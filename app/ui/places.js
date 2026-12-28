// Where a chat stands in the list: pinned, active, snoozed, muted, settled.
// The idea and most rules are T3 Code's (github.com/pingdotgg/t3code, MIT):
// settle what is done, snooze what can wait, and news brings both back.
// Loaded before app.js, whose helpers these functions use.
'use strict';

const GROUPS = [['pinned', 'Pinned'], ['active', 'Active'], ['snoozed', 'Snoozed'], ['muted', 'Muted'], ['settled', 'Settled']];
const FOREVER = Date.UTC(9999, 11, 31);
const PUTS = {
  pin: { label: 'Pin', done: 'Pinned', key: '⇧⌘P' },
  unpin: { label: 'Unpin', done: 'Unpinned', key: '⇧⌘P' },
  settle: { label: 'Settle', done: 'Settled', key: '⌘E', about: 'Done for now. The next message brings it back.' },
  front: { label: 'Bring back', done: 'Back among the active chats', key: '⌘E' },
  snooze: { label: 'Snooze…', done: 'Snoozed', key: '⌘S', about: 'Away until a time, or until the next message.' },
  mute: { label: 'Mute', done: 'Muted', key: '⇧⌘M', about: 'New messages arrive, but the chat stays out of the way.' },
  unmute: { label: 'Unmute', done: 'Unmuted', key: '⇧⌘M' },
};
// The buttons on a row, and everything for the menu and the chat's header.
const ON_ROW = { pinned: ['mute', 'snooze', 'settle'], active: ['mute', 'snooze', 'settle'], snoozed: ['settle', 'front'], muted: ['unmute'], settled: ['front'] };
const ALL = {
  pinned: ['unpin', 'mute', 'snooze', 'settle'], active: ['pin', 'mute', 'snooze', 'settle'],
  snoozed: ['pin', 'mute', 'snooze', 'front'], muted: ['unmute'], settled: ['pin', 'mute', 'snooze', 'front'],
};

const standing = (c) => c.state || 'active';
const label = (what, c) => (what === 'front' && standing(c) === 'snoozed' ? 'Wake now' : PUTS[what].label);

// "tomorrow 09:00"; `short` for the narrow column in a row.
function until(iso, short) {
  const d = new Date(iso), now = new Date();
  if (d.getFullYear() > 9000) return short ? '' : 'until you wake it';
  const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  const year = d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' };
  const days = Math.round((new Date(d).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);
  if (short) return days ? d.toLocaleDateString([], days < 7 ? { weekday: 'short' } : { day: 'numeric', month: 'short', ...year }) + ' ' + time : time;
  const day = days === 0 ? 'today' : days === 1 ? 'tomorrow' : d.toLocaleDateString([], days < 7 ? { weekday: 'long' } : { day: 'numeric', month: 'long', ...year });
  return `until ${day} ${time}`;
}

// --- doing it, and taking it back ---------------------------------------------

async function put(ids, how) {
  let before;
  try { before = await invoke('put', { chatIds: ids, how }); } catch (e) { notice(String(e), true); return; }
  const what = PUTS[how.do].done + (how.until ? ' ' + until(how.until) : '');
  toast(ids.length > 1 ? `${ids.length} chats: ${what.toLowerCase()}` : what, before);
  await leave(ids);
  refresh();
  refreshHead();
}

// The rows slide out and the ones below close up. In a search they stay.
async function leave(ids) {
  const now = getComputedStyle(document.documentElement);
  const duration = parseFloat(now.getPropertyValue('--leave')) * (/\ds$/.test(now.getPropertyValue('--leave')) ? 1000 : 1);
  if (state.query || !duration) return;
  for (const r of document.querySelectorAll('#chats .row')) {
    if (!ids.includes(r.dataset.id)) continue;
    r.style.overflow = 'hidden';
    r.animate([{ height: r.offsetHeight + 'px' }, { height: 0, transform: 'translateX(24px)', opacity: 0 }], { duration, easing: now.getPropertyValue('--ease'), fill: 'forwards' });
  }
  await new Promise((done) => setTimeout(done, duration));
}

// Five seconds to take it back, with the button or ⌘Z.
let undo = null;
function toast(text, before) {
  clearTimeout(undo?.timer);
  const box = el('div', { class: 'toast', role: 'status' }, el('span', { text }), el('button', { type: 'button', text: 'Undo', title: '⌘Z', onclick: () => undo?.run() }));
  const gone = () => { $('toast').replaceChildren(); undo = null; };
  undo = { timer: setTimeout(gone, 5000), run: async () => {
    clearTimeout(undo.timer);
    gone();
    try { await invoke('put_back', { before }); } catch (e) { notice(String(e), true); }
    refresh();
    refreshHead();
  } };
  $('toast').replaceChildren(box);
}

function act(what, c, at) {
  if (what === 'snooze') snoozeMenu(c, at);
  else put([c.chat_id], { do: what });
}

function actButton(what, c, onpointerdown) {
  const p = PUTS[what];
  return el('button', { type: 'button', class: 'act', 'data-do': what, 'aria-label': label(what, c), title: `${label(what, c).replace('…', '')} (${p.key})` + (p.about ? '\n' + p.about : ''),
    onpointerdown,
    // The row's buttons act when the pointer is let go; this is for the keyboard.
    onclick: (e) => { if (!onpointerdown || e.detail === 0) act(what, c, e.currentTarget); } }, drawing(what));
}

// Pressing Settle on one row and dragging over others takes them all, as long
// as they are in the same group. Esc leaves them alone.
function range(what, c) {
  if (what === 'snooze') return undefined;
  return (e) => {
    if (e.button) return;
    e.preventDefault();
    const from = e.currentTarget.closest('.row');
    const rows = [...document.querySelectorAll('#chats .row')].filter((r) => r.dataset.state === from.dataset.state);
    let picked = [from], over = from;
    state.dragging = true;
    $('chats').dataset.doing = what;
    const move = (ev) => {
      over = document.elementFromPoint(ev.clientX, ev.clientY)?.closest('#chats .row');
      if (!rows.includes(over)) return;
      const [a, b] = [rows.indexOf(from), rows.indexOf(over)].sort((x, y) => x - y);
      picked = rows.slice(a, b + 1);
      for (const r of rows) r.classList.toggle('picked', picked.length > 1 && picked.includes(r));
    };
    const end = (go) => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', cancel);
      removeEventListener('keydown', key, true);
      for (const r of rows) r.classList.remove('picked');
      state.dragging = false;
      delete $('chats').dataset.doing;
      if (go) put(picked.map((r) => r.dataset.id), { do: what });
      else refresh();
    };
    // Let go somewhere else: like any button, nothing happens.
    const up = () => end(picked.length > 1 || over === from);
    const cancel = () => end(false);
    const key = (ev) => { if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); end(false); } };
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', cancel);
    addEventListener('keydown', key, true);
  };
}

