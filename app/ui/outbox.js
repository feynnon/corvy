// What you send: it stands in the chat in the moment you press ↩, before anyone
// else knows of it. The field is empty, the chat is on top of the list, and only
// then does Rust get it (outbox.rs), which sends it and says what became of it.
// Nothing here waits for that. When the message is there from the index, it takes
// the place of the one that was drawn, and nobody sees it.
//
// Until then it is honest: a clock instead of the time if it takes longer, and if
// it wasn't sent, why, with Try again and Delete.
// Loaded after reply.js and files.js, before app.js.
'use strict';

// chat → what you sent and the index doesn't have yet, in the order you sent it:
//   id        its number, for good; at: when you pressed ↩
//   text, to  the words, and the message they answer
//   file      its card (files.js); cards and waits: files are still on their way to it
//   shown     what you see meanwhile, if that is more than one message; each has its `place`
//   became    the messages that took its place when the files were there
//   event_id  the server has it, since `went`
//   failed    why it wasn't sent; unsure: it may have been; lost: there is nothing to try
//             again; cut: its files are gone, only the words could go; asks: it is from a
//             program that may no longer send messages as you, so only you can send it
//   by        the name of the program it is from, if it isn't from you
//   replaces  the message that its network refused and that this one is sent anew for
//             (refused.js): that one isn't drawn as long as this one is here
const going = new Map();
const lastHeard = new Map(); // chat → the number of the last thing Rust said about it
const lastSent = new Map(); // chat → what you sent last, for the list, until the index has it
const arrived = new Set(); // what is in the index, or gave way: Rust may still mention it

const goingIn = (chat) => going.get(chat) || [];
// As you see it: one that waits for files may stand for several.
const seenIn = (chat) => goingIn(chat).flatMap((o) => (o.shown && !o.failed ? o.shown : [o]));
const setGoing = (chat, outs) => { if (outs.length) going.set(chat, outs); else going.delete(chat); };
const onItsWay = (o) => !o.failed && !o.event_id;

// --- ↩ ------------------------------------------------------------------------------

// One message for each file; the text goes with the first, if the chat and the
// kind of file take it, else before it. If Rust sees that otherwise, it says so.
function inParts(press, at, text, cards, to) {
  const [first] = cards, together = first && [...text].length <= (first.words ?? 0) && text !== first.name;
  const parts = [...(text && !together ? [{ text }] : []), ...cards.map((file, i) => ({ text: i || !together ? '' : text, file, ...(isRecording(file) ? { id: file.id, box: recordingPlayer(file) } : {}) }))];
  return parts.map((p, i) => ({ id: `${press}-${i + 1}`, at: at + i, to: i ? null : to, ...p }));
}

const pressNumber = (at) => `${at}-${Math.random().toString(36).slice(2, 10)}`;

// A recording has one number for good (voice.js): whatever happens on the way, it is
// the same message. And there is no other copy: taken back, it is in the field again.
const isRecording = (f) => f?.looks === 'voice' && !!f.id; // of your own: one from another program has no copy here

// Everything you see happens in here, without waiting for anything.
function sendNow(chat, typed) {
  const text = typed.trim(), cards = inOrder(cardsOf(chat)), late = coming.get(chat) || [], to = quoted.get(chat) || null;
  if (!text && !cards.length && !late.length) return;
  const at = Date.now(), press = pressNumber(at);
  let was = null;
  draws(() => { was = here() === chat && glide.from(); }); // before anything of it changes
  // The place for files that aren't here yet: Photos may fetch one first.
  const outs = late.length ? [{ id: press, at, text, to, cards, late, waits: true }] : inParts(press, at, text, cards, to);
  for (const f of cards) f.img = document.querySelector(`#files [data-id="${f.id}"] img`);
  for (const f of cards) if (f.player) Object.assign(f.player.audio, { currentTime: 0 }).pause();
  for (const one of late) one.taken = true;
  setGoing(chat, [...goingIn(chat), ...outs]);
  lastSent.set(chat, outs.at(-1));

  drafts.delete(chat);
  quoted.delete(chat);
  attached.delete(chat);
  coming.delete(chat);
  draws(() => {
    if (here() !== chat) return;
    $('reply').value = '';
    if ($('quoted').firstChild) drawQuoted();
    if ($('files').firstChild) drawFiles();
    if (troubles.has(chat)) trouble(chat);
    drawAtEnd(was);
  });
  draws(drawList);

  hand(chat, outs);
  lookAgain(chat, outs);
  if (late.length) withThem(chat, outs[0], () => inParts(press, at, text, inOrder(outs[0].cards), to));
}

