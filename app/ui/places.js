// Where a chat stands in the list: pinned, active, snoozed, muted, settled.
// The idea and most rules are T3 Code's (github.com/pingdotgg/t3code, MIT):
// settle what is done, snooze what can wait, and news brings both back.
// Loaded before app.js, whose helpers these functions use.
'use strict';

const GROUPS = [['snoozed', 'Snoozed'], ['muted', 'Muted'], ['settled', 'Settled']];
const FOREVER = Date.UTC(9999, 11, 31);
const PUTS = {
  pin: { label: 'Pin', key: '⇧⌘P' },
  unpin: { label: 'Unpin', key: '⇧⌘P' },
  settle: { label: 'Settle', key: '⌘E', about: words('about-settle').text },
  front: { label: 'Bring back', key: '⌘E' },
  snooze: { label: 'Snooze…', key: '⌘S', about: words('about-snooze').text },
  mute: { label: 'Mute', key: '⇧⌘M', about: words('about-mute').text },
  unmute: { label: 'Unmute', key: '⇧⌘M' },
};
// The buttons on a row, and everything for the menu.
const ON_ROW = { pinned: ['snooze', 'settle'], active: ['snooze', 'settle'], snoozed: ['settle', 'front'], muted: ['unmute'], settled: ['front'] };
const ALL = {
  pinned: ['unpin', 'mute', 'snooze', 'settle'], active: ['pin', 'mute', 'snooze', 'settle'],
  snoozed: ['pin', 'mute', 'snooze', 'front'], muted: ['unmute'], settled: ['pin', 'mute', 'snooze', 'front'],
};

const standing = (c) => c.state || 'active';
const upper = (s) => s[0].toUpperCase() + s.slice(1);
const label = (what, c) => (what === 'front' && standing(c) === 'snoozed' ? 'Wake now' : PUTS[what].label);

// "tomorrow 09:00"; `short` for the narrow column in a row.
function until(iso, short) {
  const d = new Date(iso), now = new Date();
  if (d.getFullYear() > 9000) return short ? '' : 'until you wake it';
  const time = dated(d, CLOCK);
  const year = d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' };
  const days = Math.round((new Date(d).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);
  if (short) return days ? dated(d, days < 7 ? { weekday: 'short' } : { day: 'numeric', month: 'short', ...year }) + ' ' + time : time;
  const day = days === 0 ? 'today' : days === 1 ? 'tomorrow' : dated(d, days < 7 ? { weekday: 'long' } : { day: 'numeric', month: 'long', ...year });
  return `until ${day} ${time}`;
}

// --- doing it, and taking it back ---------------------------------------------

async function put(ids, how) {
  let before;
  try { before = await invoke('put', { chatIds: ids, how }); } catch (e) { notice(e, true); return; }
  const what = words(`did-${how.do}`, { until: how.until && until(how.until) });
  toast(ids.length > 1 ? words('did-many', { n: ids.length, what: what.text.toLowerCase() }) : what, () => invoke('put_back', { before }));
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
    chatRows.forget('row ' + r.dataset.id); // it would stay as small as it gets now
    r.style.overflow = 'hidden';
    r.animate([{ height: r.offsetHeight + 'px' }, { height: 0, transform: 'translateX(24px)', opacity: 0 }], { duration, easing: now.getPropertyValue('--ease'), fill: 'forwards' });
  }
  await new Promise((done) => setTimeout(done, duration));
}

// Five seconds to take it back, with the button or ⌘Z: `back` does that. They stand still
// while the pointer is on it: who is on the way to the button has it. `text`: of words.js.
const TO_UNDO = 5000;
let undo = null;
function toast(text, back) {
  clearTimeout(undo?.timer);
  const box = el('div', { class: 'toast', role: 'status', onpointerenter: () => clearTimeout(undo?.timer), onpointerleave: () => undo?.wait() }, el('span', { text: why(text) }), el('button', { type: 'button', 'aria-keyshortcuts': 'Meta+Z', onclick: () => undo?.run() }, el('span', { text: 'Undo' }), kbd('⌘Z')));
  const gone = () => { if (!box.isConnected) return; $('toast').replaceChildren(); undo = null; };
  undo = { wait() { clearTimeout(this.timer); this.timer = setTimeout(gone, TO_UNDO); }, run: async () => {
    clearTimeout(undo.timer);
    gone();
    try { await back(); } catch (e) { notice(e, true); }
    await refresh();
    refreshHead();
  } };
  undo.wait();
  $('toast').replaceChildren(box);
}

