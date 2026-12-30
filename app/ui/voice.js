// Voice messages you record. The app listens (recorder.rs) and keeps what it heard,
// also over a restart (voice.rs). A recording is a file in the field like any other:
// it waits there and goes with ↩ (outbox.js), also before it is ready. Here are only
// its button, the line while it is recorded, and its card.
// Loaded after files.js, before app.js.
'use strict';

// The one that is being recorded:
//   chat     where it began; going to another one ends it
//   id       its number; none until the app listens
//   levels   how loud it was every 50 ms, 0 to 100
//   asks     macOS asks for the microphone; off: you don't want it any more
let live = null;

const takesVoice = () => !!here() && !!chat()?.voice;
const NO_MICROPHONE = 'Corvy may not use the microphone. Allow it in System Settings under Privacy & Security, Microphone, then record again.';
const TOO_SHORT = 'That was too short to keep. Press once to start and once to stop.';

// The button and its key: starts, and ends what is running. You see it at once,
// though it takes a moment until the app listens.
async function recordVoice() {
  if (live) { if (!live.off) stopRecording(); else if (live.chat === here()) { live.off = false; drawVoice(); } return; }
  const chat = here(), it = live = { chat, seconds: 0, levels: [] };
  hush();
  trouble(chat);
  drawVoice();
  $('reply').focus({ preventScroll: true });
  setTimeout(() => { if (live === it && !it.id) { it.asks = true; drawFiles(); } }, SOON);
  try {
    await recordVoice.ready;
    it.id = await invoke('record', { chatId: chat });
  } catch (e) {
    live = null;
    drawVoice();
    if (!it.off) trouble(chat, e === 'no-permission' ? NO_MICROPHONE : String(e));
    return;
  }
  it.asks = false;
  // You went elsewhere or pressed esc meanwhile.
  if (it.off || here() !== chat) stopRecording(true); else drawFiles();
}
recordVoice.ready = Promise.resolve(); // what is left from before is read first

// It is a card in the field at once, and can be sent; the app makes the message out
// of it meanwhile. `away`: you don't want it.
function stopRecording(away) {
  const it = live;
  if (!it) return;
  if (!it.id) { if (away) { it.off = true; drawVoice(); } return; }
  live = null;
  const { chat, id, seconds, levels } = it;
  const card = { id, name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: seconds * 1000, bars: inBars(levels) };
  card.made = invoke('recorded', { id }).then((now) => { if (now) made(chat, card, now); else spoiled(chat, card, !away && TOO_SHORT); return !!now; },
    (e) => { spoiled(chat, card, String(e)); return false; });
  drawVoice();
  if (away) throwAway(chat, card); else addRecording(chat, card);
}

function made(chat, card, now) {
  Object.assign(card, now, { ready: true });
  const { audio } = recordingPlayer(card), wanted = !audio.paused; // you pressed play already
  audio.setAttribute('src', recordingAt(card));
  if (wanted) audio.play().catch(() => {});
  if (!cardsOf(chat).includes(card)) { redrawSent(chat); return; }
  if (card.trouble) trouble(chat, card.trouble);
}
// Nothing came of it. If you pressed ↩ already, it leaves the chat again.
function spoiled(chat, card, why) {
  const sent = goingIn(chat).filter((o) => o.file === card);
  card.broken = true;
  drop(chat, [card.id]);
  sent.forEach((o) => arrived.add(o.id)); // whatever Rust still says about it
  if (sent.length) takeBack(chat, sent);
  if (why) trouble(chat, why);
}

function addRecording(chat, card) {
  attached.set(chat, [...cardsOf(chat), card]);
  if (card.trouble) trouble(chat, card.trouble);
  drawFiles();
}

// Off the screen at once. For a moment you can have it back, as there is no other
// copy; then it is off the disk too, or as soon as Corvy ends.
async function throwAway(chat, card) {
  drop(chat, [card.id]);
  trouble(chat);
  if (here() === chat) $('reply').focus({ preventScroll: true });
  if (card.made && !(await card.made)) return;
  const discard = (back) => { inTurn('discard', { id: card.id, back }).catch(() => {}); };
  discard(false);
  const timer = setTimeout(() => detach(card), 6000);
  toast('Recording discarded', () => { clearTimeout(timer); discard(true); addRecording(chat, card); });
}

