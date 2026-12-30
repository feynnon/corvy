// The field you write in, and answering one message in particular (quoting):
// from the message itself, with a right click, or with ⌘↑ and ⌘↓.
// Loaded after keys.js and places.js, before app.js.
'use strict';

// What was started, by chat: going to another chat keeps it, and so does a
// restart (drafts.rs). The files are in files.js, which also sends; they wait
// only as long as Corvy runs.
class Started extends Map {
  set(chat, what) { super.set(chat, what); keep(chat); return this; }
  delete(chat) { const had = super.delete(chat); if (had) keep(chat); return had; }
  was(chat, what) { super.set(chat, what); } // it is written down already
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
      await invoke('keep_draft', { chatId, text: drafts.get(chatId) || '', replyTo: quoted.get(chatId)?.id ?? null })
        .then(() => failed.delete(chatId), () => failed.add(chatId));
    }
  }
  failed.forEach((chat) => unkept.add(chat));
  keeping = false;
}

// What was there when Corvy last ended. What was written since then counts more.
async function startDrafts() {
  addEventListener('blur', () => { keep(); hurry(); });
  const kept = await invoke('drafts', { chatId: null }).catch(() => ({}));
  for (const [chat, { text, reply_to, goes }] of Object.entries(kept)) {
    if (drafts.has(chat) || quoted.has(chat)) continue;
    drafts.was(chat, text);
    if (reply_to) quoted.was(chat, reply_to);
    if (goes) stillGoes(chat, text);
    drawStarted(chat);
  }
}

// Only the window was loaded anew: this was on its way before, and still is.
async function stillGoes(chat, text) {
  sending.set(chat, 'Sending…');
  const left = await invoke('drafts', { chatId: chat }).catch(() => null);
  sending.delete(chat);
  if (left && !left[chat] && drafts.get(chat) === text) { drafts.delete(chat); quoted.delete(chat); }
  drawStarted(chat);
}

function drawStarted(chat) {
  if (here() !== chat) return;
  $('reply').value = drafts.get(chat) || '';
  drawSending();
  drawQuoted();
  fit();
}
const messages = new WeakMap(); // a message in the window → what it shows

const quotable = (m) => !m.deleted && !['notice', 'encrypted', 'other'].includes(m.kind);

// As high as its text, up to a third of the window; then it scrolls. The
// messages above stay at their end.
function fit() {
  const box = $('reply'), msgs = $('msgs');
  if (!box) return;
  const stick = state.stick;
  box.style.height = 'auto';
  box.style.height = Math.min(box.scrollHeight, Math.max(120, innerHeight / 3)) + 'px';
  if (stick) msgs.scrollTop = msgs.scrollHeight;
}

// What may have arrived is sent again as the same message as long as it stands
// in the field. Once that was empty, the same words are a new one.
const forgetText = (chat) => { invoke('forget_text', { chatId: chat }).catch(() => {}); };

function composer(c) {
  const id = c.chat_id;
  if (dictation && dictation.chat !== id) endDictation();
  hush();
  const box = el('textarea', { id: 'reply', rows: 1, placeholder: 'Reply on ' + netName(c.network), 'aria-label': 'Reply on ' + netName(c.network), 'aria-keyshortcuts': spoken(COMMANDS.reply.key),
    // Written over as a whole, it was emptied as well.
    onbeforeinput: () => { if (box.value && !box.selectionStart && box.selectionEnd === box.value.length) forgetText(id); },
    oninput: () => { if (!box.value.trim()) forgetText(id); drafts.set(id, box.value); fit(); } });
  box.value = drafts.get(id) || '';
  const form = el('form', { class: 'compose', onsubmit: (e) => {
    e.preventDefault();
    const text = box.value;
    if (wordsFirst(id) || sending.has(id) || !(text.trim() || cardsOf(id).length || coming.has(id))) return;
    sendAll(id, text, quoted.get(id));
  } },
  el('div', { id: 'quoted' }),
  el('div', { id: 'files', role: 'list', 'aria-label': 'Attached files' }),
  box,
  el('div', { class: 'row2' }, attachButton(c), dictateButton(),
    el('button', { type: 'submit', title: 'Send (↩), new line (⇧↩)', 'aria-keyshortcuts': 'Enter' }, el('span', { text: 'Send' }), kbd('↩', 'fill'))));
  form.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    // Held a little too long somewhere else, ↩ repeats here: that sends nothing.
    if (e.target === box && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); if (!e.repeat) form.requestSubmit(); }
    if (e.key === 'Escape' && quoted.has(id)) { e.preventDefault(); answerTo(null); }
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
  const m = quoted.get(state.shown);
  frameQuoted();
  $('quoted')?.replaceChildren(...(m ? [
    el('div', { class: 'quote' }, el('b', { text: m.from === 'me' ? 'You' : m.from }), el('span', {}, ...said(m))),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Answer no message in particular', title: 'Don’t quote (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => answerTo(null) }, drawing('close'), kbd('esc')),
  ] : []));
}

