// UI smoke test without a window: the app's HTML/JS in headless WebKit, with
// a stand-in for Tauri's invoke() that answers with made-up chats. REAL=1
// answers from the real index through the `inbox` CLI instead. Writes
// screenshots to $OUT (default: a temp folder).
//
//   node tests/ui-smoke.mjs
import { createServer } from 'node:http';
import { readFile, readdir, mkdtemp } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir, homedir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync, crc32 } from 'node:zlib';
import { webkit } from 'playwright-core';
import { below, programming, programsAsk } from './programs.mjs';
import { reactor, reacting } from './react.mjs';
import { agentAccess, isOn, notices, setting, settingUp, switchTo } from './settings.mjs';
import { locating, locations, mapsAreOn, mapSquare } from './location.mjs';
import { feeling, felt, hands } from './feel.mjs';
import { nearAndFar } from './near.mjs';
import { attaching, filing, waitingPicture } from './files.mjs';
import { recording, recorder, SPEECH } from './voice.mjs';
import { keeping, sharing, shared } from './album.mjs';
import { pointing, remember } from './pointer.mjs';
import { dictating } from './dictate.mjs';
import { things } from './things.mjs';
import { drafting, reloading, restarting } from './drafts.mjs';
import { forget, handedOver, posting, sending, server as outbox, withPosted } from './outbox.mjs';
import { forwarding } from './forward.mjs';
import { hearing, reading, tallOne, written } from './written.mjs';
import { linked } from './links.mjs';
import { typed } from './typing.mjs';
import { polling, voting } from './polls.mjs';
import { grouping, groups, known } from './group.mjs';
import { howFar, reads, ticking } from './ticks.mjs';
import { goesAllTheSame, meantTo } from './throws.mjs';
import { refusals, refusing } from './refused.mjs';
import { asLocked, inSight, lockable, locking, shut } from './locks.mjs';
import { filtering, letThrough, sorted, space, spacesOf } from './spaces.mjs';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');
const inbox = process.env.INBOX_BIN || join(homedir(), 'Library/Application Support/local-inbox/bin/inbox');
const out = process.env.OUT || (await mkdtemp(join(tmpdir(), 'inbox-ui-')));
const calls = [], sent = [];
const latest = {}; // command → what it was last called with

