package main

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	_ "github.com/mattn/go-sqlite3"
	"github.com/rs/zerolog"
	"go.mau.fi/util/dbutil"

	"go.mau.fi/whatsmeow/proto/waAdv"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/bridgeconfig"
	"maunium.net/go/mautrix/bridgev2/commands"
	"maunium.net/go/mautrix/bridgev2/database"
	"maunium.net/go/mautrix/bridgev2/matrix"
	"maunium.net/go/mautrix/bridgev2/networkid"
	"maunium.net/go/mautrix/id"

	"go.mau.fi/mautrix-whatsapp/pkg/connector"
	"go.mau.fi/mautrix-whatsapp/pkg/waid"
)

// whole is the bridge as it is, started by ours, with a made-up server and a login that is
// none. It is connected to nothing.
type whole struct {
	*listening
	br    *bridgev2.Bridge
	login *bridgev2.UserLogin
	lock  sync.Mutex
	// What the server was asked to do: how, where and with what.
	asked []string
	rooms int
}

func (w *whole) ServeHTTP(out http.ResponseWriter, r *http.Request) {
	body, _ := io.ReadAll(r.Body)
	path, _ := url.PathUnescape(r.URL.EscapedPath())
	w.lock.Lock()
	w.asked = append(w.asked, r.Method+" "+path+" "+string(body))
	w.rooms++
	answer := map[string]any{"event_id": "$made-up", "room_id": fmt.Sprintf("!%d:up", w.rooms), "user_id": "@made:up"}
	w.lock.Unlock()
	if strings.Contains(path, "/state/m.room.power_levels") && r.Method == "GET" {
		answer = map[string]any{"users": map[string]any{"@whatsappbot:up": 100}}
	}
	json.NewEncoder(out).Encode(answer)
}

// saw gives back what it was asked to do there, and forgets all of it.
func (w *whole) saw(what string) (all []string) {
	w.lock.Lock()
	defer w.lock.Unlock()
	for _, one := range w.asked {
		if strings.Contains(one, what) {
			all = append(all, one)
		}
	}
	w.asked = nil
	return all
}

func start(t *testing.T) *whole {
	must := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}
	w := &whole{listening: &listening{WhatsAppConnector: &connector.WhatsAppConnector{}, people: newEverybody(), locks: newLocks()}}
	server := httptest.NewServer(w)
	t.Cleanup(server.Close)
	folder := t.TempDir()
	db, err := dbutil.NewWithDialect("file:"+filepath.Join(folder, "bridge.db")+"?_txlock=immediate", "sqlite3-fk-wal")
	must(err)
	t.Cleanup(func() { db.Close() })
	config := &bridgeconfig.Config{
		Homeserver: bridgeconfig.HomeserverConfig{Address: server.URL, Domain: "up", Software: bridgeconfig.SoftwareStandard},
		AppService: bridgeconfig.AppserviceConfig{ID: "whatsapp", ASToken: "made-up", HSToken: "made-up", UsernameTemplate: "whatsapp_{{.}}", Bot: bridgeconfig.BotUserConfig{Username: "whatsappbot"}},
	}
	ours := matrix.NewConnector(config)
	w.br = bridgev2.NewBridge("", db, zerolog.Nop(), &config.Bridge, ours, w.listening, commands.NewProcessor)
	w.br.SetBackgroundCtx(t.Context())
	must(w.br.DB.Upgrade(t.Context()))
	must(ours.StateStore.Upgrade(t.Context()))
	must(w.DeviceStore.Upgrade(t.Context()))
	must(w.WhatsAppConnector.DB.Upgrade(t.Context()))
	w.locks.opens(w.br, filepath.Join(folder, "corvy-locks.json"))
	must(w.locks.marks(w.br))

	jid, err := types.ParseJID(device)
	must(err)
	made := w.DeviceStore.NewDevice()
	made.ID = &jid
	made.Account = &waAdv.ADVSignedDeviceIdentity{Details: []byte{1}, AccountSignature: make([]byte, 64), AccountSignatureKey: make([]byte, 32), DeviceSignature: make([]byte, 64)}
	must(made.Save(t.Context()))
	owner, err := w.br.GetUserByMXID(t.Context(), "@owner:up")
	must(err)
	w.login, err = owner.NewLogin(t.Context(), &database.UserLogin{ID: "491700000009", Metadata: &waid.UserLoginMetadata{WADeviceID: jid.Device}}, nil)
	must(err)
	return w
}