// It is there and in sight; only how the chat gets there is soft (glide.js).
function drawAtEnd(was) {
  drawSent();
  fit();
  state.fresh = false;
  state.stick = true;
  $('msgs').scrollTop = $('msgs').scrollHeight;
  glide.to(was, true);
}

// Into several chats at once, past their fields (forward.js): what is written or waits
// there stays. `soon`: makes the cards of the files that go; Rust gets those after this,
// and holds a place for them until then.
// `to`: what it answers. `replaces`: see above. In the end those that Rust doesn't have, as
// `hand` says it.
function sendPast(chats, text, soon, { to = null, replaces = null } = {}) {
  const forIt = (parts) => { if (replaces && parts.length) parts.at(-1).replaces = replaces; return parts; }; // the last one: then all of it is there
  const at = Date.now(), failed = new Map(); // chat → why
  const all = chats.map((chat) => {
    const press = pressNumber(at), cards = inOrder(soon()), place = { id: press, at, text, to, cards: [], waits: true, replaces };
    for (const f of cards) f.img = f.shows;
    const shown = forIt(inParts(cards.length ? `${press}-soon` : press, at, text, cards, to));
    if (cards.length) for (const o of place.shown = shown) o.place = place;
    const outs = cards.length ? [place] : shown;
    setGoing(chat, [...goingIn(chat), ...outs]);
    lastSent.set(chat, shown.at(-1));
    return { chat, press, cards, place, outs, shown };
  });
  draws(() => { if (chats.includes(here())) drawAtEnd(glide.from()); });
  draws(drawList);
  return Promise.all(all.map(({ chat, press, cards, place, outs, shown }) => {
    const left = hand(chat, outs, null, true);
    lookAgain(chat, shown);
    return !cards.length ? left : passOn(chat, cards).then((files) => {
      // Without what was taken back meanwhile.
      const stay = goingIn(chat).includes(place) ? place.shown : [];
      const goes = files.filter((f) => stay.some((o) => o.file?.of === f.of));
      files.filter((f) => !goes.includes(f)).forEach(detach);
      if (!stay.length) return [];
      const now = forIt(inParts(press, at, stay.some((o) => o.text) ? text : '', goes, to));
      for (const o of stay) o.became = now.filter((n) => (o.file ? n.file?.of === o.file.of : n.text));
      return fill(chat, place, now);
    }, (e) => {
      if (!goingIn(chat).includes(place)) return [];
      giveUp(chat, place);
      redrawSent(chat);
      failed.set(chat, why(e));
      const reasons = [...failed.values()].filter((w, i, all) => all.findIndex((x) => x.text === w.text) === i);
      const where = (w) => chats.filter((c) => failed.get(c)?.text === w.text).map(titleOf).join(', ');
      notice(reasons.map((w) => words('not-sent-in', { chat: where(w), why: w })), true);
      return [place];
    });
  })).then((left) => left.flat());
}

// The files that were still coming are here, or they never will be: then
// everything is in the field again, and you decide anew.
async function withThem(chat, place, parts) {
  const all = await Promise.all(place.late.map((one) => one.cards));
  if (place.late.some((one) => one.off)) return; // called off
  place.cards = [...place.cards, ...all.filter(Boolean).flat()];
  if (!all.every(Boolean)) {
    await takeBack(chat, [place], true);
    if (here() !== chat) notice(words('not-sent-in', { chat: titleOf(chat), why: troubles.get(chat)?.[0] }), true);
    return;
  }
  fill(chat, place, parts());
}
// Its messages take the place that was kept for them, here and at Rust.
function fill(chat, place, outs) {
  place.became = outs;
  arrived.add(place.id);
  setGoing(chat, goingIn(chat).flatMap((o) => (o === place ? outs : [o])));
  if ([place, ...(place.shown || [])].includes(lastSent.get(chat))) lastSent.set(chat, outs.at(-1));
  const left = hand(chat, outs, place.failed ? null : place.id, true); // Rust has none if it failed
  lookAgain(chat, outs);
  redrawSent(chat);
  return left;
}
// Nothing comes of it.
function giveUp(chat, place) {
  arrived.add(place.id);
  setGoing(chat, goingIn(chat).filter((o) => o !== place));
  lastIs(chat);
  inTurn('take_back', { chatId: chat, id: place.id, text: '' }).catch(() => {});
}
function lastIs(chat) {
  const last = seenIn(chat).at(-1);
  if (last) lastSent.set(chat, last); else lastSent.delete(chat);
}

