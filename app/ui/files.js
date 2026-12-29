// Files for a message: dragged into the window, pasted with ⌘V, or picked with
// ⌘O. They wait as cards above the words, belong to their chat like the words do,
// and go when you press Send. The window never sees the files themselves: Rust
// keeps them (attach.rs) and gives each a number, a name and a small picture.
// Loaded after reply.js, before app.js.
'use strict';

const attached = new Map(); // chat → its cards, in the order they came
const coming = new Map(); // chat → files that were let go or pasted and aren't cards yet
const troubles = new Map(); // chat → what went wrong there, as sentences
const sending = new Map(); // chat → what its Send button says while it sends

// The chat whose field is drawn: while another one loads still the one you see,
// and none while the settings are there in its place.
const here = () => ($('reply') ? state.shown : null);
const cardsOf = (chat) => attached.get(chat) || [];
const takesFiles = () => !!here() && !!chat()?.files;

// Pictures and videos first, then the others: as they stand, so they go.
const flat = (f) => f.looks === 'picture' || f.looks === 'video';
const inOrder = (cards) => [...cards.filter(flat), ...cards.filter((f) => !flat(f))];

const size = (n) => (n < 1e6 ? `${Math.max(1, Math.round(n / 1e3))} KB` : n < 1e9 ? `${(n / 1e6).toFixed(1)} MB` : `${(n / 1e9).toFixed(1)} GB`);

function trouble(chat, ...what) {
  if (what.length) troubles.set(chat, what); else troubles.delete(chat);
  drawTrouble();
}

// `from`: 'drop', 'paste' or 'pick'. Rust knows which files that means. While
// they come, `cards` is the promise of them: null if something went wrong, or if
// you called it off.
function attach(chat, from) {
  const one = {};
  const off = new Promise((done) => { one.callOff = () => { one.off = true; done(null); }; });
  one.cards = Promise.race([bring(chat, from, one), off]).finally(() => {
    const left = (coming.get(chat) || []).filter((x) => x !== one);
    if (left.length) coming.set(chat, left); else coming.delete(chat);
    drawFiles();
  });
  if (from === 'pick') return;
  coming.set(chat, [...(coming.get(chat) || []), one]);
  // Photos may have to fetch one from iCloud first.
  setTimeout(() => { if (coming.has(chat)) drawFiles(); }, 300);
}

async function bring(chat, from, one) {
  trouble(chat);
  let came;
  try { came = await invoke('attach', { chatId: chat, from }); } catch (e) {
    if (from === 'drop') forgetDrop();
    if (!one.off) trouble(chat, String(e));
    return null;
  }
  if (one.off) { came.files.forEach(detach); return null; }
  if (came.errors.length) trouble(chat, ...came.errors);
  attached.set(chat, [...cardsOf(chat), ...came.files]);
  for (const f of came.files) f.done = Promise.race([makeReady(chat, f), new Promise((done) => { f.off = () => done(false); })]);
  drawFiles();
  if (here() === chat) $('reply').focus({ preventScroll: true });
  return came.errors.length ? null : came.files;
}

const detach = (f) => { invoke('detach', { id: f.id }).catch(() => {}); };
const forgetDrop = () => { invoke('forget_drop').catch(() => {}); };

// Whether it is ready; if not, its card is gone and it says why.
async function makeReady(chat, f) {
  try {
    Object.assign(f, await invoke('make_ready', { id: f.id }), { ready: true });
  } catch (e) {
    if (!cardsOf(chat).includes(f)) return false; // taken away meanwhile
    drop(chat, [f.id]);
    trouble(chat, ...(troubles.get(chat) || []), String(e));
    return false;
  }
  drawFiles();
  return true;
}

function drop(chat, ids) {
  const left = cardsOf(chat).filter((f) => !ids.includes(f.id));
  if (left.length) attached.set(chat, left); else attached.delete(chat);
  drawFiles();
}

function takeAway(chat, f) {
  drop(chat, [f.id]);
  trouble(chat);
  f.off(); // a Send that waits for it doesn't any more
  detach(f);
  $('reply')?.focus({ preventScroll: true });
}

