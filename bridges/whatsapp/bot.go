package main

import (
	"context"
	"fmt"
	"time"

	"maunium.net/go/mautrix"
	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/commands"
	"maunium.net/go/mautrix/bridgev2/matrix"
	"maunium.net/go/mautrix/bridgev2/networkid"
	"maunium.net/go/mautrix/event"
	"maunium.net/go/mautrix/id"

	"go.mau.fi/mautrix-whatsapp/pkg/waid"
)

// bot is the bridge's own in Matrix. All it can do it does itself. Only if it makes a room
// for a chat that is locked on the phone, the room says so from its first moment: told
// later, it would stand open until then.
type bot struct {
	*matrix.ASIntent
	br    *bridgev2.Bridge
	locks *locks
}

// The room is made without us if it takes longer to look.
const aMoment = time.Second

// marks puts it in the place of the bridge's own.
func (l *locks) marks(br *bridgev2.Bridge) error {
	its, ok := br.Bot.(*matrix.ASIntent)
	if !ok {
		return fmt.Errorf("the bridge's bot is a %T", br.Bot)
	}
	br.Bot = &bot{ASIntent: its, br: br, locks: l}
	// This command takes it for what it was.
	setsPower := *matrix.CommandSetPowerLevel
	setsPower.Func = func(ce *commands.Event) {
		ce.Bot = its
		matrix.CommandSetPowerLevel.Func(ce)
	}
	br.Commands.(*commands.Processor).AddHandler(&setsPower)
	return nil
}

func (b *bot) CreateRoom(ctx context.Context, req *mautrix.ReqCreateRoom) (id.RoomID, error) {
	login, name := b.lockedFor(ctx, req)
	if login == nil {
		return b.ASIntent.CreateRoom(ctx, req)
	}
	req.InitialState = append(req.InitialState, &event.Event{
		Type: lockedThere, StateKey: new(string), Content: event.Content{Parsed: &lockedContent{Locked: true}},
	})
	room, err := b.ASIntent.CreateRoom(ctx, req)
	if err == nil {
		b.locks.later(login, func() { b.locks.hasTold(login, name, room) })
	}
	return room, err
}

// lockedFor looks which login has locked the chat this room is for, and under which name.
// Somebody's message waits for the room, so nothing here may hold it up or stop it.
func (b *bot) lockedFor(ctx context.Context, req *mautrix.ReqCreateRoom) (*bridgev2.UserLogin, string) {
	var chat event.BridgeInfoSection
	for _, evt := range req.InitialState {
		if evt == nil || evt.Type != event.StateBridge {
			continue
		}
		if info, ok := evt.Content.Parsed.(*event.BridgeEventContent); ok && info != nil {
			chat = info.Channel
		}
	}
	if chat.ID == "" {
		return nil, "" // not for a chat
	}
	type found struct {
		login *bridgev2.UserLogin
		name  string
	}
	is := make(chan found, 1)
	go func() {
		var f found
		defer func() {
			if err := recover(); err != nil {
				b.br.Log.Error().Any("panic", err).Msg("Looking whether a new room is for a locked chat failed")
			}
			is <- f
		}()
		f.login, f.name = b.looks(ctx, networkid.PortalID(chat.ID), networkid.UserLoginID(chat.Receiver))
	}()
	select {
	case f := <-is:
		return f.login, f.name
	case <-time.After(aMoment):
		b.br.Log.Warn().Msg("Looking whether a new room is for a locked chat took too long")
		return nil, ""
	}
}

func (b *bot) looks(ctx context.Context, portal networkid.PortalID, receiver networkid.UserLoginID) (*bridgev2.UserLogin, string) {
	chat, err := waid.ParsePortalID(portal)
	if err != nil {
		return nil, ""
	}
	for _, login := range b.br.GetAllCachedUserLogins() {
		if receiver != "" && login.ID != receiver {
			continue // a group is the same room for every login
		}
		for _, name := range namesOf(ctx, login, chat) {
			locked := false
			b.locks.known(login, func(k *loginLocks) {
				known := k.Chats[name.String()]
				locked = known != nil && known.Locked
			})
			if locked {
				return login, name.String()
			}
		}
	}
	return nil, ""
}

// hasTold: this room said it from the start. If the chat was opened meanwhile, it is told
// that as if it knew nothing.
func (l *locks) hasTold(login *bridgev2.UserLogin, name string, room id.RoomID) {
	l.changes(login, func(k *loginLocks) {
		if known := k.Chats[name]; known != nil && known.Locked {
			k.Chats[name] = &lock{Locked: true, Told: room}
		}
	})
}