// --- to Rust, and what it says -----------------------------------------------------------

// What is written down goes one after the other: a draft that was still being
// written must not come after the message it became.
let lastOne = Promise.resolve();
const inTurn = (cmd, args) => (lastOne = lastOne.catch(() => {}).then(() => invoke(cmd, args)));

const plainFile = ({ id, name, size, looks, picture, type, w, h, duration, words }) => ({ id, name, size, looks, picture, type, w, h, duration, words });
// `stays`: it isn't what stood in the field, so that is still there. Else it is empty from
// now on, in the same step (shelf.rs). In the end those that Rust doesn't have, or not the
// file of: why, says `failed`.
function hand(chat, outs, instead = null, stays = false) {
  const parts = outs.map((o) => ({ id: o.id, at: o.at, text: o.text, reply_to: o.to?.id ?? null, file: o.file ? plainFile(o.file) : null, waits: !!o.waits, replaces: o.replaces || null }));
  return inTurn('post', { chatId: chat, parts, instead, stays }).then((now) => {
    for (const o of outs) o.failed = now?.left?.[o.id] || o.failed;
    heard(now);
  }, (e) => {
    for (const o of outs) o.failed = String(e);
    failedIn(chat, outs[0]);
    redrawSent(chat);
  }).then(() => outs.filter((o) => o.lost || (o.failed && !o.posted)));
}

// Rust says how things stand in a chat: everything it has there, and what has
// gone a moment ago. What it doesn't know yet is on its way to it.
function heard(now) {
  if (now?.leaves) {
    now.leaves.forEach(refused.leaves);
    redrawSent(now.chat_id);
  }
  if (!now?.chat_id || now.n <= (lastHeard.get(now.chat_id) || 0)) return;
  const chat = now.chat_id, before = goingIn(chat), was = asSeen(chat);
  lastHeard.set(chat, now.n);
  const outs = now.out.filter((o) => !arrived.has(o.id)).map(({ reply_to, answers, file, ...o }) => {
    const mine = before.find((b) => b.id === o.id) || {};
    // A text that couldn't go along with its file took the quote with it.
    const its = mine.id ? mine : before.find((b) => `${b.id}-text` === o.id);
    const to = reply_to ? its?.to || answers || state.messages?.find((m) => m.id === reply_to) || { id: reply_to } : null;
    return Object.assign(mine, o, { at: canBe(o.at) ? o.at : (mine.at ?? Date.now()), to, posted: true, file: mine.file || (file && { ...file, ready: !!file.type }),
      went: o.event_id ? mine.went || Date.now() : null, toldSo: !!o.failed && !!mine.toldSo });
  });
  const has = new Set(outs.map((o) => o.id)), newly = outs.filter((o) => !before.includes(o) && onItsWay(o));
  setGoing(chat, [...before.filter((b) => b.went && !has.has(b.id)), ...outs, ...before.filter((b) => !b.posted && !has.has(b.id))]);
  if (newly.length) lookAgain(chat, newly);
  const failed = outs.find((o) => o.failed && !o.toldSo);
  if (failed) failedIn(chat, failed);
  if (asSeen(chat) !== was) redrawSent(chat);
}
// A time that is none can't be drawn, and then nothing of the chat would be.
const canBe = (at) => Number.isFinite(new Date(at ?? NaN).getTime());
// Most of what Rust says changes nothing of what you see.
const asSeen = (chat) => seenIn(chat).map((o) => JSON.stringify(asMessage(o))).join();

