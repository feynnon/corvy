package main

import (
	"context"
	"sync"
	"sync/atomic"
	"testing"
	"testing/synctest"
	"time"

	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	"maunium.net/go/mautrix/id"
)

var (
	ben      = types.NewJID("491700000001", types.DefaultUserServer)
	benToo   = types.NewJID("100000000000001", types.HiddenUserServer)
	paula    = types.NewJID("491700000002", types.DefaultUserServer)
	lastSeen = time.Date(2026, 12, 30, 14, 2, 0, 0, time.UTC)
)

func what(all *people, room id.RoomID) said {
	all.lock.Lock()
	defer all.lock.Unlock()
	if p := all.in[room]; p != nil {
		return p.now
	}
	return said{}
}

func TestOnlyThePersonInTheOpenChat(t *testing.T) {
	all := newPeople()
	all.comes(&events.Presence{From: ben})
	if len(all.in) != 0 {
		t.Fatal("nobody asked, and yet something is known")
	}
	if !all.looksAt("!ben", []types.JID{ben, benToo}, false) {
		t.Fatal("WhatsApp has to be asked")
	}
	if all.looksAt("!ben", []types.JID{ben, benToo}, false) {
		t.Fatal("once is enough")
	}
	all.comes(&events.Presence{From: paula})
	if what(all, "!ben").Online {
		t.Fatal("that was somebody else")
	}
	all.comes(&events.Presence{From: benToo})
	if !what(all, "!ben").Online {
		t.Fatal("the hidden id is the same person")
	}
	all.comes(&events.Presence{From: ben, Unavailable: true, LastSeen: lastSeen})
	if now := what(all, "!ben"); now.Online || now.LastSeen != lastSeen.UnixMilli() {
		t.Fatalf("offline since then, not %+v", now)
	}
	// Who hides it is only said to be gone.
	all.comes(&events.Presence{From: ben, Unavailable: true})
	if now := what(all, "!ben"); now.Online || now.LastSeen != 0 {
		t.Fatalf("nothing is known, not %+v", now)
	}
	all.comes(&events.Presence{From: ben})
	if all.looksAt("!group", nil, true) {
		t.Fatal("WhatsApp is never asked about a group")
	}
	if what(all, "!group").Online {
		t.Fatal("that was another chat")
	}
}

func TestWhatNobodyAsksForIsForgotten(t *testing.T) {
	all := newPeople()
	all.looksAt("!ben", []types.JID{ben}, false)
	all.comes(&events.Presence{From: ben})
	n := what(all, "!ben").N
	all.in["!ben"].until = time.Now().Add(-time.Second)
	all.comes(&events.Presence{From: ben, Unavailable: true, LastSeen: lastSeen})
	if what(all, "!ben").LastSeen != 0 {
		t.Fatal("nobody asked any more")
	}
	all.looksAt("!paula", []types.JID{paula}, false)
	if len(all.in) != 1 {
		t.Fatal("nothing is kept of a chat that was closed")
	}
	if !all.looksAt("!ben", []types.JID{ben}, false) || what(all, "!ben").Online {
		t.Fatal("after a while it starts anew")
	}
	if what(all, "!ben").N == n {
		t.Fatal("whoever was away has to hear that it isn't known any more")
	}
}

func TestANewConnectionStartsAnew(t *testing.T) {
	all := newPeople()
	all.looksAt("!ben", []types.JID{ben}, false)
	all.comes(&events.Presence{From: ben})
	all.connects()
	if now := what(all, "!ben"); now.Online || now.Connection != 1 {
		t.Fatalf("nothing is known on a new connection, not %+v", now)
	}
	if !all.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("WhatsApp has to be asked again")
	}
	all.looksAt("!paula", []types.JID{paula}, true)
	if now := what(all, "!paula"); now.Connection != 1 {
		t.Fatalf("it is the same one for every chat, not %+v", now)
	}
}

// Who opens the chat again was away in between, and WhatsApp said nothing then.
func TestWhoOpensItAnewGetsNothingOld(t *testing.T) {
	all := newPeople()
	all.looksAt("!ben", []types.JID{ben}, true)
	all.comes(&events.Presence{From: ben})
	if !all.looksAt("!ben", []types.JID{ben}, true) || what(all, "!ben").Online {
		t.Fatal("that was before")
	}
}

func TestWithoutAConnectionNothingIsKnown(t *testing.T) {
	all := newPeople()
	all.looksAt("!ben", []types.JID{ben}, false)
	all.comes(&events.Presence{From: ben})
	n := what(all, "!ben").N
	all.loses()
	if now := what(all, "!ben"); now.Online || now.N == n || now.Connection != 0 {
		t.Fatalf("whoever waits has to hear of it: %+v", now)
	}
	if !all.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("WhatsApp has to be asked again")
	}
	all.notAsked("!ben")
	if !all.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("and again, if that didn't work")
	}
}