const KINDS = { image: 'Photo', audio: 'Voice message', video: 'Video', file: 'File', sticker: 'Sticker' };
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

// On a message: the button beside it, and the menu under a right click.
// What was selected before a click: a right click on a word selects it first.
let selected = '';
addEventListener('pointerdown', () => { selected = String(getSelection()).trim(); }, true);

// The system's own menu (Copy, Look Up, Paste) comes where you write, on
// selected words, a player and a link. Everywhere else it has one line, Reload,
// and that would load the window anew in the middle of what you do.
function onSelected(e) {
  const all = getSelection(), on = (r) => e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  return !!all.rangeCount && !!String(all).trim() && [...all.getRangeAt(0).getClientRects()].some(on);
}
addEventListener('contextmenu', (e) => {
  if (!e.target.closest?.('textarea:enabled, input[type=text], input[type=search], audio, a') && !onSelected(e)) e.preventDefault();
});

function answerable(b, m) {
  asks(b, m);
  if (!quotable(m)) return b;
  if (reactable(m)) b.append(reactButton(b, m));
  b.append(el('button', { type: 'button', class: 'answer', tabindex: '-1', 'aria-label': 'Reply to this message', title: 'Reply to this message', onclick: () => answerTo(m) }, el('span', { class: 'act' }, drawing('reply'))));
  return b;
}

// Only the menu: also on each picture of an album.
function asks(b, m) {
  messages.set(b, m);
  if (!quotable(m)) return b;
  if (b.id && menuAbout?.id === b.id) b.classList.add(...menuAbout.look);
  b.addEventListener('contextmenu', (e) => {
    if ((selected && onSelected(e)) || e.defaultPrevented || e.target.closest('audio, a')) return; // the system's own menu
    e.preventDefault();
    getSelection().removeAllRanges();
    messageMenu(m, spot(e));
  });
  return b;
}

function messageMenu(m, at) {
  menu(at, 'Message', [
    reactable(m) && emojiBar(m, at),
    { text: 'Reply', key: COMMANDS.reply.key, sign: 'reply', run: () => answerTo(m) },
    wordsIn(m) && { text: 'Copy text', key: '⌘C', sign: 'copy', run: () => navigator.clipboard.writeText(wordsIn(m)).catch((x) => notice(String(x), true)) },
    m.picture_text && { text: 'Copy text in picture', key: wordsIn(m) ? null : '⌘C', sign: 'text', run: () => navigator.clipboard.writeText(m.picture_text).catch((x) => notice(String(x), true)) },
    m.attachment && { text: 'Save', key: '⌘S', sign: 'save', run: async () => { try { await invoke('save_attachment', { messageId: m.id }); } catch (x) { notice(String(x), true); } } },
  ].filter(Boolean));
}

// To a message, loading older ones on the way: the one a quote is about, or
// one that was found.
async function goTo(id) {
  for (let i = 0; !$('m-' + id) && state.more && i < 12; i++) await loadOlder();
  for (const b of document.querySelectorAll('#msgs .found')) b.classList.remove('found');
  const b = standsAt(id);
  if (!b) { notice('That message is too far back to show it here.'); return; }
  b.scrollIntoView({ block: 'center' });
  b.classList.add('found');
}
