// Files for a message: dragged into the window, pasted with ⌘V, or picked with
// ⌘O, or passed on from a message (forward.js). They wait as cards above the words,
// belong to their chat like the words do, and go with them (outbox.js). The window
// never sees the files themselves: Rust keeps them (attach.rs) and gives each a
// number, a name and a small picture.
// Loaded after reply.js, before app.js.
'use strict';

const attached = new Map(); // chat → its cards, in the order they came
const coming = new Map(); // chat → files that were let go or pasted and aren't cards yet
const troubles = new Map(); // chat → what went wrong there, each of words.js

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
  const all = what.map((w) => why(w)).filter((w, i, all) => w.text && all.findIndex((x) => x.text === w.text) === i);
  if (all.length) troubles.set(chat, all); else troubles.delete(chat);
  draws(drawTrouble);
}

// `from`: 'drop', 'paste' or 'pick'. Rust knows which files that means. Or 'message':
// then `soon` has a card for each, which stands there until Rust's own does. While
// they come, `cards` is the promise of them: null if something went wrong, or if
// you called it off. `taken`: you pressed ↩ meanwhile, so they aren't for the
// field any more.
function attach(chat, from, soon) {
  const one = { soon };
  const off = new Promise((done) => { one.callOff = () => { one.off = true; done(null); }; });
  one.cards = Promise.race([bring(chat, from, one), off]).finally(() => {
    const left = (coming.get(chat) || []).filter((x) => x !== one);
    if (left.length) coming.set(chat, left); else coming.delete(chat);
    draws(drawFiles);
  });
  if (from === 'pick') return;
  coming.set(chat, [...(coming.get(chat) || []), one]);
  if (soon) { drawFiles(); return; }
  // Photos may have to fetch one from iCloud first.
  setTimeout(() => { if (coming.has(chat)) drawFiles(); }, 300);
}

async function bring(chat, from, one) {
  trouble(chat);
  let came;
  try { came = await (one.soon ? ofMessages(chat, one.soon) : invoke('attach', { chatId: chat, from })); } catch (e) {
    if (from === 'drop') forgetDrop();
    if (!one.off) trouble(chat, e);
    return null;
  }
  if (one.off) { came.files.forEach(detach); return null; }
  if (came.errors.length) trouble(chat, ...came.errors);
  if (!one.taken || came.errors.length) attached.set(chat, [...cardsOf(chat), ...came.files]);
  for (const f of came.files) makeReady(chat, f);
  draws(drawFiles);
  if (here() === chat && !one.taken) $('reply').focus({ preventScroll: true });
  return came.errors.length ? null : came.files;
}

// The files of messages. They look as they do in the chat they come from, from the
// first moment on.
async function ofMessages(chat, soon) {
  const came = await invoke('pass_on', { chatId: chat, messageIds: soon.map((f) => f.of) });
  for (const f of came.files) {
    const { shows, w, h, duration } = soon.find((x) => x.of === f.of) || {};
    Object.assign(f, { shows, img: shows, w, h, duration });
  }
  return came;
}
// Past the field, for a message that goes by itself: all of them, or an error that says why not.
async function passOn(chat, soon) {
  const came = await ofMessages(chat, soon);
  if (came.errors.length) { came.files.forEach(detach); throw why(came.errors[0]); }
  for (const f of came.files) makeReady(chat, f);
  return inOrder(came.files);
}

const detach = (f) => { invoke('detach', { id: f.id }).catch(() => {}); };
const forgetDrop = () => { invoke('forget_drop').catch(() => {}); };

// Whether it is ready; if not, its card is gone and it says why. One that you sent
// already says so itself (outbox.js).
async function makeReady(chat, f) {
  try {
    Object.assign(f, await invoke('make_ready', { id: f.id }), { ready: true });
  } catch (e) {
    f.broken = true;
    if (!cardsOf(chat).includes(f)) return false;
    drop(chat, [f.id]);
    detach(f);
    trouble(chat, ...(troubles.get(chat) || []), e);
    return false;
  }
  if (cardsOf(chat).includes(f)) drawFiles(); else redrawSent(chat);
  return true;
}

function drop(chat, ids) {
  const left = cardsOf(chat).filter((f) => !ids.includes(f.id));
  if (left.length) attached.set(chat, left); else attached.delete(chat);
  draws(drawFiles);
}

function takeAway(chat, f) {
  if (f.looks === 'voice') { throwAway(chat, f); return; }
  const whole = coming.get(chat)?.find((one) => one.soon?.includes(f));
  if (whole) { whole.callOff(); return; }
  drop(chat, [f.id]);
  trouble(chat);
  detach(f);
  $('reply')?.focus({ preventScroll: true });
}

function callOff(chat) {
  (coming.get(chat) || []).forEach((one) => one.callOff());
  $('reply')?.focus({ preventScroll: true });
}

// --- the cards ------------------------------------------------------------------

