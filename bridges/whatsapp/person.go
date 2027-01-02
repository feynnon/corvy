package main

import (
	"context"
	"net/http"
	"strconv"
	"sync"
	"time"

	"go.mau.fi/util/exhttp"
	"go.mau.fi/whatsmeow"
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

// person is the one in the chat that is open. There is one for each login, and only as long
// as somebody asks: nothing is kept, and WhatsApp is asked about nobody else.
type person struct {
	lock    sync.Mutex
	news    chan struct{} // closed when there is something new
	now     said
	room    id.RoomID
	is      []types.JID // all they are known as; none in a group
	asked   bool        // on this connection
	until   time.Time
	patient time.Duration
}

const (
	// How long a question waits for something new.
	waits = 25 * time.Second
	// So long after the last question what comes still counts.
	forgets = time.Minute
	// By then the bridge has said on a new connection that the user is offline.
	settles = 3 * time.Second
)

func newPerson() *person {
	return &person{news: make(chan struct{}), patient: waits}
}

// changes tells everybody who waits. Call it with the lock held.
func (p *person) changes(to func(*said)) {
	to(&p.now)
	p.now.N++
	close(p.news)
	p.news = make(chan struct{})
}

// looksAt says whether WhatsApp has to be asked now. `anew`: whoever asks has just opened
// the chat. Before that the user may have been offline, and WhatsApp said nothing.
func (p *person) looksAt(room id.RoomID, is []types.JID, anew bool) (ask bool) {
	p.lock.Lock()
	defer p.lock.Unlock()
	if anew || p.room != room || time.Now().After(p.until) {
		p.room, p.is, p.asked = room, is, false
		p.changes(func(s *said) { s.Online, s.LastSeen = false, 0 })
	}
	p.until = time.Now().Add(forgets)
	ask = !p.asked && len(is) > 0
	p.asked = true
	return ask
}

func (p *person) comes(evt *events.Presence) {
	p.lock.Lock()
	defer p.lock.Unlock()
	if time.Now().After(p.until) {
		return
	}
	for _, jid := range p.is {
		if jid == evt.From.ToNonAD() {
			p.changes(func(s *said) {
				s.Online, s.LastSeen = !evt.Unavailable, 0
				if evt.Unavailable && evt.LastSeen.Unix() > 0 {
					s.LastSeen = evt.LastSeen.UnixMilli()
				}
			})
			return
		}
	}
}

func (p *person) connects() {
	p.lock.Lock()
	defer p.lock.Unlock()
	p.asked = false
	p.changes(func(s *said) { s.Connection++; s.Online, s.LastSeen = false, 0 })
}

// loses what it knew: the connection is gone, or wasn't there for a while. So it has to
// be asked again.
func (p *person) loses() {
	p.lock.Lock()
	defer p.lock.Unlock()
	p.asked = false
	p.changes(func(s *said) { s.Online, s.LastSeen = false, 0 })
}

// notAsked: it didn't work. The next question tries again.
func (p *person) notAsked() {
	p.lock.Lock()
	defer p.lock.Unlock()
	p.asked = false
}

// after waits for something newer than what `n` was.
func (p *person) after(ctx context.Context, n int) said {
	end := time.NewTimer(p.patient)
	defer end.Stop()
	for {
		p.lock.Lock()
		now, news := p.now, p.news
		p.lock.Unlock()
		if now.N != n {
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

type people struct {
	lock sync.Mutex
	all  map[networkid.UserLoginID]*person
}

func newPeople() *people {
	return &people{all: make(map[networkid.UserLoginID]*person)}
}

func (all *people) of(login networkid.UserLoginID) *person {
	all.lock.Lock()
	defer all.lock.Unlock()
	if all.all[login] == nil {
		all.all[login] = newPerson()
	}
	return all.all[login]
}

// hears never holds up the connection: it is called from it.
func (all *people) hears(login *bridgev2.UserLogin, cli *whatsmeow.Client) whatsmeow.EventHandler {
	p := all.of(login.ID)
	return func(evt any) {
		switch evt := evt.(type) {
		case *events.Presence:
			p.comes(evt)
		case *events.Connected:
			time.AfterFunc(settles, p.connects)
		case *events.Disconnected, *events.KeepAliveTimeout, *events.KeepAliveRestored:
			p.loses()
		}
	}
}

// answers GET /_matrix/provision/corvy/person/{roomID}?after=N, with the secret of the
// provisioning API like everything there. N is -1 for whoever has just opened the chat.
func (all *people) answers(br *bridgev2.Bridge, prov *matrix.ProvisioningAPI) {
	prov.Router.HandleFunc("GET /corvy/person/{roomID}", func(w http.ResponseWriter, r *http.Request) {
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
		p := all.of(login.ID)
		n, _ := strconv.Atoi(r.URL.Query().Get("after"))
		if is := knownAs(r.Context(), cli, portal.OtherUserID); p.looksAt(portal.MXID, is, n < 0) {
			if err = cli.SubscribePresence(r.Context(), is[0]); err != nil {
				p.notAsked()
				login.Log.Warn().Err(err).Msg("WhatsApp couldn't be asked whether somebody is online")
			}
		}
		exhttp.WriteJSONResponse(w, http.StatusOK, p.after(r.Context(), n))
	})
}

// knownAs: WhatsApp may answer with the number or with the hidden id of the same person.
func knownAs(ctx context.Context, cli *whatsmeow.Client, user networkid.UserID) []types.JID {
	if user == "" {
		return nil
	}
	jid := waid.ParseUserID(user)
	is := []types.JID{jid}
	var other types.JID
	switch jid.Server {
	case types.HiddenUserServer:
		other, _ = cli.Store.LIDs.GetPNForLID(ctx, jid)
	case types.DefaultUserServer:
		other, _ = cli.Store.LIDs.GetLIDForPN(ctx, jid)
	default:
		return nil // a bot of WhatsApp itself
	}
	if !other.IsEmpty() {
		is = append(is, other.ToNonAD())
	}
	return is
}
