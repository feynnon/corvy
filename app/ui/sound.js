// A sound that plays in the window: play, its wave, its length. For voice
// messages, and for a recording before it is sent. Loaded before app.js, whose
// el() and drawing() it uses.
//
//   const box = sound({ src, label, failed });
//   box.audio    the <audio> itself: pause(), currentTime, its events
//   hush();      pauses whatever is playing, before recording for example
//
// src     media://…: the window may load sounds from nowhere else
// label   what it is, for VoiceOver ("Voice message")
// failed  called once if it can't be played
'use strict';

const BARS = 44;
const waves = new Map(); // src → { bars: how loud each stretch is, 0 to 1; seconds }

let playing = null;
function hush() { playing?.pause(); }

const clock = (s) => {
  const t = Math.floor(s), two = (n) => String(n).padStart(2, '0');
  return t < 3600 ? `${Math.floor(t / 60)}:${two(t % 60)}` : `${Math.floor(t / 3600)}:${two(Math.floor(t / 60) % 60)}:${two(t % 60)}`;
};

// Read one after the other, so a chat full of sounds doesn't fill the memory.
// macOS can play Opus in its speech mode but not read it: it fails or never
// answers. Such a sound has a line instead of a wave.
let last = Promise.resolve();
function wave(src) {
  if (waves.has(src)) return waves.get(src);
  const tooLong = () => new Promise((_, no) => setTimeout(no, 15e3));
  last = last.then(() => Promise.race([measure(src), tooLong()]))
    .catch(() => ({ bars: [], seconds: 0 }))
    .then((w) => { waves.set(src, w); return w; });
  waves.set(src, last);
  return last;
}
async function measure(src) {
  const file = await (await fetch(src)).arrayBuffer();
  const heard = await new OfflineAudioContext(1, 1, 8000).decodeAudioData(file);
  const all = heard.getChannelData(0), step = all.length / BARS;
  const loud = Array.from({ length: BARS }, (_, i) => {
    const from = Math.floor(i * step), to = Math.max(from + 1, Math.floor((i + 1) * step));
    let sum = 0;
    for (let k = from; k < to; k++) sum += all[k] ** 2;
    return Math.sqrt(sum / (to - from));
  });
  const most = Math.max(...loud);
  return { bars: loud.map((x) => (most > 0.001 ? x / most : 0)), seconds: heard.duration };
}

// The bars twice, one over the other: the upper ones end where the sound is.
function layer() {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({ viewBox: `0 0 ${BARS * 4} 24`, preserveAspectRatio: 'none', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  svg.append(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  return svg;
}
function outline(bars) {
  const height = (i) => (bars.length ? 1 + 18 * bars[i] : 0.01);
  return Array.from({ length: BARS }, (_, i) => `M${i * 4 + 2} ${12 - height(i) / 2}v${height(i)}`).join('');
}

function sound({ src, label = 'Sound', failed }) {
  const audio = el('audio', { preload: 'metadata', src });
  const button = el('button', { type: 'button', class: 'play', onclick: () => (audio.paused ? audio.play().catch(() => {}) : audio.pause()) });
  const layers = [layer(), layer()];
  const place = el('input', { type: 'range', min: 0, max: 1, step: 'any', value: 0, 'aria-label': 'Position' });
  const time = el('span', { class: 'time' });
  const box = el('div', { class: 'sound', role: 'group', 'aria-label': label }, audio, button, el('span', { class: 'wave' }, layers, place), time);
  box.audio = audio;

  let known = null, held = false;
  // A recording that was just made may not say how long it is.
  const seconds = () => (Number.isFinite(audio.duration) && audio.duration) || known?.seconds || 0;
  function show() {
    const all = seconds(), at = Math.min(audio.currentTime, all || Infinity);
    if (!held) place.value = all ? at / all : 0;
    box.style.setProperty('--at', (all ? 100 * at / all : 0) + '%');
    time.textContent = all ? clock(audio.paused && !at ? Math.max(1, Math.round(all)) : at) : '';
    place.setAttribute('aria-valuetext', all ? `${clock(at)} of ${clock(all)}` : '');
  }
  function turn() {
    button.replaceChildren(drawing(audio.paused ? 'play' : 'pause'));
    button.setAttribute('aria-label', audio.paused ? 'Play' : 'Pause');
    show();
  }
  function draw(w) {
    known = w;
    for (const l of layers) l.firstChild.setAttribute('d', outline(w.bars));
    show();
  }
  const go = (to) => { if (seconds()) audio.currentTime = Math.min(Math.max(to, 0), seconds()); show(); };

  const follow = () => { show(); if (!audio.paused) requestAnimationFrame(follow); };
  audio.addEventListener('play', () => { if (playing !== audio) hush(); playing = audio; turn(); follow(); });
  audio.addEventListener('pause', () => { if (playing === audio) playing = null; turn(); });
  audio.addEventListener('ended', () => { audio.currentTime = 0; });
  for (const e of ['loadedmetadata', 'durationchange', 'timeupdate', 'seeked']) audio.addEventListener(e, show);
  audio.addEventListener('error', () => failed?.(), { once: true });
  place.addEventListener('pointerdown', () => { held = true; });
  for (const e of ['pointerup', 'pointercancel']) place.addEventListener(e, () => { held = false; });
  place.addEventListener('input', () => go(place.value * seconds()));
  place.addEventListener('keydown', (e) => {
    const by = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5 }[e.key];
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (by) { e.preventDefault(); go(audio.currentTime + by); }
    if (e.key === ' ') { e.preventDefault(); button.click(); }
  });

  const done = waves.get(src);
  draw(done && !(done instanceof Promise) ? done : { bars: [], seconds: 0 });
  turn();
  if (!known.bars.length) {
    // Its wave is read when it comes into view.
    const seen = new IntersectionObserver((all) => {
      if (!all.some((x) => x.isIntersecting)) return;
      seen.disconnect();
      Promise.resolve(wave(src)).then(draw);
    });
    seen.observe(box);
  }
  return box;
}
