// Voice messages and dictating, in the field you write in. A voice message
// keeps the recording and puts its text beside it; dictating keeps only the
// words. The app records (recorder.rs) and has Sokki write it down; this shows it.
// Loaded after reply.js, before app.js.
'use strict';

// What was recorded and not sent yet, by chat. Going to another chat or
// starting Corvy again keeps it.
//   stage  asking (macOS asks for the microphone) → recording → kept,
//          or told: only something to say
//   text   writing → tidying → ready, or failed; `why` says why
// A dictation is over once its words are there; until they are changed or sent
// it only offers them as they were heard.
const takes = new Map();
let live = null; // the one that is being recorded

const takeOf = (chat) => takes.get(chat);
const over = (take) => !take || take.stage === 'told' || (take.dictated && ['tidying', 'ready'].includes(take.text));
const canRecord = () => !!$('reply') && (!!live || over(takeOf(state.chat)));
const boxOf = (chat) => { const b = $('reply'); return b?.dataset.chat === chat ? b : null; };

// --- recording ----------------------------------------------------------------

// The keys and buttons: starts, and ends what is running.
async function record(dictated) {
  if (live) { stopTake(); return; }
  const chat = state.chat;
  if (takeOf(chat)) forget(takeOf(chat));
  const take = live = { chat, dictated, stage: 'asking', seconds: 0, levels: [], withText: true };
  takes.set(chat, take);
  hush();
  drawTake(take);
  $('reply').focus({ preventScroll: true });
  try { take.id = (await invoke('record_start', { chatId: chat, dictated })).id; } catch (e) {
    live = null;
    tell(take, String(e));
    return;
  }
  take.stage = 'recording';
  if (state.chat === chat) { drawTake(take); return; }
  // macOS asked, and you went elsewhere meanwhile.
  live = null;
  forget(take);
  drop(take);
}

const drop = (take, undoable = false) => invoke('record_drop', { id: take.id, undoable }).catch(() => {});

// Ends the recording and keeps it. Null if there is nothing to keep.
async function stopTake() {
  const take = live;
  if (take?.stage !== 'recording') return null;
  live = null;
  take.stage = 'kept';
  let rec;
  try { rec = await invoke('record_stop', { id: take.id }); } catch (e) { tell(take, String(e)); return null; }
  if (!rec) { tell(take, 'short'); return null; }
  take.seconds = rec.seconds;
  if (takeOf(take.chat) === take) writeDown(take);
  return take;
}

function heard({ id, seconds, level, ended }) {
  if (live?.id !== id) return;
  if (ended) { stopTake(); return; } // the window was closed, or the microphone is gone
  live.seconds = seconds;
  live.levels.push(level);
  drawLive(live);
}

// Off the screen at once, off the disk when it can't be taken back any more.
async function discard(take) {
  hush();
  if (take === live) {
    live = null;
    await invoke('record_stop', { id: take.id }).then((rec) => { take.seconds = rec?.seconds; }, () => { take.seconds = 0; });
    if (!take.seconds) { forget(take); return; }
  }
  forget(take);
  drop(take, true);
  const written = ['tidying', 'ready'].includes(take.text); // its words are in the field, and stay
  toast(written ? 'Recording discarded, its text is still here' : 'Recording discarded', () => {
    if (takeOf(take.chat)?.stage === 'kept' || live?.chat === take.chat) { notice('There is a newer recording in that chat.'); return; }
    invoke('record_keep', { id: take.id });
    Object.assign(take, { gone: false, stage: 'kept' });
    takes.set(take.chat, take);
    if (written) { take.text = 'ready'; drawTake(take); } else writeDown(take);
    boxOf(take.chat)?.focus();
  }, () => drop(take));
}

function forget(take) {
  take.gone = true;
  if (takeOf(take.chat) === take) takes.delete(take.chat);
  drawTake(take);
}

function tell(take, why) {
  Object.assign(take, { stage: 'told', why });
  drawTake(take);
}

// --- its words ------------------------------------------------------------------

