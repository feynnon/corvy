// Keyboard shortcuts. One table: the keys, the hints on the buttons and the
// menu bar all come from it. Hints look like T3 Code's (MIT) and are written
// the way macOS writes them: ⌃ ⌥ ⇧ ⌘, then the key.
// Loaded before places.js and app.js, whose functions the commands use.
'use strict';

const chat = () => (state.info && state.info.chat_id === state.chat ? state.info : null);
const view = (id) => () => setFilter({ view: id });
// Pin or Unpin, whichever fits the open chat.
const onChat = (key) => ({ can: () => !!chat(), run: () => {
  const what = ALL[standing(chat())].find((w) => PUTS[w].key === key);
  if (what) act(what, chat(), $('more'));
} });

// `menu`: the text in the menu bar. `can`: whether it does anything right now.
const COMMANDS = {
  search: { key: '⌘K', menu: 'Search', run: () => { showSide(true); $('q').focus(); $('q').select(); } },
  filter: { key: '⇧⌘F', menu: 'Filter…', run: () => { showSide(true); filterMenu(); } },
  settings: { key: '⌘,', menu: 'Settings…', run: () => settingsPage.toggle() },
  all: { key: '⇧⌘A', menu: 'All Chats', run: () => showAll() },
  toreply: { key: '⇧⌘R', menu: 'Needs Reply', run: view('reply') },
  unread: { key: '⇧⌘U', menu: 'Unread', run: view('unread') },
  official: { key: '⇧⌘O', menu: 'Official Mail', run: view('official') },
  // ⌥⌘2 is the first space, ⌥⌘9 the eighth.
  'space-all': { key: '⌥⌘1', menu: 'All Spaces', run: () => setFilter({ space: null }) },
  ...Object.fromEntries(Array.from({ length: 8 }, (_, i) => [`space-${i + 1}`, { key: `⌥⌘${i + 2}`, get menu() { return spaces()[i]?.name; }, can: () => !!spaces()[i], run: () => setFilter({ space: spaces()[i].id }) }])),
  sidebar: { key: '⌘B', menu: 'Show or Hide Sidebar', run: () => showSide(document.querySelector('.app').classList.contains('narrow')) },
  reply: { key: '⌘R', menu: 'Reply', can: () => !!$('reply'), run: () => $('reply').focus() },
  react: { key: '⇧⌘E', menu: 'React…', can: () => !!reactTarget(), run: () => reactTo(reactTarget(), null, true) },
  forward: { key: '⌘L', menu: 'Forward…', can: () => !!$('reply') && !!forward.target(), run: () => forward.open(forward.whole(forward.target())) },
  earlier: { key: '⌘↑', menu: 'Quote Earlier Message', can: () => !!$('reply'), run: () => quoteStep(-1) },
  later: { key: '⌘↓', menu: 'Quote Later Message', can: () => quoted.has(here()), run: () => quoteStep(1) },
  attach: { key: '⌘O', menu: 'Attach Files…', can: () => takesFiles(), run: () => attach(here(), 'pick') },
  dictate: { key: '⌘D', menu: 'Dictate', can: () => !!here(), run: () => record(true) },
  voice: { key: '⇧⌘D', menu: 'Record Voice Message', can: () => takesVoice(), run: () => record(false) },
  group: { key: '⌘I', menu: 'Group Info', can: () => chat()?.kind === 'group', run: () => groupInfo.open(chat(), $('sub')?.checkVisibility() ? $('sub') : $('more')) },
  settle: { key: '⌘E', menu: 'Settle', ...onChat('⌘E') },
  snooze: { key: '⌘S', menu: 'Snooze…', ...onChat('⌘S') },
  mute: { key: '⇧⌘M', menu: 'Mute', ...onChat('⇧⌘M') },
  pin: { key: '⇧⌘P', menu: 'Pin', ...onChat('⇧⌘P') },
  move: { key: '⌥⌘M', menu: 'Move to…', can: () => !!chat(), run: () => moveMenu(chat(), $('more')) },
  // Without a key; whole networks are not changed for one chat.
  agents: { menu: 'Keep from Agents', can: () => !!chat() && !chat().locked && !access().networks.includes(chat().network), run: () => setKept(chat(), !kept(chat())) },
  lock: { menu: 'Lock Chat', can: () => !!chat(), run: () => locks.put(chat(), !chat().locked) },
  next: { key: '⌃⇥', menu: 'Next Chat', run: () => step(1) },
  previous: { key: '⌃⇧⇥', menu: 'Previous Chat', run: () => step(-1) },
  updates: { menu: 'Check for Updates…', run: () => lookForUpdate(true) },
  uninstall: { menu: 'Delete Everything from This Mac…', run: () => askToUninstall() },
  // Only where its button is.
  confirm: { key: '⌘↩', can: () => !!document.querySelector('.checkhead .btn'), run: () => document.querySelector('.checkhead .btn').click() },
};