function act(what, c, at) {
  if (what === 'snooze') snoozeMenu(c, at);
  else put([c.chat_id], { do: what });
}

// On a row in the list. The keys are for the open chat, so they are not here.
function rowButton(what, c) {
  const { about } = PUTS[what], name = label(what, c).replace('…', '');
  const does = what === 'snooze' ? opens((e) => act(what, c, e.currentTarget))
    // It acts when the pointer is let go; the click is for the keyboard.
    : { onpointerdown: range(what, c), onclick: (e) => { if (!e.detail) act(what, c); } };
  return el('button', { type: 'button', class: 'act word', 'data-do': what, 'aria-label': label(what, c), title: name + (about ? '\n' + about : ''), ...does }, name);
}

// Pressing Settle on one row and dragging over others takes them all, as long
// as they are in the same group. Esc leaves them alone.
function range(what) {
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

const rowActs = (c) => el('div', { class: 'acts' }, ON_ROW[standing(c)].map((what) => rowButton(what, c)));

// --- menus ----------------------------------------------------------------

let closeMenu = () => {};
// The key that closed a menu may still be held down. Its repeats would go to
// the field that has the keyboard again, where ⌫ would eat what you wrote.
let held = null;
addEventListener('keydown', (e) => {
  if (!e.repeat) held = null;
  else if (e.code === held && !document.querySelector('.menu')) { e.preventDefault(); e.stopImmediatePropagation(); }
}, true);
// A button that opens a menu does so with the press, as macOS does, not when it is let
// go; a second press closes it. The click is for the keyboard and VoiceOver.
let openedBy = null;
function opens(open) {
  const go = (e) => {
    if (e.currentTarget.ariaExpanded === 'true') { closeMenu(); return; }
    openedBy = e.currentTarget;
    try { open(e); } finally { openedBy = null; }
  };
  // VoiceOver's press is all of it at once, and its click has no count, like one from the keyboard.
  let pressed = false;
  return {
    'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onmousedown: (e) => { if (e.button || e.ctrlKey) return; e.preventDefault(); pressed = true; setTimeout(() => { pressed = false; }); go(e); },
    onclick: (e) => { if (!e.detail && !pressed) go(e); },
  };
}
// Where a menu opens: below a button, or at the pointer, and the link that lies there.
function spot(at) {
  if (!(at instanceof Element)) return { left: at.clientX ?? at.left, top: at.clientY ?? at.top, right: at.right, link: at.target?.closest?.('a') };
  const r = at.getBoundingClientRect();
  return { right: r.right, top: r.bottom + 4 };
}

// `rows`: { text, run, sign, hint, about, go, key, on, off, more, id }, an element, or null for a line. `go`: the
// hint says what a click does. `on`: true or false for one of several, ticked or not. `more`: a right click. The keys
// work while the menu is open, also on a chat that isn't. `opener`: the button it belongs to; a second click there
// closes it.
// One line is on, for the pointer and the keyboard together: it is the one that ↩ takes. Whoever presses, moves onto
// a line and lets go there has chosen it, unless it was so quick or so near that it was only a click.
const HELD = 200, MOVED = 8;
function menu(at, name, rows, opener = openedBy) {
  const again = opener?.ariaExpanded === 'true';
  closeMenu();
  if (again) return;
  if (opener) opener.ariaExpanded = 'true';
  const back = document.activeElement;
  const box = el('div', { class: 'menu', role: 'menu', 'aria-label': name }, rows.map((r) => (r instanceof Element ? r
    : !r ? el('hr')
    : el('button', { type: 'button', role: r.on === undefined ? 'menuitem' : 'menuitemradio', 'aria-checked': r.on === undefined ? null : String(r.on), 'data-id': r.id, 'data-key': r.key, title: r.about, 'aria-keyshortcuts': r.key && spoken(r.key), 'aria-disabled': r.off && 'true', onclick: () => { if (r.off) return; closeMenu(); r.run(); }, oncontextmenu: r.more || (() => {}) },
      r.on ? drawing('copied') : r.on === false ? el('span', { class: 'slot' }) : r.sign instanceof Element ? r.sign : r.sign ? drawing(r.sign) : null, el('span', { text: r.text }), r.hint ? el('span', { class: r.go ? 'hint go' : 'hint', text: r.hint }) : null, r.key ? kbd(r.key) : null))));
  (document.querySelector('dialog[open]') || document.body).append(box); // a picture that is shown large covers everything else
  const { left, right, top } = spot(at);
  box.style.left = Math.max(8, Math.min(left ?? right - box.offsetWidth, innerWidth - box.offsetWidth - 8)) + 'px';
  box.style.top = Math.max(8, Math.min(top, innerHeight - box.offsetHeight - 8)) + 'px';
  const outside = (e) => { if (!box.contains(e.target) && !opener?.contains(e.target)) closeMenu(); };
  const lineAt = (e) => e.target.closest?.('[role^=menuitem]'), since = performance.now();
  let from = null, drawn = false; // where the press that opened it came in, and whether it went on from there
  box.addEventListener('pointerdown', () => { from = 'here'; });
  box.addEventListener('pointermove', (e) => {
    const line = lineAt(e);
    if (e.buttons && from !== 'here') { from ??= e; drawn ||= Math.hypot(e.clientX - from.clientX, e.clientY - from.clientY) > MOVED; }
    delete box.dataset.keys;
    if (line && line !== document.activeElement) line.focus({ preventScroll: true });
  });
  box.addEventListener('pointerup', (e) => {
    if (drawn && performance.now() - since > HELD) lineAt(e)?.click();
    [from, drawn] = [null, false];
  });
  const keys = (e) => {
    held = e.code;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeMenu(); }
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    // Of a bar of emojis (react.js) only the one the keyboard is on.
    const items = [...box.querySelectorAll('[role^=menuitem]:not([tabindex="-1"])')];
    if (!items.length || e.target.matches('input')) return;
    const pressed = e.key === '+' && !e.metaKey ? '+' : chord(e);
    const keyed = [...box.querySelectorAll('[data-key]')].find((i) => i.dataset.key === pressed);
    if (keyed || e.metaKey) e.preventDefault();
    if (keyed) keyed.click();
    if (!by) return;
    e.preventDefault();
    box.dataset.keys = ''; // the pointer may still lie on another line
    const at = items.indexOf(document.activeElement);
    items[at < 0 && by < 0 ? items.length - 1 : (at + by + items.length) % items.length].focus();
  };
  closeMenu = () => {
    box.remove();
    if (opener) opener.ariaExpanded = 'false';
    removeEventListener('pointerdown', outside, true);
    removeEventListener('keydown', keys, true);
    closeMenu = () => {};
    if (back?.isConnected) back.focus({ preventScroll: true });
  };
  addEventListener('pointerdown', outside, true);
  addEventListener('keydown', keys, true);
  const all = [...box.querySelectorAll('button, input')];
  (box.querySelector(':scope > [aria-checked=true]') || all.find((b) => !b.closest('.emojis')) || all[0])?.focus();
}

