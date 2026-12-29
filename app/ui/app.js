// The inbox window. Everything shown here is other people's text: it only
// ever goes into the page through textContent, never as HTML.
'use strict';

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, f) => window.__TAURI__.event.listen(ev, f);

const NETWORKS = {
  linkedin: 'LinkedIn', whatsapp: 'WhatsApp', signal: 'Signal', telegram: 'Telegram', instagram: 'Instagram',
  facebook: 'Messenger', elster: 'ELSTER', ba: 'Arbeitsagentur', gmail: 'Gmail', slack: 'Slack',
};
const LOGOS = ['whatsapp', 'signal', 'slack', 'facebook', 'instagram']; // in networks/, shown by style.css
const PICTURES = ['image/jpeg', 'image/png', 'image/gif', 'image/webp', 'image/heic'];
const SOUNDS = ['audio/ogg', 'audio/opus', 'audio/mpeg', 'audio/mp4', 'audio/m4a', 'audio/x-m4a', 'audio/aac', 'audio/wav', 'audio/webm'];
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
function face(place, name, picture) {
  const kept = faces.get(place);
  if (kept && kept.name === name && kept.picture === picture && !(kept.failed < Date.now() - 30e3)) return kept.box;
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
  audio: 'M8 1.8a2 2 0 0 1 2 2v4a2 2 0 0 1-4 0v-4a2 2 0 0 1 2-2zM3.8 7.6a4.2 4.2 0 0 0 8.4 0M8 11.8v2.4',
  dictate: 'M4.6 2.2a1.7 1.7 0 0 1 1.7 1.7v3.4a1.7 1.7 0 0 1-3.4 0V3.9a1.7 1.7 0 0 1 1.7-1.7zM1.2 7.3a3.4 3.4 0 0 0 6.8 0M4.6 10.7v2.5M9.6 4h5M10.6 7.4h4M8.6 10.8h6',
  sticker: 'M3.6 2.4h8.8a1.2 1.2 0 0 1 1.2 1.2v5.6l-4.4 4.4H3.6a1.2 1.2 0 0 1-1.2-1.2V3.6a1.2 1.2 0 0 1 1.2-1.2zM13.6 9.2h-3.2a1.2 1.2 0 0 0-1.2 1.2v3.2',
  location: 'M8 14.2s4.4-4.2 4.4-7.8a4.4 4.4 0 0 0-8.8 0c0 3.6 4.4 7.8 4.4 7.8zM8 4.8a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2z',
  file: 'M4 1.8h5L12.2 5v9.2H4zM9 1.8V5h3.2',
  // What can be done with a chat, see places.js.
  settle: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM5.3 8.2l1.9 1.9 3.6-4',
  front: 'M5.6 3L2.6 6l3 3M2.6 6h6.8a3.8 3.8 0 0 1 0 7.6H6.6',
  snooze: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM8 4.6V8l2.4 1.5',
  mute: 'M4.3 6.2a3.7 3.7 0 0 1 7.4 0c0 3.5 1.5 4.6 1.5 4.6H2.8s1.5-1.1 1.5-4.6M6.8 13.2a1.4 1.4 0 0 0 2.4 0M2.4 2l11.2 12',
  unmute: 'M4.3 6.2a3.7 3.7 0 0 1 7.4 0c0 3.5 1.5 4.6 1.5 4.6H2.8s1.5-1.1 1.5-4.6M6.8 13.2a1.4 1.4 0 0 0 2.4 0',
  pin: 'M5.7 1.8h4.6l-.6 4.3 2.5 2.7H3.8l2.5-2.7zM8 8.8v5.4',
  move: 'M2.6 5h9.6M9.6 2.4L12.2 5 9.6 7.6M13.4 11H3.8M6.4 8.4L3.8 11l2.6 2.6',
  agents: 'M4 5.4h8a1.4 1.4 0 0 1 1.4 1.4v4.6a1.4 1.4 0 0 1-1.4 1.4H4a1.4 1.4 0 0 1-1.4-1.4V6.8A1.4 1.4 0 0 1 4 5.4zM8 5.4V2.8M6 8.6v.8M10 8.6v.8',
  kept: 'M4 5.4h8a1.4 1.4 0 0 1 1.4 1.4v4.6a1.4 1.4 0 0 1-1.4 1.4H4a1.4 1.4 0 0 1-1.4-1.4V6.8A1.4 1.4 0 0 1 4 5.4zM8 5.4V2.8M5.4 8.6v.8M10.8 8.6v.8M2.4 2l11.2 12',
  dots: 'M3.4 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2zM8 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2zM12.6 7.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2z',
  filter: 'M2.4 4.4h11.2M4.6 8h6.8M6.6 11.6h2.8',
  search: 'M7 2.4a4.6 4.6 0 1 0 0 9.2 4.6 4.6 0 0 0 0-9.2zM10.4 10.4l3.4 3.4',
  sidebar: 'M3 2.8h10a1.2 1.2 0 0 1 1.2 1.2v8a1.2 1.2 0 0 1-1.2 1.2H3A1.2 1.2 0 0 1 1.8 12V4A1.2 1.2 0 0 1 3 2.8zM6.2 2.8v10.4',
  settings: 'M8 5.8a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4zM8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6L5 5M11 11l1.4 1.4M3.6 12.4L5 11M11 5l1.4-1.4',
  unpin: 'M5.7 1.8h4.6l-.6 4.3 2.5 2.7H3.8l2.5-2.7zM8 8.8v5.4M2.4 2l11.2 12',
  close: 'M4 4l8 8M12 4l-8 8',
  attach: 'M13.4 7.3l-5.6 5.6a3.4 3.4 0 0 1-4.8-4.8l5.8-5.8a2.3 2.3 0 0 1 3.2 3.2l-5.8 5.8a1.1 1.1 0 0 1-1.6-1.6l5.2-5.2',
  reply: 'M6.6 3.2L2.4 7l4.2 3.8V8.6c3.6 0 5.8 1.1 7 3.8 0-4.4-2.6-7-7-7z',
  react: 'M8 1.8a6.2 6.2 0 1 0 0 12.4A6.2 6.2 0 0 0 8 1.8zM5.2 9.3a3.1 3.1 0 0 0 5.6 0M6 6v.7M10 6v.7',
  more: 'M8 3.2v9.6M3.2 8h9.6',
  copy: 'M6 5.6h6.4a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6.6a1 1 0 0 1 1-1zM3.6 10.6H3.4a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1h6.4a1 1 0 0 1 1 1v.2',
  copied: 'M3.2 8.6l3.1 3.1 6.5-7',
  save: 'M8 2.4v7.4M4.9 6.9L8 10l3.1-3.1M2.8 13.2h10.4',
  play: 'M5.4 3.4v9.2L12.8 8z',
  pause: 'M5.4 3.6v8.8M10.6 3.6v8.8',
  previous: 'M9.8 3.4L5.2 8l4.6 4.6',
  next: 'M6.2 3.4L10.8 8l-4.6 4.6',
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
  if (!iso) return '';
  const d = new Date(iso), now = new Date();
  if (d.toDateString() === now.toDateString()) return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  if (now - d < 6 * 864e5) return d.toLocaleDateString([], { weekday: 'short' });
  return d.toLocaleDateString([], { day: 'numeric', month: 'short' });
}