// makes the bridge make a room for this chat, as it does when a message comes.
func (w *whole) makes(t *testing.T, chat types.JID) id.RoomID {
	t.Helper()
	portal, err := w.br.GetPortalByKey(t.Context(), networkid.PortalKey{ID: waid.MakePortalID(chat), Receiver: w.login.ID})
	if err != nil {
		t.Fatal(err)
	}
	kind := database.RoomTypeDM
	err = portal.CreateMatrixRoom(t.Context(), w.login, &bridgev2.ChatInfo{Type: &kind, Members: &bridgev2.ChatMemberList{IsFull: true, OtherUserID: waid.MakeUserID(chat)}})
	if err != nil {
		t.Fatal(err)
	}
	return portal.MXID
}

// deletes the chat here, as the bridge does when it is deleted on the phone.
func (w *whole) delete(t *testing.T, chat types.JID) error {
	portal, err := w.br.GetExistingPortalByKey(t.Context(), networkid.PortalKey{ID: waid.MakePortalID(chat), Receiver: w.login.ID})
	if err == nil {
		err = portal.Delete(t.Context())
	}
	return err
}

func (w *whole) done() { (&house{locks: w.locks}).done() }

// What the bridge's own connection says comes here too.
func TestListensToTheBridgesOwnConnection(t *testing.T) {
	w := start(t)
	says := connection(w.login).DangerousInternals().DispatchEvent
	all := w.people.of(w.login.ID)
	all.looksAt("!ben", []types.JID{ben}, true)
	says(&events.Presence{From: ben})
	if !what(all, "!ben").Online {
		t.Error("nobody heard that Ben is online")
	}
	says(locked(ben, true))
	w.done()
	w.locks.known(w.login, func(k *loginLocks) {
		if known := k.Chats[ben.String()]; known == nil || !known.Locked {
			t.Error("nobody heard that Ben's chat is locked")
		}
	})
	// Nobody is logged in: there is nothing to listen to.
	w.login.Metadata.(*waid.UserLoginMetadata).WADeviceID = 0
	if err := w.LoadUserLogin(t.Context(), w.login); err != nil || connection(w.login) != nil {
		t.Error(err)
	}
}

// With a chat open there is always a question waiting. The bridge waits for it when it ends,
// and macOS ends it the hard way after 5 seconds: WhatsApp would hear of nothing.
func TestAQuestionDoesntHoldUpTheEnd(t *testing.T) {
	w := start(t)
	room := w.makes(t, ben)
	// Connected, as far as anybody can tell who asks the library.
	is := reflect.ValueOf(connection(w.login)).Elem().FieldByName("isLoggedIn")
	(*atomic.Bool)(is.Addr().UnsafePointer()).Store(true)
	owner, _ := w.br.GetUserByMXID(t.Context(), "@owner:up")
	owner.Permissions.Login = true
	ours := w.br.Matrix.(*matrix.Connector)
	ours.Config.Provisioning.SharedSecret = strings.Repeat("made-up-", 5)
	router := http.NewServeMux()
	w.people.answers(w.br, router, ours.Provisioning)
	server := httptest.NewServer(router)
	defer server.Close()
	ask := func(after int) (now said) {
		question, _ := http.NewRequest("GET", fmt.Sprintf("%s/_matrix/provision/corvy/person/%s?user_id=@owner:up&after=%d", server.URL, url.PathEscape(string(room)), after), nil)
		question.Header.Set("Authorization", "Bearer "+ours.Config.Provisioning.SharedSecret)
		answer, err := http.DefaultClient.Do(question)
		if err != nil {
			t.Error(err)
			return
		}
		defer answer.Body.Close()
		if err = json.NewDecoder(answer.Body).Decode(&now); err != nil || answer.StatusCode != 200 {
			t.Error(answer.Status, err)
		}
		return now
	}
	now := ask(-1)
	done := make(chan said, 1)
	go func() { done <- ask(now.N) }()
	select {
	case said := <-done:
		t.Fatalf("there was nothing new to say, and yet: %+v", said)
	case <-time.After(2 * looks):
	}
	w.br.Stop()
	select {
	case <-done:
	case <-time.After(4 * time.Second):
		t.Error("the question is still waiting")
	}
}

