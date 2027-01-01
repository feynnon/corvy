// A picture or a video as large as the window. The ones it belongs with stand
// beside it: two fingers push it aside, ← and → and the buttons go on, and the
// top says which one it is. A click shows a picture in its own size, right where
// the click was; pinching zooms. Esc closes.
// Loaded before app.js, whose el() and drawing() it uses.
//
//   viewer.open(id, all, text)   all: the messages to go through, or else every picture in the chat;
//                                text: what was said about all of them
//   viewer.waiting(id, name)     one that waits in the field you write in (files.js)
'use strict';

const pictures = new Map(); // every picture in the chat, in its order; app.js and album.js fill it

const viewer = (() => {
  let box, stage, about, tools;
  let all = [], at = 0, pinched, tidy, reads = false; // reads: the texts in the pictures show below them
  const now = () => all[at];
  const isSent = (m) => !m.waits && !m.out; // else there is nothing to answer or to save yet

  function make() {
    stage = el('div', { class: 'stage' });
    about = el('div', { class: 'about', 'aria-live': 'polite' });
    tools = el('div', { class: 'tools' });
    box = el('dialog', { class: 'viewer', tabindex: '-1', 'aria-label': 'Picture' }, el('div', { class: 'bar' }, about, tools), stage);
    document.body.append(box);
    stage.addEventListener('scroll', () => {
      settled();
      const i = Math.round(stage.scrollLeft / stage.clientWidth);
      if (i !== at && all[i]) show(i);
    });
    stage.addEventListener('contextmenu', (e) => {
      const { m } = now();
      if (!isSent(m) || !quotable(m) || (selected && onSelected(e))) return;
      e.preventDefault();
      messageMenu(m, spot(e));
    });
    box.addEventListener('keydown', onkey);
    box.addEventListener('gesturestart', (e) => { e.preventDefault(); pinched = now().scale; });
    box.addEventListener('gesturechange', (e) => { e.preventDefault(); const s = now(); if (s.sides) draw(s, Math.min(Math.max(pinched * e.scale, s.fit), own(s) * 3), ...middle(s)); });
    box.addEventListener('close', () => { all.forEach(drop); all = []; stage.replaceChildren(); });
    addEventListener('resize', () => { if (box.open) { all.forEach(whole); stage.scrollLeft = at * stage.clientWidth; } });
  }

  // --- one of them -----------------------------------------------------------------

  function slide(m, text) {
    const said = wordsIn(m);
    const room = el('div', { class: 'room', onclick: (e) => { if (e.target === room) box.close(); } });
    return { m, room, fit: 1, scale: 1, box: el('div', { class: 'slide' }, room, m.picture_text ? written(m.picture_text, textIn(m)) : null, said || text ? el('div', { class: 'words' }, links.into(said || text)) : null) };
  }

  // Only the one that shows and the two beside it are loaded.
  function load(s) {
    if (s.what) return;
    const video = isFilm(s.m);
    const what = s.what = video ? el('video', { controls: true, playsinline: true, preload: 'metadata', poster: stillUrl(s.m), src: mediaUrl(s.m) })
      : el('img', { src: mediaUrl(s.m), alt: s.m.attachment.name || 'picture' });
    what.addEventListener(video ? 'loadedmetadata' : 'load', () => {
      if (s.what !== what) return; // it was taken away meanwhile
      s.sides = [what.naturalWidth || what.videoWidth, what.naturalHeight || what.videoHeight];
      what.style.aspectRatio = '';
      whole(s);
    });
    what.addEventListener('error', () => {
      if (s.what === what) s.room.replaceChildren(el('div', { class: 'att', text: video ? 'This video can’t be played here. Save it to open it in another app.' : 'This picture can’t be shown.' }));
    });
    if (video) what.addEventListener('play', hush);
    else what.addEventListener('click', (e) => {
      if (near(s)) return draw(s, s.fit);
      const r = what.getBoundingClientRect();
      draw(s, own(s), (e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height);
    });
    s.room.replaceChildren(what);
    // Its first picture is there before the video is, as large as that will be.
    const { w, h } = s.m.attachment;
    if (video && w && h) { s.sides = [w, h]; what.style.aspectRatio = `${w} / ${h}`; whole(s); }
  }
  function drop(s) {
    if (s.what?.pause) { s.what.pause(); s.what.removeAttribute('src'); s.what.load(); }
    s.what = s.sides = null;
    s.room.replaceChildren();
  }

  const near = (s) => s.scale > s.fit * 1.01;
  const own = (s) => Math.max(1, s.fit * 2);
  const middle = ({ room, what }) => [(room.scrollLeft + room.clientWidth / 2) / what.offsetWidth, (room.scrollTop + room.clientHeight / 2) / what.offsetHeight];
  // `x`, `y`: the spot of the picture (0 to 1) that stays in the middle.
  function draw(s, to, x = 0.5, y = 0.5) {
    const { room, what } = s;
    s.scale = to;
    what.style.width = s.sides[0] * to + 'px';
    room.classList.toggle('near', near(s));
    room.scrollLeft = x * what.offsetWidth - room.clientWidth / 2;
    room.scrollTop = y * what.offsetHeight - room.clientHeight / 2;
  }
  function whole(s) {
    if (!s.sides?.[0]) return;
    // Small ones grow at most to twice their size.
    s.fit = Math.min(s.room.clientWidth / s.sides[0], s.room.clientHeight / s.sides[1], 2);
    draw(s, s.fit);
  }
  function read(on) {
    reads = on;
    stage.classList.toggle('reads', on);
    for (const s of all) { // what is near stays near
      const seen = s.sides && near(s) ? [s.scale, ...middle(s)] : null;
      whole(s);
      if (seen) draw(s, ...seen);
    }
  }

  // --- going through them ---------------------------------------------------------------

  // Two fingers may still be pushing. If the row itself is laid out meanwhile, the
  // system starts anew from where it is and goes two on. It isn't as long as only
  // one slide changes at a time (they are contained, see style.css): so each
  // change is laid out on its own, and taking away waits.
  function show(i) {
    at = i;
    for (const k of [i, i + 1, i - 1]) if (all[k] && !all[k].what) { load(all[k]); all[k].room.offsetWidth; }
    all.forEach((s, k) => {
      s.box.inert = k !== i;
      s.box.classList.toggle('on', k === i);
      if (k === i || !s.what) return;
      s.what.pause?.();
      if (s.sides && near(s)) draw(s, s.fit);
    });
    stage.offsetWidth;
    head();
    settled();
  }
  function settled() {
    clearTimeout(tidy);
    tidy = setTimeout(() => all.forEach((s, k) => { if (s.what && Math.abs(k - at) > 1) { drop(s); s.room.offsetWidth; } }), 300);
  }
  function go(by) {
    if (!all[at + by]) return;
    show(at + by);
    stage.scrollLeft = at * stage.clientWidth;
  }

  function head() {
    const { m } = now(), many = all.length > 1, given = isSent(m) ? reactionsOf(m) : [];
    about.replaceChildren(...(m.waits ? [el('b', { text: m.attachment.name })] : [
      el('b', { text: m.from === 'me' ? 'You' : m.from }),
      ' ' + dated(new Date(m.at), { day: 'numeric', month: 'long', ...CLOCK }) + (many ? ` · ${at + 1} of ${all.length}` : ''),
      given.length ? el('span', { class: 'given' }, given.slice(0, 5).map((r) => glyph(r.emoji))) : '',
    ]));
    const step = (by, label, key, sign) => el('button', { type: 'button', class: 'act', 'aria-label': label, 'aria-keyshortcuts': by < 0 ? 'ArrowLeft' : 'ArrowRight', disabled: !all[at + by], onclick: () => go(by) }, drawing(sign), kbd(key));
    const had = tools.contains(document.activeElement) && document.activeElement.ariaLabel;
    tools.replaceChildren(...[
      many && step(-1, 'Previous', '←', 'previous'), many && step(1, 'Next', '→', 'next'),
      m.picture_text && el('button', { type: 'button', class: 'act', 'data-key': '⌘T', 'aria-keyshortcuts': spoken('⌘T'), 'aria-label': textIn(m), title: textIn(m), 'aria-expanded': String(reads), onclick: () => { read(!reads); head(); } }, drawing('text'), kbd('⌘T')),
      m.picture_text && copyButton(m.picture_text, '⌘C'),
      isSent(m) && quotable(m) && $('reply') && el('button', { type: 'button', class: 'btn', 'data-key': COMMANDS.reply.key, 'aria-keyshortcuts': spoken(COMMANDS.reply.key), onclick: () => answerTo(m) }, 'Reply', kbd(COMMANDS.reply.key)),
      isSent(m) && quotable(m) && el('button', { type: 'button', class: 'btn', 'data-key': COMMANDS.forward.key, 'aria-keyshortcuts': spoken(COMMANDS.forward.key), onclick: () => forward.open([m]) }, 'Forward', kbd(COMMANDS.forward.key)),
      isSent(m) && saveButton(m, 'btn', 'Save', '⌘S'),
      el('button', { class: 'act', type: 'button', 'aria-label': 'Close', 'aria-keyshortcuts': 'Escape', onclick: () => box.close() }, drawing('close'), kbd('esc')),
    ].filter(Boolean));
    // The buttons are new: the keyboard stays where it was, or the keys would go nowhere.
    if (had) ([...tools.children].find((b) => b.ariaLabel === had && !b.disabled) || box).focus();
  }

  function onkey(e) {
    // A menu has its own. Right after closing, the keyboard may still be here.
    if (!now() || box.querySelector('.menu')) return;
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key], { m, what } = now();
    if (by) { e.preventDefault(); go(by); return; }
    if (e.key === ' ' && what.pause && !e.target.closest('button, video')) { e.preventDefault(); if (what.paused) what.play().catch(() => {}); else what.pause(); }
    const pressed = chord(e);
    if (pressed === '⌘C' && String(getSelection()).trim() && box.contains(getSelection().anchorNode)) return; // only what is selected
    if (pressed === COMMANDS.react.key && isSent(m) && reactable(m)) {
      e.preventDefault();
      const r = tools.getBoundingClientRect(), where = { right: r.right, top: r.bottom + 4 };
      menu(where, 'React', [emojiBar(m, where)]);
    }
    const button = e.metaKey && tools.querySelector(`[data-key="${pressed}"]`);
    if (button) { e.preventDefault(); button.click(); }
  }

  function open(id, list = [...pictures.values()], text) {
    if (!box) make();
    all = list.map((m) => slide(m, text));
    stage.replaceChildren(...all.map((s) => s.box));
    read(false);
    box.showModal();
    box.focus(); // not a button, or the space bar would press it
    at = Math.max(0, all.findIndex((s) => s.m.id === id));
    head(); // before anything is made as large as the room it leaves
    show(at);
    stage.scrollLeft = at * stage.clientWidth;
    now().what.play?.().catch(() => {}); // a click on a video plays it
  }

  return {
    open,
    waiting: (id, name) => open(id, [{ id, waits: true, attachment: { name } }]),
    close: () => box?.close(),
    // A reaction came or went.
    about: (id) => { if (box?.open && now().m.id === id) head(); },
    get box() { return box; },
  };
})();
