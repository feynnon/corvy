package main

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waServerSync"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	waLog "go.mau.fi/whatsmeow/util/log"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/database"
	"maunium.net/go/mautrix/id"

	"go.mau.fi/mautrix-whatsapp/pkg/connector"
)

// oneKey is what a login has to read its app state with. Nothing may be written there.
type oneKey struct{ t *testing.T }

var keyID = []byte("made up")

func (k oneKey) PutAppStateSyncKey(context.Context, []byte, store.AppStateSyncKey) error {
	k.t.Fatal("the bridge's keys are only read")
	return nil
}
func (k oneKey) GetAppStateSyncKey(_ context.Context, id []byte) (*store.AppStateSyncKey, error) {
	if !bytes.Equal(id, keyID) {
		return nil, nil
	}
	return &store.AppStateSyncKey{Data: bytes.Repeat([]byte{7}, 32)}, nil
}
func (k oneKey) GetLatestAppStateSyncKeyID(context.Context) ([]byte, error) { return keyID, nil }
func (k oneKey) GetAllAppStateSyncKeys(context.Context) ([]*store.AppStateSyncKey, error) {
	return nil, nil
}

func locking(chat types.JID, locked bool) appstate.MutationInfo {
	return appstate.MutationInfo{
		Index:   []string{appstate.IndexLock, chat.String()},
		Version: 7,
		Value:   &waSyncAction.SyncActionValue{LockChatAction: &waSyncAction.LockChatAction{Locked: proto.Bool(locked)}},
	}
}

// sent makes what WhatsApp would send: each group of changes as one patch on its own page.
func sent(t *testing.T, pages ...[]appstate.MutationInfo) []*appstate.PatchList {
	phone := appstate.NewProcessor(&store.Device{Log: waLog.Noop, AppStateKeys: oneKey{t}, AppState: &inMemory{}}, waLog.Noop)
	var state appstate.HashState
	var out []*appstate.PatchList
	for n, changes := range pages {
		text, err := phone.EncodePatch(t.Context(), keyID, state, appstate.PatchInfo{Type: appstate.WAPatchRegularLow, Mutations: changes, Timestamp: time.UnixMilli(int64(n + 1))})
		if err != nil {
			t.Fatal(err)
		}
		patch := &waServerSync.SyncdPatch{}
		if err = proto.Unmarshal(text, patch); err != nil {
			t.Fatal(err)
		}
		patch.Version = &waServerSync.SyncdVersion{Version: proto.Uint64(uint64(n + 1))}
		list := &appstate.PatchList{Name: appstate.WAPatchRegularLow, HasMorePatches: n < len(pages)-1, Patches: []*waServerSync.SyncdPatch{patch}}
		if _, state, err = phone.DecodePatches(t.Context(), list, state, true); err != nil {
			t.Fatal(err)
		}
		out = append(out, list)
	}
	return out
}

// shut are those that are locked.
func shut(all map[string]*lock) (names []string) {
	for name, is := range all {
		if is.Locked {
			names = append(names, name)
		}
	}
	slices.Sort(names)
	return names
}

func TestReadsWhatWasLockedBefore(t *testing.T) {
	group := types.NewJID("120363000000000001", types.GroupServer)
	muted := appstate.MutationInfo{
		Index: []string{appstate.IndexMute, paula.String()}, Version: 2,
		Value: &waSyncAction.SyncActionValue{MuteAction: &waSyncAction.MuteAction{Muted: proto.Bool(true)}},
	}
	lists := sent(t,
		[]appstate.MutationInfo{locking(ben, true), muted},
		[]appstate.MutationInfo{locking(paula, true), locking(group, true)},
		[]appstate.MutationInfo{locking(paula, false)},
	)
	var asked []uint64
	all, err := lockedBefore(t.Context(), oneKey{t}, waLog.Noop, func(from uint64, snapshot bool) (*appstate.PatchList, error) {
		if snapshot != (from == 0) {
			t.Fatal("only the first page starts from the beginning")
		}
		asked = append(asked, from)
		return lists[from], nil
	})
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(shut(all), []string{group.String(), ben.String()}) {
		t.Fatalf("Ben and the group are locked, not %v", all)
	}
	if len(asked) != 3 {
		t.Fatalf("three pages, not %v", asked)
	}
}

