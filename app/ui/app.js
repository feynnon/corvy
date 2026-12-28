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
const VIEWS = [['all', 'All chats'], ['reply', 'Needs reply'], ['unread', 'Unread'], ['official', 'Official mail']];
const TINTS = ['#3d5a80', '#2f6f4f', '#6b4fa0', '#8a5a1c', '#7a3b52', '#3b6b75'];

const SPACES = [['work', 'Work'], ['private', 'Private']];

const state = { space: remembered('space'), review: new Map(), view: 'all', network: null, chat: null, query: '', status: null, accounts: {} };
const $ = (id) => document.getElementById(id);

// The workspace shown, across restarts: 'work', 'private' or null for both.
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
  more: 'M3.6 8h.01M8 8h.01M12.4 8h.01',
  unpin: 'M5.7 1.8h4.6l-.6 4.3 2.5 2.7H3.8l2.5-2.7zM8 8.8v5.4M2.4 2l11.2 12',
  close: 'M4 4l8 8M12 4l-8 8',
  reply: 'M6.6 3.2L2.4 7l4.2 3.8V8.6c3.6 0 5.8 1.1 7 3.8 0-4.4-2.6-7-7-7z',
  copy: 'M6 5.6h6.4a1 1 0 0 1 1 1V13a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6.6a1 1 0 0 1 1-1zM3.6 10.6H3.4a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1h6.4a1 1 0 0 1 1 1v.2',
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

// Two or three choices side by side, one of them on.
function segments(label, choices, now, pick) {
  return el('div', { class: 'seg', role: 'group', 'aria-label': label },
    choices.map(([id, text, key]) => el('button', { type: 'button', 'aria-pressed': String(id === now), 'aria-keyshortcuts': key && spoken(key), title: key && `${text} (${key})`, onclick: () => pick(id) }, text, key && kbd(key, 'hold'))));
}

function setShownSpace(id) {
  state.space = id;
  remember('space', id);
  if (state.view === 'review') state.view = 'all';
  refresh();
}

// --- sidebar --------------------------------------------------------------

function renderSide() {
  const s = state.status || { networks: [] };
  const unread = s.networks.reduce((a, n) => a + n.unread, 0);
  const chats = s.networks.reduce((a, n) => a + n.chats, 0);
  const toReview = (s.workspaces || {}).to_review || 0;
  $('spaces').replaceChildren(segments('Workspace', [[null, 'All', COMMANDS['space-all'].key], ...SPACES.map(([id, text]) => [id, text, COMMANDS[`space-${id}`].key])], state.space, setShownSpace));
  $('q').placeholder = 'Search ' + (state.space ? `${state.space} chats` : 'all chats');
  const views = toReview || state.view === 'review' ? [...VIEWS, ['review', 'Check sorting']] : VIEWS;
  $('views').replaceChildren(...views.map(([id, label]) => {
    const n = id === 'review' ? el('span', { class: 'count', text: toReview || '' })
      : id === 'all' ? el('span', { class: 'count', text: chats || '' })
      : id === 'unread' && unread ? el('span', { class: 'badge', text: unread }) : null;
    const key = COMMANDS[id === 'reply' ? 'toreply' : id]?.key;
    return el('button', { 'aria-current': state.view === id && !state.network, 'aria-keyshortcuts': key && spoken(key), onclick: () => { state.view = id; state.network = null; state.review.clear(); refresh(); } },
      el('span', { class: 'what', text: label }), key ? kbd(key) : null, el('span', { class: 'n' }, n));
  }));
  const blocked = new Set((s.agent_access || {}).networks || []);
  const nets = [...new Set([...s.networks.map((n) => n.network), ...Object.keys(state.accounts)])];
  $('networks').replaceChildren(...nets.map((n) => {
    const acc = state.accounts[n];
    const row = s.networks.find((x) => x.network === n);
    return el('button', { 'aria-current': state.network === n, title: blocked.has(n) ? 'Hidden from agents' : '', onclick: () => { state.network = n; state.view = 'all'; refresh(); } },
      el('span', { class: 'net' }, logo(n, true), el('span', { text: netName(n) })),
      acc && acc.connected === null && !row
        ? el('span', { class: 'count', text: '…', title: 'Not answering yet' })
        : acc && acc.connected === false
        ? el('span', { class: 'count', text: acc.login_ended ? 'connect again' : 'connect', onclick: (e) => { e.stopPropagation(); connect(n); } })
        : el('span', { class: 'count', text: row ? row.chats : '' }));
  }));
  const loading = s.networks.reduce((a, n) => a + n.chats_still_loading_history, 0);
  $('foot').replaceChildren(...[
    el('label', { class: 'ask', title: 'Your Claude Code finds misheard words in voice messages and looks names up on the web. The text of voice messages, the names in the chat and the words in Sokki\'s dictionary then go to Anthropic.' },
      el('input', { type: 'checkbox', id: 'ask-claude', checked: !!s.ask_claude, onchange: async (e) => {
        const on = e.target.checked;
        try { await invoke('set_ask_claude', { on }); } catch (err) { notice(String(err), true); }
        refresh();
      } }), el('span', { text: 'Claude checks voice messages for misheard words' + (s.ask_claude && s.can_tidy === false ? ' (starts when Sokki is up to date)' : '') })),
    el('div', { text: (s.ask_claude ? 'On this Mac, voice messages also with Claude' : 'All on this Mac') + (s.last_sync ? ' · synced ' + when(s.last_sync) : '') }),
    loading ? el('div', { text: `Loading history of ${loading} chats…` }) : null,
  ].filter(Boolean));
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
          !state.space && c.workspace === 'work' ? el('span', { class: 'tag', text: 'Work' }) : null,
          away ? drawing(away) : null,
          el('span', { class: 'time', text: c.snoozed_until ? until(c.snoozed_until, true) : when(c.woke_at || c.last_activity) })),
        el('div', { class: 'prev' }, from ? el('span', { class: 'from', text: from }) : null, drawing(last.kind), el('span', { class: 'text', text }),
          unread ? el('span', { class: 'eye', role: 'img', 'aria-label': 'Unread', title: `${c.unread} unread` }) : null))),
    rowActs(c));
}