// --- around the list ---------------------------------------------------------

function renderSide() {
  const s = state.status || { networks: [] };
  const toReview = s.to_review || 0;
  const on = filters(), drawn = on.map((f) => f.text).join('\n');
  $('q').placeholder = !on.length ? 'Search all chats' : state.space ? `Search in ${spaceName(state.space)}` : 'Search in these chats';
  $('filter').setAttribute('aria-pressed', String(!!on.length));
  if ($('filters').dataset.on !== drawn) {
    $('filters').dataset.on = drawn;
    $('filters').replaceChildren(...on.map(chip));
  }
  $('review').replaceChildren(...(toReview && state.view !== 'review' ? [el('button', { type: 'button', class: 'group', onclick: () => setFilter({ space: null, network: null, view: 'review' }) },
    el('span', { text: 'Check sorting' }), el('span', { class: 'count', text: toReview }))] : []));
  // A login that has ended means messages are missing, so it says so itself.
  const ended = Object.keys(state.accounts).filter((n) => state.accounts[n].connected === false && state.accounts[n].login_ended);
  $('ended').replaceChildren(...ended.map((n) => el('div', { class: 'notice' }, logo(n, true), el('span', { text: `${netName(n)} is logged out` }), el('button', { type: 'button', class: 'btn', text: 'Connect', onclick: () => connect(n) }))));
  // While all is well, there is nothing to say about how messages get here.
  const last = stoppedAt(s.last_sync), stopped = last ? `Messages stopped arriving ${dayAndTime(last)}. If this stays, restart your Mac.` : '';
  settingsPage.drawNotices(s.notices || []);
  // Only when it changes, so VoiceOver reads it once.
  if ($('stopped').textContent !== stopped) $('stopped').replaceChildren(...(stopped ? [el('div', { class: 'notice bad', text: stopped })] : []));
  const loading = s.networks.reduce((a, n) => a + n.chats_still_loading_history, 0);
  $('loading').textContent = loading ? `Older messages of ${loading === 1 ? 'one chat' : `${loading} chats`} are still loading.` : '';
}