func TestBelievesNothingThatIsntSigned(t *testing.T) {
	lists := sent(t, []appstate.MutationInfo{locking(ben, true)})
	lists[0].Patches[0].PatchMAC[0]++
	if all, err := lockedBefore(t.Context(), oneKey{t}, waLog.Noop, func(uint64, bool) (*appstate.PatchList, error) { return lists[0], nil }); err == nil {
		t.Fatalf("that was tampered with, and yet: %v", all)
	}
	// Nor does it go round in circles.
	n := 0
	if _, err := lockedBefore(t.Context(), oneKey{t}, waLog.Noop, func(uint64, bool) (*appstate.PatchList, error) {
		n++
		return &appstate.PatchList{Name: appstate.WAPatchRegularLow, HasMorePatches: true}, nil
	}); err == nil || n != pages {
		t.Fatalf("it has to end, after %d: %v", n, err)
	}
}

func TestLockIn(t *testing.T) {
	set, remove := waServerSync.SyncdMutation_SET, waServerSync.SyncdMutation_REMOVE
	yes := &waSyncAction.SyncActionValue{LockChatAction: &waSyncAction.LockChatAction{Locked: proto.Bool(true)}}
	for name, c := range map[string]struct {
		change     appstate.Mutation
		locked, ok bool
	}{
		"locked":         {appstate.Mutation{Operation: set, Index: []string{"lock", ben.String()}, Action: yes}, true, true},
		"taken away":     {appstate.Mutation{Operation: remove, Index: []string{"lock", ben.String()}, Action: yes}, false, true},
		"without words":  {appstate.Mutation{Operation: set, Index: []string{"lock", ben.String()}}, false, true},
		"something else": {appstate.Mutation{Operation: set, Index: []string{"mute", ben.String()}, Action: yes}, false, false},
		"no chat":        {appstate.Mutation{Operation: set, Index: []string{"lock"}, Action: yes}, false, false},
	} {
		chat, locked, ok := lockIn(c.change)
		if locked != c.locked || ok != c.ok || ok && chat != ben {
			t.Errorf("%s: %v %v %v", name, chat, locked, ok)
		}
	}
}

const device = "491700000009:12@s.whatsapp.net"

// house is a made-up bridge with its rooms, and what each was told. Time goes by only when
// a test says so.
type house struct {
	*locks
	login *bridgev2.UserLogin
	cli   *whatsmeow.Client
	rooms map[types.JID]id.RoomID
	names names
	told  map[id.RoomID][]bool
	later map[time.Duration][]func()
	// What WhatsApp answers, and how often it was asked.
	pages []*appstate.PatchList
	err   error
	asked int
}

// names has the other name of somebody: for a number the hidden id, and for that the number.
type names struct {
	store.LIDStore // the rest nobody needs
	other          map[types.JID]types.JID
}

func (n names) GetPNForLID(_ context.Context, id types.JID) (types.JID, error) {
	return n.other[id], nil
}
func (n names) GetLIDForPN(_ context.Context, number types.JID) (types.JID, error) {
	return n.other[number], nil
}

// version is how far the bridge has read.
type version struct {
	inMemory
	is uint64
}

func (v *version) GetAppStateVersion(_ context.Context, name string) (uint64, [128]byte, error) {
	if name != string(appstate.WAPatchRegularLow) {
		panic("it isn't about " + name)
	}
	return v.is, [128]byte{}, nil
}