// --- workspaces -------------------------------------------------------------

async function setSpace(chatId, workspace) {
  try { await invoke('set_workspace', { chatId, workspace }); return true; } catch (e) { notice(String(e), true); return false; }
}

// Chats an agent put into Work or wasn't sure about. What you decide here
// stays in the list, ticked, until you leave it: a slip is easy to undo.
function reviewRow(c) {
  return el('div', { class: 'row check' + (c.decided ? ' decided' : ''), 'aria-current': state.chat === c.chat_id, 'data-id': c.chat_id },
    el('button', { class: 'open', title: 'Open this chat', onclick: () => openChat(c.chat_id) },
      el('div', { class: 'top' }, el('span', { class: 'name', text: c.title }), c.decided ? drawing('settle') : null,
        el('span', { class: 'net' }, logo(c.network, true), el('span', { class: 'time', text: netName(c.network) }))),
      el('div', { class: 'why', text: (c.sorted_by_agent || {}).reason || '' })),
    segments(`Workspace of ${c.title}`, SPACES, c.workspace, async (w) => {
      if (!(await setSpace(c.chat_id, w))) return;
      state.review.set(c.chat_id, { ...c, workspace: w, decided: true });
      renderReview();
      refreshStatus();
      if (state.chat === c.chat_id) openChat(c.chat_id);
    }));
}

