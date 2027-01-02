package main

import (
	"bytes"
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/appstate"
	"go.mau.fi/whatsmeow/proto/waServerSync"
	"go.mau.fi/whatsmeow/proto/waSyncAction"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/types"
	waLog "go.mau.fi/whatsmeow/util/log"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/database"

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
		text, err := phone.EncodePatch(t.Context(), keyID, state, appstate.PatchInfo{Type: appstate.WAPatchRegularLow, Mutations: changes})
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
	if len(all) != 2 || all[0] != ben || all[1] != group {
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

func TestARoomIsToldOnce(t *testing.T) {
	path := filepath.Join(t.TempDir(), "corvy-locks.json")
	login := &bridgev2.UserLogin{UserLogin: &database.UserLogin{ID: "491700000009"}}
	rooms := map[types.JID]bool{ben: true}
	told := map[types.JID][]bool{}
	starts := func() *locks {
		l := newLocks()
		l.opens(nil, path)
		l.tell = func(_ context.Context, _ *bridgev2.UserLogin, chat types.JID, locked bool) error {
			if !rooms[chat] {
				return errNoRoom
			}
			told[chat] = append(told[chat], locked)
			return nil
		}
		return l
	}
	l := starts()
	l.is(t.Context(), login, ben, true)
	l.is(t.Context(), login, paula, true)
	if len(told[ben]) != 1 || !told[ben][0] || l.waits(login.ID, ben) {
		t.Fatalf("Ben's room knows, not %v", told)
	}
	// Paula's comes later, and by then the bridge was started anew.
	l = starts()
	if !l.waits(login.ID, paula) || l.waits(login.ID, ben) {
		t.Fatal("only Paula's room has to be told")
	}
	l.tellRooms(t.Context(), login)
	rooms[paula] = true
	l.tellRooms(t.Context(), login)
	l.tellRooms(t.Context(), login)
	if len(told[paula]) != 1 {
		t.Fatalf("once, not %v", told[paula])
	}
	l.is(t.Context(), login, ben, false)
	if len(told[ben]) != 2 || told[ben][1] {
		t.Fatalf("open again, not %v", told[ben])
	}
	if info, err := os.Stat(path); err != nil || info.Mode().Perm() != 0o600 {
		t.Fatalf("only for the user: %v %v", info.Mode(), err)
	}
	if _, err := os.Stat(path + ".tmp"); !errors.Is(err, os.ErrNotExist) {
		t.Fatal("something was left behind")
	}
}

// A locked chat may never get a room. Waiting for it must not become more with each
// connection.
func TestItWaitsOnceForARoom(t *testing.T) {
	login := &bridgev2.UserLogin{
		UserLogin: &database.UserLogin{ID: "491700000009"},
		Client:    &connector.WhatsAppClient{Client: &whatsmeow.Client{}},
	}
	l := newLocks()
	l.opens(nil, filepath.Join(t.TempDir(), "corvy-locks.json"))
	l.tell = func(context.Context, *bridgev2.UserLogin, types.JID, bool) error { return errNoRoom }
	waiting := make(chan func(), 100)
	l.wait = func(d time.Duration, f func()) {
		if d != triesAgain {
			t.Errorf("waits %s", d)
		}
		waiting <- f
	}
	done := make(chan bool)
	for range 3 {
		l.later(login, func() { l.is(t.Context(), login, ben, true) })
		for range 5 { // connections
			l.later(login, func() { l.tellRooms(t.Context(), login) })
		}
		l.later(login, func() { done <- true })
		<-done
		if len(waiting) != 1 {
			t.Fatalf("%d are waiting", len(waiting))
		}
		(<-waiting)() // five minutes later
	}
}

// What had to be asked again still has to after a restart.
func TestAskingAgainOutlastsAStart(t *testing.T) {
	path := filepath.Join(t.TempDir(), "corvy-locks.json")
	login := &bridgev2.UserLogin{UserLogin: &database.UserLogin{ID: "491700000009"}}
	l := newLocks()
	l.opens(nil, path)
	l.of(login.ID).Asked = "491700000009:1@s.whatsapp.net"
	if err := l.save(); err != nil {
		t.Fatal(err)
	}
	l.forgetsAsking(login)
	l = newLocks()
	l.opens(nil, path)
	if asked := l.of(login.ID).Asked; asked != "" {
		t.Fatalf("%q", asked)
	}
}

func TestWhatWasReadAnewCounts(t *testing.T) {
	login := &bridgev2.UserLogin{UserLogin: &database.UserLogin{ID: "491700000009"}}
	l := newLocks()
	l.opens(nil, filepath.Join(t.TempDir(), "corvy-locks.json"))
	told := map[types.JID][]bool{}
	l.tell = func(_ context.Context, _ *bridgev2.UserLogin, chat types.JID, locked bool) error {
		told[chat] = append(told[chat], locked)
		return nil
	}
	group := types.NewJID("120363000000000001", types.GroupServer)
	l.is(t.Context(), login, ben, true)
	l.is(t.Context(), login, paula, true)
	// A new login: Ben's was opened while nobody listened, the group's locked.
	l.are(t.Context(), login, []types.JID{paula, group})
	if len(told[ben]) != 2 || told[ben][1] || len(told[paula]) != 1 || len(told[group]) != 1 || !told[group][0] {
		t.Fatalf("%v", told)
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
