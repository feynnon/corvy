package main

import (
	"context"
	"net/http"
	"slices"
	"strconv"
	"sync"
	"time"

	"go.mau.fi/util/exhttp"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"maunium.net/go/mautrix"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/matrix"
	"maunium.net/go/mautrix/bridgev2/networkid"
	"maunium.net/go/mautrix/id"

	"go.mau.fi/mautrix-whatsapp/pkg/waid"
)

// said is what WhatsApp says about somebody. If they don't show it, neither is there.
type said struct {
	// Goes up with everything new; whoever asks says which one they have.
	N int `json:"n"`
	// Goes up with each new connection. The user is offline after that, until the window
	// has closed its chat and opened it again (viewing_chat).
	Connection int  `json:"connection"`
	Online     bool `json:"online"`
	// In milliseconds, 0 if it isn't known.
	LastSeen int64 `json:"last_seen"`
}

// person is the one in a chat that is open.
type person struct {
	now   said
	news  chan struct{} // closed when there is something new
	is    []types.JID   // all they are known as; none in a group
	asked bool          // on this connection
	until time.Time
}

// people are those one login asks about: one in each chat that is open. Mostly that is one
// chat; if Corvy is open twice, neither takes it from the other. They are there only as
// long as somebody asks: nothing is kept, and WhatsApp is asked about nobody else.
type people struct {
	lock       sync.Mutex
	in         map[id.RoomID]*person
	n          int // of what was new last, in any chat
	connection int
	next       time.Time // before that WhatsApp isn't asked again
	// How long a question waits for something new.
	patient time.Duration
	wait    func(time.Duration, func())
}

const (
	waits = 25 * time.Second
	// So long after the last question what comes still counts.
	forgets = time.Minute
	// By then the bridge has said on a new connection that the user is offline.
	settles = 3 * time.Second
	// WhatsApp isn't asked more often than that, whoever asks here and how. The window
	// waits as long before a chat counts as open (app/src-tauri/src/viewing.rs).
	apart = time.Second
	// So often a question looks whether the bridge ends.
	looks = 200 * time.Millisecond
)

func newPeople() *people {
	return &people{in: make(map[id.RoomID]*person), patient: waits, wait: func(d time.Duration, f func()) { time.AfterFunc(d, f) }}
}

// is tells everybody who waits. Call it with the lock held.
func (all *people) is(p *person, online bool, lastSeen int64) {
	all.n++
	p.now = said{N: all.n, Connection: all.connection, Online: online, LastSeen: lastSeen}
	close(p.news)
	p.news = make(chan struct{})
}

// looksAt says whether WhatsApp has to be asked now. `anew`: whoever asks has just opened
// the chat. Before that the user may have been offline, and WhatsApp said nothing.
func (all *people) looksAt(room id.RoomID, is []types.JID, anew bool) (ask bool) {
	all.lock.Lock()
	defer all.lock.Unlock()
	now := time.Now()
	for room, p := range all.in {
		if now.After(p.until) {
			delete(all.in, room)
		}
	}
	p := all.in[room]
	if p == nil {
		p, anew = &person{news: make(chan struct{})}, true
		all.in[room] = p
	}
	if anew {
		p.asked = false
		all.is(p, false, 0)
	}
	p.is, p.until = is, now.Add(forgets)
	ask = !p.asked && len(is) > 0
	p.asked = true
	return ask
}

func (all *people) comes(evt *events.Presence) {
	all.lock.Lock()
	defer all.lock.Unlock()
	for _, p := range all.in {
		if time.Now().After(p.until) || !slices.Contains(p.is, evt.From.ToNonAD()) {
			continue
		}
		var lastSeen int64
		if evt.Unavailable && evt.LastSeen.Unix() > 0 {
			lastSeen = evt.LastSeen.UnixMilli()
		}
		all.is(p, !evt.Unavailable, lastSeen)
	}
}

func (all *people) connects() {
	all.lock.Lock()
	all.connection++
	all.lock.Unlock()
	all.loses()
}

// loses what it knew: the connection is gone, or wasn't there for a while, or is a new one.
// So it has to be asked again.
func (all *people) loses() {
	all.lock.Lock()
	defer all.lock.Unlock()
	for _, p := range all.in {
		p.asked = false
		all.is(p, false, 0)
	}
}

// notAsked: it didn't work. The next question tries again.
func (all *people) notAsked(room id.RoomID) {
	all.lock.Lock()
	defer all.lock.Unlock()
	if p := all.in[room]; p != nil {
		p.asked = false
	}
}

// turn waits until WhatsApp may be asked. False if whoever asks here has gone by then.
func (all *people) turn(ctx context.Context) bool {
	for {
		all.lock.Lock()
		rest := time.Until(all.next)
		if rest <= 0 {
			all.next = time.Now().Add(apart)
		}
		all.lock.Unlock()
		if rest <= 0 {
			return true
		}
		select {
		case <-time.After(rest):
		case <-ctx.Done():
			return false
		}
	}
}

