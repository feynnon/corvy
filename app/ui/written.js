// What this Mac made out in a picture or heard in a voice message. A sign says that
// there is some; a click shows it on a card over the chat, like a menu, so nothing
// moves. The search and agents have the text, whatever shows here.
// Loaded before app.js, whose functions it uses.
'use strict';

// The card. It isn't part of the chat: when that is drawn anew, it stays, with what is
// selected in it. The next click anywhere else takes it away, and so does Esc, or when
// what it belongs to goes out of sight.
// It hangs on what was clicked: the sign of a message or a word in it, which have the
// same `data-card`.
const textCard = (() => {
  let box = null, id = null, key = null, sides = null, seen, grown;
  const opener = () => box && document.querySelector(`[data-card="${CSS.escape(key)}"]`);
  // A word may be gone from the text; and behind the last picture of an album there is no sign.
  const anchor = () => opener() || document.querySelector(`[data-card="${CSS.escape(id + ' sign')}"]`) || standsAt(id);

  // `on`: the sides of the opener, the best first. `keyboard`: it was opened with it, or by VoiceOver.
  function show(m, at, card, { on, keyboard } = {}) {
    close();
    [id, key, box, sides] = [m.id, at, card, on || ['right', 'below', 'left']];
    document.body.append(box);
    sides = [follow(), ...sides]; // it doesn't jump to another one while you read, if it can help it
    box?.querySelector('mark, .on')?.scrollIntoView({ block: 'nearest' });
    if (keyboard) (box?.querySelector('[tabindex="0"]') || box)?.focus({ preventScroll: true });
  }
  function close() {
    if (!box) return;
    const by = opener(), had = box.contains(document.activeElement);
    seen?.disconnect();
    grown?.disconnect();
    box.remove();
    box = id = key = null;
    if (by) by.ariaExpanded = 'false';
    if (had) by?.focus({ preventScroll: true });
  }
  // Drawn anew, its message may have another sign, or be gone.
  function follow() {
    if (!box) return null;
    const at = anchor();
    if (!at) { close(); return null; }
    seen?.disconnect();
    seen = new IntersectionObserver((all) => { if (!all.at(-1).isIntersecting) close(); });
    seen.observe(at);
    grown?.disconnect();
    grown = new ResizeObserver(place); // a picture above it has come
    for (const e of $('msgs').children) grown.observe(e);
    if (opener()) opener().ariaExpanded = 'true';
    return place();
  }
  // Right beside what was clicked, so the way there is short, whatever it lies on; but
  // never on that itself, nor on the field you write in.
  function place() {
    const at = box && anchor();
    if (!at) return null;
    const [s, view] = [at, $('msgs')].map((e) => e.getBoundingClientRect());
    const w = box.offsetWidth, h = box.offsetHeight, within = (x, from, to) => Math.max(from, Math.min(x, to));
    const level = within(s.bottom - h, view.top + 8, view.bottom - h), flush = at.matches('mark') ? s.left : s.right - w;
    const all = {
      right: { left: s.right + 4, top: level, fits: s.right + 4 + w <= innerWidth - 8 },
      below: { left: flush, top: s.bottom + 4, fits: s.bottom + 4 + h <= view.bottom },
      above: { left: flush, top: s.top - 4 - h, fits: s.top - 4 - h >= view.top + 8 },
      left: { left: s.left - 4 - w, top: level, fits: s.left - 4 - w >= 8 },
    };
    const side = sides.find((x) => all[x]?.fits) || sides.at(-1);
    box.style.left = within(all[side].left, 8, innerWidth - w - 8) + 'px';
    box.style.top = within(all[side].top, 8, innerHeight - h - 8) + 'px';
    return side;
  }

  addEventListener('pointerdown', (e) => { if (box && !box.contains(e.target) && !opener()?.contains(e.target)) close(); }, true);
  addEventListener('keydown', (e) => {
    if (!box || e.key !== 'Escape' || document.querySelector('.menu, dialog[open]')) return; // they are above it
    e.preventDefault();
    e.stopImmediatePropagation();
    close();
  }, true);
  addEventListener('scroll', place, true);
  addEventListener('resize', place);
  return { show, close, follow, isAt: (at) => key === at };
})();

// `more`: what stands below the text.
const onCard = (name, text, { words, more } = {}) => written(text, name, { props: { class: 'written over', role: 'dialog', tabindex: '-1' }, words, more, button: copyButton(text) });

// It may scroll, then the keyboard can do it too.
const scrolls = (text) => text.length > 400 || text.split('\n').length > 12;