// In another chat you don't see it: then it is said below the list.
function failedIn(chat, o) {
  goingIn(chat).forEach((x) => { if (x.failed) x.toldSo = true; });
  if (here() === chat) return;
  notice(words(o.unsure ? 'maybe-sent-in' : 'not-sent-in', { chat: titleOf(chat), why: why(o.failed, '') }), true);
}
// The name of a locked one is not for everyone who walks by.
const titleOf = (chat) => (locks.has(chat) ? 'In a locked chat' : null) || state.chats?.find((c) => c.chat_id === chat)?.title || forward.name(chat) || 'In another chat';
// The reason only if it means something to you.
const howFailed = (o) => words(o.unsure ? 'maybe-sent' : 'not-sent', { net: netName(state.info?.network), why: why(o.failed, '') });

// These messages are in the index. Those that were drawn before make room.
function areThere(chat, all) {
  const outs = goingIn(chat);
  if (!outs.length) return;
  const by = new Map(all.flatMap((m) => (m.txn ? [[m.id, m], [m.txn, m]] : [[m.id, m]])));
  setGoing(chat, outs.filter((o) => {
    const m = by.get(o.id) || by.get(o.event_id);
    if (o.replaces && (m || o.went)) refused.leaves(o.replaces);
    // The index is long past it: it was deleted elsewhere, or is further up.
    if (!m) return !o.went || !all.length || sentAt(all.at(-1)) < o.went + 60e3;
    arrived.add(o.id);
    inherit(asMessage(o), m);
    if (since(o) >= LONG) ticks.stillWaits(m, chat);
    glide.became('out-' + o.id, m.id);
    return false;
  }));
}

// `kept`: the drafts are here.
async function startOutbox(kept) {
  listen('outbox', ({ payload }) => {
    if (!payload?.trouble) return heard(payload);
    if (payload.trouble === true) return foundBroken();
    if (payload.back) mayStillGo++;
    notice(payload.trouble, true);
  });
  await readOutbox(kept);
}
// What is on its way when the window starts: from before a restart, or because
// only the window was loaded anew.
async function readOutbox(kept) {
  const before = new Set([...going.values()].flat());
  (await invoke('outbox').catch(() => []))?.forEach?.(heard);
  // Nobody fetches files any more for a window that is gone.
  const left = [...going].map(([chat, outs]) => [chat, outs.filter((o) => o.waits && !o.late && !o.shown && !before.has(o))]).filter(([, outs]) => outs.length);
  await kept;
  for (const [chat, outs] of left) await takeBack(chat, outs, true);
  const gone = left.filter(([, outs]) => !outs.every((o) => o.replaces));
  if (gone.length) notice(words('files-late', { chat: gone.map(([chat]) => titleOf(chat)).join(', ') }), true);
}

// --- trying again, and not at all ----------------------------------------------------------

async function tryAgain(chat, outs) {
  const cut = new Map(outs.map((o) => [o, !!o.cut])); // what the button said
  for (const o of outs) Object.assign(o, { failed: null, toldSo: false, cut: false, asks: false, since: performance.now() });
  redrawSent(chat);
  lookAgain(chat, outs);
  const known = outs.filter((o) => o.posted), rest = outs.filter((o) => !o.posted);
  if (rest.length) hand(chat, rest, null, true);
  for (const o of known) await inTurn('again', { chatId: chat, id: o.id, cut: cut.get(o) }).then(heard, (e) => notice(e, true));
}

let mayStillGo = 0; // how often Rust said so of something that was taken back

// What stands now where this one stood when you saw it. Meanwhile Corvy may have got its
// file, or parted words from their file: a menu that is open doesn't know of that.
function standsNow(chat, o) {
  if (!o.became) return [o];
  return o.became.flatMap((x) => {
    if (o.file || o.waits || !x.file || x.text) return standsNow(chat, x);
    const id = `${x.id}-text`; // if it has gone, Rust says so
    return goingIn(chat).find((y) => y.id === id) || { id, posted: true };
  });
}

