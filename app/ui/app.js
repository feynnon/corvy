// The inbox window. Everything shown here is other people's text: it only
// ever goes into the page through textContent, never as HTML.
'use strict';

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, f) => window.__TAURI__.event.listen(ev, f);
// What you do is drawn first, and then Rust gets it, also if something of it can't be drawn:
// else it would look done and never happen. The console has the error.
const draws = (run) => { try { run(); } catch (e) { reportError(e); } };

const NETWORKS = {
  linkedin: 'LinkedIn', whatsapp: 'WhatsApp', signal: 'Signal', telegram: 'Telegram', instagram: 'Instagram',
  facebook: 'Messenger', elster: 'ELSTER', ba: 'Arbeitsagentur', gmail: 'Gmail', slack: 'Slack',
};
const LOGOS = ['whatsapp', 'signal', 'slack', 'facebook', 'instagram']; // in networks/, shown by style.css
// What the window shows and plays itself; main.rs has the same list.
const PICTURES = ['image/jpeg', 'image/png', 'image/gif', 'image/webp', 'image/heic', 'image/avif', 'image/bmp', 'image/tiff'];
const FILMS = ['video/mp4', 'video/quicktime', 'video/webm', 'video/3gpp'];
const SOUNDS = ['audio/ogg', 'audio/opus', 'audio/mpeg', 'audio/mp4', 'audio/m4a', 'audio/x-m4a', 'audio/aac', 'audio/wav', 'audio/webm', 'audio/flac'];
const VIEWS = [['reply', 'Needs reply'], ['unread', 'Unread'], ['official', 'Official mail']];
const TINTS = ['#3d5a80', '#2f6f4f', '#6b4fa0', '#8a5a1c', '#7a3b52', '#3b6b75'];

// `space`, `network` and `view` are the filter. It starts empty: what it leaves
// out would be missed after a restart.
const state = { space: null, network: null, view: 'all', review: new Map(), chat: null, query: '', status: null, accounts: {} };
const $ = (id) => document.getElementById(id);

// The spaces chats are in; these two are there from the start. A chat has the id.
const spaces = () => state.status?.workspaces || [{ id: 'work', name: 'Work' }, { id: 'private', name: 'Private' }];
const spaceName = (id) => spaces().find((s) => s.id === id)?.name || id;

// How you left something, across restarts.
function remembered(key) {
  try { return localStorage.getItem(key) || null; } catch { return null; }
}
function remember(key, value) {
  try { if (value) localStorage.setItem(key, value); else localStorage.removeItem(key); } catch { /* only a convenience */ }
}

function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') e.className = v;
    else if (k === 'text') e.textContent = v;
    else if (k === 'style') Object.assign(e.style, v);
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true && !k.startsWith('aria-') ? '' : v);
  }
  for (const kid of kids.flat()) if (kid !== null && kid !== undefined && kid !== false) e.append(kid);
  return e;
}

