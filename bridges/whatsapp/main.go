// Starts the WhatsApp bridge as mautrix wrote it, and listens beside it to two things the
// bridge lets go by: when the person in the open chat is online or was last (person.go),
// and which chats the user has locked on their phone (locks.go).
//
// None of the bridge is changed. scripts/build-bridges.sh puts this folder into its source
// at the version in versions.env and builds it there, with the libraries the bridge itself
// names. Name, config, login and database are the bridge's own, so the ordinary one can
// take over at any time, and back, without a new login.
//
// This only listens: it never makes the user online, writes nothing to anyone and reads
// nothing out to the other side.
package main

import (
	"context"
	"path/filepath"

	"maunium.net/go/mautrix/bridgev2"
	"maunium.net/go/mautrix/bridgev2/matrix/mxmain"

	"go.mau.fi/mautrix-whatsapp/pkg/connector"
)

// Filled while building, as in the bridge's own main.go.
var (
	Tag       = "unknown"
	Commit    = "unknown"
	BuildTime = "unknown"
)

// listening is the bridge's connector. All it can do it does itself; only when it has made
// the connection of a login, something more listens there.
type listening struct {
	*connector.WhatsAppConnector
	people *people
	locks  *locks
}

func (l *listening) LoadUserLogin(ctx context.Context, login *bridgev2.UserLogin) error {
	if err := l.WhatsAppConnector.LoadUserLogin(ctx, login); err != nil {
		return err
	}
	// Without a client nobody is logged in there. After a new login this is called again.
	if wa, ok := login.Client.(*connector.WhatsAppClient); ok && wa.Client != nil {
		wa.Client.AddEventHandler(l.people.hears(login, wa.Client))
		wa.Client.AddEventHandler(l.locks.hears(login, wa.Client))
	}
	return nil
}

func main() {
	l := &listening{WhatsAppConnector: &connector.WhatsAppConnector{}, people: newPeople(), locks: newLocks()}
	m := mxmain.BridgeMain{
		// As the bridge's own: its database belongs to this name.
		Name:        "mautrix-whatsapp",
		URL:         "https://github.com/mautrix/whatsapp",
		Description: "A Matrix-WhatsApp puppeting bridge.",
		Version:     "", // scripts/build-bridges.sh puts the bridge's own here
		SemCalVer:   true,
		Connector:   l,
	}
	m.PostInit = func() {
		l.locks.opens(m.Bridge, filepath.Join(filepath.Dir(m.ConfigPath), "corvy-locks.json"))
	}
	m.PostStart = func() {
		l.people.answers(m.Bridge, m.Matrix.Provisioning)
	}
	m.InitVersion(Tag, Commit, BuildTime)
	m.Run()
}

var _ bridgev2.NetworkConnector = (*listening)(nil)
