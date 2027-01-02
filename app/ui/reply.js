// The field you write in, and answering one message in particular (quoting):
// from the message itself, with a right click, or with ⌘↑ and ⌘↓.
// Loaded after keys.js and places.js, before app.js.
'use strict';

// What was started, by chat: going to another chat keeps it, and so does a
// restart (shelf.rs). The files are in files.js; they wait only as long as Corvy
// runs. outbox.js sends all of it.
const inHand = new Set(); // chats about which the window knows better than what is written down
class Started extends Map {
  set(chat, what) { super.set(chat, what); inHand.add(chat); keep(chat); return this; }
  delete(chat) { const had = super.delete(chat); if (had) { inHand.add(chat); keep(chat); } return had; }
  was(chat, what) { super.set(chat, what); inHand.add(chat); } // it is written down already
}
const drafts = new Started(); // chat → text
const quoted = new Started(); // chat → the message being answered

// Written down a moment after it changed, so not with every letter; at once
// when you leave the window. One after the other, so the last one stays. What
// couldn't be written is tried again with the next, or when you leave.
const unkept = new Set();
let keeping = false, hurry = () => {};
async function keep(...changed) {
  changed.forEach((chat) => unkept.add(chat));
  if (keeping) return;
  keeping = true;
  const failed = new Set();
  while (unkept.size) {
    await new Promise((now) => { hurry = now; setTimeout(now, 200); });
    const chats = [...unkept];
    unkept.clear();
    for (const chatId of chats) {
      await writeDraft(chatId).then(() => failed.delete(chatId), () => failed.add(chatId));
    }
  }
  failed.forEach((chat) => unkept.add(chat));
  keeping = false;
}

const writeDraft = (chatId) => inTurn('keep_draft', { chatId, text: drafts.get(chatId) || '', replyTo: quoted.get(chatId)?.id ?? null }).then(lostSome);

// Something that was written couldn't be read (shelf.rs), and another file has its place.
// What stands in the fields of all chats goes into that.
function lostSome(trouble) {
  if (typeof trouble !== 'string') return;
  notice(trouble, true);
  keep(...drafts.keys(), ...quoted.keys());
}
// It was another program that found so, or the queue.
const foundBroken = () => invoke('drafts_trouble').then(lostSome, () => {});

async function startDrafts() {
  addEventListener('blur', () => { keep(); hurry(); });
  await readDrafts(false);
  lostSome(await invoke('drafts_trouble').catch(() => null));
}
// What was there when Corvy last ended. What was written since then counts more, also if that
// was taken out again; only now it can take the place of what was there. What is in locked
// chats comes when their folder opens (locks.js). Says whether it could be read.
async function readDrafts(again) {
  const kept = await invoke('drafts', { again }).catch(() => null);
  if (!kept) notice(words('drafts-closed'), true);
  for (const [chat, { text, reply_to, late }] of Object.entries(kept || {})) {
    const mine = drafts.get(chat) || '';
    if (inHand.has(chat) && !late) { if (mine !== text) keep(chat); continue; }
    // The window had another text here, and couldn't know of this one: neither goes.
    if (mine.trim()) drafts.set(chat, `${text}\n${mine}`); else drafts.was(chat, text);
    if (reply_to && !quoted.has(chat)) quoted.was(chat, reply_to);
    drawStarted(chat);
  }
  return !!kept;
}

function drawStarted(chat) {
  if (here() !== chat) return;
  $('reply').value = drafts.get(chat) || '';
  drawQuoted();
  drawFiles();
  fit();
}
const messages = new WeakMap(); // a message in the window → what it shows

const quotable = (m) => !m.deleted && !m.out && !['notice', 'encrypted', 'other'].includes(m.kind);

// As high as its text, up to a third of the window; then it scrolls. The
// messages above stay at their end.
function fit() {
  const box = $('reply'), msgs = $('msgs');
  if (!box) return;
  const stick = state.stick;
  box.style.height = box.value ? 'auto' : ''; // empty, it has its height from style.css
  if (box.value) box.style.height = Math.min(box.scrollHeight, Math.max(120, innerHeight / 3)) + 'px';
  if (stick) msgs.scrollTop = msgs.scrollHeight;
}