func TestAQuestionWaitsForNews(t *testing.T) {
	all := newPeople()
	all.looksAt("!ben", []types.JID{ben}, false)
	n := what(all, "!ben").N
	// What is new already comes at once.
	if now := all.after(t.Context(), "!ben", n-1); now.N != n {
		t.Fatalf("%+v", now)
	}
	go func() {
		time.Sleep(20 * time.Millisecond)
		all.comes(&events.Presence{From: ben})
	}()
	if now := all.after(t.Context(), "!ben", n); !now.Online {
		t.Fatalf("it should have waited, not said %+v", now)
	}
	// And nothing new ends by itself, also when whoever asked has gone.
	all.patient = 20 * time.Millisecond
	if now := all.after(t.Context(), "!ben", n+1); now.N != n+1 {
		t.Fatalf("%+v", now)
	}
	all.patient = time.Hour
	gone, stop := context.WithCancel(t.Context())
	stop()
	all.after(gone, "!ben", n+1)
}

// program asks like the window does, one question after the other, until the end.
func program(ctx context.Context, all *people, room id.RoomID, is types.JID, always bool, ask func(context.Context, types.JID) error) (answers int) {
	for n := -1; ctx.Err() == nil; answers++ {
		now, _ := all.question(ctx, room, []types.JID{is}, n, ask)
		if !always {
			n = now.N
		}
	}
	return answers
}

// Two windows with a chat each: neither takes it from the other, so WhatsApp is asked once
// about each, and nobody goes round in circles.
func TestTwoProgramsWithAChatEach(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		all := newPeople()
		ctx, stop := context.WithTimeout(t.Context(), time.Hour)
		defer stop()
		var asked atomic.Int32
		ask := func(context.Context, types.JID) error { asked.Add(1); return nil }
		var both sync.WaitGroup
		for room, is := range map[id.RoomID]types.JID{"!ben": ben, "!paula": paula} {
			both.Go(func() {
				// An hour, with an answer every 25 seconds, and one at once at the start.
				if n := program(ctx, all, room, is, false, ask); n > 146 {
					t.Errorf("%d answers", n)
				}
			})
		}
		both.Wait()
		if asked.Load() != 2 {
			t.Errorf("asked %d times", asked.Load())
		}
	})
}

// However wrong a program is that asks here: not more than once a second.
func TestWhatsAppIsNotAskedMoreOften(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		all := newPeople()
		ctx, stop := context.WithTimeout(t.Context(), 10*apart-time.Millisecond)
		defer stop()
		var asked atomic.Int32
		ask := func(context.Context, types.JID) error { asked.Add(1); return nil }
		var every sync.WaitGroup
		for _, room := range []id.RoomID{"!one", "!two", "!two", "!three"} {
			every.Go(func() { program(ctx, all, room, ben, true, ask) })
		}
		every.Wait()
		if asked.Load() != 10 {
			t.Errorf("asked %d times", asked.Load())
		}
		// Whoever has gone by their turn isn't asked for, and the next one is.
		asked.Store(0)
		all.question(ctx, "!paula", []types.JID{paula}, -1, ask)
		all.patient = 0
		if asked.Load() != 0 {
			t.Error("nobody waits for that")
		}
		if all.question(t.Context(), "!paula", []types.JID{paula}, 0, ask); asked.Load() != 1 {
			t.Errorf("asked %d times", asked.Load())
		}
	})
}

func TestHearsWhatTheConnectionSays(t *testing.T) {
	all := newPeople()
	var connects func()
	all.wait = func(d time.Duration, f func()) {
		if d != settles {
			t.Errorf("waits %s", d)
		}
		connects = f
	}
	all.looksAt("!ben", []types.JID{ben}, true)
	for _, over := range []any{&events.Disconnected{}, &events.KeepAliveTimeout{}, &events.KeepAliveRestored{}} {
		all.hears(&events.Presence{From: ben})
		if !what(all, "!ben").Online {
			t.Fatal("Ben is there")
		}
		if all.hears(over); what(all, "!ben").Online {
			t.Errorf("after %T nobody knows", over)
		}
	}
	all.hears(&events.Connected{})
	if what(all, "!ben").Connection != 0 {
		t.Error("first the bridge says that the user is offline")
	}
	if connects(); what(all, "!ben").Connection != 1 {
		t.Error("that was a new one")
	}
}