// "at 11:23", "on 28 December at 11:23"
function dayAndTime(iso) {
  const d = new Date(iso), time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  return (d.toDateString() === new Date().toDateString() ? '' : `on ${d.toLocaleDateString([], { day: 'numeric', month: 'long' })} `) + `at ${time}`;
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
  state.view !== 'all' && { text: VIEWS.find(([id]) => id === state.view)?.[1] || 'Check sorting', off: { view: 'all' } },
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
    { id: 'all', text: 'All chats', key: COMMANDS.all.key, on: !filters().length, run: () => { showAll(); filterMenu('all'); } },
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
    try { space = await invoke('add_space', { name }); } catch (e) { notice(String(e), true); return; }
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
      try { now = await invoke('rename_space', { id, name: to }); } catch (err) { notice(String(err), true); return; }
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
      try { await gone(true); } catch (err) { notice(String(err), true); return; }
      toast(`${name} deleted`, () => gone(false));
      state.review.clear();
      refresh();
    } }]),
  ]);
}

async function connect(n) {
  notice(`Log in to ${netName(n)} in the window that just opened.`);
  try {
    const r = await invoke('connect', { bridge: n });
    notice(r.ok ? `${netName(n)} is connected. Chats arrive over the next minutes.` : `${netName(n)}: ${r.message}`, !r.ok);
  } catch (e) { notice(String(e), true); }
  refreshAccounts();
  refresh();
}

function notice(text, bad) {
  $('notice').replaceChildren(el('div', { class: bad ? 'notice bad' : 'notice', role: 'status' }, el('span', { text }),
    el('button', { class: 'act', type: 'button', 'aria-label': 'Dismiss', title: 'Dismiss', onclick: () => $('notice').replaceChildren() }, drawing('close'))));
}

// --- chat list --------------------------------------------------------------

// `anywhere`: outside the groups (a search), a row says where its chat is.
function chatRow(c, anywhere) {
  const last = c.last_message || {};
  const text = last.deleted ? 'Message deleted' : last.text || '';
  // In a group, who wrote it; the notices of a bridge have no author.
  const from = last.kind === 'notice' || !text ? '' : last.from === 'me' ? 'You: ' : c.kind === 'group' && last.from ? firstName(last.from) + ': ' : '';
  const away = anywhere && { snoozed: 'snooze', muted: 'mute', settled: 'settle' }[c.state];
  const unread = c.unread && c.state !== 'muted';
  return el('div', { class: 'row' + (unread ? ' unread' : ''), 'aria-current': state.chat === c.chat_id, 'data-id': c.chat_id, 'data-state': c.state || 'active', oncontextmenu: (e) => chatMenu(c, e) },
    el('button', { class: 'main', type: 'button', onclick: () => openChat(c.chat_id) },
      el('div', { class: 'portrait' }, face('row ' + c.chat_id, c.title, c.picture), logo(c.network)),
      el('div', { class: 'body' },
        el('div', { class: 'top' }, el('span', { class: 'name', text: c.title }),
          c.woke_at ? el('span', { class: 'tag', text: 'Snooze over' }) : null,
          !state.space && c.workspace !== 'private' ? el('span', { class: 'tag', text: spaceName(c.workspace) }) : null,
          away || c.state === 'pinned' ? drawing(away || 'pin') : null,
          el('span', { class: 'time', text: c.snoozed_until ? until(c.snoozed_until, true) : when(c.woke_at || c.last_activity) })),
        el('div', { class: 'prev' }, from ? el('span', { class: 'from', text: from }) : null, drawing(last.kind), el('span', { class: 'text', text }),
          unread ? el('span', { class: 'fresh' }, el('span', { class: 'eye' }), `${c.unread} new`) : null))),
    rowActs(c));
}

// --- what an agent sorted -----------------------------------------------------

// Chats an agent didn't leave in Private, or wasn't sure about. What you decide
// here stays in the list, ticked, until you leave it: a slip is easy to undo.
function reviewRow(c) {
  return el('div', { class: 'row check' + (c.decided ? ' decided' : ''), 'aria-current': state.chat === c.chat_id, 'data-id': c.chat_id },
    el('button', { class: 'open', type: 'button', title: 'Open this chat', onclick: () => openChat(c.chat_id) },
      el('div', { class: 'top' }, el('span', { class: 'name', text: c.title }), c.decided ? drawing('settle') : null,
        el('span', { class: 'net' }, logo(c.network, true), el('span', { class: 'time', text: netName(c.network) }))),
      el('div', { class: 'why', text: (c.sorted_by_agent || {}).reason || '' })),
    el('button', { type: 'button', class: 'btn where', 'aria-haspopup': 'menu', 'aria-label': `${c.title} is in ${spaceName(c.workspace)}`, text: spaceName(c.workspace), onclick: (e) => moveMenu(c, e.currentTarget) }));
}