function drawFiles() {
  const chat = here(), box = $('files');
  if (!box) return;
  // What stays as it is isn't drawn again: a click may be on its way to it.
  const late = coming.get(chat) || [], waits = late.some((one) => !one.soon);
  const all = inOrder([...cardsOf(chat), ...late.flatMap((one) => one.soon || [])]), listens = live?.chat === chat && [live.press, !!live.asks];
  const sign = JSON.stringify([chat, all.map((f) => (isRecording(f) ? f.id : f)), waits, listens, dictatedSign(chat)]);
  if (box.sign === sign) return;
  box.sign = sign;
  const away = (f) => el('button', { type: 'button', class: 'away', 'aria-label': `Remove ${f.name}`, title: 'Remove', onclick: () => takeAway(chat, f) }, drawing('close'));
  const how = (f) => (f.ready ? '' : f.percent > 0 ? `${f.percent} %` : words('preparing').text);
  const tile = (f) => {
    const src = 'media://localhost/' + encodeURIComponent('attached/' + f.id);
    const img = f.shows && !(f.picture && f.shows.naturalWidth === 0) ? f.shows : f.picture ? el('img', { alt: '', draggable: 'false', src }) : drawing(f.looks === 'video' ? 'video' : 'image');
    const open = f.picture && f.looks === 'picture' && (() => viewer.waiting(`attached/${f.id}/large`, f.name));
    return el('div', { class: 'tile ' + f.looks, role: 'listitem', 'data-id': f.id, title: `${f.name}\n${size(f.size)}` },
      open ? el('button', { type: 'button', class: 'look', 'aria-label': `Show ${f.name} large`, onclick: open }, img) : el('div', { class: 'look', role: 'img', 'aria-label': f.name }, img),
      (f.picture || f.shows) && f.looks === 'video' && el('span', { class: 'plays' }, drawing('play')),
      how(f) && el('span', { class: 'how', text: how(f) }), away(f));
  };
  const line = (f) => el('div', { class: 'line', role: 'listitem', 'data-id': f.id, title: f.name },
    drawing(f.looks === 'sound' ? 'audio' : 'file'), el('span', { class: 'name', text: f.name }), el('span', { class: 'how', text: how(f) || size(f.size) }), away(f));
  const tiles = all.filter(flat), lines = all.filter((f) => !flat(f));
  box.replaceChildren(...[tiles.length && el('div', { class: 'tiles' }, tiles.map(tile)), ...lines.map((f) => (f.looks === 'voice' ? recordingCard(f, away(f)) : line(f))), ...dictatedLines(chat), recordingLine(chat),
    waits && el('div', { class: 'line', role: 'listitem' }, el('span', { class: 'how', role: 'status', text: words('getting-files') }),
      el('button', { type: 'button', class: 'away', 'aria-label': 'Stop getting the files', title: 'Stop', onclick: () => callOff(chat) }, drawing('close')))].filter(Boolean));
  fit();
}

// Above the field, where it can be read before the next try.
function drawTrouble() {
  const chat = here(), what = troubles.get(chat);
  $('unsent')?.remove();
  if (!what || !$('reply')) return;
  $('reply').form.before(el('div', { class: 'error', id: 'unsent', role: 'alert' },
    el('div', {}, what.map((w) => el('div', { text: w, title: w.title }))),
    what.some((w) => w.id === 'no-microphone') && el('button', { type: 'button', class: 'btn', text: 'Open System Settings', onclick: () => invoke('microphone_settings').catch((e) => notice(e, true)) }),
    what.some((w) => w.id === 'no-model') && el('button', { type: 'button', class: 'btn', text: 'Open the Setting', onclick: () => settingsPage.open('voice-text') }),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: () => trouble(chat) }, drawing('close'))));
  fit();
}

// A sign alone, at the left of the field; not there where the chat takes no files.
function attachButton(c) {
  const { key } = COMMANDS.attach;
  return el('button', { type: 'button', id: 'attach', class: 'act', hidden: !c.files, 'aria-label': 'Attach files', title: `Attach files (${key})`, 'aria-keyshortcuts': spoken(key), onclick: () => run('attach') }, drawing('attach'), kbd(key, 'hold'));
}

// --- dragging and pasting -------------------------------------------------------

// The whole chat is where they land; over the list nothing happens, because a
// file must not go to a chat you don't see. A picture out of a chat can go there:
// it opens the chat (forward.js).
function dragged({ over, dropped, x, y }) {
  $('drop')?.remove();
  if (forward.dragged({ over, dropped, x, y })) { if (dropped) forgetDrop(); return; }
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
  listen('getting-ready', ({ payload: { id, percent } }) => {
    const sent = goingIn(here()).find((o) => o.file?.id === id), f = sent?.file || cardsOf(here()).find((x) => x.id === id);
    if (!f || f.ready) return;
    f.percent = percent;
    const how = document.querySelector(sent ? `.unsent .how[data-id="${id}"]` : `#files [data-id="${id}"] .how`);
    if (how) how.textContent = sent ? words('preparing', { percent: `${percent} %` }) : `${percent} %`;
  });
  addEventListener('paste', onPasteFiles);
}