// First as they were heard, a second or so later. Then without the "um"s, if
// you haven't touched them meanwhile.
async function writeDown(take) {
  const turn = {}; // discarding and taking that back starts another one
  Object.assign(take, { text: 'writing', why: null, turn });
  const gone = () => take.gone || take.turn !== turn;
  drawTake(take);
  let words;
  try { words = await (take.writing = invoke('recording_text', { id: take.id })); } catch (e) {
    if (gone()) return;
    if (take.dictated && e === 'no-speech') { drop(take); tell(take, 'nothing'); return; }
    Object.assign(take, { text: 'failed', why: String(e) });
    drawTake(take);
    return;
  }
  if (gone()) return;
  const swap = enter(take.chat, words);
  if (take.dictated) drop(take);
  take.text = 'tidying';
  drawTake(take);
  const tidied = await invoke('tidy_words', { chatId: take.chat, text: words }).catch(() => null);
  if (gone()) return;
  take.text = 'ready';
  if (tidied && swap(tidied)) take.original = { words, tidied, swap, shown: false };
  if (take.dictated && !take.original) forget(take); else drawTake(take);
}

// The words as they were heard, and back.
function original(take) {
  const o = take.original;
  if (o.swap(o.shown ? o.tidied : o.words)) o.shown = !o.shown;
  drawTake(take);
  $('reply').focus();
}

// Typing in the field: from then on it is your text.
function touched(chat) {
  const take = takeOf(chat);
  if (!take?.original || take.original.swap()) return;
  take.original = null;
  if (take.dictated) forget(take); else drawTake(take);
}

// Puts words where the cursor is, with a space where one is missing. Returns
// what puts others in their place, as long as nothing else has changed; without
// words it only says whether that is so.
function enter(chat, words) {
  const text = () => boxOf(chat)?.value ?? drafts.get(chat) ?? '';
  const old = text(), box = boxOf(chat);
  const from = box ? box.selectionStart : old.length, to = box ? box.selectionEnd : from;
  const before = /\S$/.test(old.slice(0, from)) ? ' ' : '', after = /^\S/.test(old.slice(to)) ? ' ' : '';
  type(chat, from, to, before + words + after);
  const at = from + before.length;
  let now = text(), swapping = false;
  return (others) => {
    if (swapping) return true;
    if (text() !== now) return false;
    if (others === undefined) return true;
    swapping = true;
    type(chat, at, at + words.length, others);
    [words, now, swapping] = [others, text(), false];
    return true;
  };
}

function type(chat, from, to, text) {
  const box = boxOf(chat);
  if (!box) {
    const old = drafts.get(chat) || '';
    drafts.set(chat, old.slice(0, from) + text + old.slice(to));
    return;
  }
  box.setSelectionRange(from, to);
  // As if it was typed, so ⌘Z takes it back.
  if (document.activeElement === box && document.execCommand('insertText', false, text)) return;
  box.setRangeText(text, from, to, 'end');
  box.dispatchEvent(new Event('input'));
}

// --- sending --------------------------------------------------------------------

const PATIENCE = 2000; // so long Send waits for the text, to keep both together
const GIVE_UP = 120e3; // so long the text of a voice message that has gone may take
const within = (ms, p) => Promise.race([p, new Promise((_, no) => setTimeout(no, ms, 'it took too long'))]);

// Sends the recording with what is in the field. Returns what has to go back
// into the field: a text that didn't go though its voice message did.
async function sendTake(take, box, to) {
  if (take === live && !(await stopTake())) throw null; // the strip says why
  hush();
  if (take.withText && take.text === 'writing') await within(PATIENCE, take.writing).catch(() => {});
  const follows = take.withText && take.text === 'writing';
  const text = take.withText && !follows && box.value.trim() ? box.value.trim() : null;
  take.gone = follows; // its words no longer belong into the field
  let sent;
  try { sent = await invoke('send_voice', { id: take.id, text, replyTo: to ? to.id : null, textFollows: follows }); } catch (e) {
    if (follows) { take.gone = false; writeDown(take); }
    throw e;
  }
  const started = box.value.trim();
  forget(take);
  if (follows) sendWords(take, sent.id, started);
  return sent.text_error ? { voice: sent.id, text, why: sent.text_error } : null;
}

