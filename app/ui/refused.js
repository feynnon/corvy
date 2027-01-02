// What its network didn't take says so below itself, like what never left this Mac
// (outbox.js): why, and what you can do about it. The bridge writes the same as a line of its
// own further down; that one isn't drawn while its message stands there to say it.
// Try again sends it as a new message and takes this one out of the chat, Delete only takes
// it out. Both are there only if it is sure that the network hasn't got it (`got` is
// "failed", marks.rs): else someone might get it twice, or have it while it is gone here.
// Loaded after outbox.js and forward.js, before app.js.
//
//   refused.drawn(all, anew)  the messages that are drawn of these; `anew`: it looks again
//   refused.below(parts)      the line below these messages, or null
//   refused.why(m)            what a message shares with others of its album
//   refused.saidAt(id)        the message that says what this line of the bridge does
//   refused.rows(parts)       its lines in the menu of a message
'use strict';

const refused = (() => {
  const out = new Set(); // taken out here; the index hears of it in a moment
  const early = new Set(); // refused just now; the bridge writes why in a moment
  const MOMENT = 1000;
  let now = { all: null, drawn: null, why: new Map(), at: new Map() };

  function drawn(all, anew) {
    if (now.all === all && !anew) return now.drawn;
    const why = new Map(all.filter((m) => m.from === 'me' && !m.deleted && (m.got === 'failed' || m.got === 'unsure')).map((m) => [m.id, null]));
    const at = new Map(); // a line of the bridge → the message it is about
    if (why.size) for (const n of all) {
      const said = n.kind === 'notice' && why.has(n.reply_to?.id) && refusal(n.text);
      if (said) { why.set(n.reply_to.id, said); at.set(n.id, n.reply_to.id); }
    }
    const chat = state.shown;
    if (now.chat === chat) for (const [id, said] of why) if (!said && !now.why.has(id)) soon(chat, id);
    now = { all, chat, why, at, drawn: at.size || out.size ? all.filter((m) => !at.has(m.id) && !out.has(m.id)) : all };
    return now.drawn;
  }

  // You have the chat open, and it happens now: what is below it says it once and right, not
  // first without the reason. The sign beside the time is there at once.
  function soon(chat, id) {
    early.add(id);
    setTimeout(() => { early.delete(id); if (now.why.has(id) && here() === chat) { allAnew(); redrawSent(chat); } }, MOMENT);
  }

  const isSure = (parts) => parts.every((m) => m.got === 'failed' && now.why.has(m.id));
  // Not what would be refused again, nor what can't be sent from here.
  const canGo = (parts) => isSure(parts) && parts.every((m) => !now.why.get(m.id)?.lasts && (m.attachment ? !absent(m) : !m.kind && !!m.text));
  function below(parts) {
    const [m] = parts;
    const sure = isSure(parts), said = now.why.get(m.id);
    if (!now.why.has(m.id) || (!said && early.has(m.id))) return null;
    const text = words(sure ? 'not-sent' : 'unsure', { why: words(said?.known) });
    text.title = said?.because;
    return unsentLine(text, canGo(parts) && ['Try again', () => again(parts)], sure && ['Delete', () => remove(parts)]);
  }
  const rows = (parts) => [
    canGo(parts) && { text: 'Try again', sign: 'front', run: () => again(parts) },
    isSure(parts) && { text: 'Delete', sign: 'close', run: () => remove(parts) },
  ];

  // --- what you do about it --------------------------------------------------------------

  // A new message, with a number of its own. This one goes once Corvy has the new one written
  // down, and its files: they are only here.
  function again(parts) {
    const chat = state.shown, files = parts.filter((m) => m.attachment);
    const text = parts.filter((m) => !playable(m)).map((m) => m.text).filter(Boolean).join('\n'); // what was heard in a voice message isn't written
    hide(parts);
    sendPast([chat], text, () => files.map(forward.card), parts.find((m) => m.reply_to)?.reply_to)
      .then((left) => {
        if (!left.length) { for (const m of parts) leaves(chat, m, true); return; }
        // One of the two is enough: with both of them tried again it would go twice.
        const not = left.filter((o) => !o.posted && goingIn(chat).includes(o));
        for (const o of not) giveUp(chat, o);
        if (not.length && here() === chat) notice(words('not-sent-in', { chat: titleOf(chat), why: why(not[0].failed, '') }), true);
        comesBack(chat, parts);
      });
    $('reply').focus({ preventScroll: true });
  }
  function remove(parts) {
    const chat = state.shown;
    hide(parts);
    redrawSent(chat);
    for (const m of parts) leaves(chat, m);
    $('reply').focus({ preventScroll: true });
  }

  const allAnew = () => { if (state.messages) state.messages = [...state.messages]; }; // all of it is drawn then
  function hide(parts) { for (const m of parts) out.add(m.id); allAnew(); }
  function comesBack(chat, parts) {
    for (const m of parts) out.delete(m.id);
    if (here() === chat) { allAnew(); redrawSent(chat); }
  }
  // `went`: the new one is on its way, so this one stays away, also if the server is there only
  // later. Unless it arrived after all: then it stands there again, and says so. Not in turn
  // (outbox.js): the server may hang, and what you write next has to be at Rust at once.
  const LATER = 10e3;
  function leaves(chat, m, went) {
    invoke('take_out', { chatId: chat, messageId: m.id }).catch((e) => {
      if (went && String(e) !== 'maybe-gone') { setTimeout(leaves, LATER, chat, m, went); return; }
      comesBack(chat, [m]);
      notice(e, true);
    });
  }

  return { drawn, below, rows, why: (m) => (now.why.has(m.id) ? `${m.got} ${now.why.get(m.id)?.known || ''}` : ''), saidAt: (id) => now.at.get(id) ?? id };
})();
