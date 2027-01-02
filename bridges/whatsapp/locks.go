package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"net"
	"os"
	"runtime/debug"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waServerSync"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	waLog "go.mau.fi/whatsmeow/util/log"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/networkid"
	"maunium.net/go/mautrix/event"
	"maunium.net/go/mautrix/id"

	"go.mau.fi/mautrix-whatsapp/pkg/connector"
	"go.mau.fi/mautrix-whatsapp/pkg/waid"
)

// lockedThere is the state event that says in a chat's room whether it is locked on the
// phone. crates/inbox/src/locks.rs reads it.
var lockedThere = event.Type{Type: "org.local_inbox.locked", Class: event.StateEventType}

type lockedContent struct {
	Locked bool `json:"locked"`
}

// What is known of the locks of one login. It is kept in a file beside the bridge's
// database, not in it.
type loginLocks struct {
	// The device those from before this program were asked for with: a new login is a new
	// one. That is done once, and again only if the connection broke meanwhile.
	Asked string `json:"asked"`
	// How often that began since there was an answer.
	Tries int `json:"tries,omitempty"`
	// How far the bridge had read them when this program last listened. If it is further at
	// a start, the ordinary bridge ran in between, and they are asked for once more.
	Version uint64 `json:"version"`
	// By chat, as WhatsApp names it.
	Chats map[string]*lock `json:"chats"`
	// Counts what is heard.
	Heard int64 `json:"heard"`
}

type lock struct {
	Locked bool `json:"locked"`
	// The room that knows. A chat that was deleted gets another one with its next message.
	Told id.RoomID `json:"told,omitempty"`
	// What was heard later counts more. 0: it was locked and isn't on the phone's list any
	// more, but may be there under a name of which nobody knows yet whose it is.
	Heard int64 `json:"heard"`
}

// looks: its room may not know it yet, or may be another one by now. One that isn't locked
// needs nothing from a new room.
func (l *lock) looks() bool { return l.Locked || l.Told == "" }

// last is what was heard last of a chat, and under which of its names: with one person
// WhatsApp may say it now under the one and later under the other.
func (k *loginLocks) last(names []types.JID) (name string, is lock) {
	for _, one := range names {
		known := k.Chats[one.String()]
		if known != nil && (name == "" || known.Heard > is.Heard || known.Heard == is.Heard && known.Locked) {
			name, is = one.String(), *known
		}
	}
	return name, is
}

type locks struct {
	lock   sync.Mutex
	path   string
	logins map[networkid.UserLoginID]*loginLocks
	// For which something is done later already. Who logs in anew is another one.
	again, notes map[*bridgev2.UserLogin]bool
	soon         map[string]bool // chats
	// Everything that takes time, in the order it came in.
	work chan func()

	wait func(time.Duration, func())
	room func(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) (id.RoomID, error)
	tell func(ctx context.Context, room id.RoomID, locked bool) error
	page func(ctx context.Context, cli *whatsmeow.Client, from uint64, snapshot bool) (*appstate.PatchList, error)
	here func(*whatsmeow.Client) bool
}

const (
	// The first minute after connecting belongs to the bridge.
	asksAfter = time.Minute
	// If the connection broke before all of it was there.
	tries = 3
	// Chats from before get their room without a message, some much later. It is looked up
	// on this Mac.
	triesAgain = 5 * time.Minute
	// So much can come at once that it is noted only after a while how far that was.
	notesAfter = 10 * time.Second
	// As many pages as there can be of what was locked before.
	pages = 50
)

// A locked chat that gets a new room says so from the start (bot.go). If that failed, it is
// looked up so long after a message there.
var makesRoom = []time.Duration{time.Second, 2 * time.Second, 4 * time.Second}

var errNoRoom = errors.New("the chat has no room yet")

func newLocks() *locks {
	l := &locks{
		logins: make(map[networkid.UserLoginID]*loginLocks),
		again:  make(map[*bridgev2.UserLogin]bool),
		notes:  make(map[*bridgev2.UserLogin]bool),
		soon:   make(map[string]bool),
		work:   make(chan func(), 1000),
		wait:   func(d time.Duration, f func()) { time.AfterFunc(d, f) },
		page: func(ctx context.Context, cli *whatsmeow.Client, from uint64, snapshot bool) (*appstate.PatchList, error) {
			return cli.DangerousInternals().FetchAppStatePatches(ctx, appstate.WAPatchRegularLow, from, snapshot)
		},
		here: func(cli *whatsmeow.Client) bool { return cli.IsConnected() && cli.IsLoggedIn() },
	}
	go func() {
		for f := range l.work {
			f()
		}
	}()
	return l
}