func build(t *testing.T, path string, at uint64) *house {
	jid, err := types.ParseJID(device)
	if err != nil {
		t.Fatal(err)
	}
	h := &house{locks: newLocks(), rooms: map[types.JID]id.RoomID{}, names: names{other: map[types.JID]types.JID{}}, told: map[id.RoomID][]bool{}, later: map[time.Duration][]func(){}}
	h.cli = &whatsmeow.Client{Store: &store.Device{ID: &jid, AppStateKeys: oneKey{t}, AppState: &version{is: at}, LIDs: h.names}}
	h.login = &bridgev2.UserLogin{
		UserLogin: &database.UserLogin{ID: "491700000009"},
		Client:    &connector.WhatsAppClient{Client: h.cli},
		Bridge:    &bridgev2.Bridge{BackgroundCtx: t.Context()},
	}
	if err = h.reads(path); err != nil {
		t.Fatal(err)
	}
	h.here = func(*whatsmeow.Client) bool { return true }
	h.room = func(ctx context.Context, login *bridgev2.UserLogin, chat types.JID) (id.RoomID, error) {
		for _, name := range namesOf(ctx, login, chat) {
			if h.rooms[name] != "" {
				return h.rooms[name], nil
			}
		}
		return "", errNoRoom
	}
	h.tell = func(_ context.Context, room id.RoomID, locked bool) error {
		h.told[room] = append(h.told[room], locked)
		return nil
	}
	h.page = func(_ context.Context, _ *whatsmeow.Client, from uint64, _ bool) (*appstate.PatchList, error) {
		if from == 0 {
			h.asked++
		}
		if h.err != nil {
			return nil, h.err
		}
		return h.pages[from], nil
	}
	h.wait = func(d time.Duration, f func()) {
		h.lock.Lock()
		defer h.lock.Unlock()
		h.later[d] = append(h.later[d], f)
	}
	return h
}

// passes lets so much time go by, and everything happen that waited for it.
func (h *house) passes(d time.Duration) {
	h.done()
	h.lock.Lock()
	now := h.later[d]
	h.later[d] = nil
	h.lock.Unlock()
	for _, f := range now {
		f()
	}
	h.done()
}

// done: everything before has happened.
func (h *house) done() {
	done := make(chan bool)
	h.work <- func() { close(done) }
	<-done
}

func (h *house) is(chat types.JID, locked bool) {
	h.locks.is(context.Background(), h.login, chat, locked)
}

func (h *house) knows(t *testing.T, room id.RoomID, want ...bool) {
	t.Helper()
	if !slices.Equal(h.told[room], want) {
		t.Fatalf("%s was told %v, not %v", room, h.told[room], want)
	}
}

func in(t *testing.T) string { return filepath.Join(t.TempDir(), "corvy-locks.json") }

func wrote(chat types.JID) *events.Message {
	return &events.Message{Info: types.MessageInfo{MessageSource: types.MessageSource{Chat: chat}}}
}

func locked(chat types.JID, locked bool) *events.AppState {
	change := locking(chat, locked)
	return &events.AppState{Index: change.Index, SyncActionValue: change.Value}
}

func TestARoomIsToldOnce(t *testing.T) {
	path := in(t)
	h := build(t, path, 5)
	h.rooms[ben] = "!ben"
	h.is(ben, true)
	h.is(paula, true)
	h.knows(t, "!ben", true)
	// Paula's comes later, and by then the bridge was started anew.
	h = build(t, path, 5)
	h.rooms[ben] = "!ben"
	h.tellRooms(t.Context(), h.login)
	h.rooms[paula] = "!paula"
	h.tellRooms(t.Context(), h.login)
	h.tellRooms(t.Context(), h.login)
	h.knows(t, "!paula", true)
	h.knows(t, "!ben")
	h.is(ben, false)
	h.knows(t, "!ben", false)
	if info, err := os.Stat(path); err != nil || info.Mode().Perm() != 0o600 {
		t.Fatalf("only for the user: %v %v", info.Mode(), err)
	}
	if _, err := os.Stat(path + ".tmp"); !errors.Is(err, os.ErrNotExist) {
		t.Fatal("something was left behind")
	}
}