async function sendWords(take, voice, started) {
  let text;
  try { text = [started, await within(GIVE_UP, take.writing)].filter(Boolean).join(' '); } catch (e) {
    text = started;
    if (e !== 'no-speech') notice(`A voice message went without its text: ${REASONS[e]?.text || e}`, true);
  }
  if (!text) { drop(take); return; }
  try { await invoke('send_voice_text', { id: take.id, voiceId: voice, text }); } catch (e) { wordsLeft(take.chat, { voice, text, why: String(e) }); }
}

// The voice message went, its text didn't: it waits in the field, as an answer to it.
function wordsLeft(chat, { voice, text, why }) {
  drafts.set(chat, [drafts.get(chat), text].filter(Boolean).join(' '));
  quoted.set(chat, { id: voice, from: 'me', kind: 'audio' });
  const box = boxOf(chat);
  if (box) { box.value = drafts.get(chat); drawQuoted(); fit(); }
  notice(`The voice message went, its text didn’t: ${why}. It is in the field again.`, true);
}

// In networks that show no text with a voice message, it is a message of its
// own that answers it. In the chat the two then read as one: no text twice.
function apart(msgs) {
  const mine = new Map(msgs.filter((m) => m.from === 'me' && m.kind === 'audio').map((m) => [m.id, m]));
  const text = msgs.filter((m) => m.from === 'me' && m.text && mine.get(m.reply_to?.id)?.text === m.text);
  return new Set(text.flatMap((m) => [m.id, m.reply_to.id]));
}

// --- what it looks like ------------------------------------------------------------

// `help`: a button to the place where it can be put right.
const REASONS = {
  'no-permission': { text: 'Corvy may not use the microphone. Allow it in System Settings, then record again.', help: 'Open System Settings' },
  'no-sokki': { text: 'Sokki writes down what you say, on this Mac. It isn’t installed.', help: 'Get Sokki' },
  meeting: { text: 'Sokki is in a meeting and can’t write anything down until it is over.' },
  'no-speech': { text: 'No words were heard in it.' },
  nothing: { text: 'No words were heard. Is the right microphone on?' },
  short: { text: 'That was too short to keep. The same key starts and stops.' },
};

const small = (sign, words, key, onclick) => el('button', { type: 'button', class: 'tool', 'aria-label': words, title: `${words}${key ? ` (${key})` : ''}`, 'aria-keyshortcuts': key && spoken(key), onclick }, drawing(sign), key && kbd(key));
const worded = (words, key, onclick) => el('button', { type: 'button', class: 'tool named', 'aria-keyshortcuts': key && spoken(key), onclick }, words, key && kbd(key));

function drawTake(take) {
  const box = boxOf(take.chat), at = $('take');
  if (!box) return;
  const now = takeOf(take.chat);
  box.form.dataset.take = over(now) ? '' : now.stage;
  const voice = now?.stage === 'kept' && !now.dictated;
  box.form.classList.toggle('untexted', !!voice && !now.withText);
  box.readOnly = !!voice && !now.withText;
  box.placeholder = over(now) ? box.dataset.usual : now.text === 'failed' ? 'Write its text yourself, or send it without' : 'What you say will be here as text';
  // Dictating, ↩ only ends it.
  if (!box.disabled) box.form.querySelector('[type=submit] span').textContent = now === live && live?.dictated ? 'Done' : 'Send';
  at.replaceChildren(...(now ? LOOKS[now.stage](now) : []));
  if (now === live && live) drawLive(live);
  fit();
}

const LOOKS = {
  asking: () => [el('div', { class: 'how', role: 'status', text: 'Waiting for the microphone…' })],
  recording: whileRecording, kept: afterwards, told: explained,
};

function whileRecording(take) {
  return [el('div', { class: 'strip' },
    el('span', { class: 'on', role: 'status', text: take.dictated ? 'Listening' : 'Recording' }),
    el('span', { class: 'time', role: 'timer' }),
    levels(),
    worded('Discard', 'esc', () => discard(take)),
    worded('Stop', COMMANDS[take.dictated ? 'dictate' : 'voice'].key, stopTake))];
}