const rowActs = (c) => el('div', { class: 'acts' }, ON_ROW[standing(c)].map((what) => actButton(what, c, range(what, c))));

// --- menus ----------------------------------------------------------------

let closeMenu = () => {};
// Where a menu opens: below a button, or at the pointer.
function spot(at) {
  if (!(at instanceof Element)) return { left: at.clientX ?? at.left, top: at.clientY ?? at.top, right: at.right };
  const r = at.getBoundingClientRect();
  return { right: r.right, top: r.bottom + 4 };
}

// `rows`: [text, hint, what to do, drawing], or an element.
function menu(at, name, rows) {
  closeMenu();
  const back = document.activeElement;
  const box = el('div', { class: 'menu', role: 'menu', 'aria-label': name }, rows.map((r) => (r instanceof Element ? r
    : el('button', { type: 'button', role: 'menuitem', onclick: () => { closeMenu(); r[2](); } }, r[3] ? drawing(r[3]) : null, el('span', { text: r[0] }), el('span', { class: 'hint', text: r[1] || '' })))));
  document.body.append(box);
  const { left, right, top } = spot(at);
  box.style.left = Math.max(8, Math.min(left ?? right - box.offsetWidth, innerWidth - box.offsetWidth - 8)) + 'px';
  box.style.top = Math.max(8, Math.min(top, innerHeight - box.offsetHeight - 8)) + 'px';
  const outside = (e) => { if (!box.contains(e.target)) closeMenu(); };
  const keys = (e) => {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenu(); }
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    const items = [...box.querySelectorAll('[role=menuitem]')];
    if (!by || !items.length || e.target.matches('input')) return;
    e.preventDefault();
    items[(items.indexOf(document.activeElement) + by + items.length) % items.length].focus();
  };
  closeMenu = () => {
    box.remove();
    removeEventListener('pointerdown', outside, true);
    removeEventListener('keydown', keys, true);
    closeMenu = () => {};
    if (back?.isConnected) back.focus({ preventScroll: true });
  };
  addEventListener('pointerdown', outside, true);
  addEventListener('keydown', keys, true);
  box.querySelector('button, input')?.focus();
}

function chatMenu(c, e) {
  e.preventDefault();
  menu(e, c.title, ALL[standing(c)].map((what) => [label(what, c), PUTS[what].key, () => act(what, c, e), what]));
}

