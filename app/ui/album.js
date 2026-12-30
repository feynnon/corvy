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
    if ((m.out?.failed || '') !== (first.out?.failed || '')) break; // what wasn't sent stands on its own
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
  const signs = tiles.map((t, i) => all[i].picture_text && !t.querySelector('.rest') && inCorner(asks(pictureSign(all[i], all), all[i]), i, tiles.length));
  b.append(el('div', { class: 'tiles', 'data-n': tiles.length }, tiles.map((t, i) => [t, signs[i]]).flat()));
  if (gone.length) b.append(el('div', { class: 'att' }, gone.map((m) => el('span', { id: 'm-' + m.id })), gone.length > 1 ? `${gone.length} deleted` : `${KINDS[gone[0].kind]} deleted`));
  for (const m of texts) b.append(asks(el('div', { class: 'words', id: onlyText(m) ? 'm-' + m.id : null, text: wordsIn(m) }), m));
  b.append(reacts(...albums.get(b)), timeOf({ at: all.at(-1).at, edited: parts.some((m) => m.edited), out: all.map((m) => m.out).find((o) => o && isSlow(o)) }));
  return answerable(b, first);
}

// The place of the tile in the square (style.css), for what lies on it.
function inCorner(e, i, n) {
  const column = n === 3 ? Math.min(i, 1) : i % 2;
  e.style.gridArea = `${i < 2 ? 1 : 2} / ${column + 1} / span ${n === 3 && !i ? 2 : 1} / span 1`;
  return e;
}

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

// Its first picture, a triangle and how long it is. For that the whole file is
// read, so only once it can be seen, and one after the other.
const toRead = new WeakMap(), failed = new Map(); // a video's message → when it couldn't be read
const unplayable = (m) => failed.get(m.id) > Date.now() - 60e3;
function film(m) {
  const box = el('span', { class: 'film' }, el('span', { class: 'plays' }, drawing('play')));
  toRead.set(box, m);
  inView.observe(box);
  return box;
}
let lastRead = Promise.resolve();
const inView = new IntersectionObserver((all) => all.filter((e) => e.isIntersecting).forEach(({ target: box }) => {
  inView.unobserve(box);
  const m = toRead.get(box);
  lastRead = lastRead.then(() => (box.isConnected ? firstPicture(mediaUrl(m)) : null)).then((read) => {
    if (!read) { looks.delete(m.id); return; } // another chat is open by now
    inPlace(box, () => { box.querySelectorAll('img, .how').forEach((x) => x.remove()); box.prepend(read.still); box.removeAttribute('style'); });
    if (read.seconds < Infinity) box.append(el('span', { class: 'how', text: clock(read.seconds) }));
  }).catch(() => {
    failed.set(m.id, Date.now());
    looks.delete(m.id);
    box.dispatchEvent(new Event('error')); // on its own it turns into its file; in an album the triangle stays
  });
}));
function firstPicture(src) {
  const v = el('video', { preload: 'auto', playsinline: true });
  v.muted = true;
  return new Promise((yes, no) => {
    setTimeout(no, 15e3);
    v.addEventListener('error', no);
    v.addEventListener('loadedmetadata', () => { v.currentTime = 0.01; });
    v.addEventListener('seeked', () => {
      if (!v.videoWidth) return no(); // only sound
      const small = Math.min(1, 640 / Math.min(v.videoWidth, v.videoHeight));
      const still = el('canvas', { width: Math.round(v.videoWidth * small), height: Math.round(v.videoHeight * small) });
      still.getContext('2d').drawImage(v, 0, 0, still.width, still.height);
      yes({ still, seconds: v.duration });
    }, { once: true });
    v.setAttribute('src', src);
  }).finally(() => { v.removeAttribute('src'); v.load(); }); // or it would hold the whole file
}
