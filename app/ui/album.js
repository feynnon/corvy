// Pictures and videos that were shared together are one thing in the chat, as in
// WhatsApp: up to four of them side by side, and on the last one how many more
// there are. A click shows them large, one after the other (viewer.js). At the
// end: how a video looks, also on its own.
// Only here: in the index and for agents each stays a message of its own. No
// bridge says what belongs together, so it goes by who sent them and when:
// docs/research/2026-12-29-albums.md
// Loaded after reply.js and react.js, before app.js, whose functions it uses.
'use strict';

const TILES = 4;
const APART = 10e3; // so long after one, the next still belongs to it

const sentAt = (m) => m.ts ?? new Date(m.at).getTime();
// Not a GIF: it moves in the chat by itself. And only what is here.
const shareable = (m) => (m.kind === 'video' && isFilm(m) && !m.attachment.gif) || (m.kind === 'image' && PICTURES.includes(typeOf(m)));
const taken = (m) => m.deleted && (m.kind === 'image' || m.kind === 'video'); // one that was deleted
const onlyText = (m) => !m.kind && !m.attachment && !m.deleted && !!m.text;
// The WhatsApp bridge writes this before an album that answers a message. It is
// a notice, so nobody can have typed it.
const announced = (m) => m.kind === 'notice' && /^Sent an album( with .+)?:$/.test(m.text || '');

// --- what belongs together ---------------------------------------------------------

// Signal, Messenger and Slack: a message with several files comes as several,
// all with its time to the millisecond, its text among them. WhatsApp only says
// seconds, so there the same time proves nothing.
const writer = (m) => (m.from === 'me' ? 'me' : `${m.from} ${m.picture || ''}`); // you are one, also with another picture
const oneMessage = (a, b) => !!a && !!b && writer(a) === writer(b) && sentAt(a) === sentAt(b) && sentAt(a) % 1000 !== 0;

// How many messages from `i` on are one album, if they are one.
function reach(msgs, i) {
  const first = msgs[i];
  if (!(shareable(first) || taken(first) || announced(first) || (onlyText(first) && oneMessage(first, msgs[i + 1])))) return 1;
  let texts = wordsIn(first) && !announced(first) ? 1 : 0, whole = false, k = i + 1;
  for (; k < msgs.length; k++) {
    const before = msgs[k - 1], m = msgs[k];
    if (!(shareable(m) || taken(m) || (onlyText(m) && oneMessage(before, m)))) break;
    if (oneMessage(before, m)) { whole = true; continue; }
    // One after the other, as WhatsApp sends them: a second text, or an answer
    // to something else, starts another. A message with several is complete.
    if (whole || oneMessage(m, msgs[k + 1]) || onlyText(before)) break;
    if (writer(m) !== writer(first) || sentAt(m) - sentAt(before) > APART) break;
    if ((m.out?.failed || refused.why(m)) !== (first.out?.failed || refused.why(first))) break; // what wasn't sent stands on its own
    if (new Date(sentAt(m)).toDateString() !== new Date(sentAt(first)).toDateString() || m.id === state.newFrom) break;
    if ((wordsIn(m) && ++texts > 1) || (m.reply_to && m.reply_to.id !== first.reply_to?.id)) break;
  }
  return k - i;
}

// The messages as they stand in the chat: each on its own, or the ones of an
// album together. Of those at least two are there to see.
function gathered(msgs) {
  const out = [];
  for (let i = 0; i < msgs.length;) {
    const all = msgs.slice(i, i + reach(msgs, i));
    out.push(all.filter(shareable).length > 1 ? all : [msgs[i]]);
    i += out.at(-1).length;
  }
  return out;
}

// --- in the chat ----------------------------------------------------------------------

const albums = new WeakMap(); // a bubble → the pictures and texts in it
const inside = (b) => albums.get(b) || [messages.get(b)];
// "Photo 3", in a menu about the whole album; nothing for a message on its own.
function whichOf(m, all) {
  const i = all.filter(shareable).findIndex((x) => x.id === m.id);
  return all.length > 1 && i >= 0 ? `${KINDS[m.kind]} ${i + 1}` : '';
}