// A chat is deleted, somebody writes, and it has another room: that one has to know too,
// else a locked chat is open there.
func TestANewRoomIsToldToo(t *testing.T) {
	h := build(t, in(t), 5)
	hears := h.hears(t.Context(), h.login, h.cli)
	h.rooms[ben] = "!ben"
	hears(locked(ben, true))
	h.done()
	h.knows(t, "!ben", true)
	h.rooms[ben] = "!new"
	for range 50 {
		hears(wrote(ben))
	}
	if n := len(h.later[makesRoom[0]]); n != 1 {
		t.Fatalf("%d wait for one room", n)
	}
	h.passes(makesRoom[0])
	h.knows(t, "!new", true)
	// This time it takes longer to make it, and it is known by the other name.
	h.passes(makesRoom[1])
	h.rooms[ben] = ""
	hears(&events.Message{Info: types.MessageInfo{MessageSource: types.MessageSource{Chat: benToo, SenderAlt: ben}}})
	h.passes(makesRoom[0])
	h.rooms[ben] = "!third"
	h.passes(makesRoom[1])
	h.knows(t, "!third", true)
	// What is open needs nothing, and neither does what nobody ever locked.
	hears(locked(ben, false))
	h.done()
	h.knows(t, "!third", true, false)
	h.rooms[ben] = "!fourth"
	hears(wrote(ben))
	hears(wrote(paula))
	if n := len(h.later[makesRoom[0]]); n != 0 {
		t.Fatalf("%d wait for nothing", n)
	}
}

// A locked chat may never get a room. Waiting for it must not become more with each
// connection.
func TestItWaitsOnceForARoom(t *testing.T) {
	h := build(t, in(t), 5)
	for range 3 {
		h.is(ben, true)
		for range 5 { // connections
			h.tellRooms(t.Context(), h.login)
		}
		if n := len(h.later[triesAgain]); n != 1 {
			t.Fatalf("%d are waiting", n)
		}
		h.passes(triesAgain)
	}
	h.rooms[ben] = "!ben"
	h.passes(triesAgain)
	h.knows(t, "!ben", true)
	if n := len(h.later[triesAgain]); n != 0 {
		t.Fatalf("%d still wait", n)
	}
}

func TestWhatWasReadAnewCounts(t *testing.T) {
	h := build(t, in(t), 5)
	group := types.NewJID("120363000000000001", types.GroupServer)
	h.rooms = map[types.JID]id.RoomID{ben: "!ben", paula: "!paula", group: "!group"}
	h.is(ben, true)
	h.is(paula, true)
	// A new login: Ben's was opened while nobody listened, the group's locked.
	h.are(t.Context(), h.login, map[string]*lock{paula.String(): {Locked: true}, group.String(): {Locked: true}})
	h.knows(t, "!ben", true, false)
	h.knows(t, "!paula", true)
	h.knows(t, "!group", true)
}