function listened({ id, seconds, level, ended }) {
  if (!live?.id || (id && id !== live.id)) return;
  if (ended) { stopRecording(); return; } // the longest there can be, the window was closed, or the microphone is gone
  live.seconds = seconds;
  live.levels.push(level);
  drawLevels(live);
}

// --- what it looks like -----------------------------------------------------------

const voiceButton = (c) => el('button', { type: 'button', id: 'voice', class: 'tool', hidden: !c.voice, onclick: () => run('voice') });

function drawVoice() {
  const b = $('voice'), on = !!live && !live.off && live.chat === here();
  inMenu.voice?.setText(on ? 'Stop Recording' : COMMANDS.voice.menu);
  if (!b) return;
  const { key } = COMMANDS.voice, name = on ? 'Stop recording' : 'Record a voice message';
  for (const [k, v] of Object.entries({ 'aria-label': name, title: `${name} (${key})`, 'aria-keyshortcuts': spoken(key) })) b.setAttribute(k, v);
  b.replaceChildren(on ? el('span', { class: 'on' }) : drawing('audio'), el('span', { class: 'word', text: on ? 'Stop' : 'Voice' }), kbd(key));
  b.classList.toggle('listens', on);
  drawFiles();
}

// Where its card will be, while it is recorded.
function recordingLine(chat) {
  const it = live?.chat === chat && !live.off ? live : null;
  if (!it) return null;
  if (it.asks) return el('div', { class: 'line', role: 'listitem' }, el('span', { class: 'how', role: 'status', text: 'Waiting for the microphone…' }));
  it.line ??= el('div', { class: 'line recording', role: 'listitem' }, el('span', { class: 'on', role: 'status', text: 'Recording' }), el('span', { class: 'time', role: 'timer', text: clock(0) }), levels(),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Discard the recording', title: 'Discard (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => stopRecording(true) }, drawing('close'), kbd('esc')));
  return it.line;
}

// Its card: the player that voice messages have in the chat. It is the same one all
// the way, from the field into the chat (outbox.js), so nothing flickers.
const recordingCard = (card, away) => el('div', { class: 'line voice', role: 'listitem', 'data-id': card.id, title: card.name }, recordingPlayer(card), away);
const recordingAt = (card) => 'media://localhost/' + encodeURIComponent(`attached/${card.id}/large`);
function recordingPlayer(card) {
  if (card.player) return card.player;
  if (card.bars) waves.set(recordingAt(card), { bars: card.bars, seconds: card.duration / 1000 });
  card.player = sound({ src: recordingAt(card), label: 'Voice message' });
  if (!card.ready) card.player.audio.removeAttribute('src'); // there is nothing to play yet
  return card.player;
}
// As the wave of any other sound (sound.js): the loudest stretch is 1.
function inBars(levels) {
  const all = levels.length ? levels.map((l) => 10 ** ((l - 100) * 0.06)) : [0]; // its power; 100 is as loud as can be, 0 is 60 dB less
  const bars = Array.from({ length: BARS }, (_, i) => {
    const from = Math.floor(i * all.length / BARS), part = all.slice(from, Math.max(from + 1, Math.floor((i + 1) * all.length / BARS)));
    return Math.sqrt(part.reduce((sum, x) => sum + x, 0) / part.length);
  });
  const most = Math.max(...bars);
  return bars.map((x) => (most > 0.001 ? x / most : 0));
}

// The last six seconds, a bar for every tenth of one; new ones come from the right.
const SHOWN = 60;
function levels() {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({ class: 'levels', viewBox: `0 0 ${SHOWN * 4} 24`, preserveAspectRatio: 'none', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  svg.append(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  return svg;
}
function drawLevels(it) {
  if (!it.line) return;
  it.line.querySelector('.time').textContent = clock(it.seconds);
  const pairs = Array.from({ length: Math.floor(it.levels.length / 2) }, (_, i) => Math.max(it.levels[2 * i], it.levels[2 * i + 1])).slice(-SHOWN);
  const bars = [...Array(SHOWN - pairs.length).fill(0), ...pairs];
  it.line.querySelector('path').setAttribute('d', bars.map((l, i) => { const h = 2 + l * 0.2; return `M${i * 4 + 2} ${12 - h / 2}v${h}`; }).join(''));
}

function startVoice() {
  listen('recording', (e) => listened(e.payload));
  recordVoice.ready = invoke('recordings_left').catch(() => []).then((left) => {
    for (const { chat_id, card } of left) addRecording(chat_id, { ...card, ready: true });
  });
}