function showSide(on) {
  document.querySelector('.app').classList.toggle('narrow', !on);
  remember('sidebar', !on && 'off');
}

const NAMES = { Enter: '↩', Escape: 'esc', Tab: '⇥', ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Backspace: '⌫' };
// What was pressed, written like the keys in the table. With ⌥ a letter key
// types something else (⌥M is µ), so the key itself counts there.
function chord(e) {
  const code = /^(?:Digit(\d)|Key([A-Z]))$/.exec(e.code || '');
  const key = NAMES[e.key] || (code && (code[1] || (e.altKey && code[2]))) || e.key.toUpperCase();
  return (e.ctrlKey ? '⌃' : '') + (e.altKey ? '⌥' : '') + (e.shiftKey ? '⇧' : '') + (e.metaKey ? '⌘' : '') + key;
}

// The hint on a button. `cls`: 'fill' on a filled button, 'hold' where there
// is only room for it while ⌘ is held down.
const kbd = (key, cls) => el('kbd', { class: cls || '', 'aria-hidden': 'true', text: key });
// The same for screen readers: aria-keyshortcuts="Shift+Meta+M".
const spoken = (key) => key.replace('⌃', 'Control+').replace('⌥', 'Alt+').replace('⇧', 'Shift+').replace('⌘', 'Meta+').replace('↩', 'Enter').replace('⇥', 'Tab').replace('esc', 'Escape').replace('⌫', 'Backspace');

// That goes wherever you are, and whatever is on top.
const endsRecording = (id) => !!live && (id === 'dictate' || id === 'voice');

function run(id) {
  const c = COMMANDS[id];
  if (!endsRecording(id) && (document.querySelector('dialog[open]') || (c.can && !c.can()))) return false;
  c.run();
  return true;
}

// --- moving through the list ------------------------------------------------

const listed = () => [...document.querySelectorAll('#chats .row')];
const press = (row) => row?.querySelector('.main, .open')?.click();

function step(by) {
  const rows = listed().filter((r) => r.dataset.id);
  const at = rows.findIndex((r) => r.dataset.id === state.chat);
  const row = rows[at < 0 ? (by > 0 ? 0 : rows.length - 1) : at + by];
  press(row);
  row?.scrollIntoView({ block: 'nearest' });
}

// While the numbers show, they stay with their chats, whatever comes and moves them:
// you are aiming at one.
let shownFor = null; // the chats that had them when ⌘ was pressed, or their rows
const rowsWithKeys = () => (shownFor || listed().slice(0, 9)).map((r) => (typeof r === 'string' ? rowOfChat(r) : r));
function numbered() {
  for (const r of document.querySelectorAll('#chats [data-jump]')) delete r.dataset.jump;
  rowsWithKeys().forEach((r, i) => { if (r) r.dataset.jump = `⌘${i + 1}`; });
}

// --- listening -------------------------------------------------------------

function onKey(e) {
  if (e.isComposing) return;
  // Holding ⌘ alone for a moment shows every key in the window.
  clearTimeout(onKey.held);
  if (e.key === 'Meta') {
    onKey.held = setTimeout(() => { shownFor = listed().slice(0, 9).map((r) => r.dataset.id || r); document.body.classList.add('keys'); }, 350);
    return;
  }
  const pressed = chord(e), id = Object.keys(COMMANDS).find((k) => COMMANDS[k].key === pressed);
  if (document.querySelector('.menu, dialog[open]') && !endsRecording(id)) return; // they have their own
  const typing = e.target.matches?.('input, textarea');
  if (pressed === '⌘Z') {
    // In a text with words in it, ⌘Z is about the words.
    if (undo && !(typing && e.target.value)) { e.preventDefault(); undo.run(); }
    return;
  }
  const jump = /^⌘([1-9])$/.exec(pressed);
  if (jump) { e.preventDefault(); press(rowsWithKeys()[jump[1] - 1]); return; }
  if (pressed === 'esc' && settingsPage.isOpen() && !(typing && e.target.value)) { e.preventDefault(); settingsPage.close(); return; }
  if (pressed === '⌘F') { e.preventDefault(); run('search'); return; } // what other apps call it
  if ((id === 'dictate' || id === 'voice') && e.repeat) { e.preventDefault(); return; } // held too long, it would start and stop
  if (id && !(id === 'confirm' && typing)) { if (run(id)) e.preventDefault(); return; }
  // In the list: up and down, and from the search into it.
  const rows = listed().map((r) => r.querySelector('.main, .open'));
  const at = rows.indexOf(document.activeElement);
  const search = e.target === $('q');
  if (search && pressed === '↩' && $('q').value.trim()) { e.preventDefault(); openFirst(); }
  const by = { '↓': 1, '↑': -1 }[pressed];
  if (!by || (at < 0 && !(search && by > 0))) return;
  e.preventDefault();
  if (at + by < 0) $('q').focus(); else rows[at + by]?.focus();
}