function renderReview() {
  const rows = [...state.review.values()];
  const open = rows.filter((c) => !c.decided);
  $('chats').replaceChildren(
    el('div', { class: 'checkhead' },
      el('div', { text: open.length ? `Sorted automatically, on this Mac. Move what is wrong; chats not listed here are in ${spaceName('private')}.` : 'Nothing left to check.' }),
      open.length ? el('button', { class: 'btn', 'aria-keyshortcuts': 'Meta+Enter', onclick: async () => {
        try { await invoke('confirm_workspaces', { chatIds: open.map((c) => c.chat_id) }); } catch (e) { notice(String(e), true); return; }
        state.review.clear();
        refresh();
      } }, open.length === 1 ? 'This one is right' : `All ${open.length} are right`, kbd('⌘↩')) : null),
    ...rows.map(reviewRow));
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
  return el('div', { class: 'row' }, el('button', { class: 'main', type: 'button', onclick: () => openChat(h.chat_id, h.message_id) },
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
  const showsAll = (text) => el('button', { type: 'button', class: 'btn', onclick: showAll }, text, kbd(COMMANDS.all.key));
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
      $('chats').replaceChildren(...(all.length ? all : [filters().length ? el('div', { class: 'empty' }, 'Nothing found here.', showsAll('Search all chats')) : el('div', { class: 'empty', text: 'Nothing found.' })]));
    } else if (view === 'review') {
      const chats = await invoke('list_chats', { view: 'review', network: null, query: null, workspace: null });
      if (late()) return;
      const now = new Set(chats.map((c) => c.chat_id));
      for (const [id, c] of state.review) if (!c.decided && !now.has(id)) state.review.delete(id);
      for (const c of chats) state.review.set(c.chat_id, c);
      renderReview();
    } else {
      const chats = await invoke('list_chats', { view, network, query: null, workspace });
      if (late()) return;
      const none = filters().length ? el('div', { class: 'empty' }, workspace && !network && view === 'all' ? 'No chats here yet. To put one here, right click on it and choose “Move to…”.' : 'No chats here.', showsAll('Show all chats'))
        : el('div', { class: 'empty' }, 'No chats yet.', el('button', { type: 'button', class: 'btn', text: 'Connect an account', onclick: () => settingsPage.open() }));
      $('chats').replaceChildren(...(chats.length ? grouped(chats) : [none]));
    }
  } catch (e) {
    $('chats').replaceChildren(el('div', { class: 'error', text: String(e) }));
  }
}

// --- one chat -------------------------------------------------------------

const mediaUrl = (m) => 'media://localhost/' + encodeURIComponent(m.id);

function saveButton(m, cls, label, key) {
  return el('button', { class: cls, 'data-key': key, 'aria-keyshortcuts': key && spoken(key), title: 'Save to Downloads and show in the Finder', onclick: async (e) => {
    const b = e.currentTarget;
    b.disabled = true;
    try { await invoke('save_attachment', { messageId: m.id }); } catch (err) { b.after(el('div', { class: 'att', text: String(err) })); }
    b.disabled = false;
  } }, label, key && kbd(key));
}

const playable = (m) => !!m.attachment && SOUNDS.includes((m.attachment.type || '').split(';')[0].trim());

// Sounds that were started: a redraw puts the same player back, so it goes on.
const players = new Map();
function player(m, file) {
  if (players.has(m.id)) return players.get(m.id);
  const box = sound({ src: mediaUrl(m), label: 'Voice message', failed: () => { players.delete(m.id); box.replaceWith(file()); stay(); } });
  box.audio.addEventListener('play', () => players.set(m.id, box));
  return box;
}

// The chat stays at the bottom while its pictures and sounds load, or don't.
function stay() {
  const box = $('msgs');
  if (box && (state.stick || state.fresh)) toEnd(box);
}