// The bridge makes the room, and it is locked before anybody can look into it.
func TestTheRoomOfALockedChatSaysSoFromTheStart(t *testing.T) {
	w := start(t)
	marks := func(rooms []string) bool {
		t.Helper()
		if len(rooms) != 1 {
			t.Fatalf("the bridge makes a room, not %v", rooms)
		}
		var made struct {
			State []struct {
				Type    string          `json:"type"`
				Key     *string         `json:"state_key"`
				Content json.RawMessage `json:"content"`
			} `json:"initial_state"`
		}
		_, body, _ := strings.Cut(rooms[0], "{")
		if err := json.Unmarshal([]byte("{"+body), &made); err != nil || len(made.State) < 3 {
			t.Fatalf("all the bridge itself says there is lost: %v, %v", rooms, err)
		}
		for _, state := range made.State {
			if state.Type == "org.local_inbox.locked" {
				// As crates/inbox/src/locks.rs reads it.
				return state.Key != nil && *state.Key == "" && string(state.Content) == `{"locked":true}`
			}
		}
		return false
	}
	w.locks.is(t.Context(), w.login, ben, true)
	w.saw("")
	room := w.makes(t, ben)
	if !marks(w.saw("/createRoom")) {
		t.Error("Ben's chat is open")
	}
	// And then it needs to be told nothing.
	w.done()
	w.locks.tellRooms(t.Context(), w.login)
	w.locks.known(w.login, func(k *loginLocks) {
		if told := k.Chats[ben.String()].Told; room == "" || told != room {
			t.Errorf("it is known that %q knows, not %q", told, room)
		}
	})
	if again := w.saw("org.local_inbox.locked"); len(again) != 0 {
		t.Errorf("told once more: %v", again)
	}
	// Nobody locked Paula's.
	w.makes(t, paula)
	if marks(w.saw("/createRoom")) {
		t.Error("Paula's chat is locked")
	}
	// Mia's is locked under her number, and the bridge knows her by the hidden id.
	mia, miaToo := types.NewJID("491700000003", types.DefaultUserServer), types.NewJID("100000000000003", types.HiddenUserServer)
	if err := connection(w.login).Store.LIDs.PutLIDMapping(t.Context(), miaToo, mia); err != nil {
		t.Fatal(err)
	}
	w.locks.is(t.Context(), w.login, mia, true)
	w.saw("")
	w.makes(t, miaToo)
	if !marks(w.saw("/createRoom")) {
		t.Error("Mia's chat is open")
	}
	// It is opened under that, and the next room is open.
	w.locks.is(t.Context(), w.login, miaToo, false)
	if err := w.delete(t, miaToo); err != nil {
		t.Fatal(err)
	}
	w.saw("")
	w.makes(t, miaToo)
	if marks(w.saw("/createRoom")) {
		t.Error("Mia's chat is locked")
	}
	// Also if it turned out only now that both are the same.
	leo, leoToo := types.NewJID("491700000006", types.DefaultUserServer), types.NewJID("100000000000006", types.HiddenUserServer)
	w.locks.is(t.Context(), w.login, leo, true)
	w.locks.is(t.Context(), w.login, leoToo, false)
	if err := connection(w.login).Store.LIDs.PutLIDMapping(t.Context(), leoToo, leo); err != nil {
		t.Fatal(err)
	}
	w.saw("")
	w.makes(t, leo)
	if marks(w.saw("/createRoom")) {
		t.Error("Leo's chat is locked")
	}
	// Whatever goes wrong with us, there is a room: here the lock is never given back.
	w.locks.lock.Lock()
	w.makes(t, types.NewJID("491700000004", types.DefaultUserServer))
	w.locks.lock.Unlock()
	if marks(w.saw("/createRoom")) {
		t.Error("nobody locked that one")
	}
	w.locks.lock.Lock()
	w.locks.logins = nil // and here it panics
	w.locks.lock.Unlock()
	w.makes(t, types.NewJID("491700000005", types.DefaultUserServer))
	if marks(w.saw("/createRoom")) {
		t.Error("nobody locked that one")
	}
}

