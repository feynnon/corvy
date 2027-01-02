package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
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
	// one. That is done once, and not again if it fails: WhatsApp isn't asked in circles.
	Asked string `json:"asked"`
	// By chat, as WhatsApp names it.
	Chats map[string]*lock `json:"chats"`
}

type lock struct {
	Locked bool `json:"locked"`
	// Its room knows. Without a room yet, it hears of it when the first message comes.
	Told bool `json:"told"`
}

type locks struct {
	lock   sync.Mutex
	path   string
	logins map[networkid.UserLoginID]*loginLocks
	// For which a room is tried again later. Who logs in anew is another one.
	again map[*bridgev2.UserLogin]bool
	// Everything that takes time, in the order it came in.
	work chan func()
	tell func(ctx context.Context, login *bridgev2.UserLogin, chat types.JID, locked bool) error
	wait func(time.Duration, func())
}

const (
	// The first minute after connecting belongs to the bridge.
	asksAfter = time.Minute
	// A chat that is new has its room by then.
	makesRoom = 10 * time.Second
	// Chats from before get theirs without a message, some much later. It is looked up on
	// this Mac.
	triesAgain = 5 * time.Minute
	// As many pages as there can be of what was locked before.
	pages = 50
)

var errNoRoom = errors.New("the chat has no room yet")

func newLocks() *locks {
	l := &locks{logins: make(map[networkid.UserLoginID]*loginLocks), again: make(map[*bridgev2.UserLogin]bool), work: make(chan func(), 1000)}
	l.wait = func(d time.Duration, f func()) { time.AfterFunc(d, f) }
	go func() {
		for f := range l.work {
			f()
		}
	}()
	return l
}

func (l *locks) opens(br *bridgev2.Bridge, path string) {
	l.path = path
	l.tell = func(ctx context.Context, login *bridgev2.UserLogin, chat types.JID, locked bool) error {
		portal, err := roomOf(ctx, br, login, chat)
		if err != nil {
			return err
		}
		_, err = br.Bot.SendState(ctx, portal.MXID, lockedThere, "", &event.Content{Parsed: &lockedContent{Locked: locked}}, time.Now())
		return err
	}
	text, err := os.ReadFile(path)
	if err == nil {
		err = json.Unmarshal(text, &l.logins)
	}
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		br.Log.Warn().Err(err).Msg("What is locked can't be read")
	}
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

