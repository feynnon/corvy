// Takes a picture of the real app (app/ui) with the made-up chats of people.mjs.
//
//   node design/app/shoot.mjs OUT.png [LOOK.css]
//
// LOOK.css is put on top of the app's own style, to try something out.
// SCHEME=light|dark  SIZE=1000x720  OPEN=house  GROUPS="snoozed muted"
// WITH=photos OPEN=lake: a chat full of pictures (photos.mjs)
// CHAT='{"state":"muted","kept":true}' how the open chat stands, `kept`: from agents
// DO='js to run in the page before the picture'; if it ends in a string, that is printed
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CHATS, MESSAGES, MEMBERS, PICTURES, NOW } from './people.mjs';

const extra = process.env.WITH ? await import(`./${process.env.WITH}.mjs`) : {};
const app = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'app');
const { webkit } = createRequire(join(app, 'package.json'))('playwright-core');
const [out, look] = process.argv.slice(2);
const [width, height] = (process.env.SIZE || '1000x720').split('x').map(Number);
const open = process.env.OPEN ?? 'house';
const { kept, ...more } = JSON.parse(process.env.CHAT || '{}');
Object.assign(CHATS.find((c) => c.chat_id === open) || {}, more);

const SPACES = [{ id: 'work', name: 'Work' }, { id: 'private', name: 'Private' }, { id: 'climbing', name: 'Climbing' }];
const count = (n) => CHATS.filter((c) => c.network === n);
const answers = {
  status: () => ({
    networks: ['whatsapp', 'signal', 'slack'].map((n) => ({ network: n, chats: count(n).length, unread: count(n).filter((c) => c.unread && c.state !== 'muted').length, chats_still_loading_history: 0 })),
    workspaces: SPACES.map((s) => ({ ...s, chats: 0, unread: CHATS.filter((c) => c.workspace === s.id && c.unread && c.state !== 'muted').length })), to_review: 0, last_sync: new Date(NOW).toISOString(), agent_access: { networks: [], chats: kept ? [open] : [] },
  }),
  accounts: () => ({ whatsapp: { connected: true }, signal: { connected: true }, slack: { connected: true }, facebook: { connected: false }, instagram: { connected: false } }),
  list_chats: ({ workspace, network, view }) => CHATS.filter((c) => (!workspace || c.workspace === workspace) && (!network || c.network === network) && (view !== 'unread' || c.unread)),
  search: () => [],
  recordings_left: () => ({ waiting: [], lost: 0 }),
  refusals: () => ({}),
  pass_on: ({ messageIds }) => ({ errors: [], files: messageIds.map((of) => ({ id: 'f' + of, of, name: 'zettel.png', size: 240_000, looks: 'picture', words: 1000 })) }),
  make_ready: () => ({ picture: false }),
  drafts: () => ({}),
  chat: ({ chatId }) => ({ ...CHATS.find((c) => c.chat_id === chatId), members: MEMBERS[chatId] || [] }),
  read_chat: (a) => ({ chat: answers.chat(a), messages: MESSAGES[a.chatId] || [], more_before: false }),
};
// Nine seconds that rise and fall like someone talking.
const voice = Buffer.alloc(44 + 8000 * 9, 0x80);
for (let i = 0; i < 8000 * 9; i++) voice[44 + i] = 128 + Math.round(100 * Math.abs(Math.sin(i / 2900) * Math.cos(i / 7300 + 1)) ** 1.4 * Math.sin(i / 3));
voice.write('RIFF', 0); voice.writeUInt32LE(voice.length - 8, 4); voice.write('WAVEfmt ', 8); voice.writeUInt32LE(16, 16);
voice.writeUInt16LE(1, 20); voice.writeUInt16LE(1, 22); voice.writeUInt32LE(8000, 24); voice.writeUInt32LE(8000, 28);
voice.writeUInt16LE(1, 32); voice.writeUInt16LE(8, 34); voice.write('data', 36); voice.writeUInt32LE(voice.length - 44, 40);

const stub = `window.__TAURI__ = { core: { invoke: (cmd, args) => fetch('/invoke', { method: 'POST', body: JSON.stringify({ cmd, args: args || {} }) }).then((r) => r.json()) }, event: { listen: async () => () => {} } };
localStorage.setItem('groups', ${JSON.stringify(process.env.GROUPS ?? 'snoozed')});`;
const server = createServer(async (req, res) => {
  const url = decodeURIComponent(req.url);
  if (url === '/invoke') {
    let body = '';
    for await (const c of req) body += c;
    const { cmd, args } = JSON.parse(body);
    return res.end(JSON.stringify((answers[cmd] || (() => null))(args)));
  }
  if (url.startsWith('/media/picture/')) { res.setHeader('content-type', 'image/svg+xml'); return res.end(PICTURES[url.slice(15)]); }
  const drawn = url.startsWith('/media/') && extra.drawn?.(url.slice(7));
  if (drawn) { res.setHeader('content-type', 'image/svg+xml'); return res.end(drawn); }
  if (url.startsWith('/media/')) {
    const m = Object.values(MESSAGES).flat().find((x) => x.id === url.slice(7));
    if (m?.kind === 'image') { res.setHeader('content-type', 'image/svg+xml'); return res.end(PICTURES.note); }
    const [from, to] = (req.headers.range || 'bytes=0-').slice(6).split('-').map((n) => (n ? Number(n) : voice.length - 1));
    res.writeHead(206, { 'content-type': 'audio/wav', 'accept-ranges': 'bytes', 'content-range': `bytes ${from}-${to}/${voice.length}` });
    return res.end(voice.subarray(from, to + 1));
  }
  if (url === '/stub.js') { res.setHeader('content-type', 'text/javascript'); return res.end(stub); }
  if (url === '/favicon.ico') return res.end();
  const file = url === '/' ? 'index.html' : url.slice(1);
  let data = await readFile(join(app, 'ui', file), 'utf8');
  if (file === 'index.html') data = data.replace('<script src="places.js">', '<script src="stub.js"></script><script src="places.js">');
  res.setHeader('content-type', { js: 'text/javascript', css: 'text/css', html: 'text/html', svg: 'image/svg+xml' }[file.split('.').pop()]);
  res.end(data);
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2, colorScheme: process.env.SCHEME || 'dark', locale: 'en-GB', timezoneId: 'Europe/Berlin' });
page.on('pageerror', (e) => console.error(String(e)));
await page.clock.setFixedTime(new Date(NOW));
await page.addInitScript(() => {
  const set = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src').set;
  const attr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    const to = String(v).replace('media://localhost', '/media');
    if (this instanceof HTMLImageElement && n === 'src') return set.call(this, to);
    return attr.call(this, n, n === 'src' ? to : v);
  };
  const get = window.fetch;
  window.fetch = (a, ...b) => get(String(a).replace('media://localhost', '/media'), ...b);
});
await page.goto(`http://127.0.0.1:${server.address().port}/`);
if (look) await page.addStyleTag({ content: await readFile(look, 'utf8') });
await page.waitForSelector('.row');
if (open) {
  await page.locator(`.row[data-id=${open}] .main`).click();
  await page.waitForSelector('.msg', { state: 'attached' });
  await page.mouse.move(width - 5, 5);
}
await page.waitForTimeout(500);
if (process.env.DO) { const said = await page.evaluate(process.env.DO); if (typeof said === 'string') console.log(said); await page.waitForFunction(() => [...document.images].every((i) => i.complete || i.getBoundingClientRect().top > innerHeight || i.getBoundingClientRect().bottom < 0)); await page.waitForTimeout(300); }
await page.screenshot({ path: out });
await browser.close();
server.close();