function snoozeTimes(now = new Date()) {
  const at = (days, hour) => { const d = new Date(now); d.setDate(d.getDate() + days); d.setHours(hour, 0, 0, 0); return d.getTime(); };
  const toMonday = (8 - now.getDay()) % 7 || 7;
  return [
    ['In 1 hour', now.getTime() + 36e5], ['In 3 hours', now.getTime() + 3 * 36e5],
    now.getHours() < 18 && ['This evening', at(0, 18)], ['Tomorrow', at(1, 9)], toMonday > 1 && ['Monday', at(toMonday, 9)],
  ].filter(Boolean);
}

function snoozeMenu(c, from) {
  const at = spot(from); // the button may be drawn anew meanwhile
  const snooze = (time) => put([c.chat_id], { do: 'snooze', until: time });
  const local = (time) => new Date(time - new Date(time).getTimezoneOffset() * 6e4).toISOString().slice(0, 16);
  menu(at, 'Snooze', [
    ...snoozeTimes().map(([text, time]) => [text, new Date(time).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }), () => snooze(time)]),
    ['Pick a time…', '', () => {
      const input = el('input', { type: 'datetime-local', 'aria-label': 'Until', value: local(snoozeTimes().find(([t]) => t === 'Tomorrow')[1]), min: local(Date.now()) });
      menu(at, 'Pick a time', [el('form', { onsubmit: (e) => {
        e.preventDefault();
        const time = new Date(input.value).getTime();
        if (!(time > Date.now())) return input.focus();
        closeMenu();
        snooze(time);
      } }, input, el('button', { type: 'submit', class: 'btn', text: 'Snooze' }))]);
    }],
    ['Until I wake it', '', () => snooze(FOREVER)],
  ]);
}

// --- the list in groups -----------------------------------------------------

function grouped(chats) {
  const unfolded = (state.groups ??= new Set((remembered('groups') || '').split(' ').filter(Boolean)));
  const pinned = chats.some((c) => standing(c) === 'pinned');
  return GROUPS.flatMap(([id, name]) => {
    const rows = chats.filter((c) => standing(c) === id);
    if (!rows.length) return [];
    if (id === 'pinned' || id === 'active') return [pinned ? el('div', { class: 'part', text: name }) : null, ...rows.map((c) => chatRow(c))].filter(Boolean);
    if (id === 'snoozed') rows.sort((a, b) => new Date(a.snoozed_until) - new Date(b.snoozed_until));
    const open = unfolded.has(id);
    const news = rows.filter((c) => c.unread).length;
    return [el('button', { type: 'button', class: 'group', 'data-group': id, 'aria-expanded': String(open), onclick: () => {
      if (!unfolded.delete(id)) unfolded.add(id);
      remember('groups', [...unfolded].join(' '));
      renderList();
    } }, drawing({ snoozed: 'snooze', muted: 'mute', settled: 'settle' }[id]), el('span', { text: name }), el('span', { class: 'count', text: rows.length }),
    news ? el('span', { class: 'news', text: `${news} unread` }) : null), ...(open ? rows.map((c) => chatRow(c)) : [])];
  });
}

// --- the open chat ----------------------------------------------------------

function drawHead(c) {
  const same = state.info && $('acts').childElementCount && ['chat_id', 'state', 'snoozed_until', 'network'].every((k) => state.info[k] === c[k]);
  state.info = c;
  if (same) return;
  const where = { muted: 'Muted', settled: 'Settled', snoozed: c.snoozed_until && 'Snoozed ' + until(c.snoozed_until) }[standing(c)];
  $('sub').title = $('sub').textContent = [netName(c.network), c.kind === 'group' && c.members.length ? `${c.members.length + 1} people` : '', where].filter(Boolean).join(' · ');
  $('acts').replaceChildren(...ALL[standing(c)].map((what) => actButton(what, c)));
}

async function refreshHead() {
  const id = state.chat;
  if (!id || !$('acts')) return;
  const c = await invoke('chat', { chatId: id }).catch(() => null);
  if (c && id === state.chat && $('acts')) drawHead(c);
}

addEventListener('keydown', (e) => {
  if (!e.metaKey || e.ctrlKey || e.altKey || document.querySelector('dialog[open]')) return;
  const key = (e.shiftKey ? '⇧⌘' : '⌘') + e.key.toUpperCase();
  if (key === '⌘Z') {
    // In a text with words in it, ⌘Z is about the words.
    if (undo && !(e.target.matches('input, textarea') && e.target.value)) { e.preventDefault(); undo.run(); }
    return;
  }
  const c = state.info;
  const what = c && c.chat_id === state.chat && ALL[standing(c)].find((w) => PUTS[w].key === key);
  if (!what) return;
  e.preventDefault();
  act(what, c, $('acts').querySelector(`[data-do=${what}]`));
});