// after waits for something newer than what `n` was.
func (all *people) after(ctx context.Context, room id.RoomID, n int) said {
	end := time.NewTimer(all.patient)
	defer end.Stop()
	for {
		all.lock.Lock()
		now, news := said{N: all.n, Connection: all.connection}, (chan struct{})(nil)
		if p := all.in[room]; p != nil {
			now, news = p.now, p.news
		}
		all.lock.Unlock()
		if now.N != n || news == nil {
			return now
		}
		select {
		case <-news:
		case <-end.C:
			return now
		case <-ctx.Done():
			return now
		}
	}
}

// question answers one. `ask` asks WhatsApp.
func (all *people) question(ctx context.Context, room id.RoomID, is []types.JID, n int, ask func(context.Context, types.JID) error) (said, error) {
	var err error
	if all.looksAt(room, is, n < 0) {
		if !all.turn(ctx) {
			all.notAsked(room)
		} else if err = ask(ctx, is[0]); err != nil {
			all.notAsked(room)
		}
	}
	return all.after(ctx, room, n), err
}

// hears never holds up the connection: it is called from it.
func (all *people) hears(evt any) {
	switch evt := evt.(type) {
	case *events.Presence:
		all.comes(evt)
	case *events.Connected:
		all.wait(settles, all.connects)
	case *events.Disconnected, *events.KeepAliveTimeout, *events.KeepAliveRestored:
		all.loses()
	}
}

type everybody struct {
	lock sync.Mutex
	all  map[networkid.UserLoginID]*people
}

func newEverybody() *everybody {
	return &everybody{all: make(map[networkid.UserLoginID]*people)}
}

func (e *everybody) of(login networkid.UserLoginID) *people {
	e.lock.Lock()
	defer e.lock.Unlock()
	if e.all[login] == nil {
		e.all[login] = newPeople()
	}
	return e.all[login]
}

// answers GET /_matrix/provision/corvy/person/{roomID}?after=N, with the secret of the
// provisioning API like everything there. N is -1 for whoever has just opened the chat.
//
// It stands beside the others, not among them: those are all written down in the bridge's
// log, and when a question was answered there would say when somebody came online.
func (e *everybody) answers(br *bridgev2.Bridge, router *http.ServeMux, prov *matrix.ProvisioningAPI) {
	router.Handle("GET /_matrix/provision/corvy/person/{roomID}", prov.AuthMiddleware(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		portal, err := br.GetPortalByMXID(r.Context(), id.RoomID(r.PathValue("roomID")))
		if err != nil || portal == nil {
			mautrix.MNotFound.WithMessage("There is no such chat").Write(w)
			return
		}
		login, _, err := portal.FindPreferredLogin(r.Context(), prov.GetUser(r), false)
		if err != nil {
			matrix.RespondWithError(w, err, "No login for this chat")
			return
		}
		cli := connection(login)
		if cli == nil {
			mautrix.MNotFound.WithMessage("Not logged in").Write(w)
			return
		}
		n, _ := strconv.Atoi(r.URL.Query().Get("after"))
		ctx, done := untilItEnds(r.Context(), br.IsStopping)
		defer done()
		now, err := e.of(login.ID).question(ctx, portal.MXID, knownAs(ctx, login, portal.OtherUserID), n, cli.SubscribePresence)
		if err != nil {
			login.Log.Warn().Err(err).Msg("WhatsApp couldn't be asked whether somebody is online")
		}
		exhttp.WriteJSONResponse(w, http.StatusOK, now)
	})))
}

// untilItEnds: when the bridge ends it waits for what is still being answered, and only then
// takes leave of WhatsApp. macOS gives it 5 seconds for all of it. It tells nobody that it
// ends, so this looks.
func untilItEnds(ctx context.Context, ends func() bool) (context.Context, context.CancelFunc) {
	ctx, done := context.WithCancel(ctx)
	go func() {
		look := time.NewTicker(looks)
		defer look.Stop()
		for {
			select {
			case <-look.C:
				if ends() {
					done()
				}
			case <-ctx.Done():
				return
			}
		}
	}()
	return ctx, done
}

// knownAs: WhatsApp may answer with the number or with the hidden id of the same person.
func knownAs(ctx context.Context, login *bridgev2.UserLogin, user networkid.UserID) []types.JID {
	if user == "" {
		return nil
	}
	jid := waid.ParseUserID(user)
	if jid.Server != types.HiddenUserServer && jid.Server != types.DefaultUserServer {
		return nil // a bot of WhatsApp itself
	}
	return namesOf(ctx, login, jid)
}