// Pictures show and sounds play in the chat; anything else is saved to
// Downloads and shown in the Finder, never opened from here.
function attachment(m) {
  const file = () => saveButton(m, 'file', [drawing(m.kind) || drawing('file'), m.kind === 'audio' && /^voice message/i.test(m.attachment.name || 'voice message') ? 'Voice message' : m.attachment.name || 'Attachment']);
  if (playable(m)) return player(m, file);
  if (!PICTURES.includes(m.attachment.type)) return file();
  const img = el('img', { class: 'pic', src: mediaUrl(m), alt: m.attachment.name || 'picture' });
  const open = el('button', { class: 'enlarge', type: 'button', 'aria-label': 'Show the picture large', onclick: () => viewer.open(m.id) }, img);
  pictures.set(m.id, m);
  img.addEventListener('error', () => { open.replaceWith(file()); stay(); });
  img.addEventListener('load', stay);
  return open;
}

// Copies what is written in a picture; the sign is a tick for a moment.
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

// What is written in a picture, below it. Long texts start with six lines; a
// word or two, as on a sign, needs no buttons.
const unfolded = new Set();
function pictureText(m) {
  const text = el('div', { class: 'read', text: m.picture_text });
  const long = m.picture_text.length > 320 || m.picture_text.split('\n').length > 6;
  const fold = () => {
    text.classList.toggle('folded', long && !unfolded.has(m.id));
    if (more) more.textContent = unfolded.has(m.id) ? 'Show less' : 'Show all';
  };
  const more = long && el('button', { class: 'small', type: 'button', onclick: () => {
    if (!unfolded.delete(m.id)) unfolded.add(m.id);
    fold();
  } });
  fold();
  if (m.picture_text.length < 20) return [text];
  return [text, el('div', { class: 'under' }, more, copyButton(m))];
}

// A picture as large as the window. A click shows it in its own size, right
// where the click was; pinching zooms. Arrow keys go on to the chat's other
// pictures, Esc closes.
const pictures = new Map();
const viewer = (() => {
  let m, fit = 1, scale = 1, pinched;
  const img = el('img');
  const stage = el('div', { class: 'stage' }, img);
  const about = el('div', { class: 'about' });
  const tools = el('div', { class: 'tools' });
  const box = el('dialog', { class: 'viewer', 'aria-label': 'Picture' }, el('div', { class: 'bar' }, about, tools), stage);
  document.body.append(box);

  const own = () => Math.max(1, fit * 2);
  // `x`, `y`: the spot of the picture (0 to 1) that stays in the middle.
  function draw(to, x = 0.5, y = 0.5) {
    scale = to;
    img.style.width = img.naturalWidth * scale + 'px';
    img.classList.toggle('near', scale > fit * 1.01);
    stage.scrollLeft = x * img.offsetWidth - stage.clientWidth / 2;
    stage.scrollTop = y * img.offsetHeight - stage.clientHeight / 2;
  }
  function whole() {
    if (!img.naturalWidth) return;
    // Small pictures grow at most to twice their size.
    fit = Math.min(stage.clientWidth / img.naturalWidth, stage.clientHeight / img.naturalHeight, 2);
    draw(fit);
  }
  const all = () => [...document.querySelectorAll('#msgs img.pic')].map((i) => i.closest('.msg').id.slice(2));
  function show(id) {
    m = pictures.get(id);
    img.style.width = '';
    img.alt = m.attachment.name || 'picture';
    img.setAttribute('src', mediaUrl(m));
    const ids = m.waits ? [] : all();
    about.replaceChildren(...(m.waits ? [el('b', { text: m.attachment.name })] : [el('b', { text: m.from === 'me' ? 'You' : m.from }), ' ' + new Date(m.at).toLocaleString([], { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }) + (ids.length > 1 ? ` · ${ids.indexOf(id) + 1} of ${ids.length}` : '')]));
    const step = (by, label, key, sign) => el('button', { type: 'button', class: 'act', 'aria-label': label, 'aria-keyshortcuts': by < 0 ? 'ArrowLeft' : 'ArrowRight', disabled: !ids[ids.indexOf(id) + by], onclick: () => go(by) }, drawing(sign), kbd(key));
    tools.replaceChildren(...[
      ids.length > 1 && step(-1, 'Previous picture', '←', 'previous'), ids.length > 1 && step(1, 'Next picture', '→', 'next'),
      m.picture_text && copyButton(m, '⌘C'),
      !m.waits && saveButton(m, 'btn', 'Save', '⌘S'),
      el('button', { class: 'act', type: 'button', 'aria-label': 'Close', 'aria-keyshortcuts': 'Escape', onclick: () => box.close() }, drawing('close'), kbd('esc')),
    ].filter(Boolean));
  }
  function go(by) {
    const ids = m.waits ? [] : all();
    const next = ids[ids.indexOf(m.id) + by];
    if (next) show(next);
  }
  img.addEventListener('load', whole);
  img.addEventListener('click', (e) => {
    if (scale > fit * 1.01) return draw(fit);
    const r = img.getBoundingClientRect();
    draw(own(), (e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height);
  });
  stage.addEventListener('click', (e) => { if (e.target === stage) box.close(); });
  box.addEventListener('keydown', (e) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (by) { e.preventDefault(); go(by); }
    const button = e.metaKey && tools.querySelector(`[data-key="${chord(e)}"]`);
    if (button) { e.preventDefault(); button.click(); }
  });
  const middle = () => [(stage.scrollLeft + stage.clientWidth / 2) / img.offsetWidth, (stage.scrollTop + stage.clientHeight / 2) / img.offsetHeight];
  box.addEventListener('gesturestart', (e) => { e.preventDefault(); pinched = scale; });
  box.addEventListener('gesturechange', (e) => { e.preventDefault(); draw(Math.min(Math.max(pinched * e.scale, fit), own() * 3), ...middle()); });
  addEventListener('resize', () => { if (box.open) whole(); });
  const open = (id) => { box.showModal(); show(id); whole(); };
  // One that waits in the field you write in (files.js) has no message yet.
  const waiting = (id, name) => { pictures.set(id, { id, waits: true, attachment: { name } }); open(id); pictures.delete(id); };
  return { open, waiting, box };
})();

