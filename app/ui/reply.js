// The field you write in, and answering one message in particular (quoting):
// from the message itself, with a right click, or with ⌘↑ and ⌘↓.
// Loaded after keys.js and places.js, before app.js.
'use strict';

// What was started, by chat: going to another chat keeps it.
const drafts = new Map(); // chat → text
const quoted = new Map(); // chat → the message being answered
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

function composer(c) {
  const id = c.chat_id;
  if (live && live.chat !== id) stopTake(); // it stays in its chat
  hush();
  const box = el('textarea', { id: 'reply', 'data-chat': id, rows: 1, placeholder: 'Reply on ' + netName(c.network), 'data-usual': 'Reply on ' + netName(c.network), 'aria-label': 'Reply', 'aria-keyshortcuts': spoken(COMMANDS.reply.key),
    oninput: () => { drafts.set(id, box.value); touched(id); fit(); } });
  box.value = drafts.get(id) || '';
  const word = el('span', { text: 'Send' });
  const form = el('form', { class: 'compose', onsubmit: async (e) => {
    e.preventDefault();
    const to = quoted.get(id), take = takeOf(id);
    if (box.disabled) return;
    if (take?.dictated && take.text !== 'failed' && !over(take)) { stopTake(); return; } // the words come first
    const voice = take && !take.dictated && ['recording', 'kept'].includes(take.stage) ? take : null;
    if (!voice && !box.value.trim()) return;
    box.disabled = true;
    word.textContent = 'Sending…';
    $('unsent')?.remove();
    try {
      if (!voice) await invoke('send', { chatId: id, text: box.value, replyTo: to ? to.id : null });
      const left = voice && await sendTake(voice, box, to);
      if (take && over(take)) forget(take);
      box.value = '';
      drafts.delete(id);
      if (quoted.get(id) === to) quoted.delete(id);
      if (left) wordsLeft(id, left);
    } catch (err) { if (err) form.before(el('div', { class: 'error', id: 'unsent', role: 'alert', text: String(err) })); }
    box.disabled = false;
    word.textContent = 'Send';
    if (state.chat !== id) return;
    drawQuoted();
    fit();
    box.focus();
  } },
  el('div', { id: 'quoted' }),
  el('div', { id: 'take' }),
  box,
  el('div', { class: 'row2' }, el('div', { id: 'place' }), recordButtons(),
    el('button', { type: 'submit', title: 'Send (↩), new line (⇧↩)', 'aria-keyshortcuts': 'Enter' }, word, kbd('↩', 'fill'))));
  form.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (e.target === box && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); form.requestSubmit(); }
    if (e.key !== 'Escape' || live) return; // voice.js ends what is running
    const take = takeOf(id);
    if (quoted.has(id)) answerTo(null);
    else if (take?.stage === 'told') forget(take);
    else if (take?.player) discard(take);
    else return;
    e.preventDefault();
  });
  // A click anywhere in the frame is a click into the field.
  form.addEventListener('pointerdown', (e) => { if (!e.target.closest('button, textarea, label, .sound')) { e.preventDefault(); box.focus(); } });
  return form;
}

// --- answering one message ----------------------------------------------------

function answerTo(m) {
  if (m) quoted.set(state.chat, m); else quoted.delete(state.chat);
  drawQuoted();
  fit();
  $('reply')?.focus({ preventScroll: true });
}

// Above the field: what is being answered. In the chat: a frame around it.
function drawQuoted() {
  const m = quoted.get(state.chat);
  for (const b of document.querySelectorAll('.msg.quoted')) b.classList.remove('quoted');
  if (m) $('m-' + m.id)?.classList.add('quoted');
  $('quoted')?.replaceChildren(...(m ? [
    el('div', { class: 'quote' }, el('b', { text: m.from === 'me' ? 'You' : m.from }), el('span', {}, ...said(m))),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Answer no message in particular', title: 'Don’t quote (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => answerTo(null) }, drawing('close'), kbd('esc')),
  ] : []));
}

const KINDS = { image: 'Photo', audio: 'Voice message', video: 'Video', file: 'File', sticker: 'Sticker' };
const said = (m) => [drawing(m.kind), m.text ? m.text.replace(/\s+/g, ' ') : (m.kind === 'file' && m.attachment?.name) || KINDS[m.kind] || ''];

// ⌘↑ goes up through the messages, ⌘↓ down again and off the last one.
function quoteStep(by) {
  const all = [...document.querySelectorAll('#msgs .msg')].filter((b) => quotable(messages.get(b)));
  const now = quoted.get(state.chat);
  const at = now ? all.findIndex((b) => messages.get(b).id === now.id) : all.length;
  if (at < 0 || (by < 0 && !all[at + by])) return;
  const next = all[at + by];
  answerTo(next ? messages.get(next) : null);
  (next || all[all.length - 1])?.scrollIntoView({ block: 'nearest' });
}

// On a message: the button beside it, and the menu under a right click.
// What was selected before a click: a right click on a word selects it first.
let selected = '';
addEventListener('pointerdown', () => { selected = String(getSelection()).trim(); }, true);

function answerable(b, m) {
  messages.set(b, m);
  if (!quotable(m)) return b;
  if (quoted.get(state.chat)?.id === m.id) b.classList.add('quoted');
  b.append(el('button', { type: 'button', class: 'answer', tabindex: '-1', 'aria-label': 'Reply to this message', title: 'Reply to this message', onclick: () => answerTo(m) }, el('span', { class: 'act' }, drawing('reply'))));
  b.addEventListener('contextmenu', (e) => {
    if (selected || e.target.closest('audio, a')) return; // the system's own menu: Copy, Look Up
    e.preventDefault();
    getSelection().removeAllRanges();
    menu(spot(e), 'Message', [
      { text: 'Reply', key: COMMANDS.reply.key, sign: 'reply', run: () => answerTo(m) },
      m.text && { text: 'Copy text', key: '⌘C', sign: 'copy', run: () => navigator.clipboard.writeText(m.text).catch((x) => notice(String(x), true)) },
      m.attachment && { text: 'Save', key: '⌘S', sign: 'save', run: async () => { try { await invoke('save_attachment', { messageId: m.id }); } catch (x) { notice(String(x), true); } } },
    ].filter(Boolean));
  });
  return b;
}

// To a message, loading older ones on the way: the one a quote is about, or
// one that was found.
async function goTo(id) {
  for (let i = 0; !$('m-' + id) && state.more && i < 12; i++) await loadOlder();
  for (const b of document.querySelectorAll('.msg.found')) b.classList.remove('found');
  const b = $('m-' + id);
  if (!b) { notice('That message is too far back to show it here.'); return; }
  b.scrollIntoView({ block: 'center' });
  b.classList.add('found');
}
