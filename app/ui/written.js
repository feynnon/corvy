// What is written in a picture, read by this Mac. In the chat a sign on the picture
// says that there is some; a click shows it below the picture, another one takes it
// away. What people wrote about the picture themselves always stands there. The search
// and agents have both, whatever shows here.
// Loaded before app.js, whose functions it uses.
'use strict';

// The pictures whose text shows, as long as their chat is open: a picture → the `words`
// it was found by, how far its text is scrolled (`top`), and `aside`, see below.
const opened = new Map();

// "Text in the picture", in an album "Text in photo 2".
const textIn = (m, all = [m]) => `Text in ${whichOf(m, all).toLowerCase() || 'the picture'}`;

function textSign(m, all) {
  const name = textIn(m, all);
  return el('button', { type: 'button', class: 'textsign', 'aria-label': name, title: name, 'aria-expanded': String(opened.has(m.id)), 'aria-controls': 'text-' + m.id, onclick: () => flipText(m) }, drawing('text'));
}

// A picture on its own with its sign, and the text.
function withText(m, thing) {
  if (!m.picture_text) return [thing];
  const aside = opened.get(m.id)?.aside;
  return [el('div', { class: 'holds', style: aside ? { marginLeft: aside } : {} }, thing, textSign(m)), textBelow(m)];
}

// `alone`: its picture is behind the last one of an album and has no sign here, so the
// text itself has the button to close it.
const textBelow = (m, all, alone) => written(m, textIn(m, all), { id: 'text-' + m.id, hidden: !opened.has(m.id) }, copyButton(m),
  alone && el('button', { type: 'button', class: 'act', 'aria-label': 'Close', title: 'Close', onclick: () => flipText(m) }, drawing('close')));

// `props`: only in the chat, not in the large picture.
function written(m, name, props, ...buttons) {
  const text = m.picture_text, { words } = opened.get(m.id) || {};
  const scrolls = text.length > 400 || text.split('\n').length > 12; // it may, then the keyboard can do it too
  return el('div', { class: 'written', role: 'group', 'aria-label': name, ...props },
    el('div', { class: 'head' }, el('span', { 'aria-hidden': 'true', text: name }), buttons),
    el('div', { class: 'read', tabindex: scrolls ? '0' : null, onscroll: (e) => { if (props && opened.has(m.id)) opened.get(m.id).top = e.target.scrollTop; } }, words?.length ? lit(text, words) : text));
}

// The words it was found by, as the search marked them («…»), marked in all of it.
const foundBy = (hit) => [...hit.matchAll(/«([^»]+)»/g)].map(([, word]) => word);
function lit(text, words) {
  const any = words.map((w) => w.replace(/[\^$\\.*+?()[\]{}|/]/g, '\\$&')).join('|');
  return text.split(new RegExp(`(?<![\\p{L}\\p{N}])(${any})(?![\\p{L}\\p{N}])`, 'iu')).map((part, i) => (i % 2 ? el('mark', { text: part }) : part));
}

// The picture stays where it is, and the chat too, unless the text would be out of
// sight: then the chat moves as far as that takes, but never so far that the sign goes.
function flipText(m) {
  const box = $('msgs'), text = $('text-' + m.id), b = text.closest('.msg'), on = text.hidden;
  const shown = b.querySelector('.holds, .tiles'), sign = b.querySelector(`.textsign[aria-controls="${CSS.escape(text.id)}"]`);
  const place = (e) => e.getBoundingClientRect(), { left } = place(shown);
  state.fresh = false;
  if (on) opened.set(m.id, {}); else opened.delete(m.id);
  text.hidden = !on;
  if (sign) sign.ariaExpanded = String(on);
  // A small bubble gets wider for its text, and yours grow to the left.
  shown.style.marginLeft = '';
  const by = left - place(shown).left;
  if (on && by > 0) opened.get(m.id).aside = shown.style.marginLeft = `${by - 8}px`;
  const below = place(b).bottom + 16 - place(box).bottom, above = place(sign || shown).top - place(box).top - 28;
  if (on) box.scrollTop += Math.max(0, Math.min(below, above));
  state.stick = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
}

// Drawn anew, a long text is still where you were in it.
function textsInPlace() {
  for (const [id, { top }] of opened) if (top) $('text-' + id)?.querySelector('.read').scrollTo(0, top);
}

// Copies it; the sign is a tick for a moment.
function copyButton(m, key) {
  const show = (sign, label) => { b.firstChild.replaceWith(drawing(sign)); b.ariaLabel = b.title = label; };
  let back;
  const b = el('button', { class: 'act', type: 'button', 'data-key': key, 'aria-keyshortcuts': key && spoken(key), onclick: async () => {
    await navigator.clipboard.writeText(m.picture_text);
    show('copied', 'Copied');
    clearTimeout(back);
    back = setTimeout(show, 1500, 'copy', 'Copy text');
  } }, drawing('copy'), key && kbd(key));
  show('copy', 'Copy text');
  return b;
}