// Transcripts: the text with the words that were put right marked in it, and
// the words as they were heard. A marked word opens and closes the list of
// them, to take them back.
function transcript(m) {
  const fixes = m.fixes || [];
  const text = el('div');
  const list = el('ul', { class: 'fixes', hidden: true });
  const original = el('button', { class: 'small', type: 'button', text: 'Original', title: 'The words as they were heard', onclick: async () => {
    try { heard ??= await invoke('heard', { messageId: m.id }) || m.text; } catch (e) { list.after(el('div', { class: 'att', text: String(e) })); return; }
    asHeard = !asHeard;
    draw();
  } });
  let heard, asHeard = false;

  const flip = () => {
    list.hidden = !list.hidden;
    for (const word of text.querySelectorAll('mark')) word.ariaExpanded = String(!list.hidden);
  };

  async function change(i, on) {
    try {
      const now = await invoke('set_fix', { messageId: m.id, index: i, on });
      m.text = now.text;
      fixes.splice(0, fixes.length, ...now.fixes);
    } catch (e) { list.after(el('div', { class: 'att', text: String(e) })); }
    draw();
  }

  function draw() {
    text.replaceChildren(...(asHeard ? [heard] : marked(m.text, fixes, !list.hidden, flip)));
    original.ariaPressed = String(asHeard);
    list.replaceChildren(...fixes.map((f, i) => el('li', { class: f.state },
      el('span', { class: 'was', text: f.heard }), ' → ', el('span', { text: f.meant + (f.state === 'maybe' ? '?' : '') }),
      f.searched ? el('span', { class: 'web', text: 'looked up' }) : null,
      el('button', { class: 'small', type: 'button', text: { done: 'Undo', maybe: 'Use', undone: 'Redo' }[f.state], onclick: () => change(i, f.state !== 'done') }))));
  }
  draw();
  return [text, list, ...(m.tidied ? [el('div', { class: 'under' }, original)] : [])];
}

// `text` as nodes, with each word that was put right (or might be wrong, or
// was taken back) marked. Whole words only, as in the index.
function marked(text, fixes, open, onclick) {
  const spots = [];
  for (const f of fixes) {
    const word = f.state === 'done' ? f.meant : f.heard;
    for (let i = word ? text.indexOf(word) : -1; i >= 0; i = text.indexOf(word, i + word.length)) {
      const letter = (c) => !!c && /[\p{L}\p{N}]/u.test(c);
      if (letter(text[i - 1]) || letter(text[i + word.length])) continue;
      if (!spots.some((s) => i < s.to && i + word.length > s.from)) spots.push({ from: i, to: i + word.length, f });
    }
  }
  spots.sort((a, b) => a.from - b.from);
  const out = [];
  let at = 0;
  for (const s of spots) {
    out.push(text.slice(at, s.from), el('mark', { class: s.f.state, role: 'button', tabindex: '0', 'aria-expanded': String(open), title: { done: `Heard: ${s.f.heard}`, maybe: `Maybe: ${s.f.meant}`, undone: `Taken back: ${s.f.meant}` }[s.f.state], text: text.slice(s.from, s.to), onclick, onkeydown: (e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      e.stopPropagation();
      onclick();
    } }));
    at = s.to;
  }
  out.push(text.slice(at));
  return out.filter(Boolean);
}