// Everything that can be done with a chat, and at the right how it is now: a
// right click on its row or its header, or the button in the header.
function chatMenu(c, at) {
  at.preventDefault?.();
  const from = spot(at);
  const now = { unpin: 'Pinned', unmute: 'Muted', front: upper(c.snoozed_until ? until(c.snoozed_until) : standing(c)) };
  const rows = c.kind === 'group' ? [{ text: 'Group info', hint: c.member_count > 1 ? groupInfo.count(c) : null, key: COMMANDS.group.key, sign: 'people', run: () => groupInfo.open(c, from) }, null] : [];
  rows.push(...ALL[standing(c)].map((what) => ({ text: label(what, c), hint: now[what], about: PUTS[what].about, key: PUTS[what].key, sign: what, run: () => act(what, c, from) })));
  rows.push(null, { text: 'Move to…', hint: `In ${spaceName(c.workspace)}`, key: COMMANDS.move.key, sign: 'move', run: () => moveMenu(c, from) });
  rows.push({ text: c.locked ? 'Unlock chat' : 'Lock chat', sign: c.locked ? 'unlock' : 'lock', about: words(c.locked ? 'about-unlock' : 'about-lock').text, run: () => locks.put(c, !c.locked) });
  // A network that is kept from agents as a whole is not changed for one chat.
  rows.push(c.locked ? { text: 'Kept from agents', hint: 'While locked', sign: 'kept', off: true } : access().networks.includes(c.network) ? { text: 'Kept from agents', hint: `All of ${netName(c.network)}`, sign: 'kept', off: true }
    : kept(c) ? { text: 'Let agents read it', hint: 'Kept from them', sign: 'agents', run: () => setKept(c, false) }
      : { text: 'Keep from agents', hint: 'They may read', sign: 'kept', run: () => setKept(c, true) });
  menu(from, c.title, rows, at instanceof Element ? at : undefined);
}