// WhatsApp names somebody by their number or by their hidden id, and a lock that was heard
// under the one may be heard later under the other. It is one chat, and the last word counts.
func TestBothNamesAreOneChat(t *testing.T) {
	hidden := types.NewJID("100000000000001", types.HiddenUserServer)
	meets := func(h *house) { h.names.other[ben], h.names.other[hidden] = hidden, ben }
	for _, which := range []struct{ first, then types.JID }{{ben, hidden}, {hidden, ben}} {
		name := which.first.Server + " first"
		room := func() *house {
			h := build(t, in(t), 5)
			meets(h)
			h.rooms[ben] = "!ben"
			h.is(which.first, true)
			h.knows(t, "!ben", true)
			return h
		}
		reads := func(h *house, pages ...[]appstate.MutationInfo) {
			h.pages, h.asked = sent(t, pages...), 0
			h.changes(h.login, (*loginLocks).forgetsAsking)
			h.asksOnce(t.Context(), h.login, h.cli)
			if h.asked != 1 {
				t.Fatalf("%s: asked %d times", name, h.asked)
			}
		}
		t.Run(name, func(t *testing.T) {
			// All is read anew, and it is under the other name there.
			h := room()
			reads(h, []appstate.MutationInfo{locking(which.then, true)})
			h.tellRooms(t.Context(), h.login)
			h.knows(t, "!ben", true)

			// The phone has both, and the later one counts.
			h = room()
			reads(h, []appstate.MutationInfo{locking(which.first, true)}, []appstate.MutationInfo{locking(which.then, false)})
			reads(h, []appstate.MutationInfo{locking(which.first, true)}, []appstate.MutationInfo{locking(which.then, false)})
			h.knows(t, "!ben", true, false)
			reads(h, []appstate.MutationInfo{locking(which.first, false)}, []appstate.MutationInfo{locking(which.then, true)})
			h.knows(t, "!ben", true, false, true)

			// It is opened under the other name: nothing of before stays, whether there is a room
			// or not, and the next room is open.
			for _, h = range []*house{build(t, in(t), 5), room()} {
				meets(h)
				h.is(which.first, true)
				h.is(which.then, false)
				h.known(h.login, func(k *loginLocks) {
					if len(k.Chats) != 1 || k.Chats[which.then.String()] == nil {
						t.Errorf("%d are known", len(k.Chats))
					}
				})
			}
			h.rooms[ben] = "!new"
			h.tellRooms(t.Context(), h.login)
			h.knows(t, "!ben", true, true, false)
			h.knows(t, "!new")

			// And locked again.
			h.is(which.first, true)
			h.knows(t, "!new", true)
		})
	}

	// The phone took the one away, so the other counts, however old it is.
	all := map[string]*lock{}
	for _, change := range []appstate.Mutation{
		{Operation: waServerSync.SyncdMutation_SET, Index: []string{"lock", hidden.String()}, Action: &waSyncAction.SyncActionValue{Timestamp: proto.Int64(1), LockChatAction: &waSyncAction.LockChatAction{Locked: proto.Bool(true)}}},
		{Operation: waServerSync.SyncdMutation_SET, Index: []string{"lock", ben.String()}, Action: &waSyncAction.SyncActionValue{Timestamp: proto.Int64(2)}},
	} {
		notes(all, change)
	}
	last := func() bool {
		_, is := (&loginLocks{Chats: all}).last([]types.JID{ben, hidden})
		return is.Locked
	}
	if last() {
		t.Error("it was opened later")
	}
	notes(all, appstate.Mutation{Operation: waServerSync.SyncdMutation_REMOVE, Index: []string{"lock", ben.String()}, Action: &waSyncAction.SyncActionValue{Timestamp: proto.Int64(3)}})
	if !last() {
		t.Error("only the lock is left")
	}
	// If it isn't clear which was later, it stays locked.
	all[ben.String()] = &lock{Heard: 1}
	if !last() {
		t.Error("nobody knows, and yet it is open")
	}

	// That both are the same turns out only later.
	h := build(t, in(t), 5)
	h.rooms[ben] = "!ben"
	h.is(ben, true)
	h.is(hidden, false)
	h.knows(t, "!ben", true)
	meets(h)
	h.passes(triesAgain)
	h.knows(t, "!ben", true, false)
	h.tellRooms(t.Context(), h.login)
	h.knows(t, "!ben", true, false)
	if waits := len(h.later[triesAgain]); waits != 0 {
		t.Errorf("%d still wait for a room", waits)
	}
}