// hears never holds up the connection: it is called from it.
func (l *locks) hears(login *bridgev2.UserLogin, cli *whatsmeow.Client) whatsmeow.EventHandler {
	ctx := login.Log.WithContext(login.Bridge.BackgroundCtx)
	asks := func() {
		l.wait(asksAfter, func() { l.later(login, func() { l.asksOnce(ctx, login, cli) }) })
	}
	return func(evt any) {
		switch evt := evt.(type) {
		case *events.AppState:
			if chat, locked, ok := lockIn(appstate.Mutation{Operation: waServerSync.SyncdMutation_SET, Index: evt.Index, Action: evt.SyncActionValue}); ok {
				l.later(login, func() { l.is(ctx, login, chat, locked) })
			}
		case *events.Message:
			if l.waits(login.ID, evt.Info.Chat) {
				l.wait(makesRoom, func() { l.later(login, func() { l.tellRoom(ctx, login, evt.Info.Chat.ToNonAD()) }) })
			}
		case *events.AppStateSyncComplete:
			// The bridge has read all of it anew, after a new login or because something was
			// wrong, and then it says nothing about single changes.
			if evt.Name == appstate.WAPatchRegularLow {
				l.later(login, func() { l.forgetsAsking(login) })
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

func (l *locks) waits(login networkid.UserLoginID, chat types.JID) bool {
	l.lock.Lock()
	defer l.lock.Unlock()
	known := l.of(login).Chats[chat.ToNonAD().String()]
	return known != nil && !known.Told
}

func (l *locks) is(ctx context.Context, login *bridgev2.UserLogin, chat types.JID, locked bool) {
	l.lock.Lock()
	l.of(login.ID).Chats[chat.String()] = &lock{Locked: locked}
	err := l.save()
	l.lock.Unlock()
	if err != nil {
		login.Log.Err(err).Msg("What is locked can't be kept")
	}
	l.tellRoom(ctx, login, chat)
	l.looksAgain(ctx, login)
}

// looksAgain tries the rooms that don't know it yet, as long as there are any. However often
// it is called, it waits once.
func (l *locks) looksAgain(ctx context.Context, login *bridgev2.UserLogin) {
	l.lock.Lock()
	defer l.lock.Unlock()
	if l.again[login] || len(l.untold(login.ID)) == 0 || connection(login) == nil {
		return // logged out: the next connection goes on with it
	}
	l.again[login] = true
	l.wait(triesAgain, func() {
		l.lock.Lock()
		delete(l.again, login)
		l.lock.Unlock()
		l.later(login, func() { l.tellRooms(ctx, login) })
	})
}

func (l *locks) tellRooms(ctx context.Context, login *bridgev2.UserLogin) {
	l.lock.Lock()
	untold := l.untold(login.ID)
	l.lock.Unlock()
	for _, chat := range untold {
		l.tellRoom(ctx, login, chat)
	}
	l.looksAgain(ctx, login)
}

// Call it with the lock held.
func (l *locks) untold(login networkid.UserLoginID) (chats []types.JID) {
	for name, known := range l.of(login).Chats {
		if chat, err := types.ParseJID(name); err == nil && !known.Told {
			chats = append(chats, chat)
		}
	}
	return chats
}

func (l *locks) tellRoom(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) {
	l.lock.Lock()
	known := l.of(login.ID).Chats[chat.String()]
	l.lock.Unlock()
	if known == nil || known.Told {
		return
	}
	if err := l.tell(ctx, login, chat, known.Locked); err != nil {
		if !errors.Is(err, errNoRoom) {
			login.Log.Err(err).Msg("A room couldn't be told that its chat is locked or open")
		}
		return
	}
	l.lock.Lock()
	defer l.lock.Unlock()
	known.Told = true
	if err := l.save(); err != nil {
		login.Log.Err(err).Msg("What is locked can't be kept")
	}
}

func (l *locks) forgetsAsking(login *bridgev2.UserLogin) {
	l.lock.Lock()
	defer l.lock.Unlock()
	l.of(login.ID).Asked = ""
	if err := l.save(); err != nil {
		login.Log.Err(err).Msg("What is locked can't be kept")
	}
}

// asksOnce fetches what was locked before this program was there.
func (l *locks) asksOnce(ctx context.Context, login *bridgev2.UserLogin, cli *whatsmeow.Client) {
	l.tellRooms(ctx, login)
	device := cli.Store.GetJID().String()
	if !cli.IsConnected() || !cli.IsLoggedIn() || device == "" {
		return // nothing was asked; the next connection does
	}
	l.lock.Lock()
	asked := l.of(login.ID).Asked == device
	l.of(login.ID).Asked = device
	err := l.save()
	l.lock.Unlock()
	if asked || err != nil {
		return // if it can't be noted, it would ask each time
	}
	inside := cli.DangerousInternals()
	all, err := lockedBefore(ctx, cli.Store.AppStateKeys, waLog.Zerolog(login.Log), func(from uint64, snapshot bool) (*appstate.PatchList, error) {
		return inside.FetchAppStatePatches(ctx, appstate.WAPatchRegularLow, from, snapshot)
	})
	if err != nil {
		login.Log.Err(err).Msg("Which chats were locked before isn't known")
		return
	}
	login.Log.Info().Int("locked", len(all)).Msg("Read which chats were locked before")
	l.are(ctx, login, all)
}

// are: these are locked, and no others. What changed since was heard after it and comes
// after it.
func (l *locks) are(ctx context.Context, login *bridgev2.UserLogin, all []types.JID) {
	l.lock.Lock()
	before := map[string]bool{}
	for chat, known := range l.of(login.ID).Chats {
		before[chat] = known.Locked
	}
	l.lock.Unlock()
	for _, chat := range all {
		if !before[chat.String()] {
			l.is(ctx, login, chat, true)
		}
		delete(before, chat.String())
	}
	for name, locked := range before {
		if chat, err := types.ParseJID(name); err == nil && locked {
			l.is(ctx, login, chat, false)
		}
	}
}

// lockedBefore reads the whole state from the start, for itself: what the bridge has of it,
// and up to where, stays as it is. Only its keys are read.
func lockedBefore(ctx context.Context, keys store.AppStateSyncKeyStore, log waLog.Logger, page func(from uint64, snapshot bool) (*appstate.PatchList, error)) ([]types.JID, error) {
	reader := appstate.NewProcessor(&store.Device{Log: log, AppStateKeys: keys, AppState: &inMemory{}}, log)
	var state appstate.HashState
	locked, order := map[types.JID]bool{}, []types.JID{}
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
			if chat, is, ok := lockIn(change); ok {
				if _, seen := locked[chat]; !seen {
					order = append(order, chat)
				}
				locked[chat] = is
			}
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
	var out []types.JID
	for _, chat := range order {
		if locked[chat] {
			out = append(out, chat)
		}
	}
	return out, nil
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

// roomOf finds the room of a chat, which the bridge may have under the other name of the
// same person: their number or their hidden id.
func roomOf(ctx context.Context, br *bridgev2.Bridge, login *bridgev2.UserLogin, chat types.JID) (*bridgev2.Portal, error) {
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
	for _, name := range names {
		// A group has no receiver; this finds it all the same.
		portal, err := br.GetExistingPortalByKey(ctx, networkid.PortalKey{ID: waid.MakePortalID(name), Receiver: login.ID})
		if err != nil {
			return nil, err
		} else if portal != nil && portal.MXID != "" {
			return portal, nil
		}
	}
	return nil, errNoRoom
}

// connection is the login's own, or nil while nobody is logged in there.
func connection(login *bridgev2.UserLogin) *whatsmeow.Client {
	if wa, ok := login.Client.(*connector.WhatsAppClient); ok && wa != nil {
		return wa.Client
	}
	return nil
}
