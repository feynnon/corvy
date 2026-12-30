// Voice messages you record. The app listens (recorder.rs) and keeps what it heard,
// also over a restart (voice.rs). A recording is a file in the field like any other:
// it waits there and goes with ↩ (outbox.js), also before it is ready. Here are only
// its button, the line while it is recorded, and its card.
// Loaded after files.js, before app.js.
'use strict';

// The one that is being recorded, and never without its line in the window:
//   chat     where it began; going to another one ends it
//   press    which press it was, so that it can be called off before it has a number
//   id       its number; none until the app listens
//   levels   how loud it was every 50 ms, 0 to 100
//   asks     macOS asks for the microphone
let live = null;
let over = null; // the last one that ended by itself: that may be said before its number is known

const takesVoice = () => !!here() && !!chat()?.voice;
const NO_MICROPHONE = 'Corvy may not use the microphone. Allow it in System Settings under Privacy & Security, Microphone, then record again.';
const TOO_SHORT = 'That was too short to keep. Press once to start and once to stop.';
const ENDED = {
  gone: 'The microphone was gone, so the recording ended there.',
  silent: 'The microphone gave no sound. Choose another one in System Settings under Sound, then record again.',
  locked: 'The screen was locked, so the recording ended there.',
  slept: 'The Mac went to sleep, so the recording ended there.',
  long: 'The recording ended there: a voice message can’t be longer in this chat.',
};

// The button and its key: starts, and ends what is running. You see it at once,
// though it takes a moment until the app listens.
async function recordVoice() {
  if (live) { stopRecording(); return; }
  const chat = here(), it = live = { chat, press: Math.random().toString(36).slice(2), seconds: 0, levels: [] };
  hush();
  trouble(chat);
  drawVoice();
  $('reply').focus({ preventScroll: true });
  setTimeout(() => { if (live === it && !it.id) { it.asks = true; drawFiles(); } }, SOON);
  let id;
  try {
    await recordVoice.ready;
    if (live !== it) return;
    id = await invoke('record', { chatId: chat, press: it.press });
  } catch (e) {
    if (live !== it) return;
    live = null;
    drawVoice();
    trouble(chat, e === 'no-permission' ? NO_MICROPHONE : String(e));
    return;
  }
  // You thought better of it, and it began in the same moment.
  if (live !== it) { invoke('discard', { id, back: false }).then(() => detach({ id }), () => {}); return; }
  Object.assign(it, { id, asks: false });
  drawFiles();
  if (over === id || !inSight(it)) stopRecording();
}
recordVoice.ready = Promise.resolve(); // what is left from before is read first

// It is a card in the field at once, and can be sent; the app makes the message out
// of it meanwhile. Before the app listens there is nothing to keep. `away`: you don't
// want it; `why`: it ended by itself.
function stopRecording(away, why) {
  const it = live;
  if (!it) return;
  live = null;
  drawVoice();
  const { chat, press, id, seconds, levels } = it;
  if (!id) { invoke('never_mind', { press }).catch(() => {}); return; }
  const card = { id, name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: seconds * 1000, bars: inBars(levels) };
  if (away) { throwAway(chat, card); return; }
  make(chat, card, why);
  addRecording(chat, card);
  if (why) trouble(chat, why);
}

// The app makes the message out of it. If you threw it away meanwhile, what it says
// about that no longer counts.
function make(chat, card, short = TOO_SHORT) {
  const mine = card.making = {}, does = (what) => (now) => { if (card.making === mine) what(now); };
  invoke('recorded', { id: card.id }).then(does((now) => { if (now) made(chat, card, now); else spoiled(chat, card, short); }), does((e) => spoiled(chat, card, String(e))));
}
function made(chat, card, now) {
  Object.assign(card, now, { ready: true });
  const { audio } = recordingPlayer(card), wanted = !audio.paused; // you pressed play already
  if (!audio.hasAttribute('src')) audio.setAttribute('src', recordingAt(card));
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
  trouble(chat, why);
}

function addRecording(chat, card) {
  attached.set(chat, [...cardsOf(chat), card]);
  if (card.trouble) trouble(chat, card.trouble);
  drawFiles();
}

// Off the screen, and if Corvy ends now it is gone, all in the same moment. For a
// little while you can have it back, as there is no other copy.
const SLIP = 700; // shorter than that it was never meant (inbox/src/voice.rs)
function throwAway(chat, card) {
  card.making = null;
  drop(chat, [card.id]);
  trouble(chat);
  if (here() === chat) $('reply').focus({ preventScroll: true });
  // In turn with what you send: if you take it back and press ↩, it is there again by then.
  const discard = (back) => (card.told = inTurn('discard', { id: card.id, back }).catch(() => {}));
  discard(false);
  if (card.duration < SLIP) { card.told.then(() => detach(card)); return; }
  const timer = setTimeout(() => detach(card), 6000);
  toast('Recording discarded', () => {
    clearTimeout(timer);
    discard(true);
    if (!card.ready) card.told.then(() => make(chat, card));
    addRecording(chat, card);
  });
}

