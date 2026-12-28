// The first screen: connect a network, and this Mac gets ready on the way.
// It lies over the window as a dialog, so nothing behind it can be reached,
// and comes back until one network is connected.
// Loaded after app.js, whose parts it uses; its own names stay in the braces.
'use strict';
{
const CONNECTABLE = ['whatsapp', 'signal', 'slack', 'facebook', 'instagram'];
const BY_CODE = { whatsapp: 'Link a device', signal: 'Link a new device' };
const HINTS = (n) => (BY_CODE[n] ? 'Scan a code with your phone' : 'Log in with your account');
const STEPS = { settings: 'Getting this Mac ready…', server: 'Starting the store for your chats…', account: 'Starting the store for your chats…', index: 'Starting the search…' };

const start = { box: null, rows: {}, ready: false, settingUp: null, step: null };

async function firstScreen() {
  const now = await invoke('setup_state').catch(() => 'ready');
  start.ready = !['new', 'move_app', 'no_programs'].includes(now);
  if (start.ready) {
    // Set up, but nothing connected and nothing to read.
    const [s, a] = await Promise.all([invoke('status', {}).catch(() => null), invoke('accounts').catch(() => null)]);
    const all = Object.values(a || {});
    if (!s || !all.length || (s.networks || []).length || all.some((x) => x.connected !== false || x.login_ended)) return;
  }
  start.box = el('dialog', { id: 'start', 'aria-labelledby': 'start-title', oncancel: (e) => e.preventDefault(), onkeydown: (e) => {
    // ↩ is the blue button's, wherever the keyboard is.
    if (e.key === 'Enter' && !e.target.closest('button')) start.box.querySelector('.btn.fill')?.click();
  } });
  document.body.append(start.box);
  if (now === 'move_app') drawMove(); else if (now === 'no_programs') drawNoPrograms(); else drawNetworks();
  start.box.showModal();
}

const page = (title, text, ...more) => start.box.replaceChildren(el('div', { class: 'grip', 'data-tauri-drag-region': true }), el('div', { class: 'page' },
  el('h1', { id: 'start-title', text: title }), el('p', { text }), ...more));

function drawMove() {
  const trouble = el('p', { class: 'trouble', role: 'alert' });
  page('Move the app to your Applications folder',
    'It works in the background and has to stay where it is. Right now it is open from the disk image or from Downloads.',
    trouble,
    el('div', { class: 'last' }, el('button', { class: 'btn fill', autofocus: true, onclick: async (e) => {
      e.target.disabled = true;
      trouble.textContent = '';
      try { await invoke('move_app'); } catch (err) { trouble.textContent = String(err); e.target.disabled = false; }
    } }, 'Move and open again', kbd('↩', 'fill'))));
}

function drawNoPrograms() {
  page('The programs are missing', 'This window was built without the server and the bridges. scripts/install.sh in the source code builds and starts them.');
}

function drawNetworks() {
  const list = el('ul', { class: 'networks' }, CONNECTABLE.map((n) => (start.rows[n] = el('li', { 'data-state': 'idle' }))));
  start.trouble = el('div', { role: 'alert' });
  start.last = el('div', { class: 'last' });
  page('Your chats, on this Mac',
    'Connect an app. Its chats are copied here and kept up to date in the background, also while this window is closed. They stay on this Mac.',
    start.trouble, list, start.last,
    el('p', { class: 'fine', text: 'Most networks don’t allow apps like this one and may restrict an account that uses one.' }));
  CONNECTABLE.forEach((n) => drawRow(n, 'idle'));
}

// States of a row: idle, working, connected, failed.
function drawRow(n, what, text) {
  const row = start.rows[n];
  row.dataset.state = what;
  const any = CONNECTABLE.some((x) => ['working', 'connected'].includes(start.rows[x].dataset.state));
  const first = n === CONNECTABLE[0] && !any;
  const button = what === 'idle' || what === 'failed'
    ? el('button', { class: first ? 'btn fill' : 'btn', autofocus: first, onclick: () => connectFirst(n), 'aria-label': `Connect ${netName(n)}` }, what === 'failed' ? 'Try again' : 'Connect', first ? kbd('↩', 'fill') : null)
    : what === 'connected' ? el('span', { class: 'done' }, drawing('settle'), 'Connected') : null;
  row.replaceChildren(logo(n, true), el('div', { class: 'what' }, el('div', { class: 'name', text: netName(n) }), el('div', { class: 'hint', role: 'status', text: text || HINTS(n) }),
    what === 'working' && start.settingUp ? el('progress', { max: 5, value: 1 + Object.keys(STEPS).indexOf(start.step), 'aria-label': 'Setting up' }) : null), ...(button ? [button] : []));
}

function drawLast() {
  const any = CONNECTABLE.some((n) => start.rows[n].dataset.state === 'connected');
  if (!any || start.last.firstChild) return;
  start.last.append(el('span', { class: 'hint', text: 'The first chats arrive within minutes.' }),
    el('button', { class: 'btn fill', onclick: leave }, 'Show my chats', kbd('↩', 'fill')));
  start.last.lastChild.focus();
}

function leave() {
  start.box.close();
  start.box.remove();
  refreshAccounts();
  refresh();
}

// Everything on this Mac is set up once, by the first network.
async function setUp() {
  start.trouble.replaceChildren();
  start.step = 'settings';
  const say = (text) => CONNECTABLE.filter((x) => start.rows[x].dataset.state === 'working').forEach((x) => drawRow(x, 'working', text));
  const slow = setTimeout(() => say('macOS is checking the programs. The first time, that can take a minute.'), 8000);
  const unlisten = await listen('setup-step', (e) => { start.step = e.payload; say(STEPS[e.payload]); });
  const r = await invoke('set_up').catch((e) => ({ ok: false, message: String(e) }));
  clearTimeout(slow);
  unlisten();
  if (!r.ok) {
    start.trouble.replaceChildren(el('div', { class: 'trouble' }, el('span', { text: r.message }),
      r.not_allowed ? el('button', { class: 'btn', text: 'Open System Settings', onclick: () => invoke('open_login_items') }) : null));
  }
  return r.ok;
}

async function connectFirst(n) {
  if (!start.ready) {
    // A second network waits for the setup the first one started.
    start.settingUp ??= setUp();
    drawRow(n, 'working', STEPS.settings);
    CONNECTABLE.filter((x) => x !== n && start.rows[x].dataset.state === 'idle').forEach((x) => drawRow(x, 'idle'));
    start.ready = await start.settingUp;
    start.settingUp = null;
    if (!start.ready) { CONNECTABLE.forEach((x) => (start.rows[x].dataset.state === 'working' ? drawRow(x, 'failed', 'Not connected.') : drawRow(x, 'idle'))); return; }
  }
  drawRow(n, 'working', BY_CODE[n]
    ? `A window opens with a code. On your phone: ${netName(n)} → Settings → Linked devices → ${BY_CODE[n]}.`
    : `A window opens. Log in to ${netName(n)} there.`);
  const r = await invoke('connect', { bridge: n }).catch((e) => ({ ok: false, message: String(e) }));
  if (r.ok) drawRow(n, 'connected', 'Its chats are being copied.');
  else drawRow(n, 'failed', /window closed/.test(r.message) ? 'The window was closed before you were logged in.' : r.message);
  drawLast();
}

firstScreen();
}