// Ben's chat is locked and then missing in the phone's list, where somebody is locked of
// whom only the hidden id is known. It may be Ben.
func TestWhatIsntClearStaysLocked(t *testing.T) {
	hidden, paulas := types.NewJID("100000000000001", types.HiddenUserServer), types.NewJID("100000000000002", types.HiddenUserServer)
	group := types.NewJID("120363000000000001", types.GroupServer)
	list := func(chats ...types.JID) map[string]*lock {
		all := map[string]*lock{}
		for _, chat := range chats {
			all[chat.String()] = &lock{Locked: true, Heard: 1}
		}
		return all
	}
	path := ""
	reads := func(all map[string]*lock) *house {
		path = in(t)
		h := build(t, path, 5)
		h.names.other[paula], h.names.other[paulas] = paulas, paula
		h.rooms[ben], h.rooms[paula] = "!ben", "!paula"
		h.is(ben, true)
		h.are(t.Context(), h.login, all)
		return h
	}
	meets := func(h *house, number types.JID) {
		h.names.other[number], h.names.other[hidden] = hidden, number
	}
	leo := types.NewJID("491700000006", types.DefaultUserServer)

	// It was Ben.
	h := reads(list(hidden))
	h.passes(triesAgain)
	h.passes(triesAgain)
	h.knows(t, "!ben", true)
	meets(h, ben)
	h.tellRoom(t.Context(), h.login, ben)
	if !maybe(t.Context(), h.login, []types.JID{ben}, list(hidden)) {
		t.Error("it turned out in this moment, and it is Ben")
	}
	h.passes(triesAgain)
	h.passes(triesAgain)
	if slices.Contains(h.told["!ben"], false) {
		t.Errorf("Ben's is locked, and was told %v", h.told["!ben"])
	}
	h.is(hidden, false)
	if told := h.told["!ben"]; told[len(told)-1] {
		t.Error("it was opened")
	}

	// It was Leo, and his room knows already. The bridge was started anew meanwhile.
	h = reads(list(hidden))
	h.knows(t, "!ben", true)
	h = build(t, path, 5)
	h.rooms[ben], h.rooms[hidden] = "!ben", "!leo"
	h.tellRooms(t.Context(), h.login)
	h.passes(triesAgain)
	h.knows(t, "!leo", true)
	h.knows(t, "!ben")
	meets(h, leo)
	h.passes(triesAgain)
	h.knows(t, "!ben", false)

	// It was nobody for long: that one was opened too.
	h = reads(list(hidden))
	h.is(hidden, false)
	h.passes(triesAgain)
	h.knows(t, "!ben", true, false)

	// The next list has Ben, so it doesn't matter any more who it was.
	h = reads(list(hidden))
	h.are(t.Context(), h.login, list(hidden, ben))
	meets(h, leo)
	h.passes(triesAgain)
	if slices.Contains(h.told["!ben"], false) {
		t.Errorf("Ben's is locked, and was told %v", h.told["!ben"])
	}

	// It is clear that it isn't Ben.
	for why, all := range map[string]map[string]*lock{
		"nobody is locked":       list(),
		"Paula is":               list(paulas),
		"a group is":             list(group),
		"somebody's number is":   list(leo),
		"somebody is open there": {hidden.String(): {Heard: 1}},
	} {
		if h = reads(all); !slices.Equal(h.told["!ben"], []bool{true, false}) {
			t.Errorf("%s: Ben's was told %v", why, h.told["!ben"])
		}
	}
	h = build(t, in(t), 5)
	h.rooms[ben] = "!ben"
	h.names.other[ben] = types.NewJID("100000000000003", types.HiddenUserServer)
	h.is(ben, true)
	h.are(t.Context(), h.login, list(hidden))
	h.knows(t, "!ben", true, false)
}