// ↩ in the search opens what stands first, also right after the last letter: then the
// list still has what was there before, and the first chat of that would be a wrong one.
async function openFirst() {
  const typed = $('q').value.trim();
  if (typed !== state.query) searchFor(typed);
  await searching;
  if ($('q').value.trim() === typed) press(listed()[0]);
}

function letGo() {
  clearTimeout(onKey.held);
  document.body.classList.remove('keys');
  if (!shownFor) return;
  shownFor = null;
  numbered();
}

// --- the menu bar -----------------------------------------------------------

const inMenu = {};
async function menuBar() {
  const M = window.__TAURI__.menu;
  if (!M) return; // the test without a window
  const native = (key) => key.replace('⌃', 'Ctrl+').replace('⌥', 'Alt+').replace('⇧', 'Shift+').replace('⌘', 'Cmd+').replace('⇥', 'Tab').replace('↑', 'Up').replace('↓', 'Down');
  const updates = await invoke('updates').catch(() => null);
  delete inMenu.voice; // it may be gone
  const part = async (p) => {
    if (!COMMANDS[p]) return M.PredefinedMenuItem.new({ item: p });
    // A single & would mark a letter, as on Windows, and be gone.
    return (inMenu[p] = await M.MenuItem.new({ id: p, text: COMMANDS[p].menu.replaceAll('&', '&&'), accelerator: COMMANDS[p].key && native(COMMANDS[p].key), action: () => run(p) }));
  };
  const sub = async (text, ...parts) => M.Submenu.new({ text, items: await Promise.all(parts.map(part)) });
  const windows = await sub('Window', 'Minimize', 'Maximize');
  const bar = await M.Menu.new({ items: await Promise.all([
    sub('Corvy', { About: null }, ...(updates?.can ? ['updates'] : []), 'Separator', 'settings', 'Separator', 'uninstall', 'Separator', 'Services', 'Separator', 'Hide', 'HideOthers', 'ShowAll', 'Separator', 'Quit'),
    sub('File', 'CloseWindow'),
    sub('Edit', 'Undo', 'Redo', 'Separator', 'Cut', 'Copy', 'Paste', 'SelectAll', 'Separator', 'search'),
    sub('View', 'all', 'toreply', 'unread', 'official', 'filter', 'Separator', 'space-all', ...spaces().slice(0, 8).map((_, i) => `space-${i + 1}`), 'Separator', 'sidebar', 'Fullscreen'),
    sub('Chat', 'reply', 'react', 'forward', 'earlier', 'later', 'attach', 'dictate', ...(recordsVoice() ? ['voice'] : []), 'Separator', 'group', 'settle', 'snooze', 'mute', 'pin', 'move', 'lock', 'agents', 'Separator', 'next', 'previous'),
    windows,
  ]) });
  await bar.setAsAppMenu();
  await windows.setAsWindowsMenuForNSApp();
  menuFor(chat());
}
// Drawn anew when there is more to choose from, one after the other.
menuBar.again = () => { menuBar.drawn = Promise.resolve(menuBar.drawn).then(menuBar).catch((e) => console.error(e)); };

// The Chat menu says what its items would do with the open chat.
function menuFor(c) {
  const say = (id, text) => { inMenu[id]?.setText(text); inMenu[id]?.setEnabled(!!c); };
  const has = (what) => c && ALL[standing(c)].includes(what);
  say('settle', has('front') ? (standing(c) === 'snoozed' ? 'Wake Now' : 'Bring Back') : 'Settle');
  say('snooze', 'Snooze…');
  say('mute', has('unmute') ? 'Unmute' : 'Mute');
  say('pin', has('unpin') ? 'Unpin' : 'Pin');
  say('move', 'Move to…');
  say('lock', c?.locked ? 'Unlock Chat' : 'Lock Chat');
  say('agents', c && kept(c) ? 'Let Agents Read It' : 'Keep from Agents');
  inMenu.agents?.setEnabled(COMMANDS.agents.can());
  inMenu.group?.setEnabled(c?.kind === 'group');
  for (const id of ['reply', 'forward', 'earlier', 'later']) inMenu[id]?.setEnabled(!!c);
  inMenu.dictate?.setEnabled(!!c || !!live);
  inMenu.react?.setEnabled(!!c?.reactions);
  inMenu.attach?.setEnabled(!!c?.files);
  inMenu.voice?.setEnabled(!!c?.voice || !!live);
  if ($('attach')) $('attach').hidden = !c?.files;
  showButtons();
}

function startKeys() {
  addEventListener('keydown', onKey, true);
  addEventListener('keyup', (e) => { if (e.key === 'Meta') letGo(); }, true);
  addEventListener('blur', letGo);
  addEventListener('pointerdown', letGo, true);
  new MutationObserver(numbered).observe($('chats'), { childList: true });
  if (remembered('sidebar')) document.querySelector('.app').classList.add('narrow');
  menuBar.again();
  menuBar.drawn.then(() => { menuBar.ready = true; });
  startFiles();
  const kept = startDrafts();
  startVoice(kept);
  startOutbox(kept);
}