function quote(q) {
  const text = q.deleted ? 'Message deleted' : q.text;
  const from = q.from === 'me' ? 'You' : q.from || '';
  return el('button', { type: 'button', class: 'quote', title: 'Show the message', onclick: () => goTo(q.id) }, from + (text ? ': ' : ''), text ? drawing(q.kind) : null, text || (from ? '' : 'A message that isn’t here'));
}

// `goesOn`: right after another one from the same person, whose name and face
// stand there. `named`: more people than one write here, so it says who.
function bubble(m, goesOn, named) {
  const me = m.from === 'me';
  const time = el('span', { class: 'meta', text: new Date(m.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) + (m.edited ? ', edited' : '') });
  const b = el('div', { class: 'msg ' + (me ? 'me' : 'them') + (goesOn ? ' again' : ''), id: 'm-' + m.id, role: 'group', 'aria-label': me ? 'You' : m.from });
  if (!me && !goesOn && named) b.append(face('msg ' + m.id, m.from, m.picture || (state.isGroup ? null : state.info.picture)), el('div', { class: 'who', text: m.from }));
  if (m.reply_to) b.append(quote(m.reply_to));
  if (m.deleted) b.append(el('span', { class: 'att', text: 'Message deleted' }));
  if (m.attachment) b.append(attachment(m));
  if (m.text && m.transcript) b.append(...transcript(m));
  else if (m.text) b.append(m.attachment ? el('div', { text: m.text }) : document.createTextNode(m.text));
  if (m.picture_text) b.append(...pictureText(m));
  const unheard = { pending: 'Transcribing…', failed: 'No transcript' }[m.transcript];
  if (unheard) b.append(el('div', { class: 'att', text: unheard }));
  b.append(reacts(m), time);
  return answerable(b, m);
}

// The first message you haven't seen: the line "New" stands above it as long
// as the chat stays open.
function firstNew(msgs, unread) {
  const theirs = msgs.filter((m) => m.from !== 'me');
  return unread ? (theirs[theirs.length - unread] || theirs[0] || {}).id : null;
}

// Who a chat is with, if only one person writes in it: they need no name and no
// face there. What the network itself says (a notice) always has its name.
function onlyWriter(msgs) {
  const all = new Set(msgs.filter((m) => m.from !== 'me' && m.kind !== 'notice').map((m) => m.from));
  return !state.isGroup && all.size === 1 ? [...all][0] : null;
}

function withDays(msgs) {
  const out = [], only = onlyWriter(msgs);
  let day = '', before = null, at = 0;
  for (const m of msgs) {
    const d = new Date(m.at).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
    if (d !== day) { out.push(el('div', { class: 'day', text: d })); day = d; before = null; }
    if (m.id === state.newFrom) { out.push(el('div', { class: 'new', role: 'separator' }, el('span', { text: 'New' }))); before = null; }
    const who = m.from + ' ' + (m.picture || ''), now = new Date(m.at).getTime();
    out.push(bubble(m, before === who && now - at < 10 * 60e3, m.from !== only));
    [before, at] = [who, now];
  }
  return out;
}

// The open chat's messages that are loaded (state.messages), and a button for
// more of them.
function drawMessages() {
  $('msgs').classList.toggle('faces', !onlyWriter(state.messages));
  $('msgs').replaceChildren(...(state.more ? [el('div', { class: 'more' }, el('button', { class: 'btn', type: 'button', text: 'Older messages', onclick: loadOlder }))] : []), ...withDays(state.messages));
}

const grip = () => el('div', { class: 'grip', 'data-tauri-drag-region': true });