function callOff(chat) {
  (coming.get(chat) || []).forEach((one) => one.callOff());
  $('reply')?.focus({ preventScroll: true });
}

// What is in the field now: the files with the words, or the words alone. What
// is added later stays for the next message. What went leaves the field; what
// didn't stays in it, with the reason above.
async function sendAll(chat, text, to) {
  const says = (what) => { sending.set(chat, what); drawSending(); };
  const { title } = state.info;
  const press = `${Date.now()}-${Math.random()}`; // this ↩ and no other: nothing goes twice for it
  let left = { sent: [], text_sent: false, error: null }, all = cardsOf(chat);
  drafts.set(chat, text); // as the field has it; what is added to it comes after
  const late = (coming.get(chat) || []).map((one) => one.cards);
  trouble(chat);
  try {
    says(late.length || !all.every((f) => f.ready) ? 'Preparing…' : 'Sending…');
    // One that can't be sent, or was taken away: then you decide anew.
    const brought = await Promise.all(late);
    if (!brought.every(Boolean)) return;
    all = inOrder([...all, ...brought.flat()]);
    if (all.length) {
      const ready = (await Promise.all(all.map((f) => f.done))).every(Boolean);
      if (!ready || all.some((f) => !cardsOf(chat).includes(f))) return;
      says('Sending…');
      left = await invoke('send_files', { chatId: chat, ids: all.map((f) => f.id), text, replyTo: to ? to.id : null, press });
    } else if (text.trim()) {
      await invoke('send', { chatId: chat, text, replyTo: to ? to.id : null, press });
      left.text_sent = true;
    }
  } catch (e) {
    left.error = String(e);
  } finally {
    sending.delete(chat);
    const what = all.filter((f) => left.sent.includes(f.id) && !cardsOf(chat).includes(f)).map((f) => `“${f.name}” was already sent when you removed it.`);
    if (left.error) what.push(left.error);
    if (left.sent.length) drop(chat, left.sent);
    if (left.text_sent) {
      // Words that were dictated meanwhile stay for the next message.
      const now = drafts.get(chat) || '', more = now.startsWith(text) ? now.slice(text.length).trim() : now;
      if (more) drafts.set(chat, more); else drafts.delete(chat);
    }
    if ((left.sent.length || (left.text_sent && text.trim())) && quoted.get(chat) === to) quoted.delete(chat);
    keep(chat); // sending wrote down what went, not what was added to it since
    if (what.length) trouble(chat, ...what);
    // Elsewhere you don't see it. Also if it never came to sending: why is
    // above that field already.
    const why = what.length || left.sent.length || left.text_sent ? what : ['Nothing was sent.', ...(troubles.get(chat) || [])];
    if (why.length && here() !== chat) notice(`${title}: ${why.join(' ')}`, true);
    if (here() === chat) {
      $('reply').value = drafts.get(chat) || '';
      drawSending();
      drawQuoted();
      drawFiles();
      if ([document.body, null].includes(document.activeElement)) $('reply').focus({ preventScroll: true });
    }
  }
}

// --- the cards ------------------------------------------------------------------

function drawFiles() {
  const chat = here(), box = $('files');
  if (!box) return;
  const all = inOrder(cardsOf(chat)), away = (f) => el('button', { type: 'button', class: 'away', 'aria-label': `Remove ${f.name}`, title: 'Remove', onclick: () => takeAway(chat, f) }, drawing('close'));
  const how = (f) => (f.ready ? '' : f.percent > 0 ? `${f.percent} %` : 'Preparing…');
  const tile = (f) => {
    const src = 'media://localhost/' + encodeURIComponent('attached/' + f.id);
    const img = f.picture ? el('img', { alt: '', draggable: 'false', src }) : drawing(f.looks === 'video' ? 'video' : 'image');
    const open = f.picture && f.looks === 'picture' && (() => viewer.waiting(`attached/${f.id}/large`, f.name));
    return el('div', { class: 'tile ' + f.looks, role: 'listitem', 'data-id': f.id, title: `${f.name}\n${size(f.size)}` },
      open ? el('button', { type: 'button', class: 'look', 'aria-label': `Show ${f.name} large`, onclick: open }, img) : el('div', { class: 'look', role: 'img', 'aria-label': f.name }, img),
      f.picture && f.looks === 'video' && el('span', { class: 'plays' }, drawing('play')),
      how(f) && el('span', { class: 'how', text: how(f) }), away(f));
  };
  const line = (f) => el('div', { class: 'line', role: 'listitem', 'data-id': f.id, title: f.name },
    drawing('file'), el('span', { class: 'name', text: f.name }), el('span', { class: 'how', text: how(f) || size(f.size) }), away(f));
  const tiles = all.filter(flat), lines = all.filter((f) => !flat(f));
  box.replaceChildren(...[tiles.length && el('div', { class: 'tiles' }, tiles.map(tile)), ...lines.map(line),
    coming.has(chat) && el('div', { class: 'line', role: 'listitem' }, el('span', { class: 'how', role: 'status', text: 'Getting the files…' }),
      el('button', { type: 'button', class: 'away', 'aria-label': 'Stop getting the files', title: 'Stop', onclick: () => callOff(chat) }, drawing('close')))].filter(Boolean));
  fit();
}