function written(text, name, { props, words, more, button } = {}) {
  return el('div', { class: 'written', role: 'group', 'aria-label': name, ...props },
    el('div', { class: 'head' }, el('span', { 'aria-hidden': 'true', text: name }), button),
    el('div', { class: 'read', tabindex: scrolls(text) ? '0' : null }, links.into(text, words)), more);
}

const signKey = (m) => `${m.id} sign`;
// `open`: shows the card; it is told whether the keyboard asked for it.
function textSign(m, name, open) {
  const key = signKey(m);
  return el('button', { type: 'button', class: 'textsign', 'data-card': key, 'aria-label': name, title: name, 'aria-haspopup': 'dialog', 'aria-expanded': String(textCard.isAt(key)),
    onmousedown: (e) => e.preventDefault(), // the field you write in keeps the keyboard, to type what the card says
    onclick: (e) => { if (textCard.isAt(key)) textCard.close(); else open(!e.detail); } }, drawing('text'));
}

// --- in a picture ------------------------------------------------------------------------

// "Text in the picture", in an album "Text in photo 2".
const textIn = (m, all = [m]) => `Text in ${whichOf(m, all).toLowerCase() || 'the picture'}`;
const showText = (m, all, { words, keyboard } = {}) => textCard.show(m, signKey(m), onCard(textIn(m, all), m.picture_text, { words }), { keyboard });
const pictureSign = (m, all) => textSign(m, textIn(m, all), (keyboard) => showText(m, all, { keyboard }));

// A picture on its own or a voice message, with its sign if it has one.
function withSign(m, thing) {
  if (m.picture_text) return el('div', { class: 'holds' }, thing, pictureSign(m));
  if (m.transcript && wordsIn(m) && (m.tidied || m.fixes?.length)) return el('div', { class: 'said' }, thing, textSign(m, HEARD, (keyboard) => showHeard(m, signKey(m), { keyboard })));
  return thing;
}

// The search found `words` in a picture, which is in sight now.
function showFound(id, words) {
  const b = standsAt(id)?.closest('.msg'), all = b && inside(b), m = all?.find((x) => x.id === id);
  if (m?.picture_text) showText(m, all, { words });
}

// The words it was found by, as the search marked them («…»), marked in all of it.
const foundBy = (hit) => [...hit.matchAll(/«([^»]+)»/g)].map(([, word]) => word);
function lit(text, words) {
  const any = words.map((w) => w.replace(/[\^$\\.*+?()[\]{}|/]/g, '\\$&')).join('|');
  return text.split(new RegExp(`(?<![\\p{L}\\p{N}])(${any})(?![\\p{L}\\p{N}])`, 'iu')).map((part, i) => (i % 2 ? el('mark', { text: part }) : part));
}

// Copies it; its sign is a tick for a moment.
function copyButton(text, key) {
  const show = (sign, label) => { b.firstChild.replaceWith(drawing(sign)); b.ariaLabel = b.title = label; };
  let back;
  const b = el('button', { class: 'act', type: 'button', 'data-key': key, 'aria-keyshortcuts': key && spoken(key), onclick: async () => {
    await navigator.clipboard.writeText(text);
    show('copied', 'Copied');
    hints.say(b, 'Copied');
    clearTimeout(back);
    back = setTimeout(show, 1500, 'copy', 'Copy text');
  } }, drawing('copy'), key && kbd(key));
  show('copy', 'Copy text');
  return b;
}

// --- in a voice message --------------------------------------------------------------------

const HEARD = 'As it was heard';

// What was clicked shows at once; the index may take a moment. A message → its text and
// its words put right as they are once that has arrived.
const corrected = new Map();
const saidIn = (m) => corrected.get(m.id) || latest(m);

// One after the other, in the order of the clicks.
let lastFix = Promise.resolve();
async function setFix(m, index, on) {
  const { text, fixes } = saidIn(m), f = fixes[index], [from, to] = on ? [f.heard, f.meant] : [f.meant, f.heard];
  const now = { text: wholeWords(text, from).reverse().reduce((t, i) => t.slice(0, i) + to + t.slice(i + from.length), text),
    fixes: fixes.map((x) => (x === f ? { ...f, state: on ? 'done' : 'undone' } : x)) };
  corrected.set(m.id, now);
  drawSaid(m);
  const set = lastFix.then(() => invoke('set_fix', { messageId: m.id, index, on }));
  lastFix = set.catch(() => {});
  try { Object.assign(latest(m), await set); } catch (e) { notice(String(e), true); }
  if (corrected.get(m.id) !== now) return; // another click is on its way
  corrected.delete(m.id);
  const known = saidIn(m);
  if (JSON.stringify([known.text, known.fixes]) !== JSON.stringify([now.text, now.fixes])) drawSaid(m);
}
// Of the chat only its words are drawn anew.
let drawFixes; // those on the card
function drawSaid(m) {
  standsAt(m.id)?.querySelector('.transcript')?.replaceWith(transcript(latest(m)));
  drawFixes?.();
  textCard.follow();
}