// From the first connection on: what was locked before is asked for once, a minute later.
func TestAsksOnce(t *testing.T) {
	path := in(t)
	starts := func(at uint64) (*house, whatsmeow.EventHandler) {
		h := build(t, path, at)
		h.rooms = map[types.JID]id.RoomID{ben: "!ben", paula: "!paula"}
		h.pages = sent(t, []appstate.MutationInfo{locking(ben, true)})
		return h, h.hears(t.Context(), h.login, h.cli)
	}
	h, hears := starts(5)
	hears(&events.Connected{})
	h.done()
	if h.asked != 0 {
		t.Fatal("the first minute is the bridge's")
	}
	h.passes(asksAfter)
	h.knows(t, "!ben", true)
	hears(&events.Connected{})
	h.passes(asksAfter)
	if h.asked != 1 {
		t.Fatalf("asked %d times", h.asked)
	}
	// Something else changes, many times. It is noted how far that was, so nothing is asked
	// at the next start.
	h.cli.Store.AppState.(*version).is = 7
	for range 50 {
		hears(&events.AppState{Index: []string{appstate.IndexMute, paula.String()}, SyncActionValue: &waSyncAction.SyncActionValue{}})
	}
	if n := len(h.later[notesAfter]); n != 1 {
		t.Fatalf("%d want to note it", n)
	}
	h.passes(notesAfter)
	h, hears = starts(7)
	hears(&events.Connected{})
	h.passes(asksAfter)
	if h.asked != 0 {
		t.Fatal("nothing happened in between")
	}
	// The ordinary bridge ran, and read on: Ben's was opened then, Paula's locked.
	h, hears = starts(9)
	h.pages = sent(t, []appstate.MutationInfo{locking(ben, true), locking(paula, true)}, []appstate.MutationInfo{locking(ben, false)})
	hears(&events.Connected{})
	h.passes(asksAfter)
	h.knows(t, "!ben", false)
	h.knows(t, "!paula", true)
	// The bridge reads all of it anew.
	hears(&events.AppStateSyncComplete{Name: appstate.WAPatchRegularHigh})
	h.passes(asksAfter)
	if h.asked != 1 {
		t.Fatalf("that was about something else, and yet it asked %d times", h.asked)
	}
	hears(&events.AppStateSyncComplete{Name: appstate.WAPatchRegularLow})
	h.passes(asksAfter)
	if h.asked != 2 {
		t.Fatalf("asked %d times", h.asked)
	}
	// Somebody logs in anew.
	h.cli.Store.ID.Device++
	hears(&events.Connected{})
	h.passes(asksAfter)
	if h.asked != 3 {
		t.Fatalf("asked %d times", h.asked)
	}
}

func TestTriesAgainOnlyIfTheConnectionBroke(t *testing.T) {
	for name, c := range map[string]struct {
		err   error
		times int
	}{
		"it broke":             {whatsmeow.ErrIQDisconnected, tries},
		"no connection":        {fmt.Errorf("sending: %w", whatsmeow.ErrNotConnected), tries},
		"no answer":            {whatsmeow.ErrIQTimedOut, tries},
		"the file didn't come": {&url.Error{Op: "Get", Err: io.EOF}, tries},
		"too often":            {whatsmeow.ErrIQRateOverLimit, 1},
		"refused":              {whatsmeow.ErrIQForbidden, 1},
		"not the file":         {whatsmeow.ErrMediaDownloadFailedWith403, 1},
		"no key":               {appstate.ErrKeyNotFound, 1},
	} {
		path := in(t)
		h := build(t, path, 5)
		hears := h.hears(t.Context(), h.login, h.cli)
		h.err = c.err
		for range tries + 2 {
			hears(&events.Connected{})
			h.passes(asksAfter)
		}
		if h.asked != c.times {
			t.Errorf("%s: asked %d times, not %d", name, h.asked, c.times)
		}
		// And a start changes nothing about that.
		h = build(t, path, 5)
		h.hears(t.Context(), h.login, h.cli)(&events.Connected{})
		h.passes(asksAfter)
		if h.asked != 0 {
			t.Errorf("%s: asked again after a start", name)
		}
	}
	// The bridge was ended while it asked.
	path := in(t)
	h := build(t, path, 5)
	h.begins(t.Context(), h.login, h.cli)
	h.changes(h.login, func(k *loginLocks) { k.Asked, k.Tries = device, 1 })
	h = build(t, path, 5)
	h.pages = sent(t, []appstate.MutationInfo{locking(ben, true)})
	h.hears(t.Context(), h.login, h.cli)(&events.Connected{})
	h.passes(asksAfter)
	if h.asked != 1 {
		t.Error("nobody knows what was locked")
	}
	// Without a connection nothing was asked, so it doesn't count.
	h = build(t, in(t), 5)
	h.here = func(*whatsmeow.Client) bool { return false }
	h.asksOnce(t.Context(), h.login, h.cli)
	h.known(h.login, func(k *loginLocks) {
		if h.asked != 0 || k.Asked != "" || k.Tries != 0 {
			t.Errorf("%d %+v", h.asked, k)
		}
	})
}

