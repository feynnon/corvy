package main

import (
	"context"
	"testing"
	"time"

	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
)

var (
	ben      = types.NewJID("491700000001", types.DefaultUserServer)
	benToo   = types.NewJID("100000000000001", types.HiddenUserServer)
	paula    = types.NewJID("491700000002", types.DefaultUserServer)
	lastSeen = time.Date(2026, 12, 30, 14, 2, 0, 0, time.UTC)
)

func what(p *person) said {
	p.lock.Lock()
	defer p.lock.Unlock()
	return p.now
}

func TestOnlyThePersonInTheOpenChat(t *testing.T) {
	p := newPerson()
	p.comes(&events.Presence{From: ben})
	if what(p) != (said{}) {
		t.Fatal("nobody asked, and yet something is known")
	}
	if !p.looksAt("!ben", []types.JID{ben, benToo}, false) {
		t.Fatal("WhatsApp has to be asked")
	}
	if p.looksAt("!ben", []types.JID{ben, benToo}, false) {
		t.Fatal("once is enough")
	}
	p.comes(&events.Presence{From: paula})
	if what(p).Online {
		t.Fatal("that was somebody else")
	}
	p.comes(&events.Presence{From: benToo})
	if !what(p).Online {
		t.Fatal("the hidden id is the same person")
	}
	p.comes(&events.Presence{From: ben, Unavailable: true, LastSeen: lastSeen})
	if now := what(p); now.Online || now.LastSeen != lastSeen.UnixMilli() {
		t.Fatalf("offline since then, not %+v", now)
	}
	// Who hides it is only said to be gone.
	p.comes(&events.Presence{From: ben, Unavailable: true})
	if now := what(p); now.Online || now.LastSeen != 0 {
		t.Fatalf("nothing is known, not %+v", now)
	}
	// Another chat begins with nothing, and a group asks nobody.
	p.comes(&events.Presence{From: ben})
	if p.looksAt("!group", nil, false) {
		t.Fatal("WhatsApp is never asked about a group")
	}
	if what(p).Online {
		t.Fatal("that was the chat before")
	}
}

func TestWhatNobodyAsksForIsForgotten(t *testing.T) {
	p := newPerson()
	p.looksAt("!ben", []types.JID{ben}, false)
	p.comes(&events.Presence{From: ben})
	p.until = time.Now().Add(-time.Second)
	p.comes(&events.Presence{From: ben, Unavailable: true, LastSeen: lastSeen})
	if what(p).LastSeen != 0 {
		t.Fatal("nobody asked any more")
	}
	if !p.looksAt("!ben", []types.JID{ben}, false) || what(p).Online {
		t.Fatal("after a while it starts anew")
	}
}

func TestANewConnectionStartsAnew(t *testing.T) {
	p := newPerson()
	p.looksAt("!ben", []types.JID{ben}, false)
	p.comes(&events.Presence{From: ben})
	p.connects()
	if now := what(p); now.Online || now.Connection != 1 {
		t.Fatalf("nothing is known on a new connection, not %+v", now)
	}
	if !p.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("WhatsApp has to be asked again")
	}
}

// Who opens the chat again was away in between, and WhatsApp said nothing then.
func TestWhoOpensItAnewGetsNothingOld(t *testing.T) {
	p := newPerson()
	p.looksAt("!ben", []types.JID{ben}, true)
	p.comes(&events.Presence{From: ben})
	if !p.looksAt("!ben", []types.JID{ben}, true) || what(p).Online {
		t.Fatal("that was before")
	}
}

func TestWithoutAConnectionNothingIsKnown(t *testing.T) {
	p := newPerson()
	p.looksAt("!ben", []types.JID{ben}, false)
	p.comes(&events.Presence{From: ben})
	n := what(p).N
	p.loses()
	if now := what(p); now.Online || now.N == n || now.Connection != 0 {
		t.Fatalf("whoever waits has to hear of it: %+v", now)
	}
	if !p.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("WhatsApp has to be asked again")
	}
	p.notAsked()
	if !p.looksAt("!ben", []types.JID{ben}, false) {
		t.Fatal("and again, if that didn't work")
	}
}

func TestAQuestionWaitsForNews(t *testing.T) {
	p := newPerson()
	p.looksAt("!ben", []types.JID{ben}, false)
	n := what(p).N
	// What is new already comes at once.
	if now := p.after(context.Background(), n-1); now.N != n {
		t.Fatalf("%+v", now)
	}
	go func() {
		time.Sleep(20 * time.Millisecond)
		p.comes(&events.Presence{From: ben})
	}()
	if now := p.after(context.Background(), n); !now.Online {
		t.Fatalf("it should have waited, not said %+v", now)
	}
	// And nothing new ends by itself, also when whoever asked has gone.
	p.patient = 20 * time.Millisecond
	if now := p.after(context.Background(), n+1); now.N != n+1 {
		t.Fatalf("%+v", now)
	}
	p.patient = time.Hour
	gone, stop := context.WithCancel(context.Background())
	stop()
	p.after(gone, n+1)
}