// Above the field, where it can be read before the next try.
function drawTrouble() {
  const chat = here(), what = troubles.get(chat);
  $('unsent')?.remove();
  if (!what || !$('reply')) return;
  $('reply').form.before(el('div', { class: 'error', id: 'unsent', role: 'alert' },
    el('div', {}, what.map((w) => el('div', { text: w }))),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: () => trouble(chat) }, drawing('close'))));
  fit();
}

function drawSending() {
  const says = sending.get(here());
  if (!$('reply')) return;
  $('reply').disabled = !!says;
  $('reply').form.querySelector('[type=submit] span').textContent = says || 'Send';
}

// A sign alone, at the left of the field; not there where the chat takes no files.
function attachButton(c) {
  const { key } = COMMANDS.attach;
  return el('button', { type: 'button', id: 'attach', class: 'act', hidden: !c.files, 'aria-label': 'Attach files', title: `Attach files (${key})`, 'aria-keyshortcuts': spoken(key), onclick: () => run('attach') }, drawing('attach'), kbd(key, 'hold'));
}

// --- dragging and pasting -------------------------------------------------------

// The whole chat is where they land; over the list nothing happens, because a
// file must not go to a chat you don't see.
function dragged({ over, dropped, x, y }) {
  $('drop')?.remove();
  const area = $('chat').getBoundingClientRect();
  const inside = x >= area.left && x < area.right && y >= area.top && y < area.bottom;
  const chat = here(), lands = inside && !document.querySelector('dialog[open]');
  if (dropped && !(lands && chat)) forgetDrop();
  if (!(over || dropped) || !lands) return;
  if (over) {
    closeMenu();
    const says = !chat ? 'Pick a chat first' : takesFiles() ? 'Drop files to attach' : 'This chat takes no files';
    $('chat').append(el('div', { id: 'drop', class: takesFiles() ? '' : 'no' }, el('span', {}, takesFiles() && drawing('attach'), says)));
  } else if (chat) attach(chat, 'drop');
}

// Cells from a spreadsheet are words and a picture of them: those are words.
const pastesFiles = (e) => [...e.clipboardData.types].includes('Files') && ![...e.clipboardData.types].includes('text/plain');
function onPasteFiles(e) {
  const elsewhere = e.target !== $('reply') && e.target.matches?.('input, textarea');
  if (!here() || elsewhere || !pastesFiles(e) || document.querySelector('dialog[open]')) return;
  e.preventDefault();
  attach(here(), 'paste');
}

function startFiles() {
  listen('dragged', (e) => dragged(e.payload));
  listen('sending', ({ payload: { chat_id, at, of } }) => {
    if (sending.has(chat_id) && of > 1) { sending.set(chat_id, `Sending ${at} of ${of}…`); drawSending(); }
  });
  listen('getting-ready', ({ payload: { id, percent } }) => {
    const f = cardsOf(here()).find((x) => x.id === id);
    if (f && !f.ready) { f.percent = percent; const how = document.querySelector(`#files [data-id="${id}"] .how`); if (how) how.textContent = `${percent} %`; }
  });
  addEventListener('paste', onPasteFiles);
}