function composer(c) {
  const id = c.chat_id;
  if (live && live.chat !== id) stopRecording();
  hush();
  const box = el('textarea', { id: 'reply', rows: 1, placeholder: 'Reply on ' + netName(c.network), 'aria-label': 'Reply on ' + netName(c.network), 'aria-keyshortcuts': spoken(COMMANDS.reply.key),
    oninput: () => { drafts.set(id, box.value); fit(); } });
  box.value = drafts.get(id) || '';
  const form = el('form', { class: 'compose', onsubmit: (e) => {
    e.preventDefault();
    // ↩ ends a recording and sends it; what is dictated you read first.
    const dictates = live?.chat === id && live.toText;
    if (live?.chat === id) stopRecording();
    if (dictates || wordsFirst(id)) return;
    sendNow(id, box.value);
  } },
  el('div', { id: 'quoted' }),
  el('div', { id: 'files', role: 'list', 'aria-label': 'Attached files' }),
  box,
  el('div', { class: 'row2' }, attachButton(c), ...recordButtons(),
    el('button', { type: 'submit', title: 'Send (↩), new line (⇧↩)', 'aria-keyshortcuts': 'Enter' }, el('span', { text: 'Send' }), kbd('↩', 'fill'))));
  form.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    // Held a little too long somewhere else, ↩ repeats here: that sends nothing.
    if (e.target === box && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); if (!e.repeat) form.requestSubmit(); }
    if (e.key !== 'Escape') return;
    if (live?.chat === id) { e.preventDefault(); stopRecording(true); } else if (beingWritten(id)) { e.preventDefault(); throwAway(id, beingWritten(id)); } else if (quoted.has(id)) { e.preventDefault(); answerTo(null); }
  });
  // A click anywhere in the frame is a click into the field.
  form.addEventListener('pointerdown', (e) => { if (!e.target.closest('button, textarea')) { e.preventDefault(); box.focus(); } });
  return form;
}

// --- answering one message ----------------------------------------------------

function answerTo(m) {
  viewer.close();
  if (m) quoted.set(state.shown, m); else quoted.delete(state.shown);
  drawQuoted();
  fit();
  $('reply')?.focus({ preventScroll: true });
}

// Where a message is in the window: its bubble, or its picture in an album.
const standsAt = (id) => $('m-' + id)?.closest('.tile, .msg');

// Above the field: what is being answered. In the chat: a frame around it.
function frameQuoted() {
  const m = quoted.get(state.shown);
  for (const b of document.querySelectorAll('#msgs .quoted')) b.classList.remove('quoted');
  if (m) standsAt(m.id)?.classList.add('quoted');
}
function drawQuoted() {
  let m = quoted.get(state.shown);
  // Of one in a locked chat only its number was known at the start (drafts.rs).
  const known = m && !m.from && state.messages?.find((x) => x.id === m.id);
  if (known) quoted.was(state.shown, m = known);
  frameQuoted();
  $('quoted')?.replaceChildren(...(m ? [
    el('div', { class: 'quote' }, el('b', { text: m.from === 'me' ? 'You' : m.from || 'An earlier message' }), m.from && el('span', {}, ...said(m))),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Answer no message in particular', title: 'Don’t quote (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => answerTo(null) }, drawing('close'), kbd('esc')),
  ] : []));
}

const KINDS = { image: 'Photo', audio: 'Voice message', video: 'Video', file: 'File', sticker: 'Sticker' };
// The same in one line of text, for the list and for a quote, as the index says it.
function inShort(m, most = 120) {
  const named = m.kind === 'file' || (m.kind === 'audio' && m.attachment && !isVoice(m));
  const all = [...((m.place && m.place.name) || wordsIn(m).replace(/\s+/g, ' ').trim() || (named && (m.attachment || m.missing)?.name) || KINDS[m.kind] || '')];
  return all.length > most ? all.slice(0, most).join('') + '…' : all.join('');
}
const said = (m) => [drawing(m.kind), wordsIn(m).replace(/\s+/g, ' ') || (m.kind === 'file' && (m.attachment || m.missing)?.name) || KINDS[m.kind] || ''];

// ⌘↑ goes up through the messages, ⌘↓ down again and off the last one.
function quoteStep(by) {
  const all = [...document.querySelectorAll('#msgs .msg')].filter((b) => quotable(messages.get(b)));
  const now = quoted.get(state.shown);
  const at = now ? all.indexOf(standsAt(now.id)?.closest('.msg')) : all.length;
  if (at < 0 || (by < 0 && !all[at + by])) return;
  const next = all[at + by];
  answerTo(next ? messages.get(next) : null);
  (next || all[all.length - 1])?.scrollIntoView({ block: 'nearest' });
}

// On a message: the buttons beside it, and the menu under a right click.
// What was selected before a click: a right click on a word selects it first.
let selected = '';
addEventListener('pointerdown', () => { selected = String(getSelection()).trim(); }, true);