const access = () => state.status?.agent_access || { chats: [], networks: [] };
const kept = (c) => access().chats.includes(c.chat_id) || access().networks.includes(c.network);
async function setKept(c, on) {
  const set = (keep) => invoke('set_agent_access', { chatId: c.chat_id, network: null, allowed: !keep });
  try { await set(on); } catch (e) { notice(e, true); return; }
  toast(words(on ? 'did-keep' : 'did-let'), () => set(!on));
  await refreshStatus();
  refreshHead();
}

// Into another space, or a new one.
function moveMenu(c, from) {
  const at = spot(from);
  menu(at, 'Move to', [
    ...spaces().map(({ id, name }, i) => ({ text: name, on: id === c.workspace, key: i < 9 ? String(i + 1) : null, run: () => moveTo(c, id) })), null,
    { text: 'New space…', sign: 'more', key: 'N', run: () => newSpace(at, c) },
  ]);
}

// Also where it is already: then the user has said so, and agents leave it there.
async function moveTo(c, to) {
  const move = async (workspace) => {
    await invoke('set_workspace', { chatId: c.chat_id, workspace });
    const checked = state.review.get(c.chat_id);
    if (checked) state.review.set(c.chat_id, { ...checked, workspace, decided: true });
  };
  try { await move(to); } catch (e) { notice(e, true); return; }
  if (to !== c.workspace) toast(words('did-move', { space: spaceName(to) }), () => move(c.workspace));
  refresh();
  refreshHead();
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
    ...snoozeTimes().map(([text, time]) => ({ text, hint: dated(time, CLOCK), run: () => snooze(time) })),
    { text: 'Pick a time…', run: () => {
      const input = el('input', { type: 'datetime-local', 'aria-label': 'Until', value: local(snoozeTimes().find(([t]) => t === 'Tomorrow')[1]), min: local(Date.now()) });
      menu(at, 'Pick a time', [el('form', { onsubmit: (e) => {
        e.preventDefault();
        const time = new Date(input.value).getTime();
        if (!(time > Date.now())) return input.focus();
        closeMenu();
        snooze(time);
      } }, input, el('button', { type: 'submit', class: 'btn' }, 'Snooze', kbd('↩', 'fill')))]);
    } },
    { text: 'Until I wake it', run: () => snooze(FOREVER) },
  ].map((r, i) => ({ ...r, key: String(i + 1) })));
}

// --- the list in groups -----------------------------------------------------

// Pinned chats, then the active ones; the others are in groups at the end,
// folded, whose headings stay in sight at the bottom of the list.
function grouped(chats) {
  const unfolded = (state.groups ??= new Set((remembered('groups') || '').split(' ').filter(Boolean)));
  const of = (id) => chats.filter((c) => standing(c) === id);
  const groups = GROUPS.map(([id, name]) => ({ id, name, rows: of(id) })).filter((g) => g.rows.length);
  return [...of('pinned'), ...of('active')].map(rowOf).concat(groups.flatMap(({ id, name, rows }, i) => {
    if (id === 'snoozed') rows.sort((a, b) => new Date(a.snoozed_until) - new Date(b.snoozed_until));
    const open = unfolded.has(id);
    const news = rows.filter((c) => c.unread).length;
    const heading = () => el('button', { type: 'button', class: 'group' + (i ? '' : ' first'), 'data-group': id, 'aria-expanded': String(open), style: { bottom: (groups.length - 1 - i) * HEADING + 'px' }, onclick: () => {
      if (open && below(id)) { reveal(id); return; }
      if (!unfolded.delete(id)) unfolded.add(id);
      remember('groups', [...unfolded].join(' '));
      drawList();
      if (unfolded.has(id)) reveal(id);
    } }, el('span', { text: name }), el('span', { class: 'count', text: news ? `${news} unread` : rows.length }));
    return [chatRows.get('group ' + id, [open, news, rows.length, i, groups.length].join(), heading), ...(open ? rows.map(rowOf) : [])];
  }));
}

// The rows of a group can be further down than the window reaches, while its
// heading waits at the bottom. A click then shows as many as fit.
const HEADING = 32; // 30 and the 2 to the next
const rowsOf = (id) => [...document.querySelectorAll(`#chats .row[data-state=${id}]`)];
const after = (id) => HEADING * [...document.querySelectorAll('#chats .group')].reverse().findIndex((g) => g.dataset.group === id);
const below = (id) => rowsOf(id)[0].offsetTop + HEADING / 2 > $('chats').scrollTop + $('chats').clientHeight - after(id);
function reveal(id) {
  const list = $('chats'), rows = rowsOf(id), last = rows.at(-1);
  if (last) list.scrollTop = Math.max(list.scrollTop, Math.min(last.offsetTop + last.offsetHeight + after(id) - list.clientHeight, rows[0].offsetTop - HEADING));
}

