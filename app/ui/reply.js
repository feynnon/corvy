// The field you write in, and answering one message in particular (quoting):
// from the message itself, with a right click, or with ⌘↑ and ⌘↓.
// Loaded after keys.js and places.js, before app.js.
'use strict';

// What was started, by chat: going to another chat keeps it, and so does a
// restart (shelf.rs). The files are in files.js; they wait only as long as Corvy
// runs. outbox.js sends all of it.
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

// What was there when Corvy last ended. What was written since then counts more.
async function startDrafts() {
  addEventListener('blur', () => { keep(); hurry(); });
  const kept = await invoke('drafts').catch(() => {
    notice('Corvy can’t read what you had written and not sent. It isn’t lost, but what you write now is kept only until you quit.', true);
    return {};
  });
  for (const [chat, { text, reply_to }] of Object.entries(kept)) {
    if (drafts.has(chat) || quoted.has(chat)) continue;
    drafts.was(chat, text);
    if (reply_to) quoted.was(chat, reply_to);
    drawStarted(chat);
  }
  lostSome(await invoke('drafts_trouble').catch(() => null));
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
  const m = quoted.get(state.shown);
  frameQuoted();
  $('quoted')?.replaceChildren(...(m ? [
    el('div', { class: 'quote' }, el('b', { text: m.from === 'me' ? 'You' : m.from }), el('span', {}, ...said(m))),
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
  return b; // and Forward, once the pointer is on it (forward.js)
}

// Only the menu: also on each picture of an album.
function asks(b, m) {
  messages.set(b, m);
  if (!quotable(m) && !m.out) return b;
  if (b.id && menuAbout?.id === b.id) b.classList.add(...menuAbout.look);
  b.addEventListener('contextmenu', (e) => {
    if ((selected && onSelected(e)) || e.defaultPrevented || e.target.closest('audio, a')) return; // the system's own menu
    e.preventDefault();
    getSelection().removeAllRanges();
    (m.out ? sentMenu : messageMenu)(m, spot(e));
  });
  return b;
}

const copyable = (m) => PICTURES.includes(typeOf(m)) && !m.attachment.once;
function messageMenu(m, at) {
  menu(at, 'Message', [
    reactable(m) && emojiBar(m, at),
    { text: 'Reply', key: COMMANDS.reply.key, sign: 'reply', run: () => answerTo(m) },
    ...forward.rows(m),
    wordsIn(m) && { text: 'Copy text', key: '⌘C', sign: 'copy', run: () => navigator.clipboard.writeText(wordsIn(m)).catch((x) => notice(String(x), true)) },
    m.picture_text && { text: 'Copy text in picture', key: wordsIn(m) ? null : '⌘C', sign: 'text', run: () => navigator.clipboard.writeText(m.picture_text).catch((x) => notice(String(x), true)) },
    copyable(m) && { text: 'Copy picture', key: '⇧⌘C', sign: 'image', run: () => invoke('copy_picture', { messageId: m.id }).catch((x) => notice(String(x), true)) },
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