// Deleted, or with `keep` into the field again: the words, what they answer, and
// the files that wait there. The last one first, as each goes above what is there.
// What was sent anew (`replaces`) is then there as the one it was for, which has all of
// that; deleted, that one goes with it.
// `all`: the messages as they were drawn, or what is in `going`.
async function takeBack(chat, all, keep) {
  // The words you saw. Rust may part them from their file, before this or while it is
  // asked, and then they are no longer in `o` (`heard`).
  const seen = new Map(all.flatMap((m) => {
    const was = m.out || m;
    return standsNow(chat, was).map((o) => [o, { text: (o === was ? m.text : o.text) || '', to: o.to }]);
  }).filter(([o]) => !o.leaves)); // pressed twice
  const outs = [...seen.keys()];
  if (!outs.length) return;
  if (keep) outs.reverse();
  for (const o of outs) o.leaves = true;
  const known = (o) => !o.place && (o.posted || !o.failed), ask = (o) => inTurn('take_back', { chatId: chat, id: o.id, text: seen.get(o).text });
  // An earlier try may have arrived, though the answer didn't: only Rust knows that.
  let maybe = outs.some((o) => o.unsure);
  const heardSo = mayStillGo; // then that is what has to be read, and not this
  const say = () => mayStillGo === heardSo && notice(words('maybe-gone'));
  // A broken one is no more to be had back, and why is being said (`spoiled`).
  const discard = (o) => { if (isRecording(o.file) && !o.lost && !o.file.broken) throwAway(chat, o.file); };
  for (const o of outs) {
    let gone = Promise.resolve();
    o.late?.forEach((one) => one.callOff());
    if (keep && known(o)) {
      let it;
      try { it = await ask(o); } catch (e) { o.leaves = false; notice(e, true); continue; } // it is out already
      maybe ||= !!it?.unsure;
    } else if (known(o)) (gone = ask(o)).then((it) => { if (it?.unsure && !maybe) say(); discard(o); }, (e) => comesBack(chat, o, e));
    const { text, to } = seen.get(o);
    setGoing(chat, goingIn(chat).filter((x) => x.id !== o.id && !(text && x.id === `${o.id}-text`)));
    const old = o.replaces || o.place?.replaces;
    if (o.place) { // the others there still wait for theirs
      o.place.shown = old ? [] : o.place.shown.filter((x) => x !== o);
      if (!o.place.shown.length) giveUp(chat, o.place);
    }
    if (!keep && !known(o)) discard(o);
    if (!keep && old) refused.goesWith(chat, old, gone);
    if (!keep || old) continue;
    const now = drafts.get(chat) || '', cards = (isRecording(o.file) ? [o.file] : o.cards || []).filter((f) => !f.broken);
    if (text) drafts.set(chat, now.trim() ? `${text}\n${now}` : text);
    if (to && !quoted.has(chat)) quoted.set(chat, to);
    if (cards.length) attached.set(chat, [...cards, ...cardsOf(chat)]);
    draws(() => drawStarted(chat));
  }
  lastIs(chat);
  redrawSent(chat);
  if (maybe) say();
  if (here() === chat) $('reply').focus({ preventScroll: true });
}

// It couldn't be deleted: it is out already, or nothing can be written down. It stands there
// again, as Rust has it, and if that is over, not any more.
async function comesBack(chat, o, e) {
  notice(e, true);
  o.leaves = false;
  if (!arrived.has(o.id) && !goingIn(chat).includes(o)) setGoing(chat, [...goingIn(chat), o]);
  const all = await invoke('outbox').catch(() => []);
  if (all?.some((one) => one.chat_id === chat)) all.forEach(heard);
  else setGoing(chat, goingIn(chat).filter((x) => x !== o));
  lastIs(chat);
  redrawSent(chat);
}

// --- in the chat ------------------------------------------------------------------------------

const SOON = 400, LONG = 2000; // for so long there is nothing to say about it
const since = (o) => performance.now() - (o.since ??= performance.now());
const isSlow = (o) => onItsWay(o) && since(o) >= LONG;
// Files that aren't ready take a while, and can be stopped.
const prepares = (o) => onItsWay(o) && (o.waits || (!!o.file && !o.file.ready)) && since(o) >= SOON;
function lookAgain(chat, outs) {
  outs.forEach(since);
  for (const ms of [SOON, LONG]) setTimeout(() => { if (outs.some((o) => seenIn(chat).includes(o) && onItsWay(o) && (ms === LONG || prepares(o)))) redrawSent(chat); }, ms + 1);
}
function redrawSent(chat) {
  draws(() => { if (here() === chat) { const was = glide.from(); drawSent(calm); textCard.follow(); frameQuoted(); stay(); glide.to(was, true); } });
  draws(drawList);
  if (settingsPage.isOpen()) programs.drawAnew(); // it says who left something here
}