// The file may have anything in it. Nothing waits forever because of it.
func TestAStrangeFileStopsNobody(t *testing.T) {
	path := in(t)
	for _, text := range []string{
		`null`, `{}`, `{"491700000009":null}`, `{"491700000009":{"asked":"` + device + `","version":5,"chats":null}}`,
		`{"491700000009":{"asked":"` + device + `","version":5,"chats":{"491700000001@s.whatsapp.net":null}}}`,
		`{"491700000009":{"chats":{"":{"locked":true},"@":{"locked":true}}}}`,
	} {
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
		h := build(t, path, 5)
		h.rooms[ben] = "!ben"
		h.pages = sent(t, []appstate.MutationInfo{locking(ben, true)})
		hears := h.hears(t.Context(), h.login, h.cli)
		hears(wrote(ben))
		hears(&events.Connected{})
		h.passes(asksAfter)
		hears(wrote(ben))
		if h.asked == 1 {
			h.knows(t, "!ben", true)
		} else if !strings.Contains(text, `"chats":null`) {
			t.Errorf("%s: what was locked is missing", text)
		}
	}
	if err := os.WriteFile(path, []byte(`{"4917`), 0o600); err != nil {
		t.Fatal(err)
	}
	if l := newLocks(); l.reads(path) == nil || len(l.logins) != 0 {
		t.Error("that was half a file")
	}
	// And the lock is free again, whatever happens while it is held.
	h := build(t, in(t), 5)
	h.locks.later(h.login, func() { h.changes(h.login, func(*loginLocks) { panic("made up") }) })
	h.done()
	h.hears(t.Context(), h.login, h.cli)(wrote(ben))
}

// WhatsApp answers the first question with the whole state at once, and then with what
// changed since.
func TestReadsASnapshot(t *testing.T) {
	lists := sent(t, []appstate.MutationInfo{locking(ben, true), locking(paula, true)}, []appstate.MutationInfo{locking(paula, false)})
	patch := lists[0].Patches[0]
	snapshot := &waServerSync.SyncdSnapshot{Version: patch.Version, KeyID: patch.KeyID, Mac: patch.SnapshotMAC}
	for _, change := range patch.Mutations {
		snapshot.Records = append(snapshot.Records, change.Record)
	}
	all := &appstate.PatchList{Name: appstate.WAPatchRegularLow, Snapshot: snapshot, Patches: lists[1].Patches}
	reads := func() (map[string]*lock, error) {
		return lockedBefore(t.Context(), oneKey{t}, waLog.Noop, func(from uint64, snapshot bool) (*appstate.PatchList, error) {
			if from != 0 || !snapshot {
				t.Fatal("once is enough")
			}
			return all, nil
		})
	}
	if is, err := reads(); err != nil || !slices.Equal(shut(is), []string{ben.String()}) {
		t.Fatalf("Ben's is locked, not %v: %v", is, err)
	}
	all.Patches = nil
	if is, err := reads(); err != nil || !slices.Equal(shut(is), []string{ben.String(), paula.String()}) {
		t.Fatalf("both are locked, not %v: %v", is, err)
	}
	snapshot.Mac[0]++
	if is, err := reads(); err == nil {
		t.Fatalf("that was tampered with, and yet: %v", is)
	}
}

func TestNothingAtAllIsNoAnswer(t *testing.T) {
	empty := func(uint64, bool) (*appstate.PatchList, error) {
		return &appstate.PatchList{Name: appstate.WAPatchRegularLow}, nil
	}
	if all, err := lockedBefore(t.Context(), oneKey{t}, waLog.Noop, empty); err == nil {
		t.Fatalf("that would open every chat: %v", all)
	}
}

func TestTheBridgeGoesOnWhateverHappensHere(t *testing.T) {
	login := &bridgev2.UserLogin{UserLogin: &database.UserLogin{ID: "491700000009"}}
	l, done := newLocks(), make(chan bool)
	l.later(login, func() { panic("made up") })
	l.later(login, func() { done <- true })
	<-done
}
