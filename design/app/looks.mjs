// Draws four layouts of the whole app, by day and by night, with the made-up
// chats of people.mjs, the app's own tokens and signs, and elements after T3
// Code (github.com/pingdotgg/t3code, MIT). They are drawings to choose from, not
// the app.
//
//   node design/app/looks.mjs OUT_FOLDER [A B C D]
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHATS, MESSAGES, MEMBERS, PICTURES, NOW } from './people.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const app = join(here, '..', '..', 'app');
const { webkit } = createRequire(join(app, 'package.json'))('playwright-core');
const [out = '.', ...only] = process.argv.slice(2);
const [W, H] = (process.env.SIZE || '1280x800').split('x').map(Number);

const js = await readFile(join(app, 'ui/app.js'), 'utf8');
const SIGNS = {
  ...Object.fromEntries([...js.matchAll(/^ {2}(\w+): '(M[^']+)'/gm)].map((m) => [m[1], m[2]])),
  search: 'M7 2.4a4.6 4.6 0 1 0 0 9.2 4.6 4.6 0 0 0 0-9.2zM10.4 10.4l3.4 3.4',
  sidebar: 'M3 2.8h10a1.2 1.2 0 0 1 1.2 1.2v8a1.2 1.2 0 0 1-1.2 1.2H3A1.2 1.2 0 0 1 1.8 12V4A1.2 1.2 0 0 1 3 2.8zM6.2 2.8v10.4',
  filter: 'M2.4 4.4h11.2M4.6 8h6.8M6.6 11.6h2.8',
  settings: 'M8 5.8a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4zM8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6L5 5M11 11l1.4 1.4M3.6 12.4L5 11M11 5l1.4-1.4',
  plug: 'M5.8 1.8v3.4M10.2 1.8v3.4M4 5.2h8v2.4a4 4 0 0 1-8 0zM8 11.6v2.6',
  reply: 'M6 3.4L2.4 7 6 10.6M2.4 7h7a4 4 0 0 1 4 4v1.4',
  attach: 'M13 7.4l-5.2 5.2a3.1 3.1 0 0 1-4.4-4.4l5.6-5.600a2.1 2.1 0 0 1 3 3l-5.500 5.500a1 1 0 0 1-1.500-1.500l4.800-4.800',
  inbox: 'M2 8.8l2-5.600h8l2 5.600v3.800H2zM2 8.800h3.400l1 1.800h3.200l1-1.800H14',
  eye: 'M1.600 8S4 3.800 8 3.800 14.400 8 14.400 8 12 12.200 8 12.200 1.600 8 1.600 8zM8 6.200a1.800 1.800 0 1 0 0 3.600 1.800 1.800 0 0 0 0-3.600z',
  mail: 'M2.800 3.600h10.400a1 1 0 0 1 1 1v6.800a1 1 0 0 1-1 1H2.800a1 1 0 0 1-1-1V4.600a1 1 0 0 1 1-1zM2.200 4.400L8 8.800l5.800-4.400',
  work: 'M2.800 5h10.400a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H2.800a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM5.800 5V3.600a1 1 0 0 1 1-1h2.400a1 1 0 0 1 1 1V5M1.800 8.600h12.400',
  people: 'M6 3a2.200 2.200 0 1 0 0 4.400A2.200 2.200 0 0 0 6 3zM1.800 13c0-2.400 1.800-4 4.200-4s4.200 1.600 4.200 4M10.600 3.200a2.200 2.200 0 0 1 0 4M11.800 9.400c1.500.500 2.400 1.800 2.400 3.600',
  play: 'M5.4 3.400v9.200L12.800 8z',
  up: 'M8 13V3.200M3.800 7.400L8 3.200l4.200 4.200',
  down: 'M4.400 6.400L8 10l3.600-3.600',
};
const NAMES = { whatsapp: 'WhatsApp', signal: 'Signal', slack: 'Slack', facebook: 'Messenger', instagram: 'Instagram' };
const TINT = { jonas: '#3d5a80', team: '#6b4fa0', neigh: '#6b4fa0', som: '#7a3b52', nadia: '#8a5a1c' };
const uri = (s) => 'data:image/svg+xml,' + encodeURIComponent(s);
const LOGO = Object.fromEntries(await Promise.all(Object.keys(NAMES).map(async (n) => [n, uri((await readFile(join(app, 'ui/networks', n + '.svg'), 'utf8')).trim())])));

const sign = (k, size = 16) => `<svg class="sign" width="${size}" height="${size}" viewBox="0 0 16 16"><path d="${SIGNS[k]}"/></svg>`;
const kbd = (k) => `<kbd>${k}</kbd>`;
const logo = (n, size = 18) => `<img class="logo" src="${LOGO[n]}" width="${size}" height="${size}" alt="${NAMES[n]}">`;
const first = (s) => s.split(' ')[0];
function face(id, size = 36, net) {
  const c = CHATS.find((x) => x.chat_id === id) || { title: id };
  const letters = c.title.replace('Dr. ', '').split(' ').slice(0, 2).map((w) => w[0]).join('');
  return `<span class="face" style="--s:${size}px">${PICTURES[id] ? `<img src="${uri(PICTURES[id])}" alt="">` : `<b style="background:${TINT[id]}">${letters}</b>`}${net ? logo(net, size > 30 ? 16 : 12) : ''}</span>`;
}
const time = (iso) => { const d = new Date(iso), n = new Date(NOW); return d.toDateString() === n.toDateString() ? d.toTimeString().slice(0, 5) : d.getDate() + ' ' + d.toLocaleDateString('en', { month: 'short' }); };
const when = (c) => (c.snoozed_until ? 'Tue 09:00' : time(c.last_activity));
const from = (c) => { const f = c.last_message.from; return f === 'me' ? 'You: ' : c.kind === 'group' ? first(f) + ': ' : ''; };
const kind = (c) => (c.last_message.kind ? sign(c.last_message.kind, 14) : '');
const fresh = (c) => c.unread && c.state !== 'muted';
const eye = (c, words) => (fresh(c) ? `<span class="fresh"><i></i>${words ? `${c.unread} new` : ''}</span>` : '');
const of = (state) => CHATS.filter((c) => c.state === state);
const acts = `<span class="acts"><button class="b">${sign('snooze', 14)}Snooze ${kbd('⌘S')}</button><button class="b">${sign('settle', 14)}Settle ${kbd('⌘E')}</button></span>`;
const section = (name, n, open) => `<div class="section">${name}<span class="n">${n}</span><span class="${open ? 'open' : ''}">${sign('down', 12)}</span></div>`;
const seg = (names, on, cls = '') => `<div class="seg ${cls}">${names.map((n, i) => `<button class="${i === on ? 'on' : ''}">${n}</button>`).join('')}</div>`;
const lights = '<span class="lights"><i></i><i></i><i></i></span>';

// --- a chat's messages ---------------------------------------------------------
const wave = `<svg class="wave" viewBox="0 0 176 24">${Array.from({ length: 44 }, (_, i) => { const h = 4 + Math.round(16 * Math.abs(Math.sin(i * 1.7) * Math.cos(i * .37 + 1))); return `<rect x="${i * 4}" y="${12 - h / 2}" width="2" height="${h}" rx="1"/>`; }).join('')}</svg>`;
const voice = `<div class="voice"><button class="round">${sign('play', 14)}</button>${wave}<span>0:09</span></div>`;
function message(m, i, all) {
  const again = i && all[i - 1].from === m.from && m.at.slice(0, 13) === all[i - 1].at.slice(0, 13) && i !== 2;
  const me = m.from === 'me';
  const text = (m.text || '').replace('Apfelkuchen', '<u>Apfelkuchen</u>');
  const small = (...x) => `<div class="small">${x.join('')}</div>`;
  const body = (m.kind === 'audio' ? voice : '') + (m.kind === 'image' ? `<img class="photo" src="${uri(PICTURES.note)}" alt="">` : '')
    + (text ? `<div>${text}</div>` : '') + (m.kind === 'image' ? `<div class="read">${m.picture_text}</div>` : '')
    + (m.kind === 'audio' ? small('<a>1 put right</a>', '<a>Original</a>', '<a>Save</a>') : '') + (m.kind === 'image' ? small(`<a>Copy text</a>`) : '');
  const stamp = `<span class="stamp">${time(m.at)}</span>`;
  return (i === 2 ? '<div class="new"><span>New</span></div>' : '')
    + `<div class="m ${me ? 'me' : 'them'} ${again ? 'again' : ''}">${me || again ? '' : face(m.picture, 30)}<div class="bubble">${me || again ? '' : `<div class="who">${m.from}${stamp}</div>`}${body}${me ? stamp : ''}</div>${m.reactions ? '<span class="react">👍</span>' : ''}</div>`;
}
const talk = `<div class="talk"><div class="col"><div class="day">Today</div>${MESSAGES.house.map(message).join('')}</div></div>`;
const composer = (more = '') => `<div class="composer"><div class="col"><div class="card"><div class="ph">Message Familie &amp; Freunde</div><div class="row2"><button class="i">${sign('attach')}</button>${more}<span class="grow"></span><button class="send">Send ${kbd('↩')}</button></div></div></div></div>`;
const share = `<button class="b quiet">${sign('eye', 14)}Agents may read</button>`;
const place = `<button class="b quiet">Private ${kbd('⌥⌘M')}</button>`;
const crumb = `<div class="crumb">${logo('whatsapp', 16)}<span class="soft">WhatsApp</span><span class="slash">/</span><b>Familie &amp; Freunde</b><span class="soft">5 people</span></div>`;
const tools = `<div class="tools"><button class="b quiet">${sign('unpin')}${kbd('⇧⌘P')}</button><button class="b quiet">${sign('mute')}${kbd('⇧⌘M')}</button><button class="b line">Snooze ${kbd('⌘S')}</button><button class="b line">Settle ${kbd('⌘E')}</button></div>`;

const item = (s, text, key, cls = '') => `<div class="it ${cls}">${sign(s)}<span>${text}</span>${key ? kbd(key) : ''}</div>`;
const menu = (style) => `<div class="menu night-only" style="${style}">${item('reply', 'Reply', '⌘R')}${item('pin', 'Pin', '⇧⌘P')}${item('work', 'Move to Private', '⌥⌘M')}<hr>${item('mute', 'Mute', '⇧⌘M')}${item('snooze', 'Snooze…', '⌘S', 'on')}${item('settle', 'Settle', '⌘E')}</div>`;

const net = (n, right) => `<div class="it">${logo(n, 16)}<span>${NAMES[n]}</span><em>${right}</em></div>`;
const filter = (style) => `<div class="menu night-only" style="${style}">${item('inbox', 'All chats', '⇧⌘A', 'on')}${item('reply', 'Needs reply', '⇧⌘R')}${item('eye', 'Unread', '⇧⌘U')}${item('mail', 'Official mail', '⇧⌘O')}<hr>${net('whatsapp', 6)}${net('signal', 3)}${net('slack', 1)}${net('facebook', 'Connect')}${net('instagram', 'Connect')}</div>`;

// --- rows -----------------------------------------------------------------------
const cls = (c) => `${c.chat_id === 'house' ? 'on' : ''} ${c.chat_id === 'lea' ? 'over' : ''} ${c.chat_id === 'jonas' ? 'menued' : ''} ${fresh(c) ? 'unread' : ''}`;
const tag = (c) => (c.workspace === 'work' ? '<span class="tag">Work</span>' : '');
const card = (c) => `<div class="r ${cls(c)}">${face(c.chat_id, 36, c.network)}<div class="t"><div class="l1"><span class="name">${c.title}</span>${tag(c)}<time>${when(c)}</time></div><div class="l2"><span class="x">${from(c)}${kind(c)}${c.last_message.text}</span>${eye(c, true)}</div></div>${c.chat_id === 'lea' ? acts : ''}</div>`;
const triple = (c) => `<div class="r three ${cls(c)}"><div class="t"><div class="l0">${face(c.chat_id, 18)}<span class="name0">${c.title}</span>${fresh(c) ? eye(c, true) : `<time>${when(c)}</time>`}</div><div class="l1"><span class="x">${c.last_message.text}</span></div><div class="l2">${c.last_message.kind ? kind(c) : c.last_message.from === 'me' ? sign('reply', 14) : c.kind === 'group' ? sign('people', 14) : sign('front', 14).replace('sign', 'sign none')}<span class="x">${c.last_message.from === 'me' ? 'You' : first(c.last_message.from)}${c.workspace === 'work' ? ', Work' : ''}</span>${logo(c.network, 14)}</div></div>${c.chat_id === 'lea' ? acts : ''}</div>`;
const line = (c) => `<div class="r one ${cls(c)}">${face(c.chat_id, 24, c.network)}<span class="name">${c.title}</span><span class="x">${from(c)}${kind(c)}${c.last_message.text}</span>${tag(c)}${eye(c, false)}<time>${when(c)}</time>${c.chat_id === 'lea' ? acts : ''}</div>`;
const list = (row) => of('pinned').map(row).join('') + of('active').map(row).join('');
const shelves = (row) => section('Snoozed', 1, true) + of('snoozed').map(row).join('') + section('Muted', '1 unread', false) + section('Settled', 2, false);

const search = `<div class="search">${sign('search')}<span>Search</span>${kbd('⌘K')}</div>`;
const nav = (s, text, right, on) => `<div class="nav ${on ? 'on' : ''}">${s}<span>${text}</span>${right || ''}</div>`;
const LAYOUTS = {
  A: () => `<aside class="side" style="width:320px"><div class="bar">${lights}<span class="grow"></span><button class="i">${sign('sidebar')}</button></div>
      <div class="top">${search}<button class="i">${sign('filter')}</button></div>${seg(['All', 'Work', 'Private'], 0, 'wide')}
      <div class="rows">${list(card)}</div><div class="low">${shelves(card)}</div>
      <div class="foot"><button class="i">${sign('settings')}</button><button class="i">${sign('plug')}</button><span class="grow"></span><span class="note">All on this Mac, synced 16:42</span></div></aside>
    <main>${`<header>${crumb}${tools}</header>`}${talk}${composer(place + share)}</main>${filter('left:84px;top:80px')}`,
  B: () => `<aside class="side" style="width:220px"><div class="bar">${lights}</div>${seg(['All', 'Work', 'Private'], 0, 'wide')}
      <div class="navs">${nav(sign('inbox'), 'All chats', kbd('⇧⌘A'), true)}${nav(sign('reply'), 'Needs reply', kbd('⇧⌘R'))}${nav(sign('eye'), 'Unread', '<span class="pill">2</span>' + kbd('⇧⌘U'))}${nav(sign('mail'), 'Official mail', kbd('⇧⌘O'))}</div>
      <div class="section still">Networks</div><div class="navs">${['whatsapp', 'signal', 'slack'].map((n) => nav(logo(n, 16), NAMES[n], `<span class="n">${CHATS.filter((c) => c.network === n).length}</span>`)).join('')}${['facebook', 'instagram'].map((n) => nav(logo(n, 16), NAMES[n], '<span class="n">Connect</span>')).join('')}</div>
      <span class="grow"></span><div class="foot"><button class="i">${sign('settings')}</button><span class="note">All on this Mac, synced 16:42</span></div></aside>
    <section class="list" style="width:332px"><div class="top first">${search}</div><div class="rows">${list(card)}</div><div class="low">${shelves(card)}</div></section>
    <main class="bubbles"><header>${crumb}${tools}</header>${talk}${composer(place + share)}</main>${menu('left:312px;top:176px')}`,
  C: () => `<aside class="side" style="width:272px"><div class="bar">${lights}<span class="grow"></span><button class="i">${sign('sidebar')}</button></div>
      <div class="top">${search}<button class="i">${sign('filter')}</button></div>
      <div class="rows">${list(triple)}</div><div class="low">${section('Snoozed', 1, false) + section('Muted', '1 unread', false) + section('Settled', 2, false)}</div>
      <div class="foot"><button class="i">${sign('settings')}</button><button class="i">${sign('plug')}</button></div></aside>
    <main class="withcard"><header>${crumb}<div class="tools"><button class="i on">${sign('sidebar').replace('<svg', '<svg style="transform:scaleX(-1)"')}</button></div></header>${talk}${composer('')}
      <div class="details"><div class="it"><span class="stack">${['paula', 'ben', 'lea', 'mara'].map((p) => face(p, 22)).join('')}</span><span>5 people</span>${sign('down', 12)}</div><div class="it">${logo('whatsapp', 16)}<span>WhatsApp</span></div><div class="it">${sign('work')}<span>Private</span>${kbd('⌥⌘M')}</div><div class="it">${sign('eye')}<span>Agents may read</span><span class="switch"></span></div><hr>
        ${item('unpin', 'Unpin', '⇧⌘P')}${item('mute', 'Mute', '⇧⌘M')}${item('snooze', 'Snooze…', '⌘S')}${item('settle', 'Settle', '⌘E')}</div></main>${menu('left:32px;top:232px')}`,
  D: () => `<aside class="side rail" style="width:76px"><div class="bar">${lights}</div><button class="i on">${sign('inbox', 18)}</button><button class="i">${sign('reply', 18)}</button><button class="i dotted">${sign('eye', 18)}</button><button class="i">${sign('mail', 18)}</button><hr>${['whatsapp', 'signal', 'slack', 'facebook', 'instagram'].map((n, i) => `<button class="i ${i > 2 ? 'off' : ''}">${logo(n, 20)}</button>`).join('')}<span class="grow"></span><button class="i">${sign('settings', 18)}</button></aside>
    <section class="list ground" style="width:560px"><div class="top first">${search}${seg(['All', 'Work', 'Private'], 0)}</div><div class="rows">${list(line)}${shelves(line)}</div>
      <div class="keys">${[['↑↓', 'Move'], ['⌘R', 'Reply'], ['⌘E', 'Settle'], ['⌘S', 'Snooze'], ['⇧⌘M', 'Mute']].map(([k, t]) => `<span>${kbd(k)}${t}</span>`).join('')}</div></section>
    <main><header>${crumb}<div class="tools"><button class="b line">Settle ${kbd('⌘E')}</button></div></header>${talk}${composer(share)}</main>${menu('left:330px;top:148px')}`,
};

const css = (await readFile(join(app, 'ui/tokens.css'), 'utf8')) + (await readFile(join(here, 'looks.css'), 'utf8'));
await mkdir(out, { recursive: true });
const browser = await webkit.launch();
for (const k of only.length ? only : Object.keys(LAYOUTS)) {
  const html = `<!doctype html><meta charset="utf-8"><style>${css}</style><body class="${k}">${LAYOUTS[k]()}`;
  for (const [mode, name] of [['light', 'day'], ['dark', 'night']]) {
    const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 2, colorScheme: mode });
    await page.setContent(html);
    await page.evaluate(() => { const t = document.querySelector('.talk'); t.scrollTop = t.scrollHeight; });
    await page.waitForTimeout(150);
    await page.screenshot({ path: join(out, `${k}-${name}.png`) });
    await page.close();
  }
  if (process.env.HTML) await writeFile(join(out, k + '.html'), html);
}
await browser.close();