// It counts as its first picture: that is what the buttons beside it answer. The
// others can be answered one by one, with a right click on them.
function album(parts, goesOn, named) {
  const all = parts.filter(shareable), gone = parts.filter(taken), [first] = all;
  const texts = parts.filter((m) => wordsIn(m) && !m.deleted && !announced(m));
  const b = frame(first, goesOn, named, parts.find((m) => m.reply_to)?.reply_to);
  b.classList.add('album');
  if (parts.some((m) => passedOn(m.text)[0])) b.append(passedOnLine());
  albums.set(b, [...all, ...texts.filter(onlyText)]);
  const open = (id) => { if (canOpen(all.find((m) => m.id === id))) viewer.open(id, all.filter(canOpen), wordsIn(texts.find(onlyText))); };
  const tiles = all.slice(0, TILES).map((m, i) => {
    const more = i === TILES - 1 && all.length - TILES;
    const t = el('button', { type: 'button', class: 'tile', 'aria-label': `${KINDS[m.kind]} ${i + 1} of ${all.length}${more ? `, and ${more} more` : ''}`, onclick: () => open(m.id) },
      inTile(look(m)), more ? el('span', { class: 'rest', 'aria-hidden': 'true', text: '+' + more }) : null);
    if (!i) return t; // the bubble stands for it
    t.id = 'm-' + m.id;
    return asks(t, m);
  });
  // The ones behind the last tile, and the ones that are gone: a quote or the
  // search can still lead to them.
  tiles.at(-1).append(...all.slice(TILES).map((m) => el('span', { id: 'm-' + m.id })));
  // On each tile the sign that something is written in it, but not on the one that
  // stands for more.
  const signs = tiles.map((t, i) => all[i].picture_text && !t.querySelector('.rest') && asks(pictureSign(all[i], all), all[i]));
  const { grid, ...room } = gridOf(all);
  b.append(el('div', { class: 'tiles', 'data-grid': grid }, tiles.map((t, i) => el('div', { class: 'cell' }, t, signs[i]))));
  const lines = texts.map((m) => asks(el('span', { class: 'words', id: onlyText(m) ? 'm-' + m.id : null }, links.into(wordsIn(m))), m));
  if (gone.length) lines.unshift(el('span', { class: 'att' }, gone.map((m) => el('span', { id: 'm-' + m.id })), gone.length > 1 ? `${gone.length} deleted` : `${KINDS[gone[0].kind]} deleted`));
  return answerable(pictured(b, room, lines, reacts(...albums.get(b)), timeOf({ at: all.at(-1).at, edited: parts.some((m) => m.edited), out: all.map((m) => m.out).find((o) => o && isSlow(o)) })), first);
}

// Two stand side by side, higher if they are upright. Of three the first is the large one: at
// the left if it is upright, else above the others. Four are a square.
function gridOf(all) {
  const upright = (m) => { const [w, h] = shapeOf(m); return h > w; }, n = Math.min(all.length, TILES);
  if (n === 2) return { grid: 'two', w: ALBUM, h: all.every(upright) ? 273 : 210 };
  if (n === 3) return upright(all[0]) ? { grid: 'left', w: ALBUM, h: 378 } : { grid: 'top', w: ALBUM, h: ALBUM };
  return { grid: 'four', w: ALBUM, h: ALBUM };
}

// --- the room of a picture ----------------------------------------------------------------

// The bubble is as wide as its picture, which goes to its edges, and the picture is as large
// as it is, but not too large to take in and not too small for what lies on it. The index knows
// its size, so it has that room before it is there, and nothing moves when it comes.
const ALBUM = 420, MOST = [480, 500], LEAST = [200, 96], UNKNOWN = { w: 240, h: 180 };

// What the index says. What you send is measured a moment later, but the picture on its card
// has its shape.
function shapeOf({ attachment: { w, h }, out }) {
  if (w && h) return [w, h];
  const { naturalWidth, naturalHeight } = out?.file.img || {};
  return naturalWidth ? [naturalWidth * 1e3, naturalHeight * 1e3] : [];
}
// The size it has itself, once it is there. Of what you send a small one shows at first.
function sidesOf(what) {
  const e = what.matches('.film') ? what.querySelector('canvas, .still') : what;
  if (!e || e.dataset.small) return [];
  return e.matches('canvas') ? [e.width, e.height] : [e.naturalWidth ?? e.videoWidth, e.naturalHeight ?? e.videoHeight];
}
function roomOf(m, what) {
  let [w, h] = shapeOf(m);
  // Some networks say no size, or the one from before it was turned: then its own counts.
  const [wide, high] = sidesOf(what);
  if (wide && high && !(w && Math.abs((w * high) / (h * wide) - 1) < 0.05)) [w, h] = [wide, high];
  if (!w) return UNKNOWN;
  const part = Math.min(1, MOST[0] / w, MOST[1] / h), room = [w, h].map((x, i) => Math.max(LEAST[i], Math.round(x * part)));
  return { w: room[0], h: room[1], tiny: Math.max(room[0] / w, room[1] / h) > 1.25 }; // it isn't blown up, it stands in the middle
}
const hasRoom = (b, { w, h }) => b.style.getPropertyValue('--w') === String(w) && b.style.getPropertyValue('--h') === String(h);
function giveRoom(b, { w, h, tiny }) {
  b.classList.toggle('tiny', !!tiny);
  b.style.setProperty('--w', w);
  b.style.setProperty('--h', h);
}