const ago = (min) => new Date(Date.now() - min * 60e3).toISOString();
const chat = (id, title, network, kind, unread, min, text, from) => ({ chat_id: id, title, network, workspace: 'private', kind, unread, last_activity: ago(min), last_message: { from: from || title, text } });
const CHATS = [
  chat('!jonas:x', 'Jonas Weber', 'linkedin', 'direct', 1, 5, "Perfect, I'll send an invite for Thursday 15:00."),
  chat('!fam:x', 'Family', 'whatsapp', 'group', 2, 180, 'Sunday 1 pm at ours?', 'Mum'),
  chat('!lea:x', 'Lea Krause', 'signal', 'direct', 0, 3000, 'see you there', 'me'),
];
// The group has a picture, Lea's can't be loaded, Jonas has none.
Object.assign(CHATS[1], { title: '🏡 Family & friends', picture: 'mxc://x/1' });
Object.assign(CHATS[1].last_message, { from: 'Paula Weber', kind: 'image', text: 'Photo' });
CHATS[2].picture = 'mxc://x/lost';
CHATS[1].reactions = CHATS[2].reactions = { each: 1, only: null }; // WhatsApp and Signal; LinkedIn here takes none
CHATS[1].files = CHATS[2].files = true; // nor files
CHATS[1].voice = CHATS[2].voice = true; // nor voice messages
const GROUP = [
  { id: '$g1', from: 'Paula Weber', picture: 'mxc://x/2', at: ago(200), text: 'Who is coming on Sunday?' },
  { id: '$g2', from: 'Paula Weber', picture: 'mxc://x/2', at: ago(199), text: '1 pm at ours' },
  { id: '$g3', from: 'Ben Weber', at: ago(190), text: 'Us!', reply_to: { id: '$g2', from: 'Paula Weber', text: 'Photo', kind: 'image' } },
  { id: '$g4', from: 'me', at: ago(185), text: 'Me too' },
  { id: '$g5', from: 'Paula Weber', picture: 'mxc://x/2', at: ago(180), kind: 'image', attachment: { name: 'table.png', type: 'image/png' } },
];
// Two chats an agent sorted, for the review.
Object.assign(CHATS[0], { workspace: 'work', sorted_by_agent: { reason: 'Setting up a call about a contract', reviewed: false } });
Object.assign(CHATS[2], { sorted_by_agent: { reason: 'Says too little to tell', reviewed: false } });
const kept = new Set(), keptNetworks = [];
const reviewing = () => CHATS.filter((c) => c.sorted_by_agent);
const FIXES = [
  { heard: 'Thirsty', meant: 'Thursday', searched: false, state: 'done' },
  { heard: 'agenda', meant: 'addenda', searched: true, state: 'maybe' },
];
const slowly = new Map(); // chat → an answer that comes later
let loading = 0, lastLook = null;
let found = null; // what the search finds instead of the words below
const accounts = { linkedin: { connected: true }, whatsapp: { connected: true }, signal: { connected: null }, instagram: { connected: null }, telegram: { connected: false } };
// What the first screen gets to hear; the test changes it.
const first = { state: 'ready', setUp: async () => ({ ok: true }), connect: () => ({ ok: false, message: 'signal: 502 bad gateway', closed: false }), moved: false, newest: undefined };
const MESSAGES = [
  { id: '$1', from: 'Jonas Weber', at: ago(60), text: 'Do you have 20 minutes next week? Tuesday or Thursday? <b>not bold</b>' },
  { id: '$2', from: 'me', at: ago(40), text: 'Sounds good. Thursday 15:00?', reply_to: { id: '$1', from: 'Jonas Weber', text: 'Do you have 20 minutes…' } },
  { id: '$pic', from: 'Jonas Weber', at: ago(20), kind: 'image', attachment: { name: 'office.png', type: 'image/png' } },
  { id: '$note', from: 'Jonas Weber', at: ago(19.5), kind: 'image', text: 'from the shop', attachment: { name: 'parcel.png', type: 'image/png' }, picture_text: ['Your parcel arrives on Friday', '', ...Array.from({ length: 9 }, (_, i) => `Line ${i + 1}`)].join('\n') },
  { id: '$gone', from: 'Jonas Weber', at: ago(19), kind: 'image', attachment: { name: 'lost.png', type: 'image/png' } },
  { id: '$svg', from: 'Jonas Weber', at: ago(18), kind: 'image', attachment: { name: 'logo.svg', type: 'image/svg+xml' } },
  { id: '$pdf', from: 'Jonas Weber', at: ago(15), kind: 'file', attachment: { name: 'agenda.pdf', type: 'application/pdf' } },
  { id: '$voice', from: 'Jonas Weber', at: ago(12), kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' }, transcript: 'done', text: 'Hi, just calling about Thursday. I still need:\n\n- the agenda\n- the room', tidied: true, fixes: FIXES },
  { id: '$new', from: 'Jonas Weber', at: ago(11), kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' }, transcript: 'pending' },
  { id: '$3', from: 'Jonas Weber', at: ago(5), text: "Perfect, I'll send an invite for Thursday 15:00.", reactions: [{ emoji: '👍', from: 'me' }] },
];
let sawChats;
const seen = new Promise((r) => { sawChats = r; }); // also on a busy Mac the bridges don't answer before the test has looked
function made(cmd, args) {
  switch (cmd) {
    case 'status': return {
      networks: inSight(CHATS).map((c) => ({ network: c.network, chats: 1, unread: c.unread, chats_still_loading_history: loading })),
      locked: shut(CHATS), workspaces: spacesOf(inSight(CHATS)), to_review: reviewing().length,
      last_sync: lastLook ?? ago(0), agent_access: { networks: [...agentAccess(), ...keptNetworks], chats: [...kept] }, notices: [...notices(), ...below()], maps: isOn('maps'), records_voice: isOn('voice-record'),
    };
    // Slower than anything else, as when the bridges have just started.
    case 'accounts': return Promise.all([seen, new Promise((r) => setTimeout(r, 1500))]).then(() => accounts);
    case 'set_workspace': { const c = CHATS.find((x) => x.chat_id === args.chatId); c.workspace = args.workspace; delete c.sorted_by_agent; return null; }
    case 'confirm_workspaces': args.chatIds.forEach((id) => { delete CHATS.find((x) => x.chat_id === id).sorted_by_agent; }); return null;
    case 'list_chats': return letThrough(inSight(CHATS, args), args).filter((c) => !args.query || c.title.toLowerCase().includes(args.query.toLowerCase()));
    case 'chat': return lockable(cmd, args) ?? known(args.chatId) ?? { ...asLocked(sorted(CHATS.find((c) => c.chat_id === args.chatId))), member_count: 2, members: ['Jonas Weber'] };
    case 'put': return args.chatIds.map((id) => {
      const c = CHATS.find((x) => x.chat_id === id), { state, snoozed_until } = c;
      c.state = { settle: 'settled', snooze: 'snoozed', mute: 'muted', pin: 'pinned' }[args.how.do] || 'active';
      c.snoozed_until = args.how.until && new Date(args.how.until).toISOString();
      return { chat_id: id, was: { state, snoozed_until } };
    });
    case 'put_back': args.before.forEach((b) => { const c = CHATS.find((x) => x.chat_id === b.chat_id); c.state = b.was.state; c.snoozed_until = b.was.snoozed_until; }); return null;
    case 'read_chat': return lockable(cmd, args) ?? slowly.get(args.chatId)?.(args) ?? { chat: { ...asLocked(sorted(CHATS.find((c) => c.chat_id === args.chatId))), member_count: 2, members: ['Jonas Weber'] }, messages: withPosted(args.chatId, args.chatId === '!fam:x' ? GROUP : MESSAGES), more_before: false };
    case 'search': return found || [{ chat_id: '!jonas:x', message_id: '$3', chat: 'Jonas Weber', network: 'linkedin', from: 'Jonas Weber', at: ago(5), text: 'an invite for «Thursday» 15:00' },
      { chat_id: '!jonas:x', message_id: '$note', chat: 'Jonas Weber', network: 'linkedin', from: 'Jonas Weber', at: ago(19), text: 'open until «Thursday»', in_picture: true }]
      .filter((h) => h.text.replace(/[«»]/g, '').toLowerCase().includes(args.query.toLowerCase()) && letThrough(inSight(CHATS, args), args).some((c) => c.chat_id === h.chat_id));
    case 'set_fix': {
      FIXES[args.index].state = args.on ? 'done' : 'undone';
      const said = (f) => (f.state === 'done' ? f.meant : f.heard);
      const voice = MESSAGES.find((m) => m.id === args.messageId);
      voice.text = `Hi, just calling about ${said(FIXES[0])}. I still need:\n\n- the ${said(FIXES[1])}\n- the room`;
      setTimeout(() => page.evaluate(() => { changed(); }), 5); // the index has it, and says so
      return { text: voice.text, fixes: FIXES };
    }
    case 'set_agent_access': kept[args.allowed ? 'delete' : 'add'](args.chatId); return null;
    case 'heard': return 'um hi just calling about Thursday';
    case 'setup_state': return first.state;
    case 'services_trouble': { const t = first.trouble; first.trouble = null; return t ?? null; }
    case 'set_up': return first.setUp();
    case 'uninstall': return ['WhatsApp', 'Signal'];
    case 'move_app': first.moved = true; return null;
    case 'updates': return { can: first.newest !== undefined, automatic: true };
    case 'newest_version': return { version: first.newest, this: '0.1.0' };
    case 'connect': return first.connect(args.bridge);
    case 'react': return reactor(cmd, args, GROUP);
    case 'reactions': return reactor(cmd, args, GROUP).then((now) => ({ ...now, got: howFar(args.chatId) }));
    default: return drafting(cmd, args) ?? posting(cmd, args, sent) ?? programming(cmd, args) ?? setting(cmd, args) ?? locating(cmd, args) ?? attaching(cmd, args) ?? recorder(cmd, args) ?? keeping(cmd, args) ?? space(cmd, args, CHATS) ?? lockable(cmd, args) ?? voting(cmd, args) ?? groups(cmd, args) ?? reads(cmd, args) ?? refusing(cmd, args) ?? {};
  }
}
const REAL = process.env.REAL === '1';
const PIXEL = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');

// A made-up portrait: a round head on a coloured ground.
function portrait([r, g, b], n = 96) {
  const rows = [];
  for (let y = 0; y < n; y++) {
    const row = [0];
    for (let x = 0; x < n; x++) {
      const on = Math.hypot(x - 48, y - 38) < 17 || Math.hypot(x - 48, y - 96) < 34;
      row.push(...(on ? [245, 240, 232] : [r, g, b]));
    }
    rows.push(Buffer.from(row));
  }
  const part = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const len = Buffer.alloc(4), sum = Buffer.alloc(4);
    len.writeUInt32BE(data.length); sum.writeUInt32BE(crc32(body));
    return Buffer.concat([len, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(n, 0); head.writeUInt32BE(n, 4); head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), part('IHDR', head), part('IDAT', deflateSync(Buffer.concat(rows))), part('IEND', Buffer.alloc(0))]);
}
const FACES = { 'mxc://x/1': portrait([196, 120, 82]), 'mxc://x/2': portrait([92, 128, 104]) };
const SCREENSHOT = portrait([120, 132, 160], 1500);
const asked = [];

// Four seconds: two of silence, two of a tone.
const SOUND = Buffer.alloc(44 + 32000, 0x80);
for (let i = 16000; i < 32000; i++) SOUND[44 + i] = 128 + Math.round(90 * Math.sin(i / 3));
SOUND.write('RIFF', 0); SOUND.writeUInt32LE(36 + 32000, 4); SOUND.write('WAVEfmt ', 8); SOUND.writeUInt32LE(16, 16);
SOUND.writeUInt16LE(1, 20); SOUND.writeUInt16LE(1, 22); SOUND.writeUInt32LE(8000, 24); SOUND.writeUInt32LE(8000, 28);
SOUND.writeUInt16LE(1, 32); SOUND.writeUInt16LE(8, 34); SOUND.write('data', 36); SOUND.writeUInt32LE(32000, 40);

// Each call has to fit its command in the app: the name, no argument it doesn't
// know, none missing. Tauri says so only when the button is pressed.
const src = join(ui, '..', 'src-tauri', 'src');
const rust = (await Promise.all(['main.rs', 'settings.rs', 'attach.rs', 'drafts.rs', 'locked.rs', 'outbox.rs', 'person.rs', 'programs.rs', 'typing.rs', 'voice.rs', 'updates.rs'].map((f) => readFile(join(src, f), 'utf8')))).join('\n');
const listed = rust.slice(rust.indexOf('generate_handler!['), rust.indexOf('])', rust.indexOf('generate_handler![')));
const COMMANDS = Object.fromEntries([...rust.matchAll(/#\[tauri::command[^\]]*\]\s*(?:pub )?(?:async )?fn (\w+)\(([^)]*)\)/g)]
  .filter(([, name]) => new RegExp(`\\b${name}\\b`).test(listed))
  .map(([, name, args]) => [name, [...args.matchAll(/(\w+): (Option)?/g)].filter(([, a]) => a !== 'app' && a !== 'window').map(([, a, optional]) => [a.replace(/_(\w)/g, (_, c) => c.toUpperCase()), !!optional])]));
const wrong = new Set();
function fits(cmd, args) {
  const takes = COMMANDS[cmd];
  if (!takes) { wrong.add(`there is no ${cmd}`); return; }
  for (const k of Object.keys(args)) if (!takes.some(([a]) => a === k)) wrong.add(`${cmd} has no ${k}`);
  for (const [a, optional] of takes) if (!optional && args[a] == null) wrong.add(`${cmd} needs ${a}`);
}

const cli = (...a) => JSON.parse(execFileSync(inbox, a, { encoding: 'utf8' }));
function answer(cmd, args) {
  calls.push(cmd);
  latest[cmd] = args;
  fits(cmd, args);
  if (!REAL) return made(cmd, args);
  switch (cmd) {
    case 'accounts': return cli('status').accounts;
    case 'status': return { ...cli('status'), agent_access: { networks: [], chats: [] } };
    case 'list_chats': return cli('chats', '--include-hidden', ...(args.network ? [args.network] : [])).chats;
    case 'read_chat': return cli('read', args.chatId, '80', '--include-hidden');
    case 'search': return cli('search', '--include-hidden', ...args.query.split(/\s+/)).hits;
    case 'recordings_left': return { waiting: [], lost: 0 };
    default: return {}; // post, mark_read, set_agent_access, connect: recorded only
  }
}

const stub = `window.__TAURI__ = {
  core: { invoke: (cmd, args) => fetch('/invoke', { method: 'POST', body: JSON.stringify({ cmd, args: args || {} }) })
    .then(async (r) => { const j = await r.json(); if (!r.ok) throw j.error; return j; }) },
  event: { listen: async (name, f) => { (window.__heard ||= {})[name] = f; return () => {}; } },
};`;

const server = createServer(async (req, res) => {
  if (req.url === '/invoke') {
    let body = '';
    try { for await (const c of req) body += c; } catch { return; } // broken off: the page is loaded anew
    const { cmd, args } = JSON.parse(body);
    try { res.end(JSON.stringify(await answer(cmd, args))); } catch (e) { res.statusCode = 500; res.end(JSON.stringify({ error: String(e) })); }
    return;
  }
  const heard = req.url.endsWith(encodeURIComponent('$voice')) ? SOUND : /(attached%2F|%24)v1\d{3}(%2Flarge)?$/.test(req.url) && SPEECH;
  if (heard) {
    const [from, to] = (req.headers.range || 'bytes=0-').slice(6).split('-').map((n) => (n ? Number(n) : heard.length - 1));
    res.writeHead(206, { 'content-type': 'audio/wav', 'accept-ranges': 'bytes', 'content-range': `bytes ${from}-${to}/${heard.length}` });
    return res.end(heard.subarray(from, to + 1));
  }
  if (req.url.startsWith('/media/picture')) {
    const mxc = decodeURIComponent(req.url.slice('/media/'.length)).slice('picture/'.length);
    asked.push(mxc);
    if (!FACES[mxc]) { res.statusCode = 404; return res.end(); }
    res.setHeader('content-type', 'image/png');
    return res.end(FACES[mxc]);
  }
  const waits = req.url.startsWith('/media/attached') && waitingPicture(decodeURIComponent(req.url.slice('/media/'.length)));
  if (waits) { res.setHeader('content-type', 'image/svg+xml'); return res.end(waits); }
  if (req.url.startsWith('/media/map')) {
    const found = mapSquare(decodeURIComponent(req.url.slice('/media/'.length)));
    if (!found) res.statusCode = 404;
    return res.end(found);
  }
  if (req.url.startsWith('/media/')) {
    if (await shared(decodeURIComponent(req.url.slice('/media/'.length)), req, res)) return;
    if (decodeURIComponent(req.url).endsWith('$tall')) { res.setHeader('content-type', 'image/svg+xml'); return res.end(tallOne); }
    const png = { $pic: PIXEL, $note: SCREENSHOT }[decodeURIComponent(req.url.slice('/media/'.length))];
    if (!png) { res.statusCode = 404; return res.end(); }
    res.setHeader('content-type', 'image/png');
    return res.end(png);
  }
  const file = req.url === '/' ? 'index.html' : req.url.slice(1);
  if (file === '__stub.js') { res.setHeader('content-type', 'text/javascript'); return res.end(stub); }
  try {
    let data = await readFile(join(ui, file));
    if (file === 'index.html') data = Buffer.from(String(data).replace('<script src="app.js">', '<script src="__stub.js"></script><script src="app.js">'));
    res.setHeader('content-type', file.endsWith('.js') ? 'text/javascript' : file.endsWith('.css') ? 'text/css' : file.endsWith('.svg') ? 'image/svg+xml' : 'text/html');
    res.end(data);
  } catch { res.statusCode = 404; res.end(); }
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const url = `http://127.0.0.1:${server.address().port}/`;

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, colorScheme: process.env.SCHEME || 'light' });
page.setDefaultTimeout(8000);
outbox.page = page;
const errors = [];
// What a page still asked for when it is loaded anew is broken off. That is no error
// of the window: WebKit only calls it one, by this name.
const brokenOff = (e) => /\/(invoke|media\/\S+) due to access control checks/.test(e);
page.on('pageerror', (e) => { if (!brokenOff(e) && !meantTo(e)) errors.push(String(e)); if (process.env.DEBUG) console.log(e); });
const missing = [];
page.on('response', (r) => { if (r.status() >= 400 && !r.url().includes('/media/')) missing.push(r.url()); });
let failed = false;
const check = (ok, what) => { console.log((ok ? 'ok   ' : 'FAIL ') + what); if (!ok) failed = true; };

await page.addInitScript(remember);
const pointer = pointing(page), feel = feeling(page);

// Nobody hears the tests: also what plays with its sound does so at volume 0.
// Something that is loud all the same is an error of the page.
await page.addInitScript(() => {
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () { this.volume = 0; return play.call(this); };
  addEventListener('play', (e) => { e.target.volume = 0; }, true);
  addEventListener('playing', (e) => { if (!e.target.muted && e.target.volume) throw new Error('a test can be heard'); }, true);
});

// Stands in for the app's media:// protocol: one picture and one sound
// exist, the others don't.
await page.addInitScript(() => {
  const set = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src').set;
  const attr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    if (this instanceof HTMLImageElement && n === 'src') return set.call(this, String(v).replace('media://localhost', '/media'));
    if (this instanceof HTMLMediaElement && (n === 'src' || n === 'poster')) return attr.call(this, n, String(v).replace('media://localhost', '/media'));
    return attr.call(this, n, v);
  };
  const get = window.fetch;
  window.fetch = (a, ...b) => get(String(a).replace('media://localhost', '/media'), ...b);
});
const alike = await nearAndFar(page);
await page.goto(url);
await page.waitForSelector('.row', { timeout: 10000 });
check(await page.evaluate(() => !Object.keys(state.accounts).length), 'chats show before the bridges have answered');
sawChats();
const rows = await page.locator('.row').count();
check(rows > 0, `chat list shows ${rows} chats`);
if (!REAL) {
  const row = (n) => page.locator('.row', { hasText: n });
  await page.waitForFunction(() => document.querySelector('.row .avatar img')?.naturalWidth === 96);
  check((await row('Family').locator('.prev :is(.from, .text)').allInnerTexts()).join(' ').replace(/\s+/g, ' ') === 'Paula: Photo' && (await row('Family').locator('[data-kind=image]').count()) === 1, 'a picture shows in the list as "Photo" with a camera, and who sent it');
  check((await row('Jonas').locator('.avatar').innerText()) === 'JW' && (await row('Lea').locator('.avatar').innerText()) === 'LK', 'without a picture, or one that is missing, the initials show');
  check((await page.evaluate(() => ['🏡 Family & friends', 'Ada ❤️', '❤️', '+49 1', 'Emmi & Jakob'].map(initials).join())) === 'FF,A,#,#,EJ', 'emoji and signs are never cut in half for initials');
  check((await row('Family').locator('.fresh').innerText()) === '2 new' && (await row('Family').locator('.eye').count()) === 1 && (await row('Lea').locator('.fresh').count()) === 0, 'an unread chat has a golden eye and says how much is new, a read one has none');
  const logos = await page.evaluate(() => [...document.querySelectorAll('.row .network')].map((n) => [n.getAttribute('aria-label'), getComputedStyle(n).backgroundImage.replace(/.*networks\//, '').replace('")', ''), n.textContent]));
  check(JSON.stringify(logos) === JSON.stringify([['LinkedIn', 'none', 'L'], ['WhatsApp', 'whatsapp.svg', ''], ['Signal', 'signal.svg', '']]), 'the logo of its network is on each picture, or a letter');
  check(!missing.length, 'every file the window asks for is there' + (missing.length ? ': ' + missing : ''));
  const before = asked.length;
  await page.evaluate(() => renderList());
  await page.waitForTimeout(200);
  check(asked.length === before && (await row('Family').locator('.avatar img').evaluate((i) => i.complete && i.naturalWidth === 96)), 'drawing the list again keeps the pictures');
}
await page.screenshot({ path: join(out, '1-list.png') });
if (!REAL) {
  await page.locator('.row', { hasText: 'Family' }).click();
  await page.waitForSelector('#m-\\$g5');
  await page.waitForFunction(() => document.querySelector('#m-\\$g1 .avatar img')?.naturalWidth === 96);
  check((await page.locator('.msg .avatar').count()) === 3 && (await page.locator('.msg .who').allInnerTexts()).join() === 'Paula Weber,Ben Weber,Paula Weber', 'a group shows who writes, once for messages in a row');
  check((await page.locator('#m-\\$g3 .quote').innerText()) === 'Paula Weber: Photo' && (await page.locator('#m-\\$g3 .quote svg').count()) === 1, 'an answer to a picture says so');
  check((await page.locator('#chat .crumb').innerText()).replace(/\s+/g, ' ').trim() === 'WhatsApp / 🏡 Family & friends 2 people' && (await page.locator('#chat .crumb .network').count()) === 1, 'at the top it says where the chat is and who is in it');
  check((await page.getByLabel('Reply on WhatsApp').count()) === 1 && !(await page.locator('.compose .network').count()), 'a screen reader hears it where you write; there is no second logo there');
  const edges = await page.evaluate(() => { const at = (s) => document.querySelector(s).getBoundingClientRect(); return [at('.msg.me').right, at('.compose').right, at('.msg.them .avatar').left, at('.compose').left].map(Math.round); });
  check(edges[0] === edges[1] && edges[2] === edges[3], 'messages and the field to write in share their edges ' + edges);
  const times = await page.evaluate(() => [...document.querySelectorAll('.msg')].map((b) => { const r = b.getBoundingClientRect(), t = b.querySelector('.meta').getBoundingClientRect(); return [t.right <= r.right && t.bottom <= r.bottom, Math.round(r.right - t.right), Math.floor(r.bottom - t.bottom)].join(); }));
  check(times.length === 5 && times.every((t) => t === times[0]) && times[0].startsWith('true'), 'every message is in a bubble with its time in the lower right corner ' + [...new Set(times)].join(' '));
  check(await page.evaluate(() => [...document.querySelectorAll('.msg')].every((b) => getComputedStyle(b).backgroundColor !== 'rgba(0, 0, 0, 0)' && b.getAttribute('aria-label') === (b.matches('.me') ? 'You' : b.id === 'm-$g3' ? 'Ben Weber' : 'Paula Weber'))), 'and VoiceOver says whose it is');
  await page.waitForTimeout(200);
  await page.screenshot({ path: join(out, '1b-group.png') });
  check((await page.locator('.new + .msg').getAttribute('id')) === 'm-$g3' && (await page.locator('.new').count()) === 1, 'a line stands above the first message you have not seen');
  await page.evaluate(() => refreshMessages());
  await page.waitForTimeout(200);
  check((await page.locator('.new').count()) === 1, 'and stays while the chat is open');
}

await page.locator('.row').first().click();
await page.waitForFunction(() => state.shown === state.chat && document.querySelector('.msg')); // not those of the chat before
check((await page.locator('.msg').count()) > 0, 'opening a chat shows its messages');
check((await page.locator('.msgs b').count()) === 0, 'message text is never parsed as HTML');
if (!REAL) {
  const left = await page.evaluate(() => [document.querySelector('.msg.them').getBoundingClientRect().left, document.querySelector('.compose').getBoundingClientRect().left].map(Math.round));
  check(!(await page.locator('.msg .who, .msg .avatar').count()) && left[0] === left[1], 'with one person there are no names and no faces, and the bubbles start at the edge ' + left);
  const names = (...more) => page.evaluate((more) => {
    const was = state.messages;
    state.messages = [...was, ...more.map((m, i) => ({ id: '$x' + i, at: new Date().toISOString(), text: 'x', ...m }))];
    drawMessages();
    const all = [...document.querySelectorAll('.msg .who')].map((w) => w.textContent + (w.previousSibling?.offsetWidth ? ' with face' : ''));
    state.messages = was;
    drawMessages();
    return [...new Set(all)].join();
  }, more);
  check((await names({ from: 'LinkedIn', kind: 'notice' })) === 'LinkedIn', 'what the network says has its name');
  check((await names({ from: 'Someone Else' })) === 'Jonas Weber with face,Someone Else with face', 'and as soon as a second person writes, everyone has');
  await page.waitForTimeout(300);
  check((await page.locator('img.pic').count()) === 2, 'pictures show inline; a missing one turns into a file');
  const note = page.locator('#m-\\$note');
  await reading({ page, check, note });
  await note.locator('img.pic').click();
  const large = page.locator('.viewer .on img');
  const size = () => large.evaluate((i) => ({ w: i.offsetWidth, h: i.offsetHeight, stage: i.parentElement.clientHeight, left: i.parentElement.scrollLeft, top: i.parentElement.scrollTop }));
  await page.waitForFunction(() => document.querySelector('.viewer .on img')?.offsetWidth > 500);
  const whole = await size();
  check(whole.h <= whole.stage && whole.h > whole.stage - 2, `a click shows a picture as large as the window (${whole.w} × ${whole.h})`);
  await page.screenshot({ path: join(out, '7-viewer.png') });
  await large.click({ position: { x: whole.w * 0.9, y: whole.h * 0.9 } });
  const near = await size();
  check(near.w >= 1500 && near.top > 300, 'another click shows its own size, where the click was');
  await large.click();
  check((await size()).w === whole.w, 'and one more the whole picture again');
  await page.keyboard.press('ArrowLeft');
  await page.waitForFunction(() => document.querySelector('.viewer .on img').naturalWidth === 1);
  check((await page.locator('.viewer .about').innerText()).endsWith('1 of 2'), 'the arrow keys go through the pictures of the chat');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.viewer').isVisible()), 'Esc closes it');
  check((await page.locator('.file').count()) === 4, 'SVGs, files and a sound that is missing are only offered for saving');
  check((await page.locator('#m-\\$voice').innerText()).includes('just calling about Thursday'), 'a voice message shows what was said');
  const voice = page.locator('#m-\\$voice');
  const playing = () => page.evaluate(() => { const a = document.querySelector('audio'); return { on: !a.paused, at: a.currentTime, seconds: a.duration }; });
  await voice.scrollIntoViewIfNeeded();
  await page.waitForFunction(() => document.querySelector('.sound .time').textContent === '0:04');
  const bars = await page.waitForFunction(() => [...waves.values()].find((w) => w.bars?.length)?.bars).then((b) => b.jsonValue());
  check(bars.length === 44 && Math.max(...bars.slice(0, 21)) === 0 && Math.min(...bars.slice(23)) > 0.9, 'its wave is the real one: flat where it is silent, high where it is loud');
  await page.evaluate(() => { document.querySelector('audio').muted = true; });
  await voice.getByRole('button', { name: 'Play' }).click();
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 0.2);
  check((await playing()).seconds === 4, 'a voice message plays in the chat');
  await page.evaluate(() => refreshMessages());
  await page.waitForTimeout(300);
  const after = await playing();
  check(after.on && after.at > 0.3, 'and goes on playing when a new message arrives');
  await voice.screenshot({ path: join(out, '6-sound.png') });
  await voice.getByRole('button', { name: 'Pause' }).click();
  await page.waitForFunction(() => document.querySelector('audio').paused);
  const spot = voice.getByRole('slider', { name: 'Position' });
  const wide = await spot.boundingBox();
  await spot.click({ position: { x: wide.width * 0.75, y: 10 } });
  check(Math.abs((await playing()).at - 3) < 0.2 && !(await playing()).on, 'a click into the wave goes there');
  await spot.press('ArrowLeft');
  check((await playing()).at === 0 && (await spot.getAttribute('aria-valuetext')) === '0:00 of 0:04', 'an arrow key goes back five seconds');
  const other = await page.evaluate(async () => {
    const [src, a] = ['media://localhost/recording/' + encodeURIComponent('$voice'), document.querySelector('.msg audio')];
    const box = sound({ src, label: 'Your recording' });
    document.getElementById('toast').append(box);
    box.audio.muted = true;
    await a.play(); await box.audio.play();
    const alone = a.paused && !box.audio.paused;
    hush();
    const quiet = box.audio.paused;
    await new Promise((r) => setTimeout(r, 600));
    const drawn = waves.get(src).bars?.length;
    box.remove();
    return { alone, quiet, drawn };
  });
  check(other.alone && other.quiet && other.drawn === 44, 'a recording plays in the same way, one sound at a time');
  await hearing({ page, check, out, voice });
  // The message comes anew in the middle of a click on a marked word.
  const anewAfter = await page.evaluate(async () => {
    const word = document.getElementById('m-$voice').querySelector('mark');
    $('msgs').scrollTop = $('msgs').scrollHeight; // only there what is new is drawn at once
    const box = word.getBoundingClientRect(), centre = [box.x + box.width / 2, box.y + box.height / 2];
    const mouse = (type) => { const at = document.elementsFromPoint(...centre).find((x) => x === word) || document.body; at.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0 })); return at; };
    bubbles.clear();
    refreshMessages();
    mouse('pointerdown');
    await new Promise((r) => setTimeout(r, 100));
    if (mouse('pointerup') === word) word.click(); // else there is nothing left to click
    for (let i = 0; i < 100 && word.isConnected; i++) await new Promise((r) => setTimeout(r, 20));
    return !word.isConnected;
  });
  check(await page.waitForSelector('.written.over', { timeout: 3000 }).then(() => true, () => false) && anewAfter, 'a click counts, also if what is clicked is about to be drawn anew');
  await page.keyboard.press('Escape');
  // What is said about how messages get here.
  const looked = () => page.evaluate(() => refreshStatus()).then(() => page.evaluate(() => ['stopped', 'loading'].map((id) => document.getElementById(id).innerText)));
  const minuteLater = () => page.evaluate(() => { stale.since -= 61e3; });
  check((await looked()).join('') === '' && !(await page.locator('#stopped *').count()), 'while all is well, nothing is said below the list');
  loading = 1;
  check((await looked())[1] === 'Older messages are still loading.', 'while older messages are loading, it says so');
  await page.screenshot({ path: join(out, '2-loading.png') });
  loading = 0;
  lastLook = new Date(Date.now() - 2 * 3600e3).toISOString();
  check((await looked())[0] === '', 'right after sleep, an old look for news is not an alarm yet');
  await minuteLater();
  const stopped = (await looked())[0];
  check(/^Messages stopped arriving (on .+ )?at \d.+\. If this lasts, restart your Mac\.$/.test(stopped), 'when nothing arrives any more, it says since when and what to do: ' + stopped);
  await page.screenshot({ path: join(out, '2-stopped.png') });
  await page.keyboard.press('Meta+b');
  check(await page.locator('#stopped').isVisible(), 'also without the column');
  await page.keyboard.press('Meta+b');
  lastLook = '2026-01-05T09:30:00Z';
  await looked();
  await minuteLater();
  check(/ on (5 January|January 5) at /.test((await looked())[0]), 'and on which day, if it was not today');
  lastLook = null;
  check((await looked())[0] === '', 'and it goes when messages arrive again');
  check((await page.locator('#m-\\$new').innerText()).includes('Transcribing'), 'a new voice message says it is being transcribed');
  await page.locator('.file', { hasText: 'agenda.pdf' }).click();
  await page.waitForTimeout(200);
  check(calls.includes('save_attachment'), 'clicking a file saves it');
}
await page.screenshot({ path: join(out, '2-chat.png') });
if (!REAL) {
  accounts.whatsapp = { connected: false, login_ended: true };
  await page.evaluate(() => refreshAccounts());
  await page.locator('#ended', { hasText: 'WhatsApp is logged out' }).waitFor();
  await page.screenshot({ path: join(out, '4-logged-out.png') });
  const logins = calls.filter((c) => c === 'connect').length;
  await page.locator('#ended').getByRole('button', { name: 'Connect' }).click();
  await page.locator('.notice.bad', { hasText: 'Logging in to WhatsApp' }).waitFor();
  check(calls.filter((c) => c === 'connect').length === logins + 1, 'a login that has ended says so by itself, with the way back in');
  check((await page.locator('.notice.bad').innerText()).includes('Logging in to WhatsApp didn’t work. Try again.') && !(await page.locator('.notice.bad').innerText()).includes('502'), 'a failed login says so, without words from the inside');
  await page.screenshot({ path: join(out, '4-login-failed.png') });
  accounts.whatsapp = { connected: true };
  await page.evaluate(() => refreshAccounts());
  await page.waitForFunction(() => !document.querySelector('#ended').textContent);
  await page.locator('#notice button').click();
  const { connect } = first;
  first.connect = () => ({ ok: false, message: 'login window closed before the login finished', closed: true });
  await page.evaluate(() => connect('whatsapp'));
  check(!(await page.locator('#notice .notice').count()), 'who closes the window to log in knows that, so nothing is said');
  first.connect = connect;
}

if (!REAL) await settingUp({ page, check, out, calls, latest, accounts, kept });
if (!REAL) await programsAsk({ page, check, out, calls });

if (!REAL) {
  const names = () => page.locator('.row .name').allInnerTexts();
  await page.locator('#review button', { hasText: 'Check sorting' }).click();
  await page.waitForSelector('.row.check');
  check((await names()).join() === 'Jonas Weber,Lea Krause', 'the review lists what an agent sorted, with why');
  await page.screenshot({ path: join(out, '5-review.png') });
  await page.locator('.row.check', { hasText: 'Lea Krause' }).getByRole('button', { name: 'Lea Krause is in Private' }).click();
  await page.locator('.menu').getByRole('menuitemradio', { name: 'Work' }).click();
  await page.waitForSelector('.row.decided');
  check(CHATS[2].workspace === 'work' && (await page.locator('.row.check').count()) === 2 && (await page.locator('.row.decided .where').innerText()) === 'Work', 'a chat that is wrong is moved from there; it stays visible for undoing');
  await page.screenshot({ path: join(out, '6-corrected.png') });
  await page.locator('.checkhead .btn').click();
  await page.waitForFunction(() => !document.querySelector('.row.check'));
  check(CHATS[0].workspace === 'work' && !reviewing().length, 'the rest is confirmed with one click');
  await page.getByRole('button', { name: 'Without Check sorting' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.row').length === 3);
  check(!(await page.locator('#review').innerText()), 'with nothing to check, the review goes away');

  await page.locator('.row', { hasText: 'Lea Krause' }).click();
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause');
  // What the header says beside the name, as VoiceOver reads it.
  const marks = () => page.evaluate(() => [...document.querySelectorAll('#marks > *')].map((m) => m.getAttribute('aria-label') || m.textContent).join());
  const says = (t) => page.waitForFunction((x) => [...document.querySelectorAll('#marks > *')].map((m) => m.getAttribute('aria-label') || m.textContent).join() === x, t, { timeout: 3000 }).then(() => true, () => false);
  const lines = async () => (await page.locator('.menu [role=menuitem]').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ').trim());
  const more = page.getByRole('button', { name: 'More for this chat' });
  const item = (n) => page.getByRole('menuitem', { name: n }).click();
  const focus = () => page.evaluate(() => document.activeElement.id);
  check((await page.locator('#chat header button').count()) === 1 && !(await page.locator('#chat header kbd').count()), 'the header has one button and no keys');
  check((await page.locator('.compose button:visible').evaluateAll((all) => all.map((b) => b.id || b.type).join())) === 'attach,dictate,submit', 'where you write there is only what is about the message');
  await more.click();
  const all = await lines();
  check(all.join() === 'Pin ⇧⌘P,Mute ⇧⌘M,Snooze… ⌘S,Settle ⌘E,Move to… In Work ⌥⌘M,Lock chat,Keep from agents They may read' && (await more.getAttribute('aria-expanded')) === 'true', 'it opens the chat’s menu, which says how things are: ' + all);
  await page.screenshot({ path: join(out, '6-more.png') });
  await more.click();
  check(!(await page.locator('.menu').count()) && (await more.getAttribute('aria-expanded')) === 'false' && (await focus()) === 'reply', 'a second click closes it, and you can go on writing');
  for (const [how, open] of [['the header', page.locator('#chat .title')], ['the row', page.locator('.row', { hasText: 'Lea Krause' })]]) {
    await open.click({ button: 'right' });
    check((await lines()).join() === all.join(), `a right click on ${how} opens the same`);
    await page.keyboard.press('Escape');
  }
  await more.focus();
  await page.keyboard.press('Enter');
  await page.waitForSelector('.menu');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  check(await says('Work,Kept from agents') && kept.has('!lea:x'), 'the keyboard opens it too; a chat kept from agents says so beside its name');
  await page.screenshot({ path: join(out, '6-kept.png') });
  await page.locator('.toast', { hasText: 'Chat kept from agents' }).getByRole('button', { name: 'Undo' }).click();
  check(await says('Work') && !kept.size, 'and that can be taken back');
  await more.click();
  await item('Move to…');
  await page.locator('.menu').getByRole('menuitemradio', { name: 'Private' }).click();
  check(await says('') && CHATS[2].workspace === 'private', 'nothing stands there when all is as usual');
  await page.keyboard.press('Meta+z');
  check(await says('Work') && CHATS[2].workspace === 'work', '⌘Z moves it back');
  await page.keyboard.press('Alt+Meta+m');
  await page.keyboard.press('2');
  check(await says('') && CHATS[2].workspace === 'private', '⌥⌘M moves it as well');
  keptNetworks.push('signal');
  await page.evaluate(() => refreshStatus().then(refreshHead));
  check(await says('Signal is kept from agents'), 'a network kept as a whole shows on its chats');
  await more.click();
  check((await lines()).at(-1) === 'Kept from agents All of Signal' && (await page.getByRole('menuitem', { name: 'Kept from agents' }).getAttribute('aria-disabled')) === 'true', 'and is not changed for one of them');
  await page.keyboard.press('Escape');
  keptNetworks.pop();
  await page.evaluate(() => refreshStatus().then(refreshHead));
  await says('');
  // Every exception a chat can have, with a name that doesn't fit.
  const { title } = CHATS[2];
  Object.assign(CHATS[2], { title: 'Lea Krause and everyone from the climbing club', workspace: 'work' });
  kept.add('!lea:x');
  await page.evaluate(() => refreshStatus());
  await page.keyboard.press('Meta+s');
  await item('Tomorrow');
  check(await says('Work,Snoozed until tomorrow 09:00,Kept from agents'), 'work, snoozed and kept from agents: ' + await marks());
  await page.locator('#chat').evaluate(() => openChat('!lea:x'));
  for (const width of [1280, 860, 760]) {
    await page.setViewportSize({ width, height: 480 });
    const cut = await page.evaluate(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); return [box('.crumb').right <= box('#more').left, box('#marks').right <= box('.crumb').right + 1, box('.crumb .title').width > 120].join(); });
    check(cut === 'true,true,true', `they all fit beside a long name at ${width} ` + cut);
  }
  await page.screenshot({ path: join(out, '6-small.png') });
  await page.setViewportSize({ width: 1280, height: 800 });
  for (const [press, name] of [['Meta+e', ''], ['Shift+Meta+p', 'Pinned,'], ['Shift+Meta+m', 'Muted,'], ['Shift+Meta+m', ''], ['Meta+e', 'Settled,']]) {
    await page.keyboard.press(press);
    check(await says('Work,' + name + 'Kept from agents'), `${press}: ${name.slice(0, -1) || 'active again'}`);
  }
  kept.clear();
  Object.assign(CHATS[2], { title, workspace: 'private', state: undefined, snoozed_until: undefined });
  await page.evaluate(() => refresh().then(() => openChat('!lea:x')));
  await says('');
  await filtering({ page, check, out, chats: CHATS, calls, latest });
}

await page.fill('#q', process.env.QUERY || 'thursday');
await page.waitForSelector('.hit mark', { timeout: 5000 }).catch(() => {});
check((await page.locator('.hit mark').count()) > 0, 'search highlights hits');
if (!REAL) check((await page.locator('.row [data-kind=image]').count()) === 1, 'a hit in a picture is marked as one');
if (!process.env.REAL) {
  await page.fill('#q', 'jonas');
  await page.waitForFunction(() => document.querySelector('.part')?.textContent === 'Chats').catch(() => {});
  check((await page.locator('.part').first().innerText()).toLowerCase() === 'chats', 'search finds a chat by its name');
}
await page.screenshot({ path: join(out, '3-search.png') });

await page.fill('#q', '');
await page.waitForTimeout(400);
const heading = () => page.locator('#chat .title').innerText();
const [before, to] = [await heading(), await page.locator('.row .name').first().innerText()];
await page.locator('.row').first().click();
await page.waitForFunction((t) => document.querySelector('#chat .title')?.textContent === t, to);
await page.fill('#reply', 'test reply');
if (!REAL && before !== to) {
  for (const t of [before, to]) {
    await page.locator('.row', { hasText: t }).click();
    await page.waitForFunction((x) => document.querySelector('#chat .title')?.textContent === x, t);
  }
  check((await page.inputValue('#reply')) === 'test reply', 'a started reply is still there after a look at another chat');
}
await page.press('#reply', 'Enter');
for (let i = 0; i < 30 && !calls.includes('post'); i++) await page.waitForTimeout(100);
check(calls.includes('post'), 'Enter sends the reply');

if (!REAL) {
  // Keys.
  const title = (t) => page.waitForFunction((x) => document.querySelector('#chat .title')?.textContent.includes(x), t, { timeout: 5000 }).then(() => true, () => false);
  const focused = () => page.evaluate(() => document.activeElement.id);
  const twice = await page.evaluate(() => { const all = Object.values(COMMANDS).map((c) => c.key).filter(Boolean); return all.filter((k, i) => all.indexOf(k) !== i); });
  check(!twice.length, 'no key does two things' + twice);
  const keysOf = (s) => page.evaluate((x) => [...document.querySelectorAll(x)].map((k) => k.textContent).join(' '), s);
  await page.locator('#filter').click();
  const shown = await keysOf('.menu kbd, .compose button:not([hidden]) kbd');
  check(shown === '⌘D ↩ ⇧⌘A ⌥⌘2 ⌥⌘3 ⌥⌘4 ⇧⌘R ⇧⌘U ⇧⌘O', 'the buttons and menus show their keys: ' + shown);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Meta+2');
  check(await title('Family'), '⌘2 opens the second chat');
  await page.keyboard.press('Control+Tab');
  check(await title('Lea'), '⌃⇥ opens the next one');
  await page.keyboard.press('Control+Shift+Tab');
  check(await title('Family'), 'and ⌃⇧⇥ the one before');
  await page.waitForTimeout(100);
  check((await focused()) === 'reply', 'an opened chat can be written in at once');
  await page.keyboard.press('Meta+k');
  check((await focused()) === 'q', '⌘K goes to the search');
  await page.keyboard.press('Meta+r');
  check((await focused()) === 'reply', '⌘R to the reply');
  await page.keyboard.down('Meta');
  await page.waitForFunction(() => document.body.classList.contains('keys'));
  check((await page.locator('.row').evaluateAll((r) => r.map((x) => x.dataset.jump).join())) === '⌘1,⌘2,⌘3', 'holding ⌘ numbers the chats');
  await page.screenshot({ path: join(out, '9-keys.png') });
  await page.keyboard.up('Meta');
  check(!(await page.evaluate(() => document.body.classList.contains('keys'))), 'until it is let go');

  // Answering one message.
  await page.locator('#m-\\$g2').hover();
  await page.locator('#m-\\$g2 .answer').click();
  check((await page.locator('#quoted .quote').innerText()).replace(/\s+/g, ' ') === 'Paula Weber 1 pm at ours' && (await focused()) === 'reply', 'a message can be answered from the message');
  await page.keyboard.type('See you there');
  await page.screenshot({ path: join(out, '9-quote.png') });
  await page.keyboard.press('Enter');
  await handedOver(page);
  check(sent.at(-1).replyTo === '$g2' && sent.at(-1).text === 'See you there' && !(await page.locator('#quoted *').count()), 'the answer names it, and the next one does not');
  await page.keyboard.press('Meta+ArrowUp');
  await page.keyboard.press('Meta+ArrowUp');
  check((await page.locator('.msg.quoted').getAttribute('id')) === 'm-$g4' && (await page.locator('#quoted b').innerText()) === 'You', '⌘↑ goes up through the messages');
  await page.keyboard.press('Meta+ArrowDown');
  check((await page.locator('#quoted .quote').innerText()).includes('Photo'), '⌘↓ down again, and a picture is called one');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.msg.quoted').count()), 'Esc drops it');
  await page.keyboard.type('plain');
  await page.keyboard.press('Enter');
  await handedOver(page);
  check(sent.at(-1).replyTo === null, 'without one, it answers nothing in particular');
  await page.locator('#m-\\$g1').getByText('Who is coming').click({ button: 'right' });
  check((await page.getByRole('menuitem', { name: 'Copy text' }).count()) === 1 && !(await page.evaluate(() => String(getSelection()))), 'a right click on a word is about the whole message');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$g3').click({ button: 'right' });
  await page.screenshot({ path: join(out, '9-message-menu.png') });
  await page.keyboard.press('Meta+r');
  check((await page.locator('#quoted b').innerText()) === 'Ben Weber', 'a right click on a message offers it too');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$g3 .quote').click();
  check((await page.locator('.msg.found').getAttribute('id')) === 'm-$g2', 'a click on a quote shows the message');

  await forget(page);
  await reacting({ page, check, out, group: GROUP, family: CHATS[1], sent, open: async (name) => { await page.locator('#chats .row', { hasText: name }).locator('.main').click(); await title(name); } });

  // Long texts.
  await page.locator('.row', { hasText: 'Jonas' }).click();
  await title('Jonas');
  const box = () => page.evaluate(() => { const b = document.getElementById('reply'), m = document.getElementById('msgs'); return { h: b.offsetHeight, all: b.scrollHeight <= b.offsetHeight + 1, end: m.scrollHeight - m.scrollTop - m.clientHeight < 2, y: document.querySelector('.compose').getBoundingClientRect().bottom }; });
  await page.evaluate(() => { const m = document.getElementById('msgs'); m.scrollTop = m.scrollHeight; });
  await page.waitForTimeout(50);
  const one = await box();
  for (const line of ['Hi Jonas,', 'three things:', '- the room', '- the agenda']) { await page.keyboard.type(line); await page.keyboard.press('Shift+Enter'); }
  const five = await box();
  check(five.h === one.h + 80 && five.all && five.end && five.y === one.y, `the field grows upwards with the text (${one.h} → ${five.h}), the last message stays in sight`);
  await page.screenshot({ path: join(out, '9-long.png') });
  await page.fill('#reply', 'line\n'.repeat(60));
  check((await box()).h <= 800 / 3 + 1, 'up to a third of the window');
  await page.fill('#reply', '');
  check((await box()).h === one.h, 'and is small again when empty');

  // A chat that takes long to load, and another one clicked meanwhile.
  const click = (name) => page.locator('#chats .row', { hasText: name }).locator('.main').click();
  for (const how of ['comes', 'fails']) {
    await click('Lea');
    await title('Lea');
    let now;
    slowly.set('!fam:x', () => new Promise((done, no) => { now = () => (how === 'fails' ? no('Too late') : done({ chat: { ...CHATS[1], member_count: 1, members: [] }, messages: GROUP, more_before: false })); }));
    await click('Family');
    while (!now) await page.waitForTimeout(10);
    // What is still to be seen is Lea's: an answer to it stays with her.
    await page.keyboard.press('Meta+ArrowUp');
    await click('Jonas');
    await title('Jonas');
    const seen = () => page.evaluate(() => [document.querySelector('#chat .title')?.textContent, $('reply')?.placeholder, state.chat, state.shown, document.querySelectorAll('#msgs .msg').length].join());
    const before = await seen();
    now();
    slowly.clear();
    await page.waitForTimeout(100);
    check(await seen() === before && before.startsWith('Jonas Weber,Reply on LinkedIn,!jonas:x,!jonas:x,'), `a chat that ${how} too late isn’t shown in the one you went on to: ` + before);
    await page.evaluate(() => refreshMessages());
    check(await seen() === before && !(await page.locator('#quoted .quote').count()), 'and the next look for news changes nothing about that');
    await click('Family');
    await title('Family');
    check(!(await page.locator('#quoted .quote').count()), 'nor does it have an answer to someone else’s message');
    // News for a chat you have just left.
    slowly.set('!fam:x', () => new Promise((done) => { now = () => done({ chat: { ...CHATS[1], member_count: 1, members: [] }, messages: GROUP, more_before: false }); }));
    now = null;
    await page.evaluate(() => { refreshMessages(); });
    while (!now) await page.waitForTimeout(10);
    await click('Lea');
    await title('Lea');
    const hers = await seen();
    now();
    slowly.clear();
    await page.waitForTimeout(100);
    check(await seen() === hers && !!(await page.locator('#quoted .quote').count()), 'news for a chat you have left don’t get into the next one');
    await page.keyboard.press('Escape');
  }
  // Neither one that loads nor its quote is there while the settings are.
  let late;
  await page.keyboard.press('Meta+ArrowUp');
  slowly.set('!lea:x', () => new Promise((done) => { late = () => done({ messages: [], more_before: false }); }));
  await page.evaluate(() => { window.older = loadOlder().then(() => 'fine', String); });
  while (!late) await page.waitForTimeout(10);
  await page.keyboard.press('Meta+,');
  late();
  slowly.clear();
  const [older, quotes] = await page.evaluate(async () => [await window.older, COMMANDS.later.can()]);
  check(older === 'fine' && !quotes, 'older messages that come while the settings are open don’t get in their way: ' + older);
  await page.keyboard.press('Escape');
  await title('Lea');
  await page.keyboard.press('Escape');

  const open = async (name) => { await page.locator('#chats .row', { hasText: name }).locator('.main').click(); await title(name); await page.waitForFunction((n) => state.info?.title.includes(n), name); };
  await hands({ page, check, out, chats: CHATS, calls, open });
  await filing({ page, check, out, sent, open });
  await dictating({ page, check, out, sent, open });
  await recording({ page, check, out, sent, open });
  await forget(page);
  await sharing({ page, check, out, sent, answers: slowly, family: CHATS[1], open });
  await things({ page, check, out, sent, answers: slowly, family: CHATS[1], open });
  await written({ page, check, out, answers: slowly, family: CHATS[1], open, find: (hits) => { found = hits; } });
  await locking({ page, check, out, chats: CHATS, calls, open });
  await linked({ page, check, out, calls, latest, answers: slowly, family: CHATS[1], open });
  await typed({ page, check, out, calls, latest, answers: slowly, chats: CHATS, open });
  await polling({ page, check, out, answers: slowly, family: CHATS[1], open });
  await grouping({ page, check, out, answers: slowly, family: CHATS[1], open });
  await ticking({ page, check, out, answers: slowly, chats: CHATS, open });
  await sending({ page, check, out, sent, chats: CHATS, open, calls });
  await forwarding({ page, check, out, sent, answers: slowly, chats: CHATS, open });
  await goesAllTheSame({ page, check, answers: slowly, family: CHATS[1], open, calls });
  await refusals({ page, check, out, sent, answers: slowly, chats: CHATS, open, find: (hits) => { found = hits; } });

  mapsAreOn(() => isOn('maps'));
  await locations({ page, check, out, chats: CHATS, slowly, switchMaps: (on) => switchTo('maps', on), open: async (name) => { await page.locator('#chats .row', { hasText: name }).locator('.main').click(); await title(name); } });

  // Settle, snooze, mute, pin.
  for (const [i, name] of ['Mira Sommer', 'Book club', 'Tom Berger', 'Yoga on Mondays', 'Nadia Vogt'].entries()) CHATS.push(chat(`!more${i}:x`, name, i % 2 ? 'whatsapp' : 'signal', 'direct', 0, 5000 + i, 'See you then!'));
  CHATS[1].state = 'pinned';
  const refreshed = () => page.evaluate(() => refresh());
  await refreshed();
  const row = (n) => page.locator('#chats .row', { hasText: n });
  const group = (id) => page.locator(`.group[data-group=${id}]`);
  // The buttons are there while the pointer is on the row, and the list may just be drawn anew.
  const press = async (n, what) => {
    for (let i = 0; i < 5; i++) {
      await row(n).hover();
      if (await row(n).locator(`[data-do=${what}]`).click({ timeout: 1500 }).then(() => true, () => false)) return;
    }
    throw new Error(`${what} can’t be pressed`);
  };
  check((await page.locator('.row .name').first().innerText()).includes('Family'), 'a pinned chat is on top');
  check((await row('Family').locator('.top [data-kind=pin]').count()) === 1 && (await page.locator('.top [data-kind=pin]').count()) === 1, 'and has a pin');
  await press('Mira Sommer', 'settle');
  await page.waitForFunction(() => document.querySelector('.group')?.textContent.includes('Settled1'));
  check((await row('Mira Sommer').count()) === 0, 'a settled chat goes into its folded group');
  await page.keyboard.press('Meta+z');
  await row('Mira Sommer').waitFor();
  check((await page.locator('.group').count()) === 0 && (await page.locator('.toast').count()) === 0, '⌘Z takes it back');

  // From Mira's Settle button down to Tom.
  await row('Mira Sommer').hover();
  const from = await row('Mira Sommer').locator('[data-do=settle]').boundingBox();
  const to = await row('Tom Berger').boundingBox();
  await page.mouse.move(from.x + 10, from.y + 10);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, to.y + to.height / 2, { steps: 6 });
  check((await page.locator('.row.picked').count()) === 3, 'dragging from Settle picks the chats on the way');
  await page.screenshot({ path: join(out, '5-range.png') });
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await page.waitForTimeout(200);
  check((await page.locator('.group').count()) === 0, 'Esc leaves them alone');
  await row('Mira Sommer').hover();
  await page.mouse.move(from.x + 10, from.y + 10);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, to.y + to.height / 2, { steps: 6 });
  await page.mouse.up();
  await group('settled').waitFor();
  check((await group('settled').innerText()).includes('3') && (await page.locator('.toast').innerText()).startsWith('3 chats'), 'letting go settles them all');

  await row('Yoga').click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Mute' }).click();
  await group('muted').waitFor();
  CHATS.find((c) => c.title.startsWith('Yoga')).unread = 4;
  await refreshed();
  check((await group('muted').innerText()).includes('1 unread') && (await row('Yoga').count()) === 0, 'a muted chat stays in its group when something arrives');
  await group('muted').click();
  await row('Yoga').waitFor();
  check((await row('Yoga').locator('.eye').count()) === 0 && !(await row('Yoga').getAttribute('class')).includes('unread'), 'and is not marked as new there');
  await group('muted').click();

  await row('Nadia Vogt').click({ button: 'right' });
  await page.screenshot({ path: join(out, '6-menu.png') });
  await page.getByRole('menuitem', { name: 'Snooze' }).click();
  check((await page.getByRole('menuitem').count()) >= 5, 'snooze offers times');
  await page.screenshot({ path: join(out, '7-snooze.png') });
  await page.getByRole('menuitem', { name: 'Pick a time' }).click();
  await page.fill('.menu input', '2031-05-04T10:30');
  await page.locator('.menu').getByRole('button', { name: 'Snooze' }).click();
  await group('snoozed').waitFor();
  check(new Date(CHATS.find((c) => c.title === 'Nadia Vogt').snoozed_until).getTime() === new Date('2031-05-04T10:30').getTime(), 'a chat can be snoozed until a time of your own');
  await group('snoozed').click();
  await group('muted').click();
  await row('Nadia Vogt').waitFor();
  await row('Nadia Vogt').locator('.main').click();
  await title('Nadia Vogt');
  const snoozed = page.locator('#marks .mark');
  await snoozed.waitFor();
  check((await snoozed.innerText()).includes('2031') && (await snoozed.getAttribute('aria-label')).startsWith('Snoozed until'), 'the open chat says until when, with the year when it is not this one');
  await page.locator('#more').click();
  const wake = (await page.getByRole('menuitem', { name: 'Wake now' }).innerText()).replace(/\s+/g, ' ');
  check(wake.includes('Until') && wake.includes('2031') && wake.endsWith('⌘E'), 'and its menu wakes it: ' + wake);
  await page.keyboard.press('Escape');
  await page.screenshot({ path: join(out, '8-groups.png') });
  await page.keyboard.press('Meta+e');
  await page.waitForFunction(() => !document.querySelector('.group[data-group=snoozed]'));
  check(await snoozed.waitFor({ state: 'detached', timeout: 5000 }).then(() => true, () => false), '⌘E brings it back');
  await page.fill('#q', 'mira');
  await page.waitForFunction(() => document.querySelector('.part')?.textContent === 'Chats');
  check((await row('Mira').first().locator('.top [data-kind=settle]').count()) === 1, 'a search shows where a chat is');
  await page.fill('#q', '');
  await group('settled').waitFor();
  const settled = CHATS.filter((c) => c.state === 'settled').length;
  for (let i = 0; i < 20; i++) CHATS.push(chat(`!long${i}:x`, `Neighbour ${i + 1}`, 'signal', 'direct', 0, 4000 + i, 'Hello'));
  await refreshed();
  const heads = () => page.evaluate(() => { const list = document.getElementById('chats').getBoundingClientRect(); return [...document.querySelectorAll('.group')].map((g) => { const r = g.getBoundingClientRect(); return r.top >= list.top && r.bottom <= list.bottom + 1 && document.elementFromPoint(r.left + 40, r.top + 15).closest('.group') === g; }); });
  check((await heads()).join() === 'true,true', 'with more chats than fit, the groups stay in sight at the bottom');
  await group('settled').click();
  await page.waitForFunction(() => document.querySelector('.row[data-state=settled]'));
  const shows = (s) => page.evaluate((x) => { const r = [...document.querySelectorAll(x)].at(-1).getBoundingClientRect(), l = document.getElementById('chats').getBoundingClientRect(); return r.bottom <= l.bottom + 1 && r.top >= l.top; }, s);
  check((await page.locator('.row[data-state=settled]').count()) === settled && await shows('.row[data-state=settled]'), 'one that is unfolded comes into sight');
  await page.evaluate(() => { document.getElementById('chats').scrollTop = 0; });
  await group('settled').click();
  check((await group('settled').getAttribute('aria-expanded')) === 'true' && await shows('.row[data-state=settled]'), 'and again when it is further down');
  await page.screenshot({ path: join(out, '8-many.png') });
  await group('settled').click();
  await page.waitForFunction(() => !document.querySelector('.row[data-state=settled]'));

  // Without the column.
  await page.keyboard.press('Meta+b');
  check(!(await page.locator('.find').isVisible()) && (await page.locator('#chat .crumb').boundingBox()).x > 120, '⌘B hides the chats, and the header leaves room for the window’s buttons');
  await page.keyboard.press('Meta+e');
  await page.locator('.toast').waitFor();
  check(await page.locator('.toast').isVisible(), 'what was done can still be taken back');
  await page.screenshot({ path: join(out, '8-narrow.png') });
  await page.keyboard.press('Meta+z');
  await page.keyboard.press('Meta+k');
  check((await page.locator('.find').isVisible()) && (await focused()) === 'q', '⌘K brings them back');
  await page.keyboard.press('Meta+b');
  await page.locator('#sidebar').click();
  check(await page.locator('.find').isVisible(), 'and so does the button');
  await page.setViewportSize({ width: 760, height: 480 });
  await page.waitForTimeout(100);
  const over = await page.evaluate(() => [...document.querySelectorAll('.side, .chat header, .compose, .row2, .find, .crumb')].filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.className || e.id));
  const apart = await page.evaluate(() => document.querySelector('.crumb').getBoundingClientRect().right <= document.getElementById('more').getBoundingClientRect().left);
  check(!over.length && apart, 'nothing is cut off in the smallest window ' + over);
  const top = () => page.evaluate(() => {
    const logo = document.querySelector('.crumb .network'), l = logo.getBoundingClientRect(), t = document.querySelector('.crumb .title').getBoundingClientRect();
    return `${logo.dataset.network} ${l.width}${l.left >= document.getElementById('chat').getBoundingClientRect().left + 20 && l.right < t.left && t.width > 60 ? '' : ' hidden'}${document.querySelector('.crumb .on').offsetWidth ? ' named' : ''}`;
  });
  const least = await top();
  await page.setViewportSize({ width: 820, height: 600 });
  const middle = await top();
  await page.setViewportSize({ width: 760, height: 480 });
  check(least === 'signal 20' && middle === 'signal 20 named', `the network's logo stays at the top in the smallest window, its name down to 820 (${least}, ${middle})`);
  await page.screenshot({ path: join(out, '8-small.png') });
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.keyboard.press('Alt+Meta+3');
  await page.waitForSelector('.chip');
  await page.reload();
  await page.waitForSelector('.group');
  check(!(await page.locator('.chip').count()), 'after a restart nothing is left out of the list');
  check((await group('muted').getAttribute('aria-expanded')) === 'true' && (await group('settled').getAttribute('aria-expanded')) === 'false', 'open groups stay open after a restart');
  const opens = async (name) => { await page.locator('#chats .row', { hasText: name }).locator('.main').click(); await title(name); };
  await restarting({ page, check, sent, open: opens });
  await reloading({ page, check, open: opens });
}
// The files share one space for names: a second `leave` or `tell` silently
// replaces the first.
const names = {};
for (const f of (await readdir(ui)).filter((x) => x.endsWith('.js'))) {
  for (const [, n] of (await readFile(join(ui, f), 'utf8')).split('\n{\n')[0].matchAll(/^(?:async )?(?:function|const|let) (\w+)/gm)) (names[n] ??= []).push(f);
}
const double = Object.entries(names).filter(([, files]) => files.length > 1).map(([n, files]) => `${n} in ${files.join(' and ')}`);
check(!double.length, 'no name is used by two files of the window' + (double.length ? ': ' + double.join(', ') : ''));