// Whatever took its line out of the window: nothing goes on listening without it.
const inSight = (it) => !!it.line?.getClientRects().length;
function listened({ id, seconds, level, ended, why }) {
  if (ended) over = id;
  if (!live?.id || id !== live.id) return;
  if (ended || !inSight(live)) { stopRecording(false, ENDED[why]); return; }
  live.seconds = seconds;
  live.levels.push(level);
  drawLevels(live);
}

// --- what it looks like -----------------------------------------------------------

const voiceButton = (c) => el('button', { type: 'button', id: 'voice', class: 'tool', hidden: !c.voice, onclick: () => run('voice') });

function drawVoice() {
  const b = $('voice'), on = !!live && live.chat === here();
  inMenu.voice?.setText(live ? 'Stop Recording' : COMMANDS.voice.menu);
  if (!b) return;
  const { key } = COMMANDS.voice, name = on ? 'Stop recording' : 'Record a voice message';
  for (const [k, v] of Object.entries({ 'aria-label': name, title: `${name} (${key})`, 'aria-keyshortcuts': spoken(key) })) b.setAttribute(k, v);
  b.replaceChildren(on ? el('span', { class: 'on' }) : drawing('audio'), el('span', { class: 'word', text: on ? 'Stop' : 'Voice' }), kbd(key));
  b.classList.toggle('listens', on);
  b.hidden = !on && !takesVoice();
  drawFiles();
}

// Where its card will be, while it is recorded.
function recordingLine(chat) {
  const it = live?.chat === chat ? live : null;
  if (!it) return null;
  if (it.asks) return el('div', { class: 'line', role: 'listitem' }, el('span', { class: 'how', role: 'status', text: 'Waiting for the microphone…' }));
  it.line ??= el('div', { class: 'line recording', role: 'listitem' }, el('span', { class: 'on', role: 'status', text: 'Recording' }), el('span', { class: 'time', role: 'timer', text: clock(0) }), levels(),
    el('button', { type: 'button', class: 'act', 'aria-label': 'Discard the recording', title: 'Discard (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => stopRecording(true) }, drawing('close'), kbd('esc')));
  return it.line;
}

// Its card: the player that voice messages have in the chat. It is the same one all
// the way, from the field into the chat (outbox.js), so nothing flickers.
const recordingCard = (card, away) => el('div', { class: 'line voice', role: 'listitem', 'data-id': card.id, title: card.name }, recordingPlayer(card), away);
const READ = 300_000; // after a restart the wave is read from the file, which is large if it is long: then a line
const recordingAt = (card) => 'media://localhost/' + encodeURIComponent(`attached/${card.id}/large`);
function recordingPlayer(card) {
  if (card.player) return card.player;
  if (card.bars) waves.set(recordingAt(card), { bars: card.bars, seconds: card.duration / 1000 });
  else if (!(card.duration <= READ)) waves.set(recordingAt(card), { bars: [], seconds: (card.duration || 0) / 1000 });
  card.player = sound({ src: recordingAt(card), label: 'Voice message' });
  if (!card.ready && !card.whole) card.player.audio.removeAttribute('src'); // there is nothing to play yet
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

// What waits since before the window was there. You may not know any more where that
// was, least of all after a crash, so it is said.
function startVoice() {
  listen('recording', (e) => listened(e.payload));
  recordVoice.ready = invoke('recordings_left').catch(() => ({ waiting: [], lost: 0 })).then(({ waiting, lost }) => {
    for (const { chat_id, card } of waiting) {
      Object.assign(card, { whole: true });
      make(chat_id, card);
      addRecording(chat_id, card);
    }
    stillThere([...new Set(waiting.map((one) => one.chat_id))].filter((id) => id !== here()), lost);
  });
}
async function stillThere(chats, lost) {
  if (!chats.length && !lost) return;
  const names = await Promise.all(chats.map((chatId) => invoke('chat', { chatId }).then((c) => c.title, () => 'another chat')));
  const says = [names.length && `${new Intl.ListFormat('en').format(names)}: a voice message you recorded waits there. It isn’t sent.`,
    lost && (lost > 1 ? `${lost} voice messages you recorded are still here, but Corvy can’t say any more which chats they were for.` : 'A voice message you recorded is still here, but Corvy can’t say any more which chat it was for.')];
  notice(says.filter(Boolean).join(' '), false, lost && el('button', { type: 'button', class: 'btn', text: 'Show in Finder', onclick: () => invoke('show_lost').catch((e) => notice(String(e), true)) }));
}
