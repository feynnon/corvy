// Dictating. Sokki listens, shows the words as they come and puts them where the
// cursor is, as in any other app: with its own key, or with the button here. This
// shows that it listens, and sees to it that the words stay in the chat they were
// spoken in and that nothing is sent before you say so.
// Loaded after reply.js, before app.js.
'use strict';

// Whether there is a Sokki to ask. Until there is, there is no button and no key.
let dictates = false;

// What is being dictated into a chat, from Sokki's first moment of listening to
// its words.
//   chat     where it began
//   ended    Sokki no longer listens, its words are on their way
//   awaited  it was ended here a moment ago, so ↩ waits for them
//   here     they have come, a moment ago
let dictation = null;

function dictate() {
  if (dictation && !dictation.ended) { endDictation(); return; }
  $('reply').focus({ preventScroll: true });
  invoke('dictate', { on: true }).catch((e) => notice(String(e), true));
}

function endDictation() {
  if (dictation.ended) return;
  const it = dictation;
  it.awaited = true;
  setTimeout(() => { it.awaited = false; drawDictation(); }, PATIENCE);
  stopped();
  invoke('dictate', { on: false }).catch(() => {}); // it has quit, or stopped by itself
}

// Sokki says when it starts and stops to listen, whoever asked it to.
function listens(on) {
  if (!on) { stopped(); return; }
  if (!document.hasFocus() || !$('reply')) return; // it's for another app
  hush();
  dictation = { chat: state.shown };
  drawDictation();
}

const PATIENCE = 8000; // so long ↩ waits for the words; maybe none were heard
const LATEST = 30e3; // so long they may take, tidied by a slow model
const HOLD = 500; // Sokki can press ↩ right after them, if it is set to do that
function stopped() {
  const it = dictation;
  if (!it || it.ended) return;
  it.ended = true;
  // Stopped in another app: there they go.
  forgetDictation(it, document.hasFocus() ? LATEST : 0);
  drawDictation();
}

function forgetDictation(it, after) {
  clearTimeout(it.timer);
  it.timer = setTimeout(() => { if (dictation === it) { dictation = null; drawDictation(); } }, after);
}

// Sokki's words are pasted. If you went elsewhere meanwhile, they wait in the
// chat they are for.
function onPaste(e) {
  const it = dictation;
  if (!it?.ended || it.here || pastesFiles(e)) return; // a picture isn't what you said
  it.here = true;
  forgetDictation(it, HOLD);
  drawDictation();
  const box = $('reply');
  if (state.shown === it.chat && e.target === box) return;
  e.preventDefault();
  const words = e.clipboardData.getData('text/plain').trim();
  drafts.set(it.chat, [drafts.get(it.chat), words].filter(Boolean).join(' '));
  if (state.shown === it.chat && box) { box.value = drafts.get(it.chat); fit(); }
  else notice('What you dictated waits in the chat it is for.');
}

// ↩ ends dictating. It sends nothing until the words are there, and not in the
// moment they arrive.
function wordsFirst(chat) {
  if (dictation?.chat === chat && !dictation.ended) endDictation();
  return !!dictation && (dictation.here || (dictation.awaited && dictation.chat === chat));
}

const dictateButton = () => el('button', { type: 'button', id: 'dictate', class: 'tool', hidden: !dictates, onclick: () => run('dictate') });

function drawDictation() {
  const b = $('dictate');
  if (!b) return;
  const it = dictation?.chat === state.shown ? dictation : null, on = !!it && !it.ended, writes = !!it?.awaited && !it.here;
  const { key } = COMMANDS.dictate, name = on ? 'Stop dictating' : writes ? 'Writing what you said' : 'Dictate with Sokki';
  for (const [k, v] of Object.entries({ 'aria-label': name, title: `${name} (${key})`, 'aria-keyshortcuts': spoken(key) })) b.setAttribute(k, v);
  b.replaceChildren(on ? el('span', { class: 'on' }) : drawing('dictate'), el('span', { class: 'word', text: on ? 'Stop' : writes ? 'Writing…' : 'Dictate' }), kbd(key));
  b.classList.toggle('listens', on);
  b.form.classList.toggle('waits', on || writes);
}

// Asks for Sokki at the start, and until it is there whenever you come back to
// the window: it may have been updating itself, or you have just installed it.
async function lookForSokki() {
  if (dictates || !(await invoke('can_dictate').catch(() => false)) || dictates) return;
  dictates = true;
  if ($('dictate')) $('dictate').hidden = false;
  await menuBar.drawn;
  menuBar();
}

function startDictating() {
  addEventListener('paste', onPaste, true);
  listen('dictation', (e) => listens(e.payload));
  addEventListener('focus', lookForSokki);
  lookForSokki();
}