// As the index will have it, so it is drawn by the same hands (app.js, album.js).
const onlyFiles = (o) => !o.text && !o.file; // that aren't here yet, or no longer
const anew = (o) => (o.cut ? 'Send only the words' : o.asks ? 'Send' : 'Try again');
const KIND = { picture: 'image', video: 'video', sound: 'audio', voice: 'audio' };
const GUESS = { picture: 'image/jpeg', video: 'video/mp4' }; // until it is ready
function asMessage(o) {
  const f = o.file, m = { id: 'out-' + o.id, from: 'me', at: new Date(o.at).toISOString(), ts: o.at, text: o.text || '' };
  if (o.to) m.reply_to = { id: o.to.id, from: o.to.from, text: inShort(o.to), ...(o.to.kind ? { kind: o.to.kind } : {}) };
  const got = o.failed ? (o.unsure ? 'unsure' : 'failed') : state.info?.ticks && 'waiting'; // ticks.js
  if (got) m.got = got;
  if (f) Object.assign(m, { kind: KIND[f.looks] || 'file', attachment: { name: f.name, size: f.size, type: f.id ? f.type || GUESS[f.looks] : '', w: f.w, h: f.h, duration: f.duration, voice: f.looks === 'voice' } });
  m.stands = [o.failed || '', !!o.unsure, !!o.lost, !!o.cut, !!o.asks, !!o.waits, !!f?.ready, isSlow(o), prepares(o), o.cards?.length || 0];
  Object.defineProperty(m, 'out', { value: o }); // not part of what is compared
  return m;
}

// The messages of the open chat with what you sent: what has gone where it will
// stand, the rest at the end, where you look.
function withSent(all) {
  const outs = seenIn(state.shown);
  if (!outs.length) return all;
  const out = [...all];
  for (const o of outs) {
    let at = out.length;
    while (o.went && at && !out[at - 1].out && sentAt(out[at - 1]) > o.went) at--;
    out.splice(at, 0, asMessage(o));
  }
  return out;
}

// Below a bubble: why it wasn't sent, and what can be done about it, [text, what it does].
const lineButton = ([text, run]) => el('button', { type: 'button', text, onclick: run });
const unsentLine = (says, ...does) => el('div', { class: 'unsent bad' }, el('span', { text: says, title: says.title }), ...does.filter(Boolean).flatMap((one) => [' ', lineButton(one)]));

// The same of what is on its way, or what it waits for. `parts`: the pictures of an album
// fail and go together.
function belowSent(parts) {
  const mine = parts.filter((m) => m.out), outs = mine.map((m) => m.out), chat = state.shown, [o] = outs;
  if (o?.failed) {
    const line = unsentLine(howFailed(o), outs.some((x) => !x.lost) && [anew(o), () => tryAgain(chat, outs.filter((x) => !x.lost))], ['Delete', () => takeBack(chat, mine)]);
    line.setAttribute('role', 'alert');
    return line;
  }
  const slow = outs.filter(prepares);
  if (!slow.length) return null;
  const percent = slow.find((x) => x.file?.percent)?.file.percent;
  return el('div', { class: 'unsent', role: 'status' }, el('span', { class: 'how', 'data-id': slow[0].file?.id, text: slow[0].waits ? words('getting-files') : words('preparing', { percent: percent && `${percent} %` }) }), ' ',
    lineButton(['Cancel', () => takeBack(chat, mine.filter((m) => slow.includes(m.out)), true)]));
}

