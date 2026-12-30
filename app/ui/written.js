// What is written in a picture, read by this Mac. In the chat a sign on the picture
// says that there is some; a click shows it on a card over the chat, like a menu, so
// nothing moves. The search and agents have the text, whatever shows here.
// Loaded before app.js, whose functions it uses.
'use strict';

// "Text in the picture", in an album "Text in photo 2".
const textIn = (m, all = [m]) => `Text in ${whichOf(m, all).toLowerCase() || 'the picture'}`;

// The card with the text. It isn't part of the chat: when that is drawn anew, it stays,
// with what is selected in it. The next click anywhere else takes it away, and so does
// Esc, or when its picture goes out of sight.
const textCard = (() => {
  let box = null, id = null, side = null, seen;
  const signNow = () => box && document.querySelector(`.textsign[data-text="${CSS.escape(id)}"]`);
  const anchor = () => signNow() || standsAt(id); // behind the last picture of an album there is no sign

  // `words`: the ones it was found by. `keyboard`: it was opened with it, or by VoiceOver.
  function show(m, all, { words, keyboard } = {}) {
    close();
    id = m.id;
    box = written(m, textIn(m, all), { class: 'written over', role: 'dialog', tabindex: '-1' }, words, copyButton(m));
    document.body.append(box);
    follow();
    box?.querySelector('mark')?.scrollIntoView({ block: 'nearest' });
    if (keyboard) (box?.querySelector('[tabindex="0"]') || box)?.focus({ preventScroll: true });
  }
  function close() {
    if (!box) return;
    const sign = signNow(), had = box.contains(document.activeElement);
    seen?.disconnect();
    box.remove();
    box = id = side = null;
    if (sign) sign.ariaExpanded = 'false';
    if (had) sign?.focus({ preventScroll: true });
  }
  // Drawn anew, its picture may have another sign, or be gone.
  function follow() {
    if (!box) return;
    const at = anchor();
    if (!at) { close(); return; }
    seen?.disconnect();
    seen = new IntersectionObserver((all) => { if (!all.at(-1).isIntersecting) close(); });
    seen.observe(at);
    if (signNow()) signNow().ariaExpanded = 'true';
    place();
  }
  // Right beside its sign, so the way there is short, whatever it lies on: at the right,
  // bottom to bottom, else below, else at the left. Never on the sign, nor on the field
  // you write in. It stays on its side as long as it can, so it doesn't jump while you read.
  function place() {
    const at = box && anchor();
    if (!at) return;
    const [s, view] = [at, $('msgs')].map((e) => e.getBoundingClientRect());
    const w = box.offsetWidth, h = box.offsetHeight, within = (x, from, to) => Math.max(from, Math.min(x, to));
    const beside = within(s.bottom - h, view.top + 8, view.bottom - h);
    const sides = {
      right: { left: s.right + 4, top: beside, fits: s.right + 4 + w <= innerWidth - 8 },
      below: { left: s.right - w, top: s.bottom + 4, fits: s.bottom + 4 + h <= view.bottom },
      left: { left: s.left - 4 - w, top: beside, fits: true },
    };
    if (!sides[side]?.fits) side = Object.keys(sides).find((x) => sides[x].fits);
    box.style.left = within(sides[side].left, 8, innerWidth - w - 8) + 'px';
    box.style.top = within(sides[side].top, 8, innerHeight - h - 8) + 'px';
  }

  addEventListener('pointerdown', (e) => { if (box && !box.contains(e.target) && !signNow()?.contains(e.target)) close(); }, true);
  addEventListener('keydown', (e) => {
    if (!box || e.key !== 'Escape' || document.querySelector('.menu, dialog[open]')) return; // they are above it
    e.preventDefault();
    e.stopImmediatePropagation();
    close();
  }, true);
  addEventListener('scroll', place, true);
  addEventListener('resize', place);
  return { show, close, follow, isOf: (m) => id === m.id };
})();

function textSign(m, all) {
  const name = textIn(m, all);
  return el('button', { type: 'button', class: 'textsign', 'data-text': m.id, 'aria-label': name, title: name, 'aria-haspopup': 'dialog', 'aria-expanded': String(textCard.isOf(m)),
    onmousedown: (e) => e.preventDefault(), // the field you write in keeps the keyboard, to type what the card says
    onclick: (e) => { if (textCard.isOf(m)) textCard.close(); else textCard.show(m, all, { keyboard: !e.detail }); } }, drawing('text'));
}

// A picture on its own, with its sign.
const withSign = (m, thing) => (m.picture_text ? el('div', { class: 'holds' }, thing, textSign(m)) : thing);

// The search found `words` in a picture, which is in sight now.
function showFound(id, words) {
  const b = standsAt(id)?.closest('.msg'), all = b && inside(b), m = all?.find((x) => x.id === id);
  if (m?.picture_text) textCard.show(m, all, { words });
}

function written(m, name, props, words, button) {
  const text = m.picture_text;
  const scrolls = text.length > 400 || text.split('\n').length > 12; // it may, then the keyboard can do it too
  return el('div', { class: 'written', role: 'group', 'aria-label': name, ...props },
    el('div', { class: 'head' }, el('span', { 'aria-hidden': 'true', text: name }), button),
    el('div', { class: 'read', tabindex: scrolls ? '0' : null }, words?.length ? lit(text, words) : text));
}

// The words it was found by, as the search marked them («…»), marked in all of it.
const foundBy = (hit) => [...hit.matchAll(/«([^»]+)»/g)].map(([, word]) => word);
function lit(text, words) {
  const any = words.map((w) => w.replace(/[\^$\\.*+?()[\]{}|/]/g, '\\$&')).join('|');
  return text.split(new RegExp(`(?<![\\p{L}\\p{N}])(${any})(?![\\p{L}\\p{N}])`, 'iu')).map((part, i) => (i % 2 ? el('mark', { text: part }) : part));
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