async function openChat(id, focus) {
  closeMenu(); // it was about the chat before
  settingsPage.close(id);
  state.chat = id;
  let data;
  try {
    data = await invoke('read_chat', { chatId: id, before: null });
    if (state.chat !== id) return; // you have gone on to another one, which may be there already
  } catch (e) {
    if (state.chat !== id) return;
    state.shown = null;
    $('chat').replaceChildren(grip(), el('div', { class: 'error', text: String(e) }));
    return;
  }
  if (settingsPage.isOpen()) return; // opened meanwhile
  const c = data.chat;
  state.isGroup = c.kind === 'group';
  if (state.shown !== id || c.unread) state.newFrom = firstNew(data.messages, c.unread);
  state.shown = id;
  const msgs = el('div', { class: 'msgs', id: 'msgs' });
  $('chat').replaceChildren(
    el('header', { 'data-tauri-drag-region': 'deep', oncontextmenu: (e) => chatMenu(state.info, e) },
      el('div', { class: 'crumb' }, logo(c.network), el('span', { class: 'on', text: netName(c.network) }), el('span', { class: 'slash', text: '/', 'aria-hidden': 'true' }),
        el('span', { class: 'title', title: c.title, text: c.title }), el('span', { id: 'marks' }), el('span', { id: 'sub' })),
      // The field you write in keeps the keyboard when this is clicked.
      el('button', { type: 'button', id: 'more', class: 'act', 'aria-label': 'More for this chat', title: 'More', 'aria-haspopup': 'menu', 'aria-expanded': 'false', onmousedown: (e) => e.preventDefault(), onclick: (e) => chatMenu(state.info, e.currentTarget) }, drawing('dots'))),
    msgs, composer(c));
  Object.assign(state, { messages: data.messages, more: data.more_before });
  drawHead(c);
  state.fresh = !focus;
  for (const e of ['wheel', 'pointerdown', 'keydown']) msgs.addEventListener(e, () => { state.fresh = false; }, { passive: true });
  state.stick = false;
  drawMessages();
  drawQuoted();
  drawFiles();
  drawTrouble();
  drawSending();
  drawDictation();
  if (!focus) toEnd(msgs);
  state.stick = !focus && msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
  msgs.addEventListener('scroll', () => { state.stick = msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40; });
  const last = data.messages[data.messages.length - 1];
  if (last && c.unread) invoke('mark_read', { chatId: id, eventId: last.id }).catch(() => {});
  for (const r of document.querySelectorAll('.row')) r.setAttribute('aria-current', String(r.dataset.id === id));
  // Write at once, unless a search is being read through.
  if (!focus && document.activeElement !== $('q')) $('reply').focus({ preventScroll: true });
  if (focus) await goTo(focus);
}

// To the last message. A chat just opened with more news than fit in the
// window starts where they start.
function toEnd(msgs) {
  msgs.scrollTop = msgs.scrollHeight;
  const news = state.fresh && msgs.querySelector('.new');
  if (news && news.getBoundingClientRect().top < msgs.getBoundingClientRect().top + 16) news.scrollIntoView({ block: 'start' });
}

// New messages while a chat is open: redraw the messages only, so a reply
// being typed stays where it is.
async function refreshMessages() {
  const msgs = $('msgs'), id = state.shown;
  if (!msgs || state.chat !== id) return; // the next chat is on its way, with its own
  const atBottom = msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
  if (!atBottom) { refreshReactions(); return; }
  state.fresh = false;
  const data = await invoke('read_chat', { chatId: id, before: null }).catch(() => null);
  if (!data || state.chat !== id || $('msgs') !== msgs) return;
  // What arrives while you look elsewhere is new; what you watch arrive isn't.
  if (data.chat.unread && !document.hasFocus()) state.newFrom = firstNew(data.messages, data.chat.unread);
  Object.assign(state, { messages: data.messages, more: data.more_before });
  drawMessages();
  msgs.scrollTop = msgs.scrollHeight;
  const last = data.messages[data.messages.length - 1];
  if (last && last.from !== 'me' && document.hasFocus()) invoke('mark_read', { chatId: id, eventId: last.id }).catch(() => {});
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
for (const [id, sign, open] of [['sidebar', 'sidebar', COMMANDS.sidebar.run], ['filter', 'filter', () => filterMenu()]]) {
  const key = COMMANDS[id]?.key;
  $(id).append(drawing(sign), ...(key ? [kbd(key, 'hold')] : []));
  $(id).addEventListener('click', open);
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

const names = () => JSON.stringify(spaces().map((s) => [s.id, s.name]));
let named = names();
async function refreshStatus() {
  const s = await invoke('status').catch(() => null);
  if (!s) return; // what was last known stays
  state.status = s;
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
$('q').addEventListener('input', (e) => {
  clearTimeout(timer);
  timer = setTimeout(() => { state.query = e.target.value.trim(); renderList(); }, 200);
});

// While history loads, the index changes every second: redraw at most every
// two seconds, and never twice at once.
let busy = false, again = false;
async function changed() {
  if (busy) { again = true; return; }
  busy = true;
  await refresh();
  await Promise.all([refreshHead(), refreshMessages(), settingsPage.refresh()]);
  setTimeout(() => { busy = false; if (again) { again = false; changed(); } }, 2000);
}
listen('index-changed', changed);
startKeys();
addEventListener('resize', fit);
// The index says when it changes, but not when it no longer does.
setInterval(() => { refreshAccounts(); refreshStatus(); }, 30000);
refreshAccounts();

refresh();