const sentMenu = (m, at) => menu(at, 'Message', [
  m.out.failed && !m.out.lost && { text: anew(m.out), sign: 'front', run: () => tryAgain(state.shown, [m.out]) },
  at.link && links.row(at.link),
  m.text && { text: 'Copy text', key: '⌘C', sign: 'copy', run: () => navigator.clipboard.writeText(m.text).catch((x) => notice(x, true)) },
  m.out.failed ? { text: 'Delete', sign: 'close', run: () => takeBack(state.shown, [m]) }
    : onItsWay(m.out) && { text: 'Don’t send', sign: 'close', run: () => takeBack(state.shown, [m], true) },
].filter(Boolean));

// --- its picture --------------------------------------------------------------------------------

// At first the small picture of its card, which is there already, over all the
// room the large one will have; that one takes its place once it is drawn.
function lookSent(m) {
  const f = m.out.file, had = looks.get(m.id), stands = String(!!f.ready);
  if (had?.dataset.ready === stands) return had;
  const small = f.img?.naturalWidth ? f.img : null, picture = f.looks === 'picture' && f.id && (small || f.ready);
  const large = picture && f.ready && el('img', { src: mediaUrl(m), alt: f.name });
  const what = picture ? small || large
    : el('span', { class: 'film' }, small || drawing(f.looks === 'video' ? 'video' : 'image'), small && f.looks === 'video' && el('span', { class: 'plays' }, drawing('play')),
      f.duration ? howLong(f.duration / 1000) : null);
  what.dataset.ready = stands;
  if (what === small) what.dataset.small = 'true';
  if (large && what !== large) large.decode().then(() => {
    large.dataset.ready = stands;
    for (const [id, x] of looks) if (x === what) looks.set(id, large);
    large.className = what.className;
    if (what.isConnected) inPlace(what, () => what.replaceWith(large));
  }, () => {});
  looks.set(m.id, what);
  return what;
}

// The message is there: what is seen of it stays, so nothing flickers.
function inherit(was, m) {
  const what = looks.get(was.id), box = players.get(was.id) || was.out.box;
  looks.delete(was.id);
  if (what && m.attachment && !drawnAsIcon(what)) {
    looks.set(m.id, what);
    if (isFilm(m)) { toRead.set(what, m); inView.observe(what); }
  }
  if (box && playable(m)) {
    players.delete(was.id);
    players.set(m.id, box);
    // What it plays is only for a while where it was.
    const turn = () => box.audio.setAttribute('src', mediaUrl(m));
    if (box.audio.paused && !box.audio.currentTime) turn(); else box.audio.addEventListener('ended', turn, { once: true });
  }
}
const drawnAsIcon = (what) => what.matches('.film') && !hasPicture(what);

// --- in the list -----------------------------------------------------------------------------------

// The list with what you sent: such a chat stands where it will stand, and shows
// what it will show, or that it wasn't sent.
function listWithSent(chats) {
  if (!lastSent.size && !going.size) return chats;
  const last = (c) => Math.max(c.ts || 0, c.woke_at ? new Date(c.woke_at).getTime() : 0);
  const out = [...chats];
  for (const chat of new Set([...lastSent.keys(), ...going.keys()])) {
    const i = out.findIndex((c) => c.chat_id === chat), c = out[i], outs = seenIn(chat);
    if (!c) continue;
    const unsent = outs.find((o) => o.failed), newest = unsent || lastSent.get(chat) || outs.at(-1);
    if (!newest) continue;
    if ((c.ts || 0) >= newest.at && !unsent) { lastSent.delete(chat); continue; }
    const m = asMessage(newest), at = Math.max(newest.at, c.ts || 0);
    out.splice(i, 1);
    const place = newest.at > (c.ts || 0) ? out.findIndex((x) => last(x) < at) : i;
    out.splice(place < 0 ? out.length : place, 0, { ...c, ts: at, unsent: unsent && (unsent.unsure ? 'Maybe not sent: ' : 'Not sent: '), woke_at: undefined,
      last_activity: new Date(at).toISOString(), state: c.settled_itself ? 'active' : c.state,
      last_message: Object.defineProperty({ from: 'me', at: m.at, text: inShort(m, 160) || (onlyFiles(newest) ? 'Files' : ''), ...(m.kind ? { kind: m.kind } : {}), ...(c.ticks ? { got: 'waiting' } : {}) }, 'out', { value: newest }) });
  }
  return out;
}