// The words as they were heard, before they were tidied, and the ones that were put
// right, to take them back. `at`: the sign or the word it was opened with, `fix` that one.
async function showHeard(m, at, { fix, keyboard } = {}) {
  const list = saidIn(m).fixes?.length ? el('ul', { class: 'fixes' }) : null;
  drawFixes = list && (() => {
    const had = [...list.children].findIndex((l) => l.contains(document.activeElement));
    list.replaceChildren(...saidIn(m).fixes.map((f, i) => el('li', { class: [f.state, i === fix && 'on'].filter(Boolean).join(' ') },
      el('span', {}, el('span', { class: 'was', text: f.heard }), ' → ', el('span', { text: f.meant + (f.state === 'maybe' ? '?' : '') }),
        f.searched ? el('span', { class: 'web', text: 'looked up' }) : null),
      el('button', { type: 'button', text: { done: 'Undo', maybe: 'Use', undone: 'Redo' }[f.state], onclick: () => setFix(m, i, f.state !== 'done') }))));
    list.children[had]?.querySelector('button').focus();
  });
  drawFixes?.();
  // The words are in the index. Until they are here, those in the chat keep their room.
  const card = onCard(HEARD, wordsIn(saidIn(m)), { more: list }), [read, copy] = ['.read', '.act'].map((x) => card.querySelector(x));
  read.replaceChildren(el('span', { class: 'keeps', 'aria-hidden': 'true', text: read.textContent }));
  read.ariaBusy = 'true';
  copy.disabled = true;
  textCard.show(m, at, card, { keyboard, on: fix === undefined ? ['right', 'above', 'left', 'below'] : ['below', 'above'] });
  const late = setTimeout(() => read.prepend(el('span', { class: 'late', text: 'Getting the words…' })), 400);
  let text;
  try { text = await invoke('heard', { messageId: m.id }) || m.text; } catch (e) {
    if (card.isConnected) textCard.close();
    notice(String(e), true);
    return;
  } finally { clearTimeout(late); }
  read.replaceChildren(...links.into(text));
  read.ariaBusy = null;
  if (scrolls(text)) read.tabIndex = 0; else if (read !== document.activeElement) read.removeAttribute('tabindex');
  copy.replaceWith(copyButton(text));
  if (card.isConnected) textCard.follow();
}

// Where a word stands in a text. Whole words only, as in the index.
function wholeWords(text, word) {
  const letter = (c) => !!c && /[\p{L}\p{N}]/u.test(c), all = [];
  for (let i = word ? text.indexOf(word) : -1; i >= 0; i = text.indexOf(word, i + word.length)) if (!letter(text[i - 1]) && !letter(text[i + word.length])) all.push(i);
  return all;
}

// What was said, with each word that was put right (or might be wrong, or was taken back)
// marked. A click on one shows what was heard.
function transcript(m) {
  const now = corrected.get(m.id) || m, text = wordsIn(now), spots = [];
  (now.fixes || []).forEach((f, fix) => {
    const word = f.state === 'done' ? f.meant : f.heard;
    for (const i of wholeWords(text, word)) {
      if (!spots.some((s) => i < s.to && i + word.length > s.from)) spots.push({ from: i, to: i + word.length, f, fix });
    }
  });
  spots.sort((a, b) => a.from - b.from);
  const out = [];
  let at = 0;
  for (const { from, to, f, fix } of spots) {
    const key = `${m.id} ${fix} ${spots.filter((s) => s.fix === fix && s.from < from).length}`;
    const open = (keyboard) => { if (textCard.isAt(key)) textCard.close(); else showHeard(m, key, { fix, keyboard }); };
    out.push(...links.into(text, null, at, from), el('mark', { class: f.state, 'data-card': key, role: 'button', tabindex: '0', 'aria-haspopup': 'dialog', 'aria-expanded': String(textCard.isAt(key)), title: { done: `Heard: ${f.heard}`, maybe: `Maybe: ${f.meant}`, undone: `Taken back: ${f.meant}` }[f.state], text: text.slice(from, to), onclick: (e) => { if (e.detail) e.currentTarget.blur(); open(!e.detail); }, onkeydown: (e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      e.stopPropagation();
      open(true);
    } }));
    at = to;
  }
  return el('div', { class: 'transcript' }, ...out, ...links.into(text, null, at));
}