// What is said about it stands below, with the time in the last line. Without words the time
// lies on the picture.
function pictured(b, room, lines, reacted, time) {
  b.classList.add('pictured', ...(lines.length ? [] : ['alone']));
  giveRoom(b, room);
  b.append(...lines.map((line, i) => el('div', { class: 'below' }, line, i === lines.length - 1 && time)), reacted, ...(lines.length ? [] : [time]));
  return b;
}
// It can't be shown after all: a bubble like that of any other file.
const notPictured = (b) => b?.classList.remove('pictured', 'alone', 'tiny');

// What a tile shows, or a video on its own. The same element again when the chat
// is drawn anew, so nothing flickers; app.js forgets them with the chat.
const looks = new Map();
function inTile(what) {
  if (what.matches('img')) { what.className = ''; what.removeAttribute('style'); }
  return what;
}
function look(m) {
  if (m.out) return lookSent(m);
  if (looks.has(m.id)) return looks.get(m.id);
  const now = moves(m) ? moving(m) : isFilm(m) ? film(m) : photo(m);
  looks.set(m.id, now);
  return now;
}
// A GIF comes as a video without sound and goes on by itself, unless the Mac is
// set to keep still: then it is a video like any other.
const still = matchMedia('(prefers-reduced-motion: reduce)');
const moves = (m) => isFilm(m) && !!m.attachment.gif && !still.matches;
function moving(m) {
  const v = el('video', { class: 'pic', src: mediaUrl(m), 'aria-label': KINDS[m.kind], autoplay: !still.matches, loop: true, playsinline: true });
  v.muted = true; // or it may not start
  v.addEventListener('error', () => { failed.set(m.id, Date.now()); looks.delete(m.id); });
  return v;
}
function photo(m) {
  const img = el('img', { src: mediaUrl(m), alt: m.attachment.name || 'picture' });
  // It is tried again after a minute. On its own it turns into its file (app.js).
  img.addEventListener('error', () => { failed.set(m.id, Date.now()); looks.delete(m.id); if (img.closest('.tile')) img.replaceWith(drawing('image')); });
  return img;
}

// --- a video ------------------------------------------------------------------------------