func (l *locks) opens(br *bridgev2.Bridge, path string) {
	l.room = func(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) (id.RoomID, error) {
		return roomOf(ctx, br, login, chat)
	}
	l.tell = func(ctx context.Context, room id.RoomID, locked bool) error {
		_, err := br.Bot.SendState(ctx, room, lockedThere, "", &event.Content{Parsed: &lockedContent{Locked: locked}}, time.Now())
		return err
	}
	if err := l.reads(path); err != nil {
		br.Log.Warn().Err(err).Msg("What is locked can't be read, so it is asked for once more")
	}
}

// reads what was known. What can't be read is as if it had never been there.
func (l *locks) reads(path string) error {
	l.lock.Lock()
	defer l.lock.Unlock()
	l.path = path
	text, err := os.ReadFile(path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	var logins map[networkid.UserLoginID]*loginLocks
	if err == nil {
		err = json.Unmarshal(text, &logins)
	}
	if err != nil {
		return err
	}
	for login, of := range logins {
		if of == nil {
			continue
		}
		for chat, known := range of.Chats {
			if known == nil {
				delete(of.Chats, chat)
				of.Asked = ""
			}
		}
		l.logins[login] = of
	}
	return nil
}

// Call it with the lock held.
func (l *locks) save() error {
	text, err := json.Marshal(l.logins)
	if err != nil {
		return err
	}
	half := l.path + ".tmp"
	if err = os.WriteFile(half, text, 0o600); err != nil {
		return err
	}
	return os.Rename(half, l.path)
}

// Call it with the lock held.
func (l *locks) of(login networkid.UserLoginID) *loginLocks {
	if l.logins[login] == nil {
		l.logins[login] = &loginLocks{}
	}
	if l.logins[login].Chats == nil {
		l.logins[login].Chats = make(map[string]*lock)
	}
	return l.logins[login]
}

// known lets f see what is known of a login. Here and in the two below the lock is given
// back whatever happens in f: the connection would wait for it forever.
func (l *locks) known(login *bridgev2.UserLogin, f func(*loginLocks)) {
	l.lock.Lock()
	defer l.lock.Unlock()
	f(l.of(login.ID))
}

// changes what is known, and keeps it.
func (l *locks) changes(login *bridgev2.UserLogin, f func(*loginLocks)) error {
	l.lock.Lock()
	defer l.lock.Unlock()
	f(l.of(login.ID))
	err := l.save()
	if err != nil {
		login.Log.Err(err).Msg("What is locked can't be kept")
	}
	return err
}

// once says whether nobody does it yet, and that somebody does now, or doesn't any more.
func once[K comparable](l *locks, doing map[K]bool, what K, does bool) bool {
	l.lock.Lock()
	defer l.lock.Unlock()
	is := doing[what]
	if does {
		doing[what] = true
	} else {
		delete(doing, what)
	}
	return !is
}

// later does it after everything before. If there is no room for it the connection must not
// wait, so then it is let go.
func (l *locks) later(login *bridgev2.UserLogin, f func()) {
	select {
	case l.work <- func() {
		// The bridge goes on, whatever WhatsApp sent here.
		defer func() {
			if err := recover(); err != nil {
				login.Log.Error().Any("panic", err).Bytes("stack", debug.Stack()).Msg("Following which chats are locked failed")
			}
		}()
		f()
	}:
	default:
		login.Log.Warn().Msg("Too much at once to follow which chats are locked")
	}
}

// hears never holds up the connection: it is called from it. It is made before there is one.
func (l *locks) hears(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) whatsmeow.EventHandler {
	l.begins(ctx, login, cli)
	ctx = login.Log.WithContext(login.Bridge.BackgroundCtx)
	asks := func() {
		l.wait(asksAfter, func() { l.later(login, func() { l.asksOnce(ctx, login, cli) }) })
	}
	return func(evt any) {
		switch evt := evt.(type) {
		case *events.AppState:
			if chat, locked, ok := lockIn(appstate.Mutation{Operation: waServerSync.SyncdMutation_SET, Index: evt.Index, Action: evt.SyncActionValue}); ok {
				l.later(login, func() { l.is(ctx, login, chat, locked) })
			}
			l.notesVersion(ctx, login, cli)
		case *events.Message:
			// In a chat with one person either of their names may be the one that is known.
			l.looksSoon(ctx, login, evt.Info.Chat, evt.Info.SenderAlt, evt.Info.RecipientAlt)
		case *events.AppStateSyncComplete:
			// The bridge has read all of it anew, after a new login or because something was
			// wrong, and then it says nothing about single changes.
			if evt.Name == appstate.WAPatchRegularLow {
				l.later(login, func() { l.changes(login, (*loginLocks).forgetsAsking) })
				asks()
			}
		case *events.Connected:
			asks()
		}
	}
}

// lockIn reads a change of the app state, if it is about a lock.
func lockIn(m appstate.Mutation) (chat types.JID, locked, ok bool) {
	if len(m.Index) < 2 || m.Index[0] != appstate.IndexLock {
		return
	}
	chat, err := types.ParseJID(m.Index[1])
	if err != nil || chat.IsEmpty() {
		return
	}
	return chat.ToNonAD(), m.Operation == waServerSync.SyncdMutation_SET && m.Action.GetLockChatAction().GetLocked(), true
}

func (k *loginLocks) forgetsAsking() { k.Asked, k.Tries = "", 0 }

// begins sees whether the bridge has read on without this program, and whether this program
// ended while it asked.
func (l *locks) begins(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) {
	version, _, err := cli.Store.AppState.GetAppStateVersion(ctx, string(appstate.WAPatchRegularLow))
	if err != nil {
		login.Log.Err(err).Msg("How far the bridge has read what is locked isn't known")
		return
	}
	l.changes(login, func(k *loginLocks) {
		if k.Version != version {
			k.Version = version
			k.forgetsAsking()
		} else if k.Tries > 0 && k.Tries < tries {
			k.Asked = ""
		}
	})
}

// notesVersion notes after a while how far the bridge has read.
func (l *locks) notesVersion(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) {
	if !once(l, l.notes, login, true) {
		return
	}
	l.wait(notesAfter, func() {
		once(l, l.notes, login, false)
		l.later(login, func() { l.hasRead(ctx, login, cli) })
	})
}

func (l *locks) hasRead(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) {
	version, _, err := cli.Store.AppState.GetAppStateVersion(ctx, string(appstate.WAPatchRegularLow))
	if err != nil {
		login.Log.Err(err).Msg("How far the bridge has read what is locked isn't known")
		return
	}
	l.changes(login, func(k *loginLocks) { k.Version = version })
}

func (l *locks) is(ctx context.Context, login *bridgev2.UserLogin, chat types.JID, locked bool) {
	l.changes(login, func(k *loginLocks) {
		k.Heard++
		k.Chats[chat.String()] = &lock{Locked: locked, Heard: k.Heard}
	})
	l.tellRoom(ctx, login, chat)
	l.looksAgain(ctx, login)
}

// looksSoon: somebody wrote in this chat. Maybe its room is only being made.
func (l *locks) looksSoon(ctx context.Context, login *bridgev2.UserLogin, names ...types.JID) {
	for _, name := range names {
		chat, looks := name.ToNonAD(), false
		l.known(login, func(k *loginLocks) {
			known := k.Chats[chat.String()]
			looks = known != nil && known.looks()
		})
		key := string(login.ID) + " " + chat.String()
		if !looks || !once(l, l.soon, key, true) {
			continue
		}
		for n, d := range makesRoom {
			l.wait(d, func() {
				if n == 0 {
					once(l, l.soon, key, false)
				}
				l.later(login, func() { l.tellRoom(ctx, login, chat) })
			})
		}
	}
}

// looksAgain tries the chats without a room again, as long as there are any. However often
// it is called, it waits once.
func (l *locks) looksAgain(ctx context.Context, login *bridgev2.UserLogin) {
	untold := false
	l.known(login, func(k *loginLocks) {
		for _, known := range k.Chats {
			untold = untold || known.Told == "" || known.Locked && known.Heard == 0
		}
	})
	// Logged out: the next connection goes on with it.
	if !untold || connection(login) == nil || !once(l, l.again, login, true) {
		return
	}
	l.wait(triesAgain, func() {
		once(l, l.again, login, false)
		l.later(login, func() { l.tellRooms(ctx, login) })
	})
}

func (l *locks) tellRooms(ctx context.Context, login *bridgev2.UserLogin) {
	var chats []types.JID
	l.known(login, func(k *loginLocks) {
		for name, known := range k.Chats {
			if chat, err := types.ParseJID(name); err == nil && known.looks() {
				chats = append(chats, chat)
			}
		}
	})
	for _, chat := range chats {
		l.tellRoom(ctx, login, chat)
	}
	l.looksAgain(ctx, login)
}

// maybe one of these locks is for the person with this name: of neither the other name is
// known.
func maybe(ctx context.Context, login *bridgev2.UserLogin, names []types.JID, all map[string]*lock) bool {
	other := map[string]string{types.DefaultUserServer: types.HiddenUserServer, types.HiddenUserServer: types.DefaultUserServer}[names[0].Server]
	for name, is := range all {
		chat, err := types.ParseJID(name)
		if err != nil || !is.Locked || len(names) > 1 || chat.Server != other {
			continue
		}
		// It may have turned out in this moment.
		if its := namesOf(ctx, login, chat); len(its) == 1 || its[1] == names[0] {
			return true
		}
	}
	return false
}

// tellRoom tells the room this chat has now, unless it was told. What is still known under
// another name of the chat is forgotten.
func (l *locks) tellRoom(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) {
	names, known := namesOf(ctx, login, chat), 0
	var name string
	var is lock
	var all map[string]*lock
	l.known(login, func(k *loginLocks) {
		name, is = k.last(names)
		all = maps.Clone(k.Chats)
		for _, one := range names {
			if k.Chats[one.String()] != nil {
				known++
			}
		}
	})
	if known == 0 {
		return
	}
	if is.Locked && is.Heard == 0 && !maybe(ctx, login, names, all) {
		is.Locked, is.Told = false, "" // now it is clear that it isn't that one
	}
	room, err := l.room(ctx, login, chat)
	if err == nil && room != is.Told {
		err = l.tell(ctx, room, is.Locked)
	}
	if errors.Is(err, errNoRoom) {
		room = "" // also if there was one
	} else if err != nil {
		login.Log.Err(err).Msg("A room couldn't be told that its chat is locked or open")
		return
	}
	if room != is.Told || known > 1 {
		is.Told = room
		l.changes(login, func(k *loginLocks) {
			for _, one := range names {
				delete(k.Chats, one.String())
			}
			k.Chats[name] = &is
		})
	}
}

// asksOnce fetches what was locked before this program was there.
func (l *locks) asksOnce(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) {
	l.tellRooms(ctx, login)
	device, asked := cli.Store.GetJID().String(), false
	l.known(login, func(k *loginLocks) { asked = k.Asked == device })
	if asked || device == "" || !l.here(cli) {
		return // without a connection nothing was asked; the next one does
	}
	// It is noted before. If it can't be, it would ask each time.
	if l.changes(login, func(k *loginLocks) { k.Asked = device; k.Tries++ }) != nil {
		return
	}
	all, err := lockedBefore(ctx, cli.Store.AppStateKeys, waLog.Zerolog(login.Log), func(from uint64, snapshot bool) (*appstate.PatchList, error) {
		return l.page(ctx, cli, from, snapshot)
	})
	if err != nil {
		more := broke(err)
		l.changes(login, func(k *loginLocks) {
			if !more {
				k.Tries = 0
			} else if more = k.Tries < tries; more {
				k.Asked = ""
			}
		})
		login.Log.Err(err).Bool("tries_again", more).Msg("Which chats were locked before isn't known")
		return
	}
	login.Log.Info().Int("chats", len(all)).Msg("Read which chats were locked before")
	l.are(ctx, login, all)
	l.changes(login, func(k *loginLocks) { k.Tries = 0 })
	l.hasRead(ctx, login, cli)
}

// broke: the connection did, on the way, or the bridge ends. Everything else was an answer,
// also that it was asked too often, and is left at that.
func broke(err error) bool {
	var gone *whatsmeow.DisconnectedError
	var way net.Error
	return errors.As(err, &gone) || errors.As(err, &way) || errors.Is(err, whatsmeow.ErrNotConnected) ||
		errors.Is(err, whatsmeow.ErrIQTimedOut) || errors.Is(err, io.ErrUnexpectedEOF) || errors.Is(err, context.Canceled)
}

// are: so it is for all chats, and the others aren't locked. What changed since was heard
// after it and comes after it.
func (l *locks) are(ctx context.Context, login *bridgev2.UserLogin, all map[string]*lock) {
	chats := maps.Clone(all)
	l.known(login, func(k *loginLocks) { maps.Copy(chats, k.Chats) })
	for name := range chats {
		chat, err := types.ParseJID(name)
		if err != nil {
			continue
		}
		// Both are asked about the person, whatever name each of them has.
		names := namesOf(ctx, login, chat)
		there, is := (&loginLocks{Chats: all}).last(names)
		var here string
		var was lock
		l.known(login, func(k *loginLocks) { here, was = k.last(names) })
		if there == "" && was.Locked && maybe(ctx, login, names, all) {
			l.changes(login, func(k *loginLocks) { k.Chats[here].Heard = 0 })
			l.looksAgain(ctx, login)
		} else if is.Locked != was.Locked || was.Locked && was.Heard == 0 {
			l.is(ctx, login, chat, is.Locked)
		}
	}
}

// lockedBefore reads the whole state from the start, for itself: what the bridge has of it,
// and up to where, stays as it is. Only its keys are read. What is there about a chat under
// two names was heard when the phone says so.
func lockedBefore(ctx context.Context, keys store.AppStateSyncKeyStore, log waLog.Logger, page func(from uint64, snapshot bool) (*appstate.PatchList, error)) (map[string]*lock, error) {
	reader := appstate.NewProcessor(&store.Device{Log: log, AppStateKeys: keys, AppState: &inMemory{}}, log)
	var state appstate.HashState
	all := map[string]*lock{}
	for n := 0; ; n++ {
		if n == pages {
			return nil, fmt.Errorf("more than %d pages", pages)
		}
		list, err := page(state.Version, n == 0)
		if err != nil {
			return nil, err
		}
		var changes []appstate.Mutation
		changes, state, err = reader.DecodePatches(ctx, list, state, true)
		if err != nil {
			return nil, err
		}
		for _, change := range changes {
			notes(all, change)
		}
		if !list.HasMorePatches {
			break
		}
	}
	// Every login has something there. Nothing at all is an answer that went wrong, and not
	// that nothing is locked.
	if state.Version == 0 {
		return nil, errors.New("WhatsApp sent nothing")
	}
	return all, nil
}

// notes what a change says. With one that is taken away only the chat's other name still says
// something, if any.
func notes(all map[string]*lock, change appstate.Mutation) {
	chat, is, ok := lockIn(change)
	if !ok {
		return
	}
	if change.Operation == waServerSync.SyncdMutation_REMOVE {
		delete(all, chat.String())
	} else {
		all[chat.String()] = &lock{Locked: is, Heard: change.Action.GetTimestamp()}
	}
}

// inMemory stands in for the bridge's own notes of how far it is.
type inMemory struct{ macs map[string][]byte }

func (s *inMemory) PutAppStateVersion(context.Context, string, uint64, [128]byte) error { return nil }
func (s *inMemory) GetAppStateVersion(context.Context, string) (v uint64, h [128]byte, err error) {
	return
}
func (s *inMemory) DeleteAppStateVersion(context.Context, string) error { return nil }
func (s *inMemory) PutAppStateMutationMACs(_ context.Context, _ string, _ uint64, all []store.AppStateMutationMAC) error {
	if s.macs == nil {
		s.macs = make(map[string][]byte)
	}
	for _, m := range all {
		s.macs[string(m.IndexMAC)] = m.ValueMAC
	}
	return nil
}
func (s *inMemory) DeleteAppStateMutationMACs(_ context.Context, _ string, all [][]byte) error {
	for _, m := range all {
		delete(s.macs, string(m))
	}
	return nil
}
func (s *inMemory) GetAppStateMutationMAC(_ context.Context, _ string, index []byte) ([]byte, error) {
	return s.macs[string(index)], nil
}

// namesOf a chat: with one person it may be known by their number and by their hidden id.
func namesOf(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) []types.JID {
	names := []types.JID{chat}
	if cli := connection(login); cli != nil {
		var other types.JID
		switch chat.Server {
		case types.HiddenUserServer:
			other, _ = cli.Store.LIDs.GetPNForLID(ctx, chat)
		case types.DefaultUserServer:
			other, _ = cli.Store.LIDs.GetLIDForPN(ctx, chat)
		}
		if !other.IsEmpty() {
			names = append(names, other.ToNonAD())
		}
	}
	return names
}

func roomOf(ctx context.Context, br *bridgev2.Bridge, login *bridgev2.UserLogin, chat types.JID) (id.RoomID, error) {
	for _, name := range namesOf(ctx, login, chat) {
		// A group has no receiver; this finds it all the same.
		portal, err := br.GetExistingPortalByKey(ctx, networkid.PortalKey{ID: waid.MakePortalID(name), Receiver: login.ID})
		if err != nil {
			return "", err
		} else if portal != nil && portal.MXID != "" {
			return portal.MXID, nil
		}
	}
	return "", errNoRoom
}

// connection is the login's own, or nil while nobody is logged in there.
func connection(login *bridgev2.UserLogin) *whatsmeow.Client {
	if wa, ok := login.Client.(*connector.WhatsAppClient); ok && wa != nil {
		return wa.Client
	}
	return nil
}