function renderReview() {
  const rows = [...state.review.values()];
  const open = rows.filter((c) => !c.decided);
  $('chats').replaceChildren(
    el('div', { class: 'checkhead' },
      el('div', { text: open.length ? 'Sorted automatically, on this Mac. Switch what is wrong; chats not listed here are private.' : 'Nothing left to check.' }),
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
  const query = state.query;
  try {
    if (query) {
      // Chats by name first, then messages that hold the words.
      const [chats, hits] = await Promise.all([
        invoke('list_chats', { view: 'all', network: null, query, workspace: state.space }),
        invoke('search', { query, workspace: state.space }).catch(() => []),
      ]);
      if (state.query !== query || state.dragging) return;
      const part = (title, rows) => rows.length ? [el('div', { class: 'part', text: title }), ...rows] : [];
      const all = [...part('Chats', chats.map((c) => chatRow(c, true))), ...part('Messages', hits.map(hitRow))];
      $('chats').replaceChildren(...(all.length ? all : [el('div', { class: 'empty', text: 'Nothing found.' })]));
    } else if (state.view === 'review') {
      const chats = await invoke('list_chats', { view: 'review', network: null, query: null, workspace: null });
      if (state.query || state.view !== 'review') return;
      const now = new Set(chats.map((c) => c.chat_id));
      for (const [id, c] of state.review) if (!c.decided && !now.has(id)) state.review.delete(id);
      for (const c of chats) state.review.set(c.chat_id, c);
      renderReview();
    } else {
      const asked = [state.view, state.network, state.space].join();
      const chats = await invoke('list_chats', { view: state.view, network: state.network, query: null, workspace: state.space });
      if (state.query || asked !== [state.view, state.network, state.space].join() || state.dragging) return;
      $('chats').replaceChildren(...(chats.length ? grouped(chats) : [el('div', { class: 'empty', text: state.network || state.space || state.view !== 'all' ? 'No chats here.' : 'No chats yet. Connect an account on the left.' })]));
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
  const box = sound({ src: mediaUrl(m), label: 'Voice message', failed: () => { players.delete(m.id); box.replaceWith(file()); } });
  box.audio.addEventListener('play', () => players.set(m.id, box));
  return box;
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
  img.addEventListener('error', () => open.replaceWith(file()));
  // The chat stays at the bottom while its pictures load.
  img.addEventListener('load', () => { const box = $('msgs'); if (box && (state.stick || state.fresh)) toEnd(box); });
  return open;
}

async function copy(text, button) {
  await navigator.clipboard.writeText(text);
  const words = button.firstChild; // the key after it stays
  const label = words.textContent;
  words.textContent = 'Copied';
  setTimeout(() => { words.textContent = label; }, 1500);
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
  return [text, el('div', { class: 'under' }, more,
    el('button', { class: 'small', type: 'button', text: 'Copy text', onclick: (e) => copy(m.picture_text, e.currentTarget) }))];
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
    const ids = all();
    about.replaceChildren(el('b', { text: m.from === 'me' ? 'You' : m.from }), ' ' + new Date(m.at).toLocaleString([], { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }) + (ids.length > 1 ? ` · ${ids.indexOf(id) + 1} of ${ids.length}` : ''));
    const step = (by, label, key, sign) => el('button', { type: 'button', class: 'act', 'aria-label': label, 'aria-keyshortcuts': by < 0 ? 'ArrowLeft' : 'ArrowRight', disabled: !ids[ids.indexOf(id) + by], onclick: () => go(by) }, drawing(sign), kbd(key));
    tools.replaceChildren(...[
      ids.length > 1 && step(-1, 'Previous picture', '←', 'previous'), ids.length > 1 && step(1, 'Next picture', '→', 'next'),
      m.picture_text && el('button', { class: 'btn', type: 'button', 'data-key': '⌘C', 'aria-keyshortcuts': 'Meta+C', onclick: (e) => copy(m.picture_text, e.currentTarget) }, 'Copy text', kbd('⌘C')),
      saveButton(m, 'btn', 'Save', '⌘S'),
      el('button', { class: 'act', type: 'button', 'aria-label': 'Close', 'aria-keyshortcuts': 'Escape', onclick: () => box.close() }, drawing('close'), kbd('esc')),
    ].filter(Boolean));
  }
  function go(by) {
    const ids = all();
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
  return { open(id) { box.showModal(); show(id); whole(); }, box };
})();

// Transcripts: the text with the words that were put right marked in it, a
// list of them to take back, and the words as they were heard.
function transcript(m) {
  const fixes = m.fixes || [];
  const text = el('div');
  const list = el('ul', { class: 'fixes', hidden: true });
  const under = el('div', { class: 'under' });
  let heard, asHeard = false;

  const toggle = (label, on, props) => el('button', { class: 'small', type: 'button', 'aria-pressed': String(on), text: label, ...props });
  const open = (on) => { list.hidden = !on; draw(); };

  async function change(i, on) {
    try {
      const now = await invoke('set_fix', { messageId: m.id, index: i, on });
      m.text = now.text;
      fixes.splice(0, fixes.length, ...now.fixes);
    } catch (e) { list.after(el('div', { class: 'att', text: String(e) })); }
    draw();
  }

  function draw() {
    text.replaceChildren(...(asHeard ? [heard] : marked(m.text, fixes, () => open(true))));
    const done = fixes.filter((f) => f.state === 'done').length;
    const maybe = fixes.filter((f) => f.state === 'maybe').length;
    const count = [done && `${done} put right`, maybe && `${maybe} unsure`].filter(Boolean).join(', ') || 'Corrections';
    under.replaceChildren(...[
      fixes.length && toggle(count, !list.hidden, { onclick: () => open(list.hidden), 'aria-expanded': String(!list.hidden) }),
      m.tidied && toggle('Original', asHeard, { title: 'The words as they were heard', onclick: async () => {
        try { heard ??= await invoke('heard', { messageId: m.id }) || m.text; } catch (e) { under.after(el('div', { class: 'att', text: String(e) })); return; }
        asHeard = !asHeard;
        draw();
      } }),
      playable(m) && saveButton(m, 'small', 'Save'),
    ].filter(Boolean));
    list.replaceChildren(...fixes.map((f, i) => el('li', { class: f.state },
      el('span', { class: 'was', text: f.heard }), ' → ', el('span', { text: f.meant + (f.state === 'maybe' ? '?' : '') }),
      f.searched ? el('span', { class: 'web', text: 'looked up' }) : null,
      el('button', { class: 'small', type: 'button', text: { done: 'Undo', maybe: 'Use', undone: 'Redo' }[f.state], onclick: () => change(i, f.state !== 'done') }))));
  }
  draw();
  return [text, list, under];
}

// `text` as nodes, with each word that was put right (or might be wrong)
// marked. Whole words only, as in the index.
function marked(text, fixes, onclick) {
  const spots = [];
  for (const f of fixes) {
    const word = f.state === 'done' ? f.meant : f.state === 'maybe' ? f.heard : null;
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
    out.push(text.slice(at, s.from), el('mark', { class: s.f.state, title: s.f.state === 'done' ? `Heard: ${s.f.heard}` : `Maybe: ${s.f.meant}`, text: text.slice(s.from, s.to), onclick }));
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

// `goesOn`: the message before is from the same person, so a group shows
// their name and picture there. `split`: a voice message and its text are two
// messages (voice.js); neither repeats the other.
function bubble(m, goesOn, split) {
  const me = m.from === 'me';
  const b = el('div', { class: 'msg ' + (me ? 'me' : 'them') + (state.isGroup && !me ? ' faced' : '') + (goesOn ? ' again' : ''), id: 'm-' + m.id });
  if (!me && state.isGroup && !goesOn) b.append(face('msg ' + m.id, m.from, m.picture), el('div', { class: 'who', text: m.from }));
  if (m.reply_to && !(split && m.kind !== 'audio')) b.append(quote(m.reply_to));
  if (m.deleted) b.append(el('span', { class: 'att', text: 'Message deleted' }));
  if (m.attachment) b.append(attachment(m));
  if (m.text && m.transcript && !split) b.append(...transcript(m));
  else {
    if (m.text && !(split && m.attachment)) b.append(m.attachment ? el('div', { text: m.text }) : document.createTextNode(m.text));
    if (playable(m)) b.append(el('div', { class: 'under' }, saveButton(m, 'small', 'Save')));
  }
  if (m.picture_text) b.append(...pictureText(m));
  const unheard = { pending: 'Transcribing…', failed: 'No transcript' }[m.transcript];
  if (unheard) b.append(el('div', { class: 'att', text: unheard }));
  if (m.reactions) b.append(el('div', { class: 'reacts', text: m.reactions.map((r) => r.emoji).join(' ') }));
  b.append(el('div', { class: 'meta', text: new Date(m.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) + (m.edited ? ' · edited' : '') }));
  return answerable(b, m);
}

// The first message you haven't seen: the line "New" stands above it as long
// as the chat stays open.
function firstNew(msgs, unread) {
  const theirs = msgs.filter((m) => m.from !== 'me');
  return unread ? (theirs[theirs.length - unread] || theirs[0] || {}).id : null;
}

function withDays(msgs) {
  const out = [], split = apart(msgs);
  let day = '', before = null;
  for (const m of msgs) {
    const d = new Date(m.at).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
    if (d !== day) { out.push(el('div', { class: 'day', text: d })); day = d; before = null; }
    if (m.id === state.newFrom) { out.push(el('div', { class: 'new', role: 'separator' }, el('span', { text: 'New' }))); before = null; }
    const who = m.from + ' ' + (m.picture || '');
    out.push(bubble(m, before === who, split.has(m.id)));
    before = who;
  }
  return out;
}

// The open chat's messages that are loaded (state.messages), and a button for
// more of them.
function drawMessages() {
  $('msgs').replaceChildren(...(state.more ? [el('div', { class: 'more' }, el('button', { class: 'btn', type: 'button', text: 'Older messages', onclick: loadOlder }))] : []), ...withDays(state.messages));
}

async function openChat(id, focus) {
  state.chat = id;
  let data;
  try {
    data = await invoke('read_chat', { chatId: id, before: null });
  } catch (e) {
    $('chat').replaceChildren(el('div', { class: 'error', text: String(e) }));
    return;
  }
  const c = data.chat;
  state.isGroup = c.kind === 'group';
  if (state.shown !== id || c.unread) state.newFrom = firstNew(data.messages, c.unread);
  state.shown = id;
  const msgs = el('div', { class: 'msgs', id: 'msgs' });
  $('chat').replaceChildren(
    el('header', {},
      el('div', { class: 'whom' }, face('head ' + id, c.title, c.picture),
        el('div', {}, el('div', { class: 'title', text: c.title }),
          el('div', { class: 'sub', id: 'sub' }))),
      el('div', { class: 'acts', id: 'acts' })),
    msgs, composer(c));
  Object.assign(state, { messages: data.messages, more: data.more_before });
  drawHead(c);
  state.fresh = !focus;
  for (const e of ['wheel', 'pointerdown', 'keydown']) msgs.addEventListener(e, () => { state.fresh = false; }, { passive: true });
  state.stick = false;
  drawMessages();
  drawQuoted();
  drawTake({ chat: id });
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
  const msgs = $('msgs');
  if (!msgs || !state.chat) return;
  const atBottom = msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 40;
  if (!atBottom) return;
  state.fresh = false;
  const data = await invoke('read_chat', { chatId: state.chat, before: null }).catch(() => null);
  if (!data) return;
  // What arrives while you look elsewhere is new; what you watch arrive isn't.
  if (data.chat.unread && !document.hasFocus()) state.newFrom = firstNew(data.messages, data.chat.unread);
  Object.assign(state, { messages: data.messages, more: data.more_before });
  drawMessages();
  msgs.scrollTop = msgs.scrollHeight;
  const last = data.messages[data.messages.length - 1];
  if (last && last.from !== 'me' && document.hasFocus()) invoke('mark_read', { chatId: state.chat, eventId: last.id }).catch(() => {});
}

async function loadOlder() {
  const [first] = state.messages, chat = state.chat;
  if (!first) return;
  const data = await invoke('read_chat', { chatId: chat, before: new Date(first.at).getTime() });
  if (state.chat !== chat) return;
  Object.assign(state, { messages: data.messages.concat(state.messages), more: data.more_before });
  const msgs = $('msgs');
  const h = msgs.scrollHeight;
  drawMessages();
  msgs.scrollTop = msgs.scrollHeight - h;
}

// --- wiring ----------------------------------------------------------------

// Draw what is known at once; nothing waits for a slow part. The bridges can
// take seconds to answer while they start.
async function refresh() {
  renderSide();
  await Promise.all([renderList(), refreshStatus()]);
}

async function refreshStatus() {
  const space = state.space;
  const s = await invoke('status', { workspace: space }).catch(() => null);
  if (space !== state.space) return; // switched meanwhile
  state.status = s;
  renderSide();
}

async function refreshAccounts() {
  try {
    const now = await invoke('accounts');
    // A bridge that doesn't answer keeps what was last known about it.
    for (const [n, a] of Object.entries(now)) if (a.connected === null && state.accounts[n]) now[n] = state.accounts[n];
    state.accounts = now;
    renderSide();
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
  await Promise.all([refreshHead(), refreshMessages()]);
  setTimeout(() => { busy = false; if (again) { again = false; changed(); } }, 2000);
}
listen('index-changed', changed);
startKeys();
startVoice();
addEventListener('resize', fit);
setInterval(refreshAccounts, 30000);
refreshAccounts();

refresh();