if (!REAL) {
  // The first screen, on a Mac where nothing is set up.
  check((await page.locator('#start').count()) === 0, 'once an account is connected, there is no first screen');
  first.state = 'new';
  let done;
  first.setUp = () => new Promise((r) => { done = r; });
  await page.reload();
  const start = page.locator('#start'), line = (n) => start.locator('li', { hasText: n }), blue = start.locator('.btn.fill');
  await start.waitFor();
  check((await start.locator('li').count()) === 5 && (await blue.count()) === 1 && (await blue.getAttribute('aria-label')) === 'Connect WhatsApp', 'the first screen offers five networks and one blue button');
  check(!/corvy|bridge|matrix/i.test(await start.innerText()) && (await start.locator('.network').first().evaluate((e) => getComputedStyle(e).backgroundImage)).includes('whatsapp.svg'), 'it shows their logos, and no name or word from the inside');
  await page.screenshot({ path: join(out, '9-start.png') });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Meta+k');
  check(await start.isVisible() && !(await page.evaluate(() => document.activeElement.id === 'q')), 'esc and shortcuts do not reach the window behind it');
  await page.keyboard.press('Enter');
  await line('WhatsApp').locator('progress').waitFor();
  await page.evaluate(() => window.__heard['setup-step']({ payload: 'server' }));
  check((await line('WhatsApp').innerText()).includes('Getting ready…'), '↩ sets this Mac up and says that it takes a moment');
  await page.screenshot({ path: join(out, '9b-start-setup.png') });
  done({ ok: false, message: 'macOS doesn\'t let Corvy work in the background. Turn Corvy on in System Settings → General → Login Items & Extensions, then try again.', not_allowed: true });
  await start.locator('.trouble').getByRole('button', { name: 'Open System Settings' }).waitFor();
  check((await line('WhatsApp').innerText()).includes('Try again'), 'when macOS does not allow it, it says where to turn it on');
  await page.screenshot({ path: join(out, '9c-start-not-allowed.png') });
  first.setUp = () => ({ ok: true });
  await line('Signal').getByRole('button').click();
  await line('Signal').getByText('Logging in didn’t work.').waitFor();
  first.connect = () => ({ ok: false, message: 'Broken pipe (os error 32)', closed: true });
  await line('Signal').getByRole('button').click();
  await line('Signal').getByText('Not connected.').waitFor();
  check((await start.locator('.trouble').count()) === 0, 'a closed login window can be tried again, and the old trouble is gone');
  let login;
  first.connect = () => new Promise((r) => { login = r; });
  await line('WhatsApp').getByRole('button').click();
  await line('WhatsApp').getByText('Linked devices → Link a device').waitFor();
  await page.screenshot({ path: join(out, '9d-start-login.png') });
  login({ ok: true });
  await line('WhatsApp').getByText('Connected', { exact: true }).waitFor();
  check((await blue.count()) === 1 && (await blue.innerText()).includes('Show my chats'), 'after the login the blue button leads to the chats');
  await page.screenshot({ path: join(out, '9e-start-connected.png') });
  await page.keyboard.press('Enter');
  check((await start.count()) === 0 && (await page.locator('.row').count()) > 0, 'and there they are');

  // A new version: asked for once a day, and from the menu.
  const asks = () => calls.filter((c) => c === 'newest_version').length, bar = page.locator('#update');
  check(asks() === 0, 'without a key for updates it never asks for them');
  first.state = 'ready';
  first.newest = '0.2.0';
  await page.reload();
  await bar.getByText('Version 0.2.0 is out.').waitFor();
  await page.screenshot({ path: join(out, '10-update.png') });
  await bar.getByRole('button', { name: 'Later' }).click();
  check((await bar.innerText()) === '' && asks() === 1, 'a new version is offered, and can wait');
  await page.reload();
  await page.waitForSelector('.row');
  check(asks() === 1, 'it asks once a day, not at every start');
  first.newest = null;
  await page.evaluate(() => run('updates'));
  await bar.getByText('You have the newest version.').waitFor();
  check(asks() === 2, 'the menu asks at once and always answers');

  // The app could not take over the services that ran before it.
  first.trouble = 'The app could not take over what runs on this Mac: Signal did not start. Everything goes on as before.';
  await page.evaluate(() => window.__heard['services-trouble']({}));
  for (let i = 0; i < 100 && !latest.note_down?.what.includes('take over'); i++) await page.waitForTimeout(20);
  check(latest.note_down?.what === 'The app could not take over what runs on this Mac: Signal did not start. Everything goes on as before.' && !(await bar.innerText()), 'what failed and changes nothing is only written down for who looks for it later');
  const late = (who) => `${who} did not start after Corvy was updated. Nothing is lost, but nothing new arrives there. A newer version may put that right.`;
  first.trouble = late('Signal');
  first.setUp = () => ({ ok: false, message: late('the search') });
  await page.evaluate(() => window.__heard['services-trouble']({}));
  await bar.getByText('No new messages are arriving from Signal.').waitFor();
  await page.screenshot({ path: join(out, '10b-trouble.png') });
  await bar.getByRole('button', { name: 'Try again' }).click();
  await bar.getByText('No new messages are arriving. Try again, or restart your Mac.').waitFor();
  first.setUp = () => ({ ok: true });
  await bar.getByRole('button', { name: 'Try again' }).click();
  await page.waitForFunction(() => !document.getElementById('update').innerText);
  check(true, 'when no messages arrive, it says so and can try again; once they do, it is quiet');

  // Deleting everything: only after a question, and Cancel has the keyboard.
  const ask = page.locator('dialog.sure'), gone = () => calls.filter((c) => c === 'uninstall').length;
  await page.evaluate(() => run('uninstall'));
  await ask.waitFor();
  check(/go to the Trash[^]*logged out[^]*may not come back/.test(await ask.innerText()), 'deleting everything says what is lost');
  await page.screenshot({ path: join(out, '11-uninstall.png') });
  await page.keyboard.press('Enter');
  check((await ask.count()) === 0 && gone() === 0, 'deleting everything asks first, and ↩ is Cancel');
  await page.evaluate(() => run('uninstall'));
  await ask.getByRole('button', { name: 'Delete everything' }).click();
  await ask.getByRole('button', { name: 'Show the app' }).waitFor();
  check(gone() === 1, 'then it does, and says what is left to do');
  check(/WhatsApp and Signal may still list this Mac/.test(await ask.innerText()), 'and which networks still list this Mac');

  first.state = 'move_app';
  await page.reload();
  await start.getByRole('button', { name: 'Move and open again' }).click();
  await page.waitForTimeout(100);
  check(first.moved, 'opened from the disk image, it offers to move to Applications');
  await page.screenshot({ path: join(out, '9f-start-move.png') });
}
check(!wrong.size && Object.keys(COMMANDS).length > 25, `what the window asks for fits the app's ${Object.keys(COMMANDS).length} commands` + (wrong.size ? ': ' + [...wrong].join(', ') : ''));
const pointed = pointer();
check(!pointed.wrong.length && pointed.kinds.length > 60, `over whatever can be clicked, ${pointed.kinds.length} kinds of it, the pointer is a hand` + pointed.wrong.map((x) => '\n     ' + x).join(''));
check(!pointed.dull.length, 'and all of it changes its looks under the pointer' + pointed.dull.map((x) => '\n     ' + x).join(''));
felt(feel(), check);
const { wrong: unlike, kinds } = alike();
check(!unlike.length && kinds > 40, `a message looks the same whether it is near or far, whatever is in it: ${unlike.join('; ') || kinds + ' kinds of parts'}`);
check(errors.length === 0, 'no page errors' + (errors.length ? ': ' + errors.join('; ') : ''));

await browser.close();
server.close();
console.log('screenshots:', out);
process.exit(failed ? 1 : 0);