// What came may move the rows just before you press, and then another chat is under the
// pointer: it would open, and whoever wrote there would see that you have read it. So a
// press is for the chat that stood there as long ago as people need to react to what
// they see, if the pointer has rested since: who moved it has aimed anew, at what is
// there now. (T3 Code lets such a press do nothing: Sidebar.shiftGuard.ts.)
const aimed = (() => {
  const SEEN = 300, RESTS = 6; // a hand on the mouse is never quite still
  let before = [], meant = null; // how the rows stood, until when, and where the pointer was
  let x = 0, y = 0;
  addEventListener('pointermove', (e) => { [x, y] = [e.clientX, e.clientY]; }, { capture: true, passive: true });
  const lately = () => (before = before.filter((b) => performance.now() - b.until < SEEN));
  // Draws the list. What you did yourself in that moment moves nothing by surprise.
  function keep(draw) {
    if (performance.now() - touched < SEEN) before = [];
    else if ($('chats').matches(':hover')) lately().push({ until: performance.now(), x, y, rows: listed().map((r) => [r.dataset.id, r.offsetTop, r.offsetHeight]) });
    draw();
  }
  addEventListener('pointerdown', (e) => {
    meant = null;
    const row = e.target.closest?.('#chats .row'), [then] = lately(), list = $('chats');
    if (!row || !then || Math.hypot(e.clientX - then.x, e.clientY - then.y) > RESTS) return;
    const at = e.clientY - list.getBoundingClientRect().top + list.scrollTop, id = then.rows.find(([, top, high]) => at >= top && at < top + high)?.[0];
    if (!id || id === row.dataset.id) return;
    meant = id;
    e.stopImmediatePropagation();
  }, true);
  // The buttons of the row do nothing then: Settle would be for the wrong one.
  for (const type of ['mousedown', 'click', 'contextmenu']) addEventListener(type, (e) => {
    if (!meant || (type === 'click' && !e.detail)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const chat = state.chats?.find((c) => c.chat_id === meant);
    if (type === 'click' && e.target.closest('#chats .main')) openChat(meant);
    if (type === 'contextmenu' && chat) chatMenu(chat, e);
  }, true);
  return { keep };
})();
const rowOfChat = (id) => document.querySelector(`#chats .row[data-id="${CSS.escape(id)}"]`);

// --- the open chat ----------------------------------------------------------

// Beside the name stands only what is not as usual, with the signs of the list.
// Everything else, and every change, is in the menu.
function drawHead(c) {
  const where = standing(c), all = access().networks.includes(c.network);
  const people = c.member_count > 1 ? groupInfo.count(c) : '';
  const drawn = [people, where, c.snoozed_until, spaceName(c.workspace), kept(c), all, !!c.locked, !!c.reactions, !!c.files, !!c.voice && recordsVoice()].join();
  const same = state.info?.chat_id === c.chat_id && $('marks').dataset.drawn === drawn;
  state.info = c;
  drawToEnd();
  if (same) return;
  $('marks').dataset.drawn = drawn;
  if ($('sub')) $('sub').textContent = people; // only a group has it
  const mark = (sign, name, about, text) => el('span', { class: 'mark', role: 'img', 'aria-label': name, title: about ? `${name}\n${about}` : name }, drawing(sign), text && el('span', { class: 'time', text }));
  $('marks').replaceChildren(...[
    c.workspace !== 'private' && el('span', { class: 'tag', text: spaceName(c.workspace), title: `In ${spaceName(c.workspace)}` }),
    where === 'pinned' && mark('pin', 'Pinned'),
    where === 'muted' && mark('mute', 'Muted', PUTS.mute.about),
    where === 'snoozed' && mark('snooze', c.snoozed_until ? 'Snoozed ' + until(c.snoozed_until) : 'Snoozed', PUTS.snooze.about, c.snoozed_until && until(c.snoozed_until, true)),
    where === 'settled' && mark('settle', 'Settled', PUTS.settle.about),
    c.locked && mark('lock', 'Locked'),
    !c.locked && kept(c) && mark('kept', all ? `${netName(c.network)} is kept from agents` : 'Kept from agents'),
  ].filter(Boolean));
  menuFor(c);
}

async function refreshHead() {
  const id = state.shown;
  if (!id || !$('marks')) return;
  const c = await invoke('chat', { chatId: id }).catch(() => null);
  if (id !== state.shown || !$('marks')) return;
  if (c?.shut) closeChat(); // it was locked meanwhile, on the phone
  else if (c) drawHead(c);
}