// What stands in a list. Drawn anew, everything whose `sign` is still the same
// stays as it is, with what is selected in it, its pictures and the keyboard; only
// the others are made and put in their place.
class Drawn {
  #all = new Map(); // key → { sign, node }
  #keys = new WeakMap();
  get(key, sign, make) {
    const had = this.#all.get(key);
    if (had && sign !== null && had.sign === sign) return had.node;
    const node = make();
    this.#all.set(key, { sign, node });
    this.#keys.set(node, key);
    return node;
  }
  // `from`: the first one that may be another now.
  put(box, nodes, from = box.firstChild) {
    const wanted = new Set(nodes);
    let at = from;
    const past = () => {
      while (at && !wanted.has(at)) {
        const gone = at, key = this.#keys.get(gone);
        at = at.nextSibling;
        gone.remove();
        if (this.#all.get(key)?.node === gone) this.#all.delete(key);
      }
    };
    for (const node of nodes) {
      past();
      if (at === node) at = at.nextSibling; else box.insertBefore(node, at);
    }
    past();
  }
  forget(key) { this.#all.delete(key); }
  clear() { this.#all.clear(); }
}
// What there is to see of a message or a chat, as text. They don't change; the
// next time something is read, they come as others.
const signs = new WeakMap();
function signOf(it) {
  if (signs.has(it)) return signs.get(it);
  const { reactions, poll, got, readers, last_message, ...rest } = it; // these are drawn where they stand when they change
  if (last_message) Object.assign(rest, { last_message: { ...last_message, got: last_message.got === 'failed' || ticks.goesIn(it) && 'ticks', readers: 0 } });
  const sign = JSON.stringify(rest);
  signs.set(it, sign);
  return sign;
}

// A time or a day in the way of this Mac. WebKit takes a millisecond to find out
// what that is, so it is kept; for a minute, because the Mac may be elsewhere then.
let ways = new Map(), waysFrom = 0;
function dated(when, how) {
  if (Math.abs(Date.now() - waysFrom) > 60e3) [ways, waysFrom] = [new Map(), Date.now()];
  const key = JSON.stringify(how);
  if (!ways.has(key)) ways.set(key, new Intl.DateTimeFormat([], how));
  return ways.get(key).format(when);
}
const CLOCK = { hour: '2-digit', minute: '2-digit' };

const netName = (n) => NETWORKS[n] || n || 'Other';
// The network's own logo; its first letter while there is no logo. `named`:
// the name stands next to it.
const logo = (n, named) => el('span', { class: 'network', 'data-network': n, title: named ? null : netName(n), role: named ? null : 'img', 'aria-label': named ? null : netName(n), 'aria-hidden': named ? 'true' : null, text: LOGOS.includes(n) ? '' : netName(n)[0] });
// The first letters of two words; emoji, signs and numbers don't count.
function initials(s) {
  const w = (s || '').replace(/\(.*?\)/g, '').match(/\p{L}[\p{L}\p{N}]*/gu) || [];
  return w.slice(0, 2).map((x) => [...x][0]).join('').toUpperCase() || '#';
}
function tint(s) {
  let h = 0;
  for (const c of s || '') h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return TINTS[h % TINTS.length];
}

// A chat's or a person's picture; their initials while there is none. The
// same element is used again when a list is drawn anew, so nothing flickers.
// `place` says where it is shown: an element can only be in one place.
const faces = new Map();
const faceFailed = (place) => faces.get(place)?.failed < Date.now() - 30e3; // it is tried again
function face(place, name, picture) {
  const kept = faces.get(place);
  if (kept && kept.name === name && kept.picture === picture && !faceFailed(place)) return kept.box;
  const box = el('div', { class: 'avatar', style: { background: tint(name) }, 'aria-hidden': 'true' }, el('span', { text: initials(name) }));
  if (faces.size > 5000) faces.clear();
  const now = { name, picture, box };
  faces.set(place, now);
  if (picture) {
    const img = el('img', { alt: '', loading: 'lazy', decoding: 'async', draggable: 'false', src: 'media://localhost/' + encodeURIComponent('picture/' + picture) });
    img.addEventListener('load', () => { box.replaceChildren(img); box.style.background = 'none'; });
    img.addEventListener('error', () => { img.remove(); now.failed = Date.now(); });
    box.append(img);
  }
  return box;
}

// What a message is, as a small drawing before "Photo", "Video", ….
const DRAWINGS = {
  image: 'M3 4.8h2l1-1.6h4l1 1.6h2a1.2 1.2 0 0 1 1.2 1.2v5.6a1.2 1.2 0 0 1-1.2 1.2H3a1.2 1.2 0 0 1-1.2-1.2V6A1.2 1.2 0 0 1 3 4.8zM8 6.2a2.4 2.4 0 1 0 0 4.8 2.4 2.4 0 0 0 0-4.8z',
  video: 'M2.8 4.2h6.4a1.2 1.2 0 0 1 1.2 1.2v5.2a1.2 1.2 0 0 1-1.2 1.2H2.8a1.2 1.2 0 0 1-1.2-1.2V5.4a1.2 1.2 0 0 1 1.2-1.2zM10.4 7l4-2.2v6.4l-4-2.2',
  dictate: 'M4.6 2.2a1.7 1.7 0 0 1 1.7 1.7v3.4a1.7 1.7 0 0 1-3.4 0V3.9a1.7 1.7 0 0 1 1.7-1.7zM1.2 7.3a3.4 3.4 0 0 0 6.8 0M4.6 10.7v2.5M9.6 4h5M10.6 7.4h4M8.6 10.8h6',
  audio: 'M8 1.8a2 2 0 0 1 2 2v4a2 2 0 0 1-4 0v-4a2 2 0 0 1 2-2zM3.8 7.6a4.2 4.2 0 0 0 8.4 0M8 11.8v2.4',
  sticker: 'M3.6 2.4h8.8a1.2 1.2 0 0 1 1.2 1.2v5.6l-4.4 4.4H3.6a1.2 1.2 0 0 1-1.2-1.2V3.6a1.2 1.2 0 0 1 1.2-1.2zM13.6 9.2h-3.2a1.2 1.2 0 0 0-1.2 1.2v3.2',
  location: 'M8 14.2s4.4-4.2 4.4-7.8a4.4 4.4 0 0 0-8.8 0c0 3.6 4.4 7.8 4.4 7.8zM8 4.8a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2z',
  file: 'M4 1.8h5L12.2 5v9.2H4zM9 1.8V5h3.2',
  phone: 'M5 1.8h6a1 1 0 0 1 1 1v10.4a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V2.8a1 1 0 0 1 1-1zM7.2 12h1.6',
  contact: 'M8 2.6a2.6 2.6 0 1 0 0 5.2 2.6 2.6 0 0 0 0-5.2zM3 13.6a5 5 0 0 1 10 0',
  people: 'M6 3a2.3 2.3 0 1 0 0 4.6A2.3 2.3 0 0 0 6 3zM1.8 13a4.2 4.2 0 0 1 8.4 0M10.4 3.2a2.3 2.3 0 0 1 0 4.2M11.8 9.3A4.2 4.2 0 0 1 14.2 13',
  // How far a message got, see ticks.js.
  sent: 'M2 8.3l3 3 5.8-6.6',
  read: 'M2 8.3l3 3 5.8-6.6M7.8 10.6l.7.7 5.8-6.6',
  failed: 'M8 1.6a6.4 6.4 0 1 0 0 12.8A6.4 6.4 0 0 0 8 1.6zM8 4.8v3.8M8 11v.2',
  // What can be done with a chat, see places.js.
  settle: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM5.3 8.2l1.9 1.9 3.6-4',
  going: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 4.4V8h2.6',
  front: 'M5.6 3L2.6 6l3 3M2.6 6h6.8a3.8 3.8 0 0 1 0 7.6H6.6',
  snooze: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 4.6V8l2.4 1.5',
  mute: 'M4.3 6.2a3.7 3.7 0 0 1 7.4 0c0 3.5 1.5 4.6 1.5 4.6H2.8s1.5-1.1 1.5-4.6M6.8 13.2a1.4 1.4 0 0 0 2.4 0M2.4 2l11.2 12',
  unmute: 'M4.3 6.2a3.7 3.7 0 0 1 7.4 0c0 3.5 1.5 4.6 1.5 4.6H2.8s1.5-1.1 1.5-4.6M6.8 13.2a1.4 1.4 0 0 0 2.4 0',
  pin: 'M5.7 1.8h4.6l-.6 4.3 2.5 2.7H3.8l2.5-2.7zM8 8.8v5.4',
  move: 'M2.6 5h9.6M9.6 2.4L12.2 5 9.6 7.6M13.4 11H3.8M6.4 8.4L3.8 11l2.6 2.6',
  agents: 'M4 5.4h8a1.4 1.4 0 0 1 1.4 1.4v4.6a1.4 1.4 0 0 1-1.4 1.4H4a1.4 1.4 0 0 1-1.4-1.4V6.8A1.4 1.4 0 0 1 4 5.4zM8 5.4V2.8M6 8.6v.8M10 8.6v.8',
  lock: 'M4.6 7.2h6.8a1 1 0 0 1 1 1v4.4a1 1 0 0 1-1 1H4.6a1 1 0 0 1-1-1V8.2a1 1 0 0 1 1-1zM5.6 7.2V4.8a2.4 2.4 0 0 1 4.8 0v2.4M8 9.8v1.4',
  unlock: 'M4.6 7.2h6.8a1 1 0 0 1 1 1v4.4a1 1 0 0 1-1 1H4.6a1 1 0 0 1-1-1V8.2a1 1 0 0 1 1-1zM5.6 7.2V4.4a2.4 2.4 0 0 1 4.6-1M8 9.8v1.4',
  kept: 'M4 5.4h8a1.4 1.4 0 0 1 1.4 1.4v4.6a1.4 1.4 0 0 1-1.4 1.4H4a1.4 1.4 0 0 1-1.4-1.4V6.8A1.4 1.4 0 0 1 4 5.4zM8 5.4V2.8M5.4 8.6v.8M10.8 8.6v.8M2.4 2l11.2 12',
  dots: 'M3.4 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2zM8 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2zM12.6 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2z',
  filter: 'M2.4 4.4h11.2M4.6 8h6.8M6.6 11.6h2.8',
  search: 'M7 2.4a4.6 4.6 0 1 0 0 9.2 4.6 4.6 0 0 0 0-9.2zM10.4 10.4l3.4 3.4',
  sidebar: 'M3 2.8h10a1.2 1.2 0 0 1 1.2 1.2v8a1.2 1.2 0 0 1-1.2 1.2H3A1.2 1.2 0 0 1 1.8 12V4A1.2 1.2 0 0 1 3 2.8zM6.2 2.8v10.4',
  settings: 'M6.5 3.4L6.7 1.5L9.3 1.5L9.5 3.4A4.8 4.8 0 0 1 11.2 4.4L13 3.7L14.2 5.9L12.7 7A4.8 4.8 0 0 1 12.7 9L14.2 10.1L13 12.3L11.2 11.6A4.8 4.8 0 0 1 9.5 12.6L9.3 14.5L6.7 14.5L6.5 12.6A4.8 4.8 0 0 1 4.8 11.6L3 12.3L1.8 10.1L3.3 9A4.8 4.8 0 0 1 3.3 7L1.8 5.9L3 3.7L4.8 4.4A4.8 4.8 0 0 1 6.5 3.4zM8 5.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z',
  unpin: 'M5.7 1.8h4.6l-.6 4.3 2.5 2.7H3.8l2.5-2.7zM8 8.8v5.4M2.4 2l11.2 12',
  close: 'M4 4l8 8M12 4l-8 8',
  attach: 'M13.4 7.3l-5.6 5.6a3.4 3.4 0 0 1-4.8-4.8l5.8-5.8a2.3 2.3 0 0 1 3.2 3.2l-5.8 5.8a1.1 1.1 0 0 1-1.6-1.6l5.2-5.2',
  reply: 'M6.6 3.2L2.4 7l4.2 3.8V8.6c3.6 0 5.8 1.1 7 3.8 0-4.4-2.6-7-7-7z',
  forward: 'M9.4 3.2L13.6 7l-4.2 3.8V8.6c-3.6 0-5.8 1.1-7 3.8 0-4.4 2.6-7 7-7z',
  react: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM5.2 9.3a3.1 3.1 0 0 0 5.6 0M6 6v.7M10 6v.7',
  more: 'M8 3.2v9.6M3.2 8h9.6',
  copy: 'M6 5.6h6.4a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6.6a1 1 0 0 1 1-1zM3.6 10.6H3.4a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1h6.4a1 1 0 0 1 1 1v.2',
  copied: 'M3.2 8.6l3.1 3.1 6.5-7',
  link: 'M6.6 9.4a2.6 2.6 0 0 0 3.8.2l2.3-2.3a2.6 2.6 0 0 0-3.7-3.7L8 4.6M9.4 6.6a2.6 2.6 0 0 0-3.8-.2L3.3 8.7A2.6 2.6 0 0 0 7 12.4l1-1',
  text: 'M2.2 5V3.2a1 1 0 0 1 1-1H5M11 2.2h1.8a1 1 0 0 1 1 1V5M13.8 11v1.8a1 1 0 0 1-1 1H11M5 13.8H3.2a1 1 0 0 1-1-1V11M5 5.8h6M5 8h6M5 10.2h3.4',
  save: 'M8 2.4v7.4M4.9 6.9L8 10l3.1-3.1M2.8 13.2h10.4',
  play: 'M5.4 3.4v9.2L12.8 8z',
  pause: 'M5.4 3.6v8.8M10.6 3.6v8.8',
  previous: 'M9.8 3.4L5.2 8l4.6 4.6',
  next: 'M6.2 3.4L10.8 8l-4.6 4.6',
  down: 'M3.4 6.2L8 10.8l4.6-4.6',
};
function drawing(kind) {
  if (!DRAWINGS[kind]) return null;
  const make = (tag, attrs) => {
    const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    return e;
  };
  const svg = make('svg', { viewBox: '0 0 16 16', class: 'kind', 'data-kind': kind, 'aria-hidden': 'true' });
  svg.append(make('path', { d: DRAWINGS[kind] }));
  return svg;
}

// "Renate" for "Renate Muster"; a number or "Dr. Muster" stays whole.
function firstName(name) {
  const first = (name || '').trim().split(/\s+/)[0];
  return /^\p{L}/u.test(first) && first.length > 1 && !first.endsWith('.') ? first : name;
}

function when(iso) {
  if (!iso || !canBe(iso)) return '';
  const d = new Date(iso), now = new Date();
  if (d.toDateString() === now.toDateString()) return dated(d, CLOCK);
  if (now - d < 6 * 864e5) return dated(d, { weekday: 'short' });
  return dated(d, { day: 'numeric', month: 'short' });
}

// --- around the list ---------------------------------------------------------

function renderSide() {
  const s = state.status || { networks: [] };
  const toReview = s.to_review || 0;
  const on = filters(), drawn = on.map((f) => f.text).join('\n');
  $('q').placeholder = locks.isOpen() ? 'Search locked chats' : !on.length ? 'Search all chats' : state.space ? `Search in ${spaceName(state.space)}` : 'Search in these chats';
  $('filter').setAttribute('aria-pressed', String(!!on.length));
  if ($('filters').dataset.on !== drawn) {
    $('filters').dataset.on = drawn;
    $('filters').replaceChildren(...on.map(chip));
  }
  $('review').replaceChildren(...(toReview && state.view !== 'review' ? [el('button', { type: 'button', class: 'group', onclick: () => setFilter({ space: null, network: null, view: 'review' }) },
    el('span', { text: 'Check sorting' }), el('span', { class: 'count', text: toReview }))] : []));
  // A login that has ended means messages are missing, so it says so itself.
  const ended = Object.keys(state.accounts).filter((n) => state.accounts[n].connected === false && state.accounts[n].login_ended);
  $('ended').replaceChildren(...ended.map((n) => el('div', { class: 'notice' }, logo(n, true), el('span', { text: words('logged-out', { net: netName(n) }) }), el('button', { type: 'button', class: 'btn', text: 'Connect', disabled: connecting.has(n), onclick: () => connect(n) }))));
  // While all is well, there is nothing to say about how messages get here.
  const last = stoppedAt(s.last_sync), stopped = last ? words('stopped', { when: dayAndTime(last) }).text : '';
  settingsPage.drawNotices(s.notices || []);
  // Only when it changes, so VoiceOver reads it once.
  if ($('stopped').textContent !== stopped) $('stopped').replaceChildren(...(stopped ? [el('div', { class: 'notice bad', text: stopped })] : []));
  $('loading').textContent = s.networks.some((n) => n.chats_still_loading_history) ? words('loading-older') : '';
}

// "at 11:23", "on 28 December at 11:23"
function dayAndTime(iso) {
  const d = new Date(iso);
  return (d.toDateString() === new Date().toDateString() ? '' : `on ${dated(d, { day: 'numeric', month: 'long' })} `) + `at ${dated(d, CLOCK)}`;
}

// The indexer looks for news every half minute and writes down that it did,
// also when there was none. When its last look stays minutes old, nothing
// arrives any more. Right after sleep it is old too, for a moment: so the window
// has to see it for a minute, on a clock that stands still while the Mac sleeps.
let stale = null;
function stoppedAt(last) {
  if (!last || Date.now() - new Date(last) < 3 * 60e3) stale = null;
  else if (stale?.last !== last) stale = { last, since: performance.now() };
  return stale && performance.now() - stale.since > 60e3 ? last : null;
}

// --- the filter ------------------------------------------------------------------

// The list has all chats until you say otherwise. A space, a network and a view
// go together, and a search looks only there too.
function setFilter(part) {
  if (locks.isOpen() && part.view !== 'locked') locks.left({ view: 'all', ...part });
  if (state.view === 'review') state.view = 'all';
  Object.assign(state, part);
  state.review.clear();
  return refresh();
}
const showAll = () => setFilter({ space: null, network: null, view: 'all' });

// What is on, each with how to take it off.
const filters = () => [
  state.space && { text: spaceName(state.space), off: { space: null } },
  state.network && { text: netName(state.network), network: state.network, off: { network: null } },
  state.view !== 'all' && !locks.isOpen() && { text: VIEWS.find(([id]) => id === state.view)?.[1] || 'Check sorting', off: { view: 'all' } },
].filter(Boolean);
const chip = (f) => el('span', { class: 'chip' }, f.network && logo(f.network, true), el('span', { text: f.text }),
  el('button', { type: 'button', 'aria-label': `Without ${f.text}`, title: `Without ${f.text}`, onclick: (e) => {
    if (document.activeElement === e.currentTarget) $('filter').focus(); // it goes away
    setFilter(f.off);
  } }, drawing('close')));

// Stays open, so that things can be put together: after a click it is drawn
// anew, and the keyboard is back at the line `at`.
function filterMenu(at) {
  const line = (what, id, off = null) => ({ id: `${what} ${id}`, on: state[what] === id, run: () => { setFilter({ [what]: state[what] === id ? off : id }); filterMenu(`${what} ${id}`); } });
  const networks = (state.status?.networks || []).map((n) => ({ ...line('network', n.network), name: netName(n.network), network: n.network }));
  menu($('filter'), 'Filter', [
    { id: 'all', text: 'All chats', key: COMMANDS.all.key, on: !filters().length && !locks.isOpen(), run: () => { showAll(); filterMenu('all'); } },
    null,
    ...spaces().map(({ id, name, unread }, i) => ({ ...line('space', id), text: name, hint: unread && `${unread} new`, key: COMMANDS[`space-${i + 1}`]?.key, about: 'Right click: rename or delete it', more: (e) => spaceMenu(id, e) })),
    { text: 'New space…', sign: 'more', run: () => newSpace($('filter')) },
    null,
    ...(networks.length > 1 ? [el('div', { class: 'logos', role: 'group', 'aria-label': 'Network' }, networks.map((n) => el('button', { type: 'button', role: 'menuitemradio', 'data-id': n.id, 'aria-checked': String(n.on), 'aria-label': n.name, title: n.name, onclick: () => { closeMenu(); n.run(); } }, logo(n.network, true)))), null] : []),
    ...VIEWS.map(([id, text]) => ({ ...line('view', id, 'all'), text, key: COMMANDS[id === 'reply' ? 'toreply' : id].key })),
  ], $('filter'));
  [...document.querySelectorAll('.menu [data-id]')].find((b) => b.dataset.id === at)?.focus();
}

// --- spaces ------------------------------------------------------------------------

function askName(at, title, value, word, done) {
  const input = el('input', { type: 'text', placeholder: 'Name', 'aria-label': 'Name of the space', value, maxlength: 30, autocomplete: 'off', spellcheck: 'false' });
  menu(at, title, [el('form', { onsubmit: (e) => {
    e.preventDefault();
    if (!input.value.trim()) return;
    closeMenu();
    done(input.value.trim());
  } }, input, el('button', { type: 'submit', class: 'btn' }, word, kbd('↩', 'fill')))]);
  input.select();
}

// For a chat, which goes there at once, or to look into. A name that is there
// already means that one.
const newSpace = (at, c) => askName(at, 'New space', '', 'Create', async (name) => {
  let space = spaces().find((s) => s.name.toLowerCase() === name.toLowerCase());
  if (!space) {
    try { space = await invoke('add_space', { name }); } catch (e) { notice(e, true); return; }
    state.status?.workspaces.push(space);
  }
  if (c) moveTo(c, space.id); else setFilter({ space: space.id });
});

// A right click on a space in the filter. Chats nobody has sorted are in
// Private, so that one stays.
function spaceMenu(id, e) {
  e.preventDefault();
  const at = spot(e), name = spaceName(id);
  menu(at, name, [
    { text: 'Rename…', run: () => askName(at, `Rename ${name}`, name, 'Rename', async (to) => {
      const shown = state.space === id;
      let now;
      try { now = await invoke('rename_space', { id, name: to }); } catch (err) { notice(err, true); return; }
      // The window may have heard of it before this answer came: then it has
      // the new name, and no filter for the old one.
      const before = spaces().find((s) => s.id === id);
      if (before) Object.assign(before, now);
      if (shown && (state.space === id || !state.space)) state.space = now.id;
      state.review.clear();
      refresh();
    }) },
    ...(id === 'private' ? [] : [{ text: 'Delete space', hint: `Chats go to ${spaceName('private')}`, run: async () => {
      const gone = (on) => invoke('delete_space', { id, on });
      try { await gone(true); } catch (err) { notice(err, true); return; }
      toast(words('did-delete-space', { space: name }), () => gone(false));
      state.review.clear();
      refresh();
    } }]),
  ]);
}

// A window opens, where you see all there is to do. That it was closed, or worked, needs no word.
const connecting = new Set();
async function connect(n) {
  connecting.add(n);
  renderSide();
  const failed = await loggedIn(n);
  connecting.delete(n);
  if (failed) notice(why(failed, 'connect-failed', { net: netName(n) }), true);
  refreshAccounts();
  refresh();
}
// Null if it worked or was called off; else why not.
const loggedIn = (n) => invoke('connect', { bridge: n }).then((r) => (r.ok || r.closed ? null : r.message || 'no reason given'), String);

// What failed, or one of words.js (or several); no other text shows. Nothing at all if nobody has to know.
function notice(what, bad, more) {
  const all = [what].flat().map((w) => why(w)).filter((w) => w.text);
  if (!all.length) return;
  $('notice').replaceChildren(el('div', { class: bad ? 'notice bad' : 'notice', role: 'status' }, el('span', { text: all.join(' '), title: all.find((w) => w.title)?.title }), more || null,
    el('button', { class: 'act', type: 'button', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: () => $('notice').replaceChildren() }, drawing('close'))));
}

// --- chat list --------------------------------------------------------------

// `anywhere`: outside the groups (a search), a row says where its chat is.
function chatRow(c, anywhere) {
  const last = c.last_message || {};
  const text = last.deleted ? 'Message deleted' : String((last.kind === 'notice' && fromBridge(last.text)) || last.text || '');
  // In a group, who wrote it; the notices of a bridge have no author. A tick says that it was you.
  const unsent = c.unsent || (last.got === 'failed' && 'Not sent: '), tick = ticks.goesIn(c);
  const from = unsent ? unsent : tick ? '' : last.kind === 'notice' || !text ? '' : last.from === 'me' ? 'You: ' : c.kind === 'group' && last.from ? firstName(last.from) + ': ' : '';
  const away = anywhere && { snoozed: 'snooze', muted: 'mute', settled: 'settle' }[c.state];
  const unread = c.unread && c.state !== 'muted', typed = !anywhere && typing.line(c);
  return ticks.inRow(el('div', { class: 'row' + (unread ? ' unread' : ''), 'aria-current': state.chat === c.chat_id, 'data-id': c.chat_id, 'data-state': c.state || 'active', oncontextmenu: (e) => chatMenu(c, e) },
    el('button', { class: 'main', type: 'button', onclick: () => openChat(c.chat_id) },
      el('div', { class: 'portrait' }, face('row ' + c.chat_id, c.title, c.picture), logo(c.network)),
      el('div', { class: 'body' },
        el('div', { class: 'top' }, el('span', { class: 'name', title: c.title, text: c.title }),
          c.woke_at ? el('span', { class: 'tag', text: 'Snooze over' }) : null,
          !state.space && c.workspace !== 'private' ? el('span', { class: 'tag', text: spaceName(c.workspace) }) : null,
          away || c.state === 'pinned' ? drawing(away || 'pin') : null,
          el('span', { class: 'time', text: c.snoozed_until ? until(c.snoozed_until, true) : when(c.woke_at || c.last_activity) })),
        el('div', { class: 'prev' }, ...(typed ? [el('span', { class: 'typed', text: typed })] : [tick ? el('span', { class: 'ticks' }) : from ? el('span', { class: unsent ? 'from bad' : 'from', text: from }) : null, drawing(last.kind), el('span', { class: 'text', text })]),
          unread ? el('span', { class: 'fresh' }, el('span', { class: 'eye' }), `${c.unread} new`) : null))),
    rowActs(c)), c);
}

// What the row of a chat was, if nothing on it is another.
function rowOf(c) {
  const id = 'row ' + c.chat_id, on = String(state.chat === c.chat_id);
  const row = chatRows.get(id, [signOf(c), when(c.woke_at || c.last_activity), state.space, spaceName(c.workspace), faceFailed(id), typing.line(c)].join(), () => chatRow(c));
  if (row.getAttribute('aria-current') !== on) row.setAttribute('aria-current', on);
  return ticks.inRow(row, c);
}
const chatRows = new Drawn();

// --- what an agent sorted -----------------------------------------------------

// Chats an agent didn't leave in Private, or wasn't sure about. What you decide
// here stays in the list, ticked, until you leave it: a slip is easy to undo.
function reviewRow(c) {
  return el('div', { class: 'row check' + (c.decided ? ' decided' : ''), 'aria-current': state.chat === c.chat_id, 'data-id': c.chat_id },
    el('button', { class: 'open', type: 'button', title: 'Open this chat', onclick: () => openChat(c.chat_id) },
      el('div', { class: 'top' }, el('span', { class: 'name', text: c.title }), c.decided ? drawing('settle') : null,
        el('span', { class: 'net' }, logo(c.network, true), el('span', { class: 'time', text: netName(c.network) }))),
      el('div', { class: 'why', text: (c.sorted_by_agent || {}).reason || '' })),
    el('button', { type: 'button', class: 'btn where', 'aria-label': `${c.title} is in ${spaceName(c.workspace)}`, text: spaceName(c.workspace), ...opens((e) => moveMenu(c, e.currentTarget)) }));
}

function renderReview() {
  const rows = [...state.review.values()];
  const open = rows.filter((c) => !c.decided);
  chatRows.put($('chats'), [
    el('div', { class: 'checkhead' },
      el('div', { text: words(open.length ? 'check-these' : 'all-checked') }),
      open.length ? el('button', { class: 'btn', 'aria-keyshortcuts': 'Meta+Enter', onclick: async () => {
        try { await invoke('confirm_workspaces', { chatIds: open.map((c) => c.chat_id) }); } catch (e) { notice(e, true); return; }
        state.review.clear();
        refresh();
      } }, open.length === 1 ? 'This one is right' : `All ${open.length} are right`, kbd('⌘↩')) : null),
    ...rows.map(reviewRow)]);
}

// «…» marks a search hit in the snippet; built as text nodes and <mark>s.
function snippet(text) {
  const out = el('span', { class: 'hit' });
  text.split(/(«[^»]*»)/).forEach((part) => {
    out.append(part.startsWith('«') ? el('mark', { text: part.slice(1, -1) }) : document.createTextNode(part));
  });
  return out;
}

function hitRow(h) {
  return el('div', { class: 'row' }, el('button', { class: 'main', type: 'button', onclick: () => openChat(h.chat_id, h.message_id, h.in_picture && foundBy(h.text)) },
    el('div', { class: 'portrait' }, face('hit ' + h.message_id, h.chat, h.picture), logo(h.network)),
    el('div', { class: 'body' },
      el('div', { class: 'top' }, el('span', { class: 'name', text: h.chat }), el('span', { class: 'time', text: when(h.at) })),
      el('div', { class: 'prev' },
        el('span', { class: 'text' }, document.createTextNode((h.from === 'me' ? 'You' : h.from) + ': '), h.in_picture ? drawing('image') : null, snippet(h.text))))));
}

async function renderList() {
  const { query, view, network, space: workspace } = state;
  // Something else is asked for by now, or rows are being dragged over.
  const late = () => state.dragging || query !== state.query || view !== state.view || network !== state.network || workspace !== state.space;
  try {
    if (query) {
      // Chats by name first, then messages that hold the words.
      const [chats, hits] = await Promise.all([
        invoke('list_chats', { view, network, query, workspace }),
        invoke('search', { query, view, network, workspace }).catch(() => []),
      ]);
      if (late()) return;
      const part = (title, rows) => rows.length ? [el('div', { class: 'part', text: title }), ...rows] : [];
      const all = [...part('Chats', chats.map((c) => chatRow(c, true))), ...part('Messages', hits.map(hitRow))];
      chatRows.put($('chats'), [...locks.top(), ...(all.length ? all : [filters().length ? el('div', { class: 'empty' }, words('nothing-found-here'), showsAll('Search all chats')) : el('div', { class: 'empty', text: words('nothing-found') })])]);
    } else if (view === 'review') {
      const chats = await invoke('list_chats', { view: 'review', network: null, query: null, workspace: null });
      const now = new Set(chats.map((c) => c.chat_id));
      // What you have decided stays, but not if that chat was locked meanwhile.
      const shut = await Promise.all([...state.review.values()].filter((c) => c.decided && !now.has(c.chat_id)).map((c) => invoke('chat', { chatId: c.chat_id }).then((x) => x.shut && c.chat_id, () => null)));
      if (late()) return;
      for (const [id, c] of state.review) if (!now.has(id) && (!c.decided || shut.includes(id))) state.review.delete(id);
      for (const c of chats) state.review.set(c.chat_id, c);
      renderReview();
    } else {
      const chats = await calmly(() => invoke('list_chats', { view, network, query: null, workspace }));
      if (late()) return;
      if (view === 'locked' && !chats.length) { showAll(); return; }
      state.chats = chats;
      if (view === 'all' && !filters().length) forward.knows(chats);
      drawList();
    }
  } catch (e) {
    if (late()) return;
    state.chats = null;
    chatRows.put($('chats'), [failedHere(e, 'list-failed')]);
  }
}
// In place of what can't be read.
const failedHere = (e, id) => { const text = why(e, id); return el('div', { class: 'error', text, title: text.title }); };
const showsAll = (text) => el('button', { type: 'button', class: 'btn', onclick: showAll }, text, kbd(COMMANDS.all.key));

// The chats as they were read last, with what you sent since.
function drawList() {
  const { chats, query, view, network, space } = state;
  if (!chats || query || view === 'review' || state.dragging) return;
  const none = () => (filters().length ? el('div', { class: 'empty' }, words(space && !network && view === 'all' ? 'empty-space' : 'no-chats-here'), showsAll('Show all chats'))
    : el('div', { class: 'empty' }, words('no-chats'), el('button', { type: 'button', class: 'btn', text: 'Connect an account', onclick: () => settingsPage.open() })));
  aimed.keep(() => chatRows.put($('chats'), [...locks.top(), ...(chats.length ? grouped(listWithSent(chats)) : locks.any() && !filters().length ? [] : [none()])]));
}

// --- one chat -------------------------------------------------------------

const mediaUrl = (m) => 'media://localhost/' + encodeURIComponent(m.out ? `attached/${m.out.file.id}/large` : m.id);

function saveButton(m, cls, label, key) {
  return el('button', { class: cls, 'data-key': key, 'aria-keyshortcuts': key && spoken(key), title: 'Save to Downloads and show in the Finder', onclick: async (e) => {
    const b = e.currentTarget;
    b.disabled = true;
    try { await invoke('save_attachment', { messageId: m.id }); } catch (err) { b.after(el('div', { class: 'att', text: why(err) })); }
    b.disabled = false;
  } }, label, key && kbd(key));
}

// Sounds that were started: a redraw puts the same player back, so it goes on.
const players = new Map();
function player(m, file) {
  if (players.has(m.id) || m.out?.box) return players.get(m.id) || m.out.box;
  const box = sound({ src: mediaUrl(m), label: isVoice(m) ? 'Voice message' : m.attachment.name, failed: () => { players.delete(m.id); box.replaceWith(file()); stay(); } });
  box.audio.addEventListener('play', () => players.set(m.id, box));
  if (m.out) m.out.box = box;
  return box;
}

// The chat stays at the bottom while its pictures and sounds load, or don't.
function stay() {
  const box = $('msgs');
  if (box && (state.stick || state.fresh)) toEnd(box);
  polls.drawn();
}
// And where it was, when something at its upper edge gets another height.
function inPlace(e, change) {
  const box = $('msgs'), bubble = e.closest('.msg'), was = bubble?.getBoundingClientRect();
  change();
  if (was && was.top < box.getBoundingClientRect().top) box.scrollTop += bubble.getBoundingClientRect().bottom - was.bottom;
  stay();
}

const typeOf = (m) => (m.attachment?.type || '').split(';')[0].trim();
const playable = (m) => SOUNDS.includes(typeOf(m));
const isFilm = (m) => FILMS.includes(typeOf(m));

// Pictures and videos show and sounds play in the chat; anything else is saved
// to Downloads and shown in the Finder, never opened from here.
function attachment(m) {
  const file = () => fileRow(m);
  if (playable(m)) return player(m, file);
  if (unplayable(m) || !(isFilm(m) || PICTURES.includes(typeOf(m)))) return file();
  if (m.kind === 'sticker') return sticker(m, file);
  const what = look(m);
  if (!what.matches('.film, video')) what.className = 'pic';
  const open = el('button', { class: 'enlarge', type: 'button', 'aria-label': isFilm(m) ? 'Play the video' : 'Show the picture large', onclick: () => { if (canOpen(m)) viewer.open(m.id); } }, what);
  const b = () => open.closest('.msg');
  what.addEventListener('error', () => { failed.set(m.id, Date.now()); looks.delete(m.id); if (!open.isConnected) return; pictures.delete(m.id); inPlace(open, () => { notPictured(b()); open.replaceWith(file()); }); });
  const there = () => {
    if (!open.isConnected || !open.contains(what)) return;
    const room = roomOf(m, what);
    if (!hasRoom(b(), room)) inPlace(open, () => giveRoom(b(), room));
  };
  for (const e of ['load', 'loadedmetadata']) what.addEventListener(e, there);
  return open;
}

// What the viewer shows; a video only once it is sent.
const canOpen = (m) => !m.out || (m.kind === 'image' && !!m.out.file.ready && !!m.out.file.id);
const isPicture = (m) => !!m.attachment && !m.deleted && !isContact(m) && m.kind !== 'sticker' && !playable(m) && !unplayable(m) && (isFilm(m) || PICTURES.includes(typeOf(m)));
const shows = (m) => isPicture(m) && canOpen(m);

function quote(q) {
  const text = q.deleted ? 'Message deleted' : q.text;
  const from = q.from === 'me' ? 'You' : q.from || '';
  return el('button', { type: 'button', class: 'quote', title: 'Show the message', onclick: () => goTo(q.id) }, from + (text ? ': ' : ''), text ? drawing(q.kind) : null, text || (from ? '' : 'A message that isn’t here'));
}

// The bubble itself: whose it is, and what it answers.
// `goesOn`: right after another one from the same person, whose name and face
// stand there. `named`: more people than one write here, so it says who.
function frame(m, goesOn, named, answers) {
  const me = m.from === 'me';
  const b = el('div', { class: 'msg ' + (me ? 'me' : 'them') + (goesOn ? ' again' : ''), id: 'm-' + m.id, role: 'group', 'aria-label': me ? 'You' : m.from });
  if (!me && !goesOn && named) b.append(face('msg ' + m.id, m.from, m.picture || (state.isGroup ? null : state.info.picture)), el('div', { class: 'who', text: m.from }));
  if (answers) b.append(quote(answers));
  return b;
}
// What is on its way for longer than a moment has a clock: beside it, where the ticks come
// (ticks.js), or if the chat has none, in the same room as the time.
function timeOf(m) {
  const text = dated(new Date(m.at), CLOCK) + (m.edited ? ', edited' : '');
  if (!m.out || state.info?.ticks || !isSlow(m.out)) return el('span', { class: 'meta', text });
  return el('span', { class: 'meta going', role: 'img', 'aria-label': 'On its way', title: 'On its way' }, el('span', { text }), drawing('going'));
}

// `all`: things that aren't here and take one line together.
function bubble(m, goesOn, named, all = [m]) {
  const b = frame(m, goesOn, named, m.reply_to), [on, text] = saidOf(m);
  if (m.kind === 'notice' && fromBridge(m.text)) b.title = fromBridge(m.text).title;
  if (on) b.append(passedOnLine());
  if (isPicture(m)) {
    b.append(withSign(m, attachment(m)));
    return answerable(pictured(b, roomOf(m, look(m)), text ? [el('span', { class: 'words' }, links.into(text))] : [], reacts(m), timeOf(m)), m);
  }
  if (absent(m)) { b.classList.add('absent'); b.append(absentLine(all)); }
  if (m.deleted) b.append(el('span', { class: 'att', text: 'Message deleted' }));
  if (playable(m) && !isVoice(m)) b.append(el('div', { class: 'title', text: m.attachment.name }));
  if (m.out && (m.out.waits || onlyFiles(m.out))) b.append(filesComing(m.out));
  if (isContact(m) && !m.out) b.append(...contact(m));
  else if (m.attachment) b.append(withSign(m, attachment(m)));
  if (m.poll) {
    b.classList.add('polled');
    b.append(...polls.parts(m), reacts(m));
    return answerable(b, m);
  }
  const card = m.link && !m.attachment && text && preview(m, text);
  if (card) { b.classList.add('linked'); b.append(card); }
  if (m.place) b.append(...locations.parts(m));
  else if (text && m.transcript) b.append(transcript(m));
  else if (text) b.append(...(m.attachment || absent(m) ? [el('div', {}, links.into(text))] : links.into(text)));
  const unheard = { pending: 'Transcribing…', failed: 'No transcript' }[m.transcript];
  if (unheard) b.append(el('div', { class: 'att', text: unheard }));
  b.append(reacts(m), timeOf(m));
  return answerable(b, m);
}

// The first message you haven't seen: the line "New" stands above it as long
// as the chat stays open.
function firstNew(msgs, unread) {
  if (!unread) return null;
  const theirs = msgs.filter((m) => m.from !== 'me'), drawn = new Set(refused.drawn(msgs));
  return theirs.slice(Math.max(0, theirs.length - unread)).find((m) => drawn.has(m))?.id;
}

// Who a chat is with, if only one person writes in it: they need no name and no
// face there. What the network itself says (a notice) always has its name.
function onlyWriter(msgs) {
  const all = new Set(msgs.filter((m) => m.from !== 'me' && m.kind !== 'notice').map((m) => m.from));
  return !state.isGroup && all.size === 1 ? [...all][0] : null;
}

// `end` is where the last thing in the chat begins, and what stood before it: from
// there on it can be drawn without looking at the rest. `calm` is the last such place
// with nothing in it or above it that you sent and the index doesn't have yet.
const START = { i: 0, day: '', before: null, at: 0 };
let end = null, calm = null;
function withDays(msgs, from = START) {
  let { i, day, before, at } = from, still = from !== end || from === calm;
  const out = [], only = onlyWriter(state.messages);
  const line = (key, make) => out.push(bubbles.get(key, '', make));
  for (const parts of gatheredAbsent(gathered(i ? msgs.slice(i) : msgs))) {
    const [m] = parts, first = out.length;
    end = { of: refused.drawn(state.messages), i, day, before, at };
    if (still &&= !parts.some((p) => p.out)) calm = end;
    const d = dated(sentAt(m), { weekday: 'long', day: 'numeric', month: 'long' });
    // What wasn't sent days ago stands at the end all the same.
    if (d !== day && !(m.out && sentAt(m) < at)) { line(`day ${d} ${m.id}`, () => el('div', { class: 'day', text: d })); day = d; before = null; }
    if (parts.some((p) => p.id === state.newFrom)) { line('new', () => el('div', { class: 'new', role: 'separator' }, el('span', { text: 'New' }))); before = null; }
    const who = writer(m), goesOn = before === who, named = m.from !== only;
    const whose = named && !goesOn && m.from !== 'me' && [state.isGroup || state.info.picture, faceFailed('msg ' + m.id)];
    // A place may have a map now, or be somebody's no longer.
    const sign = m.place ? null : [parts.map(signOf), goesOn, named, whose, !!reactable(m), parts.some(unplayable)].join();
    const b = bubbles.get(m.id, sign, () => drawnWith(parts.length > 1 && !absent(m) ? album(parts, goesOn, named) : bubble(m, goesOn, named, parts)));
    checkReactions(b);
    if (m.from === 'me') ticks.check(b, parts, state.isGroup);
    out.push(b);
    if (m.poll) polls.check(m, b);
    const below = parts.some((p) => p.out) ? belowSent(parts) : refused.below(parts);
    if (below) line(`below ${parts.map((p) => p.id)} ${m.stands} ${below.textContent}`, () => below); // its buttons are about these
    for (const p of parts) { pictures.delete(p.id); if (shows(p)) pictures.set(p.id, p); }
    end.node = out[first];
    [before, at, i] = [who, Math.max(at, sentAt(parts.at(-1))), i + parts.length];
  }
  return out;
}

// The open chat's messages that are loaded (state.messages), with what you sent
// since, and a button for more of them.
const bubbles = new Drawn();
function drawMessages() {
  pictures.clear();
  end = calm = null;
  $('msgs').classList.toggle('faces', !onlyWriter(state.messages));
  const more = state.more && bubbles.get('more', '', () => el('div', { class: 'more' }, el('button', { class: 'btn', type: 'button', text: 'Older messages', onclick: loadOlder })));
  bubbles.put($('rows'), [...(more ? [more] : []), ...withDays(withSent(refused.drawn(state.messages, true))), ...typing.dots()]);
  textCard.follow();
  frameQuoted();
  polls.drawn();
  drawNear();
}
// Only the end of it, for ↩: a long chat takes no longer than a short one. From `calm` on
// it is all that you sent, for when one of those is another now.
function drawSent(from = end) {
  const there = refused.drawn(state.messages), all = withSent(there), first = all.findIndex((m) => m.out);
  if (from?.of !== there || from.node.parentNode !== $('rows') || (from === calm && first >= 0 && first <= from.i)) { drawMessages(); return; }
  if (from === calm) for (const [id, m] of pictures) if (m.out) pictures.delete(id);
  bubbles.put($('rows'), [...withDays(all, from), ...typing.dots()], from.node);
  polls.drawn();
  drawNear();
}

// Nothing is open, and nothing of what was is kept.
function closeChat() {
  glide.land();
  textCard.close();
  stopRecording();
  for (const box of players.values()) box.audio.pause();
  for (const all of [bubbles, looks, pictures, players, near]) all.clear();
  end = calm = null;
  Object.assign(state, { chat: null, shown: null, info: null, messages: null, more: false });
  menuFor(null);
  if (!settingsPage.isOpen()) $('chat').replaceChildren(grip(), el('div', { class: 'empty', text: words('pick') }));
}

const grip = () => el('div', { class: 'grip', 'data-tauri-drag-region': true });

// `focus`: the message to go to; `words`: found in the picture, whose text then shows.
async function openChat(id, focus, words) {
  closeMenu(); // it was about the chat before
  textCard.close();
  settingsPage.close(id);
  state.chat = id;
  let data;
  try {
    data = await invoke('read_chat', { chatId: id, before: null });
    if (state.chat !== id) return; // you have gone on to another one, which may be there already
  } catch (e) {
    if (state.chat !== id) return;
    state.shown = null;
    $('chat').replaceChildren(grip(), failedHere(e, 'chat-failed'));
    stopRecording();
    return;
  }
  if (settingsPage.isOpen()) return; // opened meanwhile
  const c = data.chat;
  if (c.locked && !locks.isOpen()) { state.chat = state.shown; return; } // the folder was shut meanwhile
  state.isGroup = c.kind === 'group';
  if (state.shown !== id || c.unread) state.newFrom = firstNew(data.messages, c.unread);
  if (state.shown !== id) looks.clear();
  state.shown = id;
  areThere(id, data.messages);
  bubbles.clear();
  glide.land();
  const msgs = el('div', { class: 'msgs', id: 'msgs' }, el('div', { class: 'cut' }, el('div', { class: 'rows', id: 'rows' })));
  $('chat').replaceChildren(
    el('header', { 'data-tauri-drag-region': 'deep', oncontextmenu: (e) => chatMenu(state.info, e) },
      el('div', { class: 'crumb' }, logo(c.network), el('span', { class: 'on', text: netName(c.network) }), el('span', { class: 'slash', text: '/', 'aria-hidden': 'true' }),
        el('span', { class: 'named' }, el('span', { class: 'title', title: c.title, text: c.title }), el('span', { id: 'now' })), el('span', { id: 'marks' }), c.kind === 'group' && el('button', { type: 'button', id: 'sub', title: `Group info (${COMMANDS.group.key})`, ...opens((e) => groupInfo.open(state.info, e.currentTarget)) })),
      el('button', { type: 'button', id: 'more', class: 'act', 'aria-label': 'More for this chat', title: 'More', ...opens((e) => chatMenu(state.info, e.currentTarget)) }, drawing('dots'))),
    msgs, el('div', { id: 'toend' }), composer(c));
  Object.assign(state, { messages: data.messages, more: data.more_before });
  drawHead(c);
  state.fresh = !focus;
  for (const e of ['wheel', 'pointerdown', 'keydown']) msgs.addEventListener(e, () => { state.fresh = false; }, { passive: true });
  state.stick = false;
  drawMessages();
  drawQuoted();
  drawFiles();
  notAbove(id);
  drawTrouble();
  drawVoice();
  if (!focus) toEnd(msgs);
  state.stick = !focus && msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
  state.behind = false;
  msgs.addEventListener('scroll', () => {
    state.stick = msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
    if (state.stick && state.behind) refreshMessages(); // what came while you read further up
    drawToEnd();
    drawNear();
  });
  drawToEnd();
  const last = data.messages[data.messages.length - 1];
  if (last && c.unread) invoke('mark_read', { chatId: id, eventId: last.id }).catch(() => {});
  for (const r of document.querySelectorAll('.row')) r.setAttribute('aria-current', String(r.dataset.id === id));
  // Write at once, unless a search is being read through.
  if (!focus && document.activeElement !== $('q')) $('reply').focus({ preventScroll: true });
  if (focus) await goTo(focus);
  if (words) showFound(focus, words);
}

// To the last message. A chat just opened with more news than fit in the
// window starts where they start.
function toEnd(msgs) {
  msgs.scrollTop = msgs.scrollHeight;
  const news = state.fresh && msgs.querySelector('.new');
  if (news && news.getBoundingClientRect().top < msgs.getBoundingClientRect().top + 16) news.scrollIntoView({ block: 'start' });
}

// The buttons beside a message are for the mouse. So only what is in sight has them, and as
// much again above and below: with 3,000 messages loaded WebKit would look at every one of
// them for each picture. It comes a moment later, so that nothing you do waits for it.
let near = new Set(), nearing = null;
function drawNear() {
  nearing ??= setTimeout(() => {
    nearing = null;
    const all = $('rows')?.children, now = new Set();
    if (!all?.length) return;
    const { top, bottom, height } = $('msgs').getBoundingClientRect(), at = (i) => all[i].getBoundingClientRect();
    let low = 0, high = all.length - 1;
    while (low < high) { const i = (low + high) >> 1; if (at(i).bottom < top - height) low = i + 1; else high = i; }
    for (let i = low; i < all.length && at(i).top < bottom + height; i++) now.add(all[i]);
    for (const row of near) if (!now.has(row)) row.classList.remove('near');
    for (const row of now) row.classList.add('near');
    near = now;
  }, 50);
}
addEventListener('resize', drawNear);

// While you read further up: the way back, and how much came there meanwhile. It stands
// above the field you write in, which keeps the keyboard. The shape is T3 Code's.
const FAR = 300; // less than that is in sight, more or less
function drawToEnd() {
  const msgs = $('msgs'), box = $('toend');
  if (!box) return;
  const news = state.behind && state.info?.state !== 'muted' ? state.info?.unread || 0 : 0;
  const away = msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight, sign = state.stick || away < (news ? 40 : FAR) ? '' : `at ${news}`;
  if ((box.dataset.sign || '') === sign) return;
  box.dataset.sign = sign;
  box.replaceChildren(...(sign ? [el('button', { type: 'button', class: 'btn', onmousedown: (e) => e.preventDefault(), onclick: () => { const was = glide.from(); state.fresh = false; msgs.scrollTop = msgs.scrollHeight; glide.to(was); $('reply')?.focus({ preventScroll: true }); } },
    drawing('down'), 'To the end', news ? el('span', { class: 'fresh' }, el('span', { class: 'eye' }), `${news} new`) : null)] : []));
}

// New messages while a chat is open: redraw the messages only, so a reply
// being typed stays where it is.
async function refreshMessages() {
  const msgs = $('msgs'), id = state.shown;
  if (!msgs || state.chat !== id) return; // the next chat is on its way, with its own
  const atBottom = () => msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
  const later = () => { state.behind = true; refreshReactions(); };
  if (!atBottom()) return later();
  const from = msgs.scrollTop;
  state.fresh = state.behind = false;
  const data = await calmly(() => invoke('read_chat', { chatId: id, before: null }).catch(() => null));
  if (!data || state.chat !== id || $('msgs') !== msgs) return;
  // You scrolled up meanwhile. That something above grew isn't that.
  if (!atBottom() && (msgs.scrollTop < from || !state.stick)) return later();
  // What arrives while you look elsewhere is new; what you watch arrive isn't.
  if (data.chat.unread && !document.hasFocus()) state.newFrom = firstNew(data.messages, data.chat.unread);
  const was = glide.from();
  areThere(id, data.messages);
  // What was loaded further up stays for now, if nothing is missing in between.
  const first = state.messages.length > data.messages.length ? state.messages.findIndex((m) => m.id === data.messages[0]?.id) : 0;
  if (first > 0) { state.messages = state.messages.slice(0, first).concat(data.messages); refreshReactions(); }
  else Object.assign(state, { messages: data.messages, more: data.more_before });
  drawMessages();
  notAbove(id);
  cutBack();
  msgs.scrollTop = msgs.scrollHeight;
  glide.to(was);
  const last = data.messages[data.messages.length - 1];
  if (last && last.from !== 'me' && last.id !== state.seen && document.hasFocus()) {
    state.seen = last.id; // once, not with every change of the index
    invoke('mark_read', { chatId: id, eventId: last.id }).catch(() => { state.seen = null; });
  }
}

// What is new waits while the mouse button is down: a click on something that was
// drawn anew under it does nothing. Then it is read again, because the click may have
// changed it. No longer than a slow click takes, though: who moves the window or
// opens a menu never lets go here.
const CLICK = 1000;
let pressed = 0, presses = 0;
addEventListener('pointerdown', (e) => { if (!e.button) { pressed = performance.now(); presses++; } }, true);
for (const e of ['pointerup', 'pointercancel']) addEventListener(e, () => { pressed = 0; }, true);
async function calmly(read) {
  for (;;) {
    while (pressed && performance.now() - pressed < CLICK) await new Promise((r) => setTimeout(r, 5));
    const before = presses, data = await read();
    if (presses === before) return data;
  }
}

// Back at the end, what was loaded far above goes again: every message there makes
// each picture a little slower. To let thousands go takes a moment too, so that
// waits until nobody has touched anything for a while.
const ENOUGH = 80; // as many as are read at once
let touched = 0, letting = null;
for (const e of ['keydown', 'pointerdown', 'wheel']) addEventListener(e, () => { touched = performance.now(); }, { capture: true, passive: true });
function cutBack() {
  if (letting || !(state.messages?.length > 2 * ENOUGH)) return;
  letting = setTimeout(() => {
    letting = null;
    if (!$('msgs') || !state.stick) return; // the next message asks again
    if (performance.now() - touched < 3000) { cutBack(); return; }
    Object.assign(state, { messages: state.messages.slice(-ENOUGH), more: true });
    drawMessages();
    stay();
  }, 3000);
}

async function loadOlder() {
  const [first] = state.messages, chat = state.shown;
  if (!first) return;
  const data = await invoke('read_chat', { chatId: chat, before: new Date(first.at).getTime() });
  if (here() !== chat) return;
  Object.assign(state, { messages: data.messages.concat(state.messages), more: data.more_before });
  const msgs = $('msgs');
  const h = msgs.scrollHeight;
  drawMessages();
  msgs.scrollTop = msgs.scrollHeight - h;
}

// --- wiring ----------------------------------------------------------------

document.querySelector('.search').prepend(drawing('search'));
for (const [id, sign, on] of [['sidebar', 'sidebar', { onclick: COMMANDS.sidebar.run }], ['filter', 'filter', opens(() => filterMenu())]]) {
  const key = COMMANDS[id]?.key;
  $(id).append(drawing(sign), ...(key ? [kbd(key, 'hold')] : []));
  for (const [k, v] of Object.entries(on)) if (k.startsWith('on')) $(id).addEventListener(k.slice(2), v); else $(id).setAttribute(k, v);
  if (key) { $(id).title = `${$(id).getAttribute('aria-label')} (${key})`; $(id).setAttribute('aria-keyshortcuts', spoken(key)); }
}

$('settings').append(drawing('settings'), el('span', { text: 'Settings' }), kbd(COMMANDS.settings.key));
$('settings').addEventListener('click', COMMANDS.settings.run);

// Draw what is known at once; nothing waits for a slow part. The bridges can
// take seconds to answer while they start.
async function refresh() {
  renderSide();
  await Promise.all([renderList(), refreshStatus()]);
}

// What the menu bar goes by.
const names = () => JSON.stringify([spaces().map((s) => [s.id, s.name]), recordsVoice()]);
let named = names();
async function refreshStatus() {
  const s = await invoke('status').catch(() => null);
  if (!s) return; // what was last known stays
  const counted = locks.counted(s);
  state.status = s;
  if (counted) drawList();
  // The filter's menu may have been open since before a space went.
  const lost = state.space && !spaces().some((x) => x.id === state.space);
  if (lost) state.space = null;
  if (lost || names() !== named) {
    // The spaces are others than those that were drawn, also when a command
    // changed them.
    named = names();
    renderList();
    refreshHead();
    menuBar.again();
  }
  locations.changed();
  renderSide();
}

async function refreshAccounts() {
  try {
    const now = await invoke('accounts');
    // A bridge that doesn't answer keeps what was last known about it.
    for (const [n, a] of Object.entries(now)) if (a.connected === null && state.accounts[n]) now[n] = state.accounts[n];
    state.accounts = now;
    renderSide();
    settingsPage.draw();
  } catch (e) { /* asked again below */ }
}

let timer;
let searching = null;
function searchFor(words) {
  clearTimeout(timer);
  state.query = words;
  searching = renderList();
}
$('q').addEventListener('input', () => {
  clearTimeout(timer);
  timer = setTimeout(() => searchFor($('q').value.trim()), 200);
});

// What is new shows at once. After that the window rests nine times as long as it
// took, so that a slow Mac isn't kept busy. While history loads the index changes
// all the time: then it rests longer each time, until it draws about twice a second.
// What nobody sees can wait.
const REST = 100, STEADY = 400, SELDOM = 2000, UNSEEN = 10e3;
let busy = false, again = false, resting = null, inARow = 0;
async function changed() {
  if (busy) { again = true; return; }
  [busy, again] = [true, false];
  const from = performance.now();
  await Promise.allSettled([refreshMessages(), refresh(), refreshHead(), settingsPage.refresh()]);
  const rest = Math.max(REST, 9 * (performance.now() - from));
  resting = setTimeout(rested, document.hidden ? UNSEEN : Math.min(SELDOM, Math.max(rest, Math.min(STEADY, rest * ++inARow))));
}
function rested() {
  if (!resting) return; // it is still being drawn
  clearTimeout(resting);
  [resting, busy] = [null, false];
  if (again) changed(); else inARow = 0;
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) rested(); });
listen('index-changed', changed);
listen('typing', ({ payload }) => typing.told(payload));
listen('person', ({ payload }) => online.told(payload));
typing.watch();
listen('locked-shut', locks.shut);
listen('programs', programs.load);
programs.load();
startKeys();
addEventListener('resize', fit);
// The index says when it changes, but not when it no longer does.
setInterval(() => { refreshAccounts(); refreshStatus(); }, 30000);
refreshAccounts();

refresh();
