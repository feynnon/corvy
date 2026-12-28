// UI smoke test without a window: the app's HTML/JS in headless WebKit, with
// a stand-in for Tauri's invoke() that answers with made-up chats. REAL=1
// answers from the real index through the `inbox` CLI instead. Writes
// screenshots to $OUT (default: a temp folder).
//
//   node tests/ui-smoke.mjs
import { createServer } from 'node:http';
import { readFile, mkdtemp } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir, homedir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync, crc32 } from 'node:zlib';
import { webkit } from 'playwright-core';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');
const inbox = process.env.INBOX_BIN || join(homedir(), 'Library/Application Support/local-inbox/bin/inbox');
const out = process.env.OUT || (await mkdtemp(join(tmpdir(), 'inbox-ui-')));
const calls = [];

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
const reviewing = () => CHATS.filter((c) => c.sorted_by_agent);
const FIXES = [
  { heard: 'Thirsty', meant: 'Thursday', searched: false, state: 'done' },
  { heard: 'agenda', meant: 'addenda', searched: true, state: 'maybe' },
];
let asks = false;
const MESSAGES = [
  { id: '$1', from: 'Jonas Weber', at: ago(60), text: 'Do you have 20 minutes next week? Tuesday or Thursday? <b>not bold</b>' },
  { id: '$2', from: 'me', at: ago(40), text: 'Sounds good. Thursday 15:00?', reply_to: { id: '$1', from: 'Jonas Weber', text: 'Do you have 20 minutes…' } },
  { id: '$pic', from: 'Jonas Weber', at: ago(20), kind: 'image', attachment: { name: 'office.png', type: 'image/png' } },
  { id: '$gone', from: 'Jonas Weber', at: ago(19), kind: 'image', attachment: { name: 'lost.png', type: 'image/png' } },
  { id: '$svg', from: 'Jonas Weber', at: ago(18), kind: 'image', attachment: { name: 'logo.svg', type: 'image/svg+xml' } },
  { id: '$pdf', from: 'Jonas Weber', at: ago(15), kind: 'file', attachment: { name: 'agenda.pdf', type: 'application/pdf' } },
  { id: '$voice', from: 'Jonas Weber', at: ago(12), kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' }, transcript: 'done', text: 'Hi, just calling about Thursday. I still need:\n\n- the agenda\n- the room', tidied: true, fixes: FIXES },
  { id: '$new', from: 'Jonas Weber', at: ago(11), kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' }, transcript: 'pending' },
  { id: '$3', from: 'Jonas Weber', at: ago(5), text: "Perfect, I'll send an invite for Thursday 15:00.", reactions: [{ emoji: '👍', from: 'me' }] },
];
function made(cmd, args) {
  switch (cmd) {
    case 'status': return {
      networks: CHATS.filter((c) => !args.workspace || c.workspace === args.workspace).map((c) => ({ network: c.network, chats: 1, unread: c.unread, chats_still_loading_history: 0 })),
      workspaces: { work: 1, private: 2, to_review: reviewing().length },
      ask_claude: asks, last_sync: ago(0), agent_access: { networks: [], chats: [] },
    };
    // Slower than anything else, as when the bridges have just started.
    case 'accounts': return new Promise((r) => setTimeout(r, 1500, { linkedin: { connected: true }, whatsapp: { connected: true }, signal: { connected: null }, instagram: { connected: null }, telegram: { connected: false } }));
    case 'set_workspace': { const c = CHATS.find((x) => x.chat_id === args.chatId); c.workspace = args.workspace; delete c.sorted_by_agent; return null; }
    case 'confirm_workspaces': args.chatIds.forEach((id) => { delete CHATS.find((x) => x.chat_id === id).sorted_by_agent; }); return null;
    case 'list_chats': return CHATS.filter((c) => (args.view !== 'review' || c.sorted_by_agent) && (!args.workspace || c.workspace === args.workspace) && (!args.network || c.network === args.network) && (!args.query || c.title.toLowerCase().includes(args.query.toLowerCase())));
    case 'read_chat': return { chat: { ...CHATS.find((c) => c.chat_id === args.chatId), members: ['Jonas Weber'] }, messages: args.chatId === '!fam:x' ? GROUP : MESSAGES, more_before: false };
    case 'search': return [{ chat_id: '!jonas:x', message_id: '$3', chat: 'Jonas Weber', network: 'linkedin', from: 'Jonas Weber', at: ago(5), text: 'an invite for «Thursday» 15:00' }];
    case 'set_fix': {
      FIXES[args.index].state = args.on ? 'done' : 'undone';
      const said = (f) => (f.state === 'done' ? f.meant : f.heard);
      return { text: `Hi, just calling about ${said(FIXES[0])}. I still need:\n\n- the ${said(FIXES[1])}\n- the room`, fixes: FIXES };
    }
    case 'set_ask_claude': asks = args.on; return null;
    case 'heard': return 'um hi just calling about Thursday';
    case 'connect': return { network: args.bridge, ok: false, message: 'login window closed before the login finished' };
    default: return {};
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
const asked = [];

// Four seconds of silence.
const SOUND = Buffer.alloc(44 + 32000, 0x80);
SOUND.write('RIFF', 0); SOUND.writeUInt32LE(36 + 32000, 4); SOUND.write('WAVEfmt ', 8); SOUND.writeUInt32LE(16, 16);
SOUND.writeUInt16LE(1, 20); SOUND.writeUInt16LE(1, 22); SOUND.writeUInt32LE(8000, 24); SOUND.writeUInt32LE(8000, 28);
SOUND.writeUInt16LE(1, 32); SOUND.writeUInt16LE(8, 34); SOUND.write('data', 36); SOUND.writeUInt32LE(32000, 40);

const cli = (...a) => JSON.parse(execFileSync(inbox, a, { encoding: 'utf8' }));
function answer(cmd, args) {
  calls.push(cmd);
  if (!REAL) return made(cmd, args);
  switch (cmd) {
    case 'accounts': return cli('status').accounts;
    case 'status': return { ...cli('status'), agent_access: { networks: [], chats: [] } };
    case 'list_chats': return cli('chats', ...(args.network ? [args.network] : []));
    case 'read_chat': return cli('read', args.chatId, '80');
    case 'search': return cli('search', ...args.query.split(/\s+/));
    default: return {}; // send, mark_read, set_agent_access, connect: recorded only
  }
}

const stub = `window.__TAURI__ = {
  core: { invoke: (cmd, args) => fetch('/invoke', { method: 'POST', body: JSON.stringify({ cmd, args: args || {} }) })
    .then(async (r) => { const j = await r.json(); if (!r.ok) throw j.error; return j; }) },
  event: { listen: async () => () => {} },
};`;

const server = createServer(async (req, res) => {
  if (req.url === '/invoke') {
    let body = '';
    for await (const c of req) body += c;
    const { cmd, args } = JSON.parse(body);
    try { res.end(JSON.stringify(await answer(cmd, args))); } catch (e) { res.statusCode = 500; res.end(JSON.stringify({ error: String(e) })); }
    return;
  }
  if (req.url.endsWith(encodeURIComponent('$voice'))) {
    const [from, to] = (req.headers.range || 'bytes=0-').slice(6).split('-').map((n) => (n ? Number(n) : SOUND.length - 1));
    res.writeHead(206, { 'content-type': 'audio/wav', 'accept-ranges': 'bytes', 'content-range': `bytes ${from}-${to}/${SOUND.length}` });
    return res.end(SOUND.subarray(from, to + 1));
  }
  if (req.url.startsWith('/media/picture')) {
    const mxc = decodeURIComponent(req.url.slice('/media/'.length)).slice('picture/'.length);
    asked.push(mxc);
    if (!FACES[mxc]) { res.statusCode = 404; return res.end(); }
    res.setHeader('content-type', 'image/png');
    return res.end(FACES[mxc]);
  }
  if (req.url.startsWith('/media/')) {
    if (!req.url.endsWith(encodeURIComponent('$pic'))) { res.statusCode = 404; return res.end(); }
    res.setHeader('content-type', 'image/png');
    return res.end(PIXEL);
  }
  const file = req.url === '/' ? 'index.html' : req.url.slice(1);
  if (file === '__stub.js') { res.setHeader('content-type', 'text/javascript'); return res.end(stub); }
  try {
    let data = await readFile(join(ui, file));
    if (file === 'index.html') data = Buffer.from(String(data).replace('<script src="app.js">', '<script src="__stub.js"></script><script src="app.js">'));
    res.setHeader('content-type', file.endsWith('.js') ? 'text/javascript' : file.endsWith('.css') ? 'text/css' : 'text/html');
    res.end(data);
  } catch { res.statusCode = 404; res.end(); }
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const url = `http://127.0.0.1:${server.address().port}/`;

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, colorScheme: process.env.SCHEME || 'light' });
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
let failed = false;
const check = (ok, what) => { console.log((ok ? 'ok   ' : 'FAIL ') + what); if (!ok) failed = true; };

// Stands in for the app's media:// protocol: one picture and one sound
// exist, the others don't.
await page.addInitScript(() => {
  const set = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src').set;
  const attr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    if (this instanceof HTMLImageElement && n === 'src') return set.call(this, String(v).replace('media://localhost', '/media'));
    if (this instanceof HTMLAudioElement && n === 'src') return attr.call(this, n, String(v).replace('media://localhost', '/media'));
    return attr.call(this, n, v);
  };
});
await page.goto(url);
await page.waitForSelector('.row', { timeout: 10000 });
check(!(await page.locator('#networks').innerText()).includes('Telegram'), 'chats show before the bridges have answered');
const rows = await page.locator('.row').count();
check(rows > 0, `chat list shows ${rows} chats`);
if (!REAL) {
  const row = (n) => page.locator('.row', { hasText: n });
  await page.waitForFunction(() => document.querySelector('.row .avatar img')?.naturalWidth === 96);
  check((await row('Family').locator('.prev').innerText()).replace(/\s+/g, ' ').trim() === 'Paula: Photo' && (await row('Family').locator('[data-kind=image]').count()) === 1, 'a picture shows in the list as "Photo" with a camera, and who sent it');
  check((await row('Jonas').locator('.avatar').innerText()) === 'JW' && (await row('Lea').locator('.avatar').innerText()) === 'LK', 'without a picture, or one that is missing, the initials show');
  check((await page.evaluate(() => ['🏡 Family & friends', 'Ada ❤️', '❤️', '+49 1', 'Emmi & Jakob'].map(initials).join())) === 'FF,A,#,#,EJ', 'emoji and signs are never cut in half for initials');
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
  check((await page.locator('#chat header .avatar img').count()) === 1, 'the open chat shows its picture at the top');
  await page.waitForTimeout(200);
  await page.screenshot({ path: join(out, '1b-group.png') });
}

await page.locator('.row').first().click();
await page.waitForSelector('.msg');
check((await page.locator('.msg').count()) > 0, 'opening a chat shows its messages');
check((await page.locator('.msgs b').count()) === 0, 'message text is never parsed as HTML');
if (!REAL) {
  await page.waitForTimeout(300);
  check((await page.locator('img.pic').count()) === 1, 'a picture shows inline; a missing one turns into a file');
  check((await page.locator('.file').count()) === 4, 'SVGs, files and a sound that is missing are only offered for saving');
  check((await page.locator('#m-\\$voice').innerText()).includes('just calling about Thursday'), 'a voice message shows what was said');
  const voice = page.locator('#m-\\$voice');
  const playing = () => page.evaluate(() => { const a = document.querySelector('audio'); return { on: !a.paused, at: a.currentTime, seconds: a.duration }; });
  await page.evaluate(() => { const a = document.querySelector('audio'); a.muted = true; return a.play(); });
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 0.2);
  check((await playing()).seconds === 4, 'a voice message plays in the chat');
  await page.evaluate(() => refreshMessages());
  await page.waitForTimeout(300);
  const after = await playing();
  check(after.on && after.at > 0.3, 'and goes on playing when a new message arrives');
  await page.evaluate(() => document.querySelector('audio').pause());
  await voice.getByText('Original').click();
  await page.waitForFunction(() => document.getElementById('m-$voice').innerText.includes('um hi'));
  check(!(await voice.innerText()).includes('the agenda'), 'a tidied voice message can show the words as heard');
  await voice.getByText('Original').click();
  check((await voice.innerText()).includes('- the agenda\n- the room'), 'and goes back to the tidied text with its list');
  check((await voice.locator('mark.done').innerText()) === 'Thursday' && (await voice.locator('mark.maybe').innerText()) === 'agenda', 'words put right and unsure ones are marked');
  await voice.getByText('1 put right, 1 unsure').click();
  await page.screenshot({ path: join(out, '6-fixes.png') });
  await voice.getByText('Undo').click();
  await voice.getByText('Use', { exact: true }).click();
  await page.waitForFunction(() => document.getElementById('m-$voice').innerText.includes('Thirsty'));
  check((await voice.locator('mark').allInnerTexts()).join() === 'addenda', 'one is taken back, the other one taken');
  check(await page.locator('#ask-claude').isChecked() === false, 'nothing goes to Claude unless the user turns it on');
  await page.locator('#ask-claude').click();
  await page.waitForFunction(() => document.getElementById('foot').innerText.includes('also with Claude'));
  check(calls.includes('set_ask_claude'), 'and the window says so when it does');
  check((await page.locator('#m-\\$new').innerText()).includes('Transcribing'), 'a new voice message says it is being transcribed');
  await page.locator('.file', { hasText: 'agenda.pdf' }).click();
  await page.waitForTimeout(200);
  check(calls.includes('save_attachment'), 'clicking a file saves it');
}
await page.screenshot({ path: join(out, '2-chat.png') });
if (!REAL) {
  const side = async (n) => (await page.locator('#networks button', { hasText: n }).innerText()).replace(n, '').trim();
  check((await side('Signal')) === '1' && (await side('Instagram')) === '…', 'a bridge that does not answer is not offered as "connect"');
  await page.locator('#networks button', { hasText: 'Telegram' }).getByText('connect').click();
  await page.waitForSelector('.notice.bad');
  check((await page.locator('.notice.bad').innerText()).includes('closed before'), 'a failed login says why');
  await page.screenshot({ path: join(out, '4-login-failed.png') });
  await page.locator('.notice button').click();
}

if (!REAL) {
  const names = () => page.locator('.row .name').allInnerTexts();
  const space = (n) => page.locator('#spaces button', { hasText: n }).click();
  await space('Work');
  await page.waitForFunction(() => document.querySelectorAll('.row').length === 1);
  check((await names()).join() === 'Jonas Weber', 'the work workspace shows only work chats');
  await space('All');
  await page.waitForFunction(() => document.querySelectorAll('.row').length === 3);
  check((await page.locator('.tag').count()) === 1, 'work chats are marked when both workspaces show');

  await page.locator('#views button', { hasText: 'Check sorting' }).click();
  await page.waitForSelector('.row.check');
  check((await names()).join() === 'Jonas Weber,Lea Krause', 'the review lists what an agent sorted, with why');
  await page.screenshot({ path: join(out, '5-review.png') });
  await page.locator('.row.check', { hasText: 'Lea Krause' }).getByRole('button', { name: 'Work', exact: true }).click();
  await page.waitForSelector('.row.decided');
  check(CHATS[2].workspace === 'work' && (await page.locator('.row.check').count()) === 2, 'one click corrects a chat; it stays visible for undoing');
  await page.screenshot({ path: join(out, '6-corrected.png') });
  await page.locator('.checkhead button').click();
  await page.waitForFunction(() => !document.querySelector('.row.check'));
  check(CHATS[0].workspace === 'work' && !reviewing().length, 'the rest is confirmed with one click');
  await page.locator('#views button', { hasText: 'All chats' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.row').length === 3);
  check(!(await page.locator('#views').innerText()).includes('Check sorting'), 'with nothing to check, the review goes away');

  await page.locator('.row', { hasText: 'Lea Krause' }).click();
  await page.locator('#chat header').getByRole('button', { name: 'Private', exact: true }).click();
  await page.waitForTimeout(200);
  check(CHATS[2].workspace === 'private', 'a chat can be moved from its header');
}

await page.fill('#q', process.env.QUERY || 'thursday');
await page.waitForSelector('.hit mark', { timeout: 5000 }).catch(() => {});
check((await page.locator('.hit mark').count()) > 0, 'search highlights hits');
if (!process.env.REAL) {
  await page.fill('#q', 'jonas');
  await page.waitForFunction(() => document.querySelector('.part')?.textContent === 'Chats').catch(() => {});
  check((await page.locator('.part').first().innerText()).toLowerCase() === 'chats', 'search finds a chat by its name');
}
await page.screenshot({ path: join(out, '3-search.png') });

await page.fill('#q', '');
await page.waitForTimeout(400);
await page.locator('.row').first().click();
await page.fill('#reply', 'test reply');
await page.press('#reply', 'Enter');
await page.waitForTimeout(300);
check(calls.includes('send'), 'Enter sends the reply');
check(errors.length === 0, 'no page errors' + (errors.length ? ': ' + errors.join('; ') : ''));

await browser.close();
server.close();
console.log('screenshots:', out);
process.exit(failed ? 1 : 0);
