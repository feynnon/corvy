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
import { webkit } from 'playwright-core';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');
const inbox = process.env.INBOX_BIN || join(homedir(), 'Library/Application Support/local-inbox/bin/inbox');
const out = process.env.OUT || (await mkdtemp(join(tmpdir(), 'inbox-ui-')));
const calls = [];

const ago = (min) => new Date(Date.now() - min * 60e3).toISOString();
const chat = (id, title, network, kind, unread, min, text, from) => ({ chat_id: id, title, network, kind, unread, last_activity: ago(min), last_message: { from: from || title, text } });
const CHATS = [
  chat('!jonas:x', 'Jonas Weber', 'linkedin', 'direct', 1, 5, "Perfect, I'll send an invite for Thursday 15:00."),
  chat('!fam:x', 'Family', 'whatsapp', 'group', 2, 180, 'Sunday 1 pm at ours?', 'Mum'),
  chat('!lea:x', 'Lea Krause', 'signal', 'direct', 0, 3000, 'see you there', 'me'),
];
const MESSAGES = [
  { id: '$1', from: 'Jonas Weber', at: ago(60), text: 'Do you have 20 minutes next week? Tuesday or Thursday? <b>not bold</b>' },
  { id: '$2', from: 'me', at: ago(40), text: 'Sounds good. Thursday 15:00?', reply_to: { id: '$1', from: 'Jonas Weber', text: 'Do you have 20 minutes…' } },
  { id: '$pic', from: 'Jonas Weber', at: ago(20), kind: 'image', attachment: { name: 'office.png', type: 'image/png' } },
  { id: '$gone', from: 'Jonas Weber', at: ago(19), kind: 'image', attachment: { name: 'lost.png', type: 'image/png' } },
  { id: '$svg', from: 'Jonas Weber', at: ago(18), kind: 'image', attachment: { name: 'logo.svg', type: 'image/svg+xml' } },
  { id: '$pdf', from: 'Jonas Weber', at: ago(15), kind: 'file', attachment: { name: 'agenda.pdf', type: 'application/pdf' } },
  { id: '$3', from: 'Jonas Weber', at: ago(5), text: "Perfect, I'll send an invite for Thursday 15:00.", reactions: [{ emoji: '👍', from: 'me' }] },
];
function made(cmd, args) {
  switch (cmd) {
    case 'status': return {
      networks: CHATS.map((c) => ({ network: c.network, chats: 1, unread: c.unread, chats_still_loading_history: 0 })),
      last_sync: ago(0), agent_access: { networks: [], chats: [] },
    };
    // Slower than anything else, as when the bridges have just started.
    case 'accounts': return new Promise((r) => setTimeout(r, 1500, { linkedin: { connected: true }, whatsapp: { connected: true }, signal: { connected: null }, instagram: { connected: null }, telegram: { connected: false } }));
    case 'list_chats': return CHATS.filter((c) => (!args.network || c.network === args.network) && (!args.query || c.title.toLowerCase().includes(args.query.toLowerCase())));
    case 'read_chat': return { chat: { ...CHATS.find((c) => c.chat_id === args.chatId), members: ['Jonas Weber'] }, messages: MESSAGES, more_before: false };
    case 'search': return [{ chat_id: '!jonas:x', message_id: '$3', chat: 'Jonas Weber', network: 'linkedin', from: 'Jonas Weber', at: ago(5), text: 'an invite for «Thursday» 15:00' }];
    case 'connect': return { network: args.bridge, ok: false, message: 'login window closed before the login finished' };
    default: return {};
  }
}
const REAL = process.env.REAL === '1';
const PIXEL = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');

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

// Stands in for the app's media:// protocol: one picture exists, one doesn't.
await page.addInitScript(() => {
  const set = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src').set;
  const attr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    if (this instanceof HTMLImageElement && n === 'src') return set.call(this, String(v).replace('media://localhost', '/media'));
    return attr.call(this, n, v);
  };
});
await page.goto(url);
await page.waitForSelector('.row', { timeout: 10000 });
check(!(await page.locator('#networks').innerText()).includes('Telegram'), 'chats show before the bridges have answered');
const rows = await page.locator('.row').count();
check(rows > 0, `chat list shows ${rows} chats`);
await page.screenshot({ path: join(out, '1-list.png') });

await page.locator('.row').first().click();
await page.waitForSelector('.msg');
check((await page.locator('.msg').count()) > 0, 'opening a chat shows its messages');
check((await page.locator('.msgs b').count()) === 0, 'message text is never parsed as HTML');
if (!REAL) {
  await page.waitForTimeout(300);
  check((await page.locator('img.pic').count()) === 1, 'a picture shows inline; a missing one turns into a file');
  check((await page.locator('.file').count()) === 3, 'SVGs and files are only offered for saving');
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