function afterwards(take) {
  const reason = REASONS[take.why] || { text: `It couldn’t be written down: ${take.why}` };
  const status = { writing: 'Writing down what you said…', tidying: 'Tidying up the text…', failed: reason.text, ready: take.original && 'Tidied up' }[take.text];
  const failed = take.text === 'failed';
  const again = failed && !['no-speech', 'no-sokki'].includes(take.why);
  const how = status && take.withText && el('div', { class: 'how' + (failed ? ' failed' : ''), role: 'status' }, el('span', { text: status }),
    take.original && el('button', { type: 'button', class: 'tool named', 'aria-pressed': String(take.original.shown), title: 'The words as they were heard', text: 'Original', onclick: () => original(take) }),
    failed && reason.help && worded(reason.help, null, () => invoke('open_help', { what: take.why })),
    again && worded('Try again', null, () => writeDown(take)),
    failed && take.dictated && worded('Make it a voice message', null, () => { take.dictated = false; drawTake(take); }));
  const played = take.dictated && !failed ? null : take.player ??= preview(take);
  return [
    played && el('div', { class: 'strip' }, played,
      !take.dictated && el('label', { class: 'with', title: 'Whoever gets it can read it too' }, el('input', { type: 'checkbox', checked: take.withText, onchange: (e) => { take.withText = e.target.checked; drawTake(take); $('reply').focus(); } }), 'With text'),
      small('close', 'Discard the recording', 'esc', () => discard(take))),
    how,
  ].filter(Boolean);
}

function explained(take) {
  const reason = REASONS[take.why] || { text: take.why };
  return [el('div', { class: 'how failed', role: 'alert' }, el('span', { text: reason.text }),
    reason.help && worded(reason.help, null, () => invoke('open_help', { what: take.why })),
    small('close', 'Dismiss', 'esc', () => forget(take)))];
}

const preview = (take) => sound({ src: 'media://localhost/' + encodeURIComponent('recording/' + take.id), label: 'Your recording' });

// The last seconds as they are heard: a new bar every tenth of a second, from the right.
const BARS_SHOWN = 60;
function levels() {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({ class: 'levels', viewBox: `0 0 ${BARS_SHOWN * 4} 24`, preserveAspectRatio: 'xMaxYMid slice', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  svg.append(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  return svg;
}
function drawLive(take) {
  const at = boxOf(take.chat) && $('take');
  if (!at?.querySelector('.levels')) return;
  at.querySelector('.time').textContent = clock(take.seconds);
  const pairs = Array.from({ length: Math.floor(take.levels.length / 2) }, (_, i) => Math.max(take.levels[2 * i], take.levels[2 * i + 1])).slice(-BARS_SHOWN);
  const bars = [...Array(BARS_SHOWN - pairs.length).fill(0), ...pairs];
  at.querySelector('.levels path').setAttribute('d', bars.map((l, i) => { const h = 2 + l * 0.2; return `M${i * 4 + 2} ${12 - h / 2}v${h}`; }).join(''));
}

// Below the text, before Send.
const recordButton = (id, sign, word) => el('button', { type: 'button', class: 'tool', 'aria-label': COMMANDS[id].menu, title: `${COMMANDS[id].menu} (${COMMANDS[id].key})`, 'aria-keyshortcuts': spoken(COMMANDS[id].key), onclick: () => run(id) }, drawing(sign), el('span', { class: 'word', text: word }), kbd(COMMANDS[id].key));
const recordButtons = () => el('div', { class: 'speak' }, recordButton('voice', 'audio', 'Voice'), recordButton('dictate', 'dictate', 'Dictate'));

// --- starting ------------------------------------------------------------------------

async function startVoice() {
  listen('recording', (e) => heard(e.payload));
  addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.defaultPrevented || !live || document.querySelector('.menu, dialog[open]')) return;
    e.preventDefault();
    if (live.stage === 'recording') discard(live);
  });
  const left = await invoke('recordings').catch(() => []);
  for (const { id, chat_id: chat, dictated, seconds } of left) {
    const take = { id, chat, dictated, seconds, stage: 'kept', levels: [], withText: true };
    if (takes.has(chat)) continue;
    takes.set(chat, take);
    writeDown(take);
  }
  if (!left.length) return;
  const { title } = await invoke('chat', { chatId: left[left.length - 1].chat_id }).catch(() => ({}));
  notice(left.length > 1 ? `${left.length} recordings haven’t been sent. They wait in their chats.` : `A recording for ${title || 'a chat'} hasn’t been sent. It waits there.`);
}
