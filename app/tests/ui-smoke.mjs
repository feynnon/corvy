// UI smoke test without a window: the app's HTML/JS in headless WebKit, with
// a stand-in for Tauri's invoke() that answers from the real index through
// the `inbox` CLI. Writes screenshots to $OUT (default: a temp folder).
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

const cli = (...a) => JSON.parse(execFileSync(inbox, a, { encoding: 'utf8' }));
function answer(cmd, args) {
  calls.push(cmd);
  switch (cmd) {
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
    try { res.end(JSON.stringify(answer(cmd, args))); } catch (e) { res.statusCode = 500; res.end(JSON.stringify({ error: String(e) })); }
    return;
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

await page.goto(url);
await page.waitForSelector('.row', { timeout: 10000 });
const rows = await page.locator('.row').count();
check(rows > 0, `chat list shows ${rows} chats`);
await page.screenshot({ path: join(out, '1-list.png') });

await page.locator('.row').first().click();
await page.waitForSelector('.msg');
check((await page.locator('.msg').count()) > 0, 'opening a chat shows its messages');
check((await page.locator('.msgs b').count()) === 0, 'message text is never parsed as HTML');
await page.screenshot({ path: join(out, '2-chat.png') });

await page.fill('#q', process.env.QUERY || 'thursday');
await page.waitForSelector('.hit mark', { timeout: 5000 }).catch(() => {});
check((await page.locator('.hit mark').count()) > 0, 'search highlights hits');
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