// Its first picture, a triangle and how long it is. Once the picture is read, it
// is kept in the index and there at once. Until then the whole file is read for
// it, so only when it can be seen, and one after the other.
const toRead = new WeakMap(), failed = new Map(); // a video's message → when it couldn't be read
const unplayable = (m) => failed.get(m.id) > Date.now() - 60e3;
const stillUrl = (m) => 'media://localhost/' + encodeURIComponent('still/' + m.id);
const howLong = (seconds) => el('span', { class: 'how' }, drawing('video'), clock(seconds));
function film(m) {
  const { still, duration } = m.attachment;
  const box = el('span', { class: 'film' }, el('span', { class: 'plays' }, drawing('play')), duration ? howLong(duration / 1000) : null);
  toRead.set(box, m);
  if (!still) { inView.observe(box); return box; }
  const kept = el('img', { class: 'still', alt: '', crossorigin: 'anonymous', src: stillUrl(m) });
  kept.addEventListener('load', () => {
    box.dispatchEvent(new Event('load'));
    const { w, h } = m.attachment; // one from before pictures were as large as now
    if (w && h && kept.naturalWidth * 1.2 < w * sharp(w, h)) inView.observe(box);
  });
  kept.addEventListener('error', () => { kept.remove(); inView.observe(box); });
  box.prepend(kept);
  return box;
}
const hasPicture = (box) => !!box.querySelector('img, canvas');
let lastRead = Promise.resolve();
const inView = new IntersectionObserver((all) => all.filter((e) => e.isIntersecting).forEach(({ target: box }) => {
  inView.unobserve(box);
  const m = toRead.get(box);
  lastRead = lastRead.then(() => (box.isConnected ? firstPicture(mediaUrl(m)) : null)).then((read) => {
    if (!read) { looks.delete(m.id); return; } // another chat is open by now
    const { picture, seconds } = read;
    if (picture) {
      box.querySelectorAll('img').forEach((x) => x.remove());
      box.prepend(picture);
      box.dispatchEvent(new Event('load'));
      picture.toBlob(async (jpeg) => {
        if (jpeg) invoke('keep_still', { messageId: m.id, picture: [...new Uint8Array(await jpeg.arrayBuffer())], ms: seconds < Infinity ? Math.round(seconds * 1000) : null }).catch(() => {}); // it is read again next time
      }, 'image/jpeg', 0.8);
    } else if (document.hidden) inView.observe(box); // nothing is drawn for a window nobody sees: once it is seen again
    else if (!hasPicture(box)) box.classList.add('blank');
    if (seconds < Infinity && !box.querySelector('.how')) box.append(howLong(seconds));
  }).catch(() => {
    if (hasPicture(box)) return; // a small one is better than none
    failed.set(m.id, Date.now());
    looks.delete(m.id);
    box.dispatchEvent(new Event('error')); // on its own it turns into its file; in an album the triangle stays
  });
}));
// It takes what WebKit says is there to be seen. With `seeked` or `loadeddata` it isn't
// yet: what is drawn then stays empty, and the window stands still for up to a second.
// And no time is asked for: some videos have their first picture only after 0.08 s.
async function firstPicture(src) {
  const v = el('video', { preload: 'auto', playsinline: true, crossorigin: 'anonymous' });
  v.muted = true;
  const broken = new Promise((_, no) => {
    v.addEventListener('error', () => no(new Error('it can’t be played')));
    v.addEventListener('loadedmetadata', () => { if (!v.videoWidth) no(new Error('it has only sound')); });
  });
  const opened = new Promise((yes) => v.addEventListener('loadedmetadata', yes));
  const told = () => Promise.race([broken, new Promise((yes) => v.requestVideoFrameCallback(() => yes(true)))]);
  const over = (ms) => new Promise((yes) => setTimeout(yes, ms, false));
  try {
    const first = told();
    v.setAttribute('src', src);
    await Promise.race([first, opened, over(15e3)]);
    let picture = null;
    // Now and then WebKit doesn't say so while others play: then one looks.
    for (const ms of [500, 500, 2e3]) if (!picture && ((await Promise.race([first, over(ms)])) || contrast(v))) picture = drawn(v);
    // Many begin with black: then one from a little later, if there is more on it.
    for (const at of [0.5, 1, 2, 4]) {
      if (!picture || contrast(picture) > FLAT || !(at < v.duration)) break;
      const next = told();
      v.currentTime = at;
      await Promise.race([next, over(500)]);
      if (contrast(v) > FLAT) picture = drawn(v);
    }
    return { picture, seconds: v.duration };
  } finally { v.removeAttribute('src'); v.load(); } // or it would hold the whole file
}
// How much of its size a picture needs to be sharp where it shows: two points for one, on its
// own and in an album.
const sharp = (w, h) => Math.min(1, Math.max(Math.min((2 * MOST[0]) / w, (2 * MOST[1]) / h), ALBUM / Math.min(w, h)));
function drawn(v) {
  const { videoWidth: w, videoHeight: h } = v, part = sharp(w, h);
  const c = el('canvas', { width: Math.max(1, Math.round(w * part)), height: Math.max(1, Math.round(h * part)) });
  c.getContext('2d').drawImage(v, 0, 0, c.width, c.height);
  return c;
}
// How far its spots are apart in the colour they differ in most, from 1 (one colour
// all over) to 256; 0 if nothing was drawn somewhere. The tests ask this too.
const FLAT = 16;
function contrast(picture) {
  const x = el('canvas', { width: 32, height: 32 }).getContext('2d', { willReadFrequently: true });
  x.drawImage(picture, 0, 0, 32, 32);
  const { data } = x.getImageData(0, 0, 32, 32);
  const low = [255, 255, 255], high = [0, 0, 0];
  for (let i = 0; i < data.length; i++) {
    if (i % 4 < 3) { low[i % 4] = Math.min(low[i % 4], data[i]); high[i % 4] = Math.max(high[i % 4], data[i]); }
    else if (!data[i]) return 0;
  }
  return Math.max(...high.map((h, c) => h - low[c])) + 1;
}
