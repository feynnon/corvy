// Dictating: what you say becomes words in the field, where the cursor is. It is
// recorded like a voice message (voice.js), and written down on this Mac as soon as
// it ends. Nothing is sent by that: ↩ waits until you can read the words. The sound
// is gone once they are there; until then it waits, also over a restart.
// Loaded after voice.js, before app.js.
'use strict';

// chat → what was said there and isn't in the field yet, in the order it was said:
//   id, duration  the recording
//   failed        it couldn't be written down, and waits for another try
//   eager         you pressed ↩ meanwhile
const dictated = new Map();
const dictatedIn = (chat) => dictated.get(chat) || [];
const beingWritten = (chat) => dictatedIn(chat).findLast((it) => !it.failed);

const NO_MODEL = 'Dictating needs a speech model, 550 MB, which Corvy loads once from GitHub. It doesn’t, because Write down voice messages is turned off.';
const NO_WORDS = 'No words were heard. If you did speak, choose another microphone in System Settings under Sound.';

// `why`: it ended by itself.
async function writeDown(chat, it, why) {
  const mine = it.making = {}, because = why ? [why] : [];
  it.failed = it.eager = false;
  if (!dictatedIn(chat).includes(it)) dictated.set(chat, [...dictatedIn(chat), it]);
  trouble(chat, ...because);
  drawFiles();
  let words = null, wrong = null;
  try {
    await it.told; // it was thrown away, and you took that back
    words = await invoke('write_down', { id: it.id });
  } catch (e) { wrong = e === 'no-model' ? NO_MODEL : String(e); }
  if (it.making !== mine) return; // thrown away meanwhile
  if (words) {
    await handsRest(chat);
    if (it.making !== mine) return;
    notInTheField(chat, it);
    putIn(chat, words);
    // Only when the words are written down themselves is the sound gone.
    writeDraft(chat).then(() => detach(it), () => {});
  } else if (words === null && !wrong) {
    notInTheField(chat, it);
    trouble(chat, why || TOO_SHORT);
  } else {
    it.failed = true;
    drawFiles();
    trouble(chat, ...because, wrong || NO_WORDS);
    if (here() !== chat) notice(`${titleOf(chat)}: what you dictated isn’t written down yet. ${wrong || NO_WORDS}`, true);
  }
}

function notInTheField(chat, it) {
  const left = dictatedIn(chat).filter((x) => x !== it);
  if (left.length) dictated.set(chat, left); else dictated.delete(chat);
  drawFiles();
}

// While you type, the words wait until your hands rest: else they would come into the
// middle of what you are writing. In turn, so what was said first comes first.
const PAUSE = 700;
let typedAt = -Infinity, hands = Promise.resolve();
addEventListener('input', (e) => { if (e.target.id === 'reply') typedAt = performance.now(); }, true);
const handsRest = (chat) => (hands = hands.then(async () => {
  for (let left; here() === chat && (left = typedAt + PAUSE - performance.now()) > 0;) await new Promise((r) => { setTimeout(r, left); });
}));

// Where the cursor is, but never within a word, or at the end if you are elsewhere by
// now. Nothing that is selected is written over. ⌘Z takes out these words alone: what is
// typed counts as one step until the cursor moves, so it moves before and after them. Only
// a field that has the keyboard can take it back, so it gets it for that moment, and keeps
// it if nobody else had it: a click on the button took it away.
let cameAt = -Infinity;
function putIn(chat, words) {
  const box = here() === chat ? $('reply') : null;
  if (!box) {
    const had = drafts.get(chat) || '';
    drafts.set(chat, had + spaced(had, words, ''));
    notice(`${titleOf(chat)}: what you dictated waits there. It isn’t sent.`);
    return;
  }
  cameAt = performance.now();
  const had = document.activeElement, before = box.value.slice(0, box.selectionEnd);
  const at = before.length + (/[\p{L}\p{N}]$/u.test(before) ? box.value.slice(before.length).match(/^[\p{L}\p{M}\p{N}]*/u)[0].length : 0);
  const text = spaced(box.value.slice(0, at), words, box.value.slice(at));
  const stepEnds = (at) => { box.setSelectionRange(at ? 0 : box.value.length, at ? 0 : box.value.length); box.setSelectionRange(at, at); };
  box.focus({ preventScroll: true });
  stepEnds(at);
  if (document.activeElement === box && document.execCommand('insertText', false, text)) stepEnds(at + text.length);
  else {
    box.setRangeText(text, at, at, 'end');
    box.dispatchEvent(new Event('input'));
  }
  typedAt = -Infinity; // that wasn't you
  if (had !== box && had !== document.body) had.focus({ preventScroll: true });
}
// With a space where they would touch another word.
const spaced = (before, words, after) => (/[^\s([{„‚«/-]$/.test(before) ? ' ' : '') + words + (/^[\p{L}\p{N}]/u.test(after) ? ' ' : '');

// ↩ sends nothing while words are on their way, nor in the moment they come: nobody
// has read them by then.
const READING = 400;
function wordsFirst(chat) {
  const it = beingWritten(chat);
  if (it) { it.eager = true; drawFiles(); }
  return !!it || performance.now() - cameAt < READING;
}

// --- what it looks like -----------------------------------------------------------

// Where its line was while it was recorded.
const dictatedLines = (chat) => dictatedIn(chat).map((it) => el('div', { class: 'line dictated', role: 'listitem', 'data-id': it.id },
  it.failed ? [el('span', { class: 'how', text: `What you said, ${clock((it.duration || 0) / 1000)}` }), el('button', { type: 'button', class: 'btn', text: 'Try again', onclick: () => writeDown(chat, it) })]
    : el('span', { class: 'how', role: 'status', text: it.eager ? 'Not sent yet: your words are still being written down…' : 'Writing down what you said…' }),
  el('button', { type: 'button', class: 'act', 'aria-label': 'Discard what you said', title: it.failed ? 'Discard' : 'Discard (esc)', ...(it.failed ? {} : { 'aria-keyshortcuts': 'Escape' }), onclick: () => throwAway(chat, it) }, drawing('close'), !it.failed && kbd('esc'))));
const dictatedSign = (chat) => dictatedIn(chat).map((it) => [it.id, !!it.failed, !!it.eager]);