// The system's own menu (Copy, Look Up, Paste) comes where you write, on
// selected words and a player. Everywhere else it has one line, Reload,
// and that would load the window anew in the middle of what you do.
function onSelected(e) {
  const all = getSelection(), on = (r) => e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  return !!all.rangeCount && !!String(all).trim() && [...all.getRangeAt(0).getClientRects()].some(on);
}
addEventListener('contextmenu', (e) => {
  if (!e.target.closest?.('textarea:enabled, input[type=text], input[type=search], audio') && !onSelected(e)) e.preventDefault();
});

function answerable(b, m) {
  asks(b, m);
  if (!quotable(m)) return b;
  if (reactable(m)) b.append(reactButton(b, m));
  b.append(el('button', { type: 'button', class: 'answer', tabindex: '-1', 'aria-label': 'Reply to this message', title: 'Reply to this message', onclick: () => answerTo(m) }, el('span', { class: 'act' }, drawing('reply'))));
  return b;
}

// Forward and "…", the menu of a right click, come once the pointer is on the message. There is
// one of each, and they go with it: a button on each of 3,000 made every ↩ there a third slower.
let besides = [];
function standBeside(b) {
  if (besides.some((x) => x.parentNode === b || (x.isConnected && x.ariaExpanded === 'true'))) return;
  for (const x of besides) x.remove();
  const m = messages.get(b);
  besides = m && quotable(m) ? [forward.button(m), moreButton(m)].filter(Boolean) : [];
  b.append(...besides);
}
const moreButton = (m) => el('button', { type: 'button', class: 'etc', tabindex: '-1', 'aria-label': 'More for this message', title: 'More', ...opens((e) => messageMenu(m, edgeOf(e.currentTarget.firstChild, m), forward.whole(m))) },
  el('span', { class: 'act' }, drawing('dots')));
// Also `pointermove`: a chat that is drawn again may put another bubble below a pointer that rests.
for (const what of ['pointerover', 'pointermove']) addEventListener(what, (e) => { const b = e.target.closest?.('#msgs .msg'); if (b) standBeside(b); }, { passive: true });

// Only the menu: also on each picture of an album.
function asks(b, m) {
  messages.set(b, m);
  if (!quotable(m) && !m.out) return b;
  if (b.id && menuAbout?.id === b.id) b.classList.add(...menuAbout.look);
  b.addEventListener('contextmenu', (e) => {
    if ((selected && onSelected(e)) || e.defaultPrevented || e.target.closest('audio')) return; // the system's own menu
    e.preventDefault();
    getSelection().removeAllRanges();
    (m.out ? sentMenu : messageMenu)(m, spot(e));
  });
  return b;
}

const copyable = (m) => PICTURES.includes(typeOf(m)) && !m.attachment.once;
// `all`: an album as a whole. A right click is about the one picture below it.
function messageMenu(m, at, all = [m]) {
  const one = all.length === 1, text = all.map(wordsIn).filter(Boolean).join('\n'), files = all.filter((x) => x.attachment && !x.deleted);
  const copy = (what) => () => navigator.clipboard.writeText(what).catch((x) => notice(x, true));
  menu(at, 'Message', [
    reactable(m) && emojiBar(m, at),
    { text: 'Reply', key: COMMANDS.reply.key, sign: 'reply', run: () => answerTo(m) },
    ...(one ? forward.rows(m) : forward.rows(m).slice(0, 1)),
    at.link && links.row(at.link),
    text && { text: 'Copy text', key: '⌘C', sign: 'copy', run: copy(text) },
    one && m.picture_text && { text: 'Copy text in picture', key: text ? null : '⌘C', sign: 'text', run: copy(m.picture_text) },
    one && copyable(m) && { text: 'Copy picture', key: '⇧⌘C', sign: 'image', run: () => invoke('copy_picture', { messageId: m.id }).catch((x) => notice(x, true)) },
    files.length && { text: one ? 'Save' : `Save all ${files.length}`, key: '⌘S', sign: 'save', run: async () => {
      for (const { id } of files) try { await invoke('save_attachment', { messageId: id }); } catch (x) { notice(x, true); }
    } },
    ...refused.rows(all),
  ].filter(Boolean));
}

// To a message, loading older ones on the way: the one a quote is about, or
// one that was found.
async function goTo(id) {
  const there = () => standsAt(refused.saidAt(id));
  for (let i = 0; !there() && state.more && i < 12; i++) await loadOlder();
  for (const b of document.querySelectorAll('#msgs .found')) b.classList.remove('found');
  const b = there();
  if (!b) { notice(words('too-far-back')); return; }
  b.scrollIntoView({ block: 'center' });
  b.classList.add('found');
}