// The bridge looks in some places what its bot can do. All of it ours can as well.
func TestTheBotIsStillTheBridgesOwn(t *testing.T) {
	w := start(t)
	its := w.br.Bot.(*bot).ASIntent
	if w.br.Bot.GetMXID() != "@whatsappbot:up" {
		t.Errorf("%s", w.br.Bot.GetMXID())
	}
	for name, can := range map[string]func(any) bool{
		"lists rooms":   func(b any) bool { _, ok := b.(bridgev2.MatrixAPIWithRoomListing); return ok },
		"reads state":   func(b any) bool { _, ok := b.(bridgev2.MatrixAPIWithArbitraryRoomState); return ok },
		"reads threads": func(b any) bool { _, ok := b.(bridgev2.ThreadReadingMatrixAPI); return ok },
		"reads streams": func(b any) bool { _, ok := b.(bridgev2.StreamOrderReadingMatrixAPI); return ok },
		"marks a DM":    func(b any) bool { _, ok := b.(bridgev2.MarkAsDMMatrixAPI); return ok },
		"marks as done": func(b any) bool { _, ok := b.(bridgev2.MarkAsDoneMatrixAPI); return ok },
	} {
		if can(its) != can(w.br.Bot) {
			t.Errorf("%s: its own %v, ours %v", name, can(its), can(w.br.Bot))
		}
	}
	// The one command that wants exactly the type it was.
	owner, _ := w.br.GetUserByMXID(t.Context(), "@owner:up")
	owner.Permissions.Admin, owner.Permissions.Commands = true, true
	room := w.makes(t, ben)
	w.saw("")
	w.br.Commands.Handle(t.Context(), room, "$made-up", owner, "set-pl 50", "")
	if set := w.saw("PUT /_matrix/client/v3/rooms/" + string(room) + "/state/m.room.power_levels"); len(set) != 1 || !strings.Contains(set[0], `"@owner:up":50`) {
		t.Errorf("set-pl: %v", set)
	}
}

// Where a new version looks at what type the bot is, or takes another one, somebody has to
// see whether ours does for it.
func TestNobodyElseLooksWhatTheBotIs(t *testing.T) {
	known := []string{
		"bridge.go: br.Matrix.(botIntentGetter).BotIntent()", // before ours takes its place
		"matrix/cmdadmin.go: ce.Bot.(*ASIntent)",             // marks gives it the bridge's own
		"matrix/cmddoublepuppet.go: intent.(*ASIntent)",      // the user's
		"matrix/connector.go: br.AS.BotIntent()",
		"matrix/mxmain/legacymigrate.go: ghost.Intent.(*matrix.ASIntent)", // a ghost's
		"portal.go: intent.(StreamOrderReadingMatrixAPI)",                 // ours has these too
		"portal.go: intent.(ThreadReadingMatrixAPI)",
		"unknownrooms.go: br.Bot.(MatrixAPIWithRoomListing)",
	}
	looks := regexp.MustCompile(`[\w.]+(\.\(\w+\))?\.(\([^)]+\)|BotIntent\(\))`)
	about := regexp.MustCompile(`(?i)(bot|intent)\.\(|\*(matrix\.)?ASIntent\)$|BotIntent\(\)$`)
	var found []string
	for module, folder := range map[string]string{"maunium.net/go/mautrix": "bridgev2", "go.mau.fi/mautrix-whatsapp": "pkg"} {
		dir, err := exec.Command("go", "list", "-m", "-f", "{{.Dir}}", module).Output()
		if err != nil {
			t.Fatal(err)
		}
		root, files := filepath.Join(strings.TrimSpace(string(dir)), folder), 0
		err = filepath.WalkDir(root, func(path string, entry os.DirEntry, err error) error {
			if err != nil || !strings.HasSuffix(path, ".go") || strings.HasSuffix(path, "_test.go") {
				return err
			}
			files++
			text, err := os.ReadFile(path)
			name, _ := filepath.Rel(root, path)
			for line := range strings.Lines(string(text)) {
				if !strings.Contains(line, ".(") && !strings.Contains(line, "BotIntent()") {
					continue
				}
				for _, one := range looks.FindAllString(line, -1) {
					if about.MatchString(one) {
						found = append(found, filepath.ToSlash(name)+": "+one)
					}
				}
			}
			return err
		})
		if err != nil || files < 30 {
			t.Fatalf("read %d files of %s: %v", files, module, err)
		}
	}
	slices.Sort(found)
	if found = slices.Compact(found); !slices.Equal(found, known) {
		t.Errorf("bot.go has to do for these what the bridge's own does:\n%s", strings.Join(found, "\n"))
	}
}
