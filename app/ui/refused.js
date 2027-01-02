// What its network didn't take says so below itself, like what never left this Mac
// (outbox.js): why, and what you can do about it. The bridge writes the same as a line of its
// own further down; that one isn't drawn while its message stands there to say it.
// Try again sends it as a new message in the place of this one, Delete only takes this one out
// of the chat. Both are there only if it is sure that the network hasn't got it (`got` is
// "failed", marks.rs): else someone might get it twice, or have it while it is gone here.
// You see one of the two, the new one or the old one: as long as the new one is on its way the
// old one isn't drawn. Rust takes that out once the new one is there (`replaces` in
// outbox.rs), also if Corvy ends meanwhile. If nothing comes of the new one, the old one stands
// there again, with its file.
// Loaded after outbox.js and forward.js, before app.js.
//
//   refused.drawn(all, anew)  the messages that are drawn of these; `anew`: it looks again
//   refused.below(parts)      the line below these messages, or null
//   refused.why(m)            what a message shares with others of its album
//   refused.saidAt(id)        the message that says what this line of the bridge does
//   refused.rows(parts)       its lines in the menu of a message
//   refused.leaves(id)        Rust takes it out, or has: the index hears of it in a moment
//   refused.goesWith(chat, id, gone)  has it taken out once the one that was sent for it is gone
'use strict';

const refused = (() => {
  const out = new Set(); // these leave
  const early = new Set(); // refused just now; the bridge writes why in a moment
  const MOMENT = 1000;
  let now = { all: null, drawn: null, away: '', why: new Map(), at: new Map() };

  // What leaves, and what is on its way anew. If such a one arrived after all, it is drawn.
  const away = (chat) => new Set([...out, ...goingIn(chat).flatMap((o) => o.replaces || [])]);
  const isAway = (m, all) => m.got === 'failed' && all.has(m.id);

  function drawn(all, anew) {
    const chat = state.shown, gone = away(chat), sign = [...gone].join();
    if (now.all === all && now.away === sign && !anew) return now.drawn;
    const why = new Map(all.filter((m) => m.from === 'me' && !m.deleted && (m.got === 'failed' || m.got === 'unsure')).map((m) => [m.id, null]));
    const at = new Map(); // a line of the bridge → the message it is about
    if (why.size) for (const n of all) {
      const said = n.kind === 'notice' && why.has(n.reply_to?.id) && refusal(n.text);
      if (said) { why.set(n.reply_to.id, said); at.set(n.id, n.reply_to.id); }
    }
    if (now.chat === chat) for (const [id, said] of why) if (!said && !now.why.has(id)) soon(chat, id);
    now = { all, chat, away: sign, why, at, drawn: at.size || gone.size ? all.filter((m) => !at.has(m.id) && !isAway(m, gone)) : all };
    return now.drawn;
  }

  // You have the chat open, and it happens now: what is below it says it once and right, not
  // first without the reason. The sign beside the time is there at once.
  function soon(chat, id) {
    early.add(id);
    setTimeout(() => { early.delete(id); if (now.why.has(id) && here() === chat) { allAnew(); redrawSent(chat); } }, MOMENT);
  }

  const waits = (m) => early.has(m.id) && !now.why.get(m.id);
  const isSure = (parts) => parts.length > 0 && parts.every((m) => m.got === 'failed' && now.why.has(m.id) && !waits(m));
  // Not what would be refused again, nor what can't be sent from here.
  const canGo = (parts) => isSure(parts) && parts.every((m) => !now.why.get(m.id)?.lasts && (m.attachment ? !absent(m) : !m.kind && !!m.text));
  // One more of an album is refused: until it is known why, the line is about the others.
  const settled = (parts) => parts.filter((m) => !waits(m));
  function below(all) {
    const parts = settled(all), [m] = parts;
    if (!now.why.has(m?.id)) return null;
    const sure = isSure(parts), said = now.why.get(m.id);
    const text = words(sure ? 'not-sent' : 'unsure', { why: words(said?.known) });
    text.title = said?.because;
    return unsentLine(text, canGo(parts) && ['Try again', () => again(all)], sure && ['Delete', () => remove(all)]);
  }
  function rows(all) {
    const parts = settled(all);
    return [
      canGo(parts) && { text: 'Try again', sign: 'front', run: () => again(parts) },
      isSure(parts) && { text: 'Delete', sign: 'close', run: () => remove(parts) },
    ];
  }

  // --- what you do about it --------------------------------------------------------------

  // `parts` are from when the line was drawn or the menu opened. Meanwhile one may have arrived
  // after all, or be on its way again: that is left alone.
  function still(parts) {
    const gone = away(state.shown);
    return parts.map((p) => state.messages?.find((m) => m.id === p.id)).filter((m) => m && isSure([m]) && !isAway(m, gone));
  }
  // What you wrote, without what the index heard in it or read out of a contact's card.
  const wrote = (m) => (m.transcript ? '' : isContact(m) ? cardOf(m)[1] : wordsIn(m)).trim();

  // Each one as it was, with a number of its own.
  function again(parts) {
    const chat = state.shown;
    for (const m of still(parts).filter((m) => canGo([m]))) {
      sendPast([chat], wrote(m), () => (m.attachment ? [forward.card(m)] : []), { to: m.reply_to, replaces: m.id }).then((left) => {
        const not = left.filter((o) => goingIn(chat).includes(o));
        for (const o of not) giveUp(chat, o);
        if (not.length) notice(words('not-sent-in', { chat: titleOf(chat), why: why(not[0].failed, '') }), true);
        redrawSent(chat);
      });
    }
    $('reply').focus({ preventScroll: true });
  }
  function remove(parts) {
    const chat = state.shown;
    for (const m of still(parts)) takeOut(chat, m.id);
    redrawSent(chat);
    $('reply').focus({ preventScroll: true });
  }

  const allAnew = () => { if (state.messages) state.messages = [...state.messages]; }; // all of it is drawn then
  const leaves = (id) => { out.add(id); };
  // Not in turn (outbox.js): the server may hang, and what you write next has to be at Rust at
  // once. If it can't be, it stands there again.
  function takeOut(chat, id) {
    leaves(id);
    invoke('take_out', { chatId: chat, messageId: id }).catch((e) => {
      out.delete(id);
      redrawSent(chat);
      notice(e, true);
    });
  }

  // Both are out of sight at once. If the new one can't be taken back, it stands there again,
  // and nothing has become of the old one.
  function goesWith(chat, id, gone) {
    leaves(id);
    gone.then(() => takeOut(chat, id), () => out.delete(id));
  }

  return { drawn, below, rows, leaves, goesWith, why: (m) => (now.why.has(m.id) ? `${m.got} ${now.why.get(m.id)?.known || ''}` : ''), saidAt: (id) => now.at.get(id) ?? id };
})();
