// What you do, you see in the next picture on the screen. This measures it (how:
// press.js), in headless WebKit with 300 made-up chats and 3,000 messages in the
// open one, also while the server is silent, with all those messages loaded, and
// while the index changes all the time. scripts/merge-gate.sh fails if it takes
// longer than it may. It ends with 1 then, and with 3 if the Mac was too busy to say
// (yardstick.mjs): that is no yes either.
//
//   node tests/instant.mjs           TIMES=60: so many presses each (else 24)
//   node tests/instant.mjs glide     only how things glide into their place (glide.mjs)
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { webkit } from 'playwright-core';
import { gliding } from './glide.mjs';
import { yardstick, BUSY } from './yardstick.mjs';

const TIMES = Number(process.env.TIMES || 24);

const ui = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');

// The app's side, in the page itself, so that only the window is measured. With
// `silent` nothing answers any more. Every command takes as long as in the app.
function app() {
  const MINUTE = 60e3, now = Date.now(), iso = (t) => new Date(t).toISOString();
  const words = 'the boat leaves at nine and we still need bread for the way there maybe also some apples'.split(' ');
  const text = (n) => Array.from({ length: 3 + (n * 7) % 22 }, (_, i) => words[(n * 5 + i * 3) % words.length]).join(' ');
  const people = ['Mira Sommer', 'Tom Berger', 'Nadia Vogt', 'Ben Weber'];
  const chats = Array.from({ length: 300 }, (_, i) => ({ chat_id: `!c${i}:x`, title: i ? `${people[i % 4]} ${i}` : 'The boat', network: ['whatsapp', 'signal', 'telegram'][i % 3], workspace: 'private', kind: i % 5 ? 'direct' : 'group',
    unread: i % 9 ? 0 : 2, ts: now - i * 7 * MINUTE, last_activity: iso(now - i * 7 * MINUTE), last_message: i % 7 ? { from: people[i % 4], text: text(i) } : { from: 'me', text: text(i), got: 'read' }, ticks: true, state: i > 200 ? 'settled' : 'active', reactions: { each: 1, only: null }, files: true, voice: true }));
  const messages = Array.from({ length: 3000 }, (_, i) => ({ id: `$${i}`, from: i % 3 ? people[i % 4] : 'me', at: iso(now - (3000 - i) * 9 * MINUTE), ts: now - (3000 - i) * 9 * MINUTE, text: text(i), ...(i % 3 ? {} : { got: 'read', readers: 1 + i % 4 }),
    ...(i % 11 ? {} : { reply_to: { id: `$${i - 3}`, from: people[1], text: text(i - 3) } }), ...(i % 13 ? {} : { reactions: [{ emoji: '👍', from: people[2] }] }) }));
  const world = window.world = { silent: false, long: false, posts: [], messages, chats, n: 0, asked: {} };
  const boat = chats[0];
  const answers = {
    list_chats: () => [9, () => world.chats.map((c) => ({ ...c }))],
    read_chat: () => [20, () => ({ chat: { ...boat, member_count: 5, members: people }, messages: world.messages.slice(world.long ? 0 : -80).map((m) => ({ ...m })), more_before: !world.long })],
    chat: () => [4, () => ({ ...boat, member_count: 5, members: people })],
    status: () => [4, () => ({ networks: [{ network: 'whatsapp', chats: 300, unread: 9, chats_still_loading_history: 3 }], workspaces: [], to_review: 0, last_sync: iso(Date.now()), agent_access: { networks: [], chats: [] }, notices: [], records_voice: true })],
    reactions: () => [4, () => ({ reactions: {}, failed: [], got: Object.fromEntries(world.messages.filter((m) => m.got).map(({ id, got, readers }) => [id, { got, readers }])) })],
    react: ({ emoji }) => [40, () => [{ emoji, from: 'me' }]],
    post: ({ chatId, parts }) => { world.posts.push(...parts); return [3, () => ({ chat_id: chatId, n: ++world.n, out: world.posts.map((p) => ({ ...p, event_id: null })) })]; },
    record: () => [120, () => `v${++world.n}`], recorded: ({ id }) => [80, () => ({ id, duration: 1000, size: 9000 })], write_down: () => [900, () => 'We still need bread'], recordings_left: () => [3, () => ({ waiting: [], lost: 0 })],
    accounts: () => [30, () => ({})], drafts: () => [3, () => ({})], outbox: () => [3, () => []], updates: () => [3, () => ({})], setup_state: () => [3, () => 'ready'], settings: () => [3, () => ({ settings: [] })],
  };
  const heard = window.heard = {};
  window.__TAURI__ = {
    core: { invoke: (cmd, args = {}) => new Promise((done) => {
      world.asked[cmd] = (world.asked[cmd] || 0) + 1;
      const [ms, make] = answers[cmd]?.(args) || [2, () => null];
      if (!world.silent) setTimeout(() => done(make()), ms);
    }) },
    event: { listen: async (name, f) => { (heard[name] ||= []).push(f); return () => {}; } },
  };
  // Somebody writes in the open chat: from the moment the index has it to the picture
  // in which its first line can be read. It comes from below the field (glide.js).
  world.arrives = () => new Promise((done) => {
    const t = Date.now(), from = performance.now(), text = `Hello ${world.n} ${Math.random().toString(36).slice(2, 8)}`;
    world.messages.push({ id: `$new${world.n++}`, from: people[1], at: iso(t), ts: t, text });
    const firstLine = () => {
      const b = [...document.querySelectorAll('#msgs .msg.them')].findLast((b) => b.textContent.includes(text)), words = b && document.createTreeWalker(b, NodeFilter.SHOW_TEXT, (n) => (n.data.includes(text) ? 1 : 3)).nextNode();
      if (!words) return null;
      const range = document.createRange();
      range.selectNode(words);
      return range.getClientRects()[0];
    };
    const look = () => {
      if (performance.now() - from > 9e3) return;
      const line = firstLine();
      if (!line || line.bottom > document.getElementById('msgs').getBoundingClientRect().bottom) { requestAnimationFrame(look); return; }
      const c = new MessageChannel();
      c.port1.onmessage = () => done({ seen: 'bubble', ms: performance.now() - from });
      c.port2.postMessage(0);
    };
    requestAnimationFrame(look);
    setTimeout(() => done({ seen: 'nothing', ms: 10e3 }), 10e3);
    heard['index-changed'].forEach((f) => f({}));
  });
  // Someone else writes, or old messages arrive: the list and the chat are others. And somebody
  // reads what you wrote.
  world.change = () => {
    const i = 1 + (world.n++ * 37) % 250, t = Date.now();
    world.chats.splice(1, 0, ...world.chats.splice(i, 1).map((c) => ({ ...c, ts: t, last_activity: iso(t), last_message: { from: people[1], text: text(world.n) } })));
    if (world.n % 5 === 0) world.messages.push({ id: `$new${world.n}`, from: people[1], at: iso(t), ts: t, text: text(world.n) });
    const mine = world.messages.findLast((m) => m.from === 'me');
    Object.assign(mine, { got: 'read', readers: 1 + world.n % 4 });
    heard['index-changed']?.forEach((f) => f({}));
  };
}

const press = await readFile(new URL('press.js', import.meta.url), 'utf8');
const server = createServer(async (req, res) => {
  const file = req.url === '/' ? 'index.html' : req.url.slice(1);
  try {
    let data = await readFile(join(ui, file));
    if (file === 'index.html') data = String(data).replace('<script src="keys.js">', `<script>(${app})();${press}</script><script src="keys.js">`);
    res.setHeader('content-type', file.endsWith('.js') ? 'text/javascript' : file.endsWith('.css') ? 'text/css' : file.endsWith('.svg') ? 'image/svg+xml' : 'text/html');
    res.end(data);
  } catch { res.statusCode = 404; res.end(); }
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
page.setDefaultTimeout(10000);
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
const bad = [];
const say = (ok, what) => { console.log((ok ? 'ok   ' : 'FAIL ') + what); if (!ok) bad.push(what); return ok; };
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

// Loads the window and opens the chat; the server answers so far.
async function start({ long = false } = {}) {
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitForSelector('.row');
  await page.evaluate((long) => { world.long = long; }, long);
  // Not on top, so that it has somewhere to go.
  await page.evaluate(() => { const [boat] = world.chats.splice(0, 1), ts = world.chats[5].ts - 1; world.chats.splice(6, 0, Object.assign(boat, { ts, last_activity: new Date(ts).toISOString() })); return renderList(); });
  await page.evaluate(() => openChat('!c0:x'));
  await page.waitForFunction((n) => document.querySelectorAll('.msg').length >= n, long ? 3000 : 80);
  await pause(300);
}

// Presses ↩ again and again. In the first picture after each the message is the
// last in the chat and in sight, the field is empty, and the chat is on top.
async function presses(times = TIMES, before = async () => {}) {
  const all = [];
  for (let i = 0; i < times; i++) {
    await before();
    const text = `Message ${i} ${Math.random().toString(36).slice(2, 8)}`;
    await page.evaluate((text) => { pressing.write(text); window.next = pressing.next('keydown', pressing.shows('!c0:x', text)); }, text);
    await pause(20 + Math.random() * 60); // anywhere between two pictures, and between two changes
    await page.keyboard.press('Enter');
    all.push(await page.evaluate(() => window.next));
  }
  return all;
}
async function judge(all, how = {}) {
  const { ok, at_once, ...says } = await page.evaluate(([all, how]) => pressing.judge(all, how), [all, how]);
  return { ok, at_once, says: `${how.whole === 'bubble' ? 'shown' : 'in the next picture'} ${says.in_the_next_picture} of ${says.times} times, half within ${says.half_within_ms} ms, nine in ten within ${says.nine_in_ten_within_ms} ms${says.once_only ? `; once only: ${says.once_only}` : ''}` };
}
// Something else may keep the Mac busy for a moment: too slow is only what is so twice.
// Or for longer: then nobody can say, and it waits and measures again (yardstick.mjs). What
// isn't in the next picture has no excuse.
const PATIENCE = 6 * 60e3; // for all of them together
const unsaid = [];
let waited = 0;
async function weigh(press, how = {}) {
  const its = await beside(press), it = await judge(its.all, how);
  return { says: it.says + (it.ok && its.half < BUSY ? '' : `. The Mac takes ${its.half.toFixed(1)} times as long for anything as at rest`), is: verdict(it, its, how.limit || LIMIT), at_once: it.at_once };
}
async function measure(name, press, how) {
  let it = await weigh(press, how);
  if (it.is === 'too slow' && it.at_once) { console.log(`     ${name}: ${it.says}. Once more`); it = await weigh(press, how); }
  while (it.is === 'no result' && waited < PATIENCE) {
    console.log(`     ${name}: ${it.says}. That says nothing. Again in 20 seconds`);
    await pause(20e3);
    waited += 20e3;
    it = await weigh(press, how);
  }
  if (it.is !== 'no result') return say(it.is === 'ok', `${name}: ${it.says}`);
  console.log(`NO RESULT ${name}: ${it.says}`);
  unsaid.push(name);
}

async function finish() {
  say(!errors.length, 'no page errors' + (errors.length ? ': ' + [...new Set(errors)].join('; ') : ''));
  await browser.close();
  server.close();
  console.log(bad.length ? `Too slow, or not at once: ${bad.length}` : unsaid.length ? `The Mac is too busy to say: ${unsaid.length}` : 'What you do, you see at once.');
  process.exit(bad.length ? 1 : unsaid.length ? 3 : 0);
}

await gliding({ page, say, start, pause });
if (process.argv[2] === 'glide') await finish();

await start();
const { NOTICED, LIMIT } = await page.evaluate(() => ({ NOTICED: pressing.NOTICED, LIMIT: pressing.LIMIT }));
const { beside, verdict } = await yardstick(browser);
await presses(3); // WebKit compiles what runs often
await measure('↩', () => presses());

// From further up it goes down to the end, a little or all the way. Each ↩ comes while the
// window may still be busy with that.
const upwards = () => page.evaluate(() => { const m = document.getElementById('msgs'), all = m.scrollHeight - m.clientHeight; m.scrollTop = Math.random() < 0.3 ? 0 : all - 100 - Math.random() * 900; });
await measure('first scrolled up, then ↩', () => presses(TIMES, upwards));

// A chat that settled by itself comes back into the list with the ↩. One you settled
// stays in its group, which is closed: its row can't show anything.
for (const [name, itself] of [['a chat that settled by itself', true], ['a chat you settled', false]]) {
  await start();
  await page.evaluate(async (itself) => { Object.assign(world.chats.find((c) => c.chat_id === '!c0:x'), { state: 'settled', ...(itself && { settled_itself: true }) }); await renderList(); }, itself);
  if (await page.locator('.row[data-id="!c0:x"]').count()) throw new Error('the group isn’t closed');
  await measure(`↩ in ${name}`, () => presses(TIMES / 3));
}

// The server is gone for ten seconds, and so is everything that waits for it.
await start();
await page.evaluate(() => { world.silent = true; });
let pressed = 0;
await measure('↩ while the server says nothing for more than ten seconds', async () => {
  const since = Date.now(), all = [];
  while (Date.now() - since < 10e3 || all.length < TIMES) { all.push(...await presses(4)); await pause(700); }
  pressed += all.length;
  return all;
});
const order = await page.evaluate(() => { const all = [...document.querySelectorAll('#msgs .msg.me')].map((b) => /Message (\d+) \w+/.exec(b.textContent)?.[0]).filter(Boolean); return [all.length, new Set(all).size]; });
say(order[0] === pressed && order[1] === pressed, `each of them stands there once: ${order}`);

await start({ long: true });
const loaded = async () => { await page.evaluate(() => openChat('!c0:x')); if ((await page.locator('.msg').count()) < 3000) throw new Error('the chat isn’t long'); await pause(200); };
await presses(2, loaded);
// Hardly anybody scrolls back that far and then writes at once: here it may take longer. It takes 35 to 50.
const LONG = 80;
await measure('↩ with 3,000 messages loaded', () => presses(TIMES / 2, loaded), { limit: LONG });
await measure('scrolled up in those, then ↩', () => presses(TIMES / 2, async () => { await loaded(); await upwards(); }), { limit: LONG });
await pause(500);
await page.evaluate(() => refreshMessages());
await page.waitForFunction(() => document.querySelectorAll('.msg').length < 200);
say(true, 'and a while later only the last ones are loaded');

// The index changes thirty times a second, as while old messages are loading.
await start();
await page.evaluate(() => { world.busy = setInterval(world.change, 33); });
await pause(1000);
await measure('↩ while the index changes all the time', () => presses(TIMES * 2));
await start();
await page.evaluate(() => { world.busy = setInterval(world.change, 33); });

// What others write takes longer, as it has to be read first. Now, too, it comes
// while the window rests from all those changes: that is what keeps it from
// taking a whole processor.
const arrive = async () => { const all = []; for (let i = 0; i < TIMES; i++) { all.push(await page.evaluate(() => world.arrives())); await pause(300 + Math.random() * 300); } return all; };
await measure('a message from someone else while the index changes all the time', arrive, { whole: 'bubble', limit: 600 });
const read = await page.evaluate(async () => { const n = world.asked.read_chat; await new Promise((r) => setTimeout(r, 3000)); return (world.asked.read_chat - n) / 3; });
say(read < 4, `and the window doesn’t draw all of it: ${read.toFixed(1)} times a second, for thirty changes`);
await start();
await measure('a message from someone else', arrive, { whole: 'bubble', limit: NOTICED });

// A reaction, with the emoji's number in the bar.
await start();
const given = async () => {
  const all = [];
  for (let i = 0; i < TIMES; i++) {
    await page.evaluate(() => { const b = [...document.querySelectorAll('#msgs .msg.them')].at(-1 - (Math.random() * 4 | 0)); b.scrollIntoView({ block: 'nearest' }); reactTo(b); window.about_ = b.id; });
    const has = await page.evaluate(() => document.getElementById(window.about_).querySelector('.reacts.mine')?.textContent || '');
    await page.evaluate((has) => { window.next = pressing.next('keydown', () => ((document.getElementById(window.about_).querySelector('.reacts.mine')?.textContent || '') !== has ? 'reaction' : '')); }, has);
    await page.keyboard.press(String(1 + i % 5));
    all.push(await page.evaluate(() => window.next));
    await pause(80);
  }
  return all;
};
await measure('a reaction', given, { whole: 'reaction' });

// A vote in a poll: the tick, the number and the bar, while nothing answers.
await start();
await page.evaluate(() => {
  const answer = (id, text, ...by) => ({ id, text, votes: by.length, by: by.map((from) => ({ from, ts: Date.now() })) });
  Object.assign(world.messages.at(-2), { from: 'Tom Berger', poll: { question: 'When does the boat leave?', most: 1, voters: 2, answers: [answer('a', 'Friday', 'Mira Sommer'), answer('b', 'Saturday', 'Ben Weber')] } });
  state.info.votes = true;
  return refreshMessages();
});
await page.waitForSelector('.poll');
await page.evaluate(() => { state.info.votes = true; drawMessages(); world.silent = true; });
// The poll glides into its place, and a click that was for what stood there before doesn't count (polls.mjs).
await page.waitForFunction(() => !glide.isOn());
await pause(350);
const poll = "[...document.querySelectorAll('.poll .choice')].map((c) => c.ariaPressed + c.querySelector('.count').textContent + c.querySelector('.share > span').style.width).join()";
const voted = async () => {
  const all = [];
  for (let i = 0; i < TIMES; i++) {
    await page.evaluate((poll) => { const look = new Function(`return ${poll}`), was = look(); window.next = pressing.next('click', () => (look() !== was ? 'vote' : '')); }, poll);
    await pause(20 + Math.random() * 60);
    // Not with `click()`: while the button still comes back from the last press, Playwright
    // scrolls it elsewhere first. Then another answer is below the pointer, and a click on what
    // has just moved there counts for none (meant.js).
    await page.mouse.click(...await page.locator('.poll .choice').nth(i % 2).evaluate((b) => { const { left, top, width, height } = b.getBoundingClientRect(); return [left + width / 2, top + height / 2]; }));
    all.push(await page.evaluate(() => window.next));
  }
  return all;
};
await measure('a vote, while the index says nothing', voted, { whole: 'vote' });

// What a group is about, while nothing answers.
await start();
await page.evaluate(() => { world.silent = true; });
const told = async () => {
  const all = [];
  for (let i = 0; i < TIMES; i++) {
    await page.evaluate(() => { window.next = pressing.next('mousedown', () => (document.querySelector('.groupinfo .name') ? 'group' : '')); });
    await pause(20 + Math.random() * 60);
    await page.locator('#sub').click();
    all.push(await page.evaluate(() => window.next));
    await page.keyboard.press('Escape');
  }
  return all;
};
await measure('what a group is about, while the index says nothing', told, { whole: 'group' });

// The card of a voice message, and a word taken back on it, while nothing answers.
await start();
await page.evaluate(() => {
  const m = world.messages.at(-2);
  waves.set(mediaUrl(m), { seconds: 9, bars: Array(44).fill(0.5) }); // there is no sound here
  Object.assign(m, { from: 'Tom Berger', kind: 'audio', attachment: { name: 'voice.ogg', type: 'audio/ogg' }, transcript: 'done', tidied: true, text: 'We still need bread for the way there.', fixes: [{ heard: 'thread', meant: 'bread', state: 'done' }] });
  return refreshMessages();
});
await page.evaluate(() => { world.silent = true; });
const clicks = (what, seen, before = async () => {}) => async () => {
  const all = [];
  for (let i = 0; i < TIMES; i++) {
    await before();
    await page.evaluate((seen) => { const look = new Function(`return ${seen}`), was = look(); window.next = pressing.next('click', () => (look() !== was ? 'shown' : '')); }, seen);
    await pause(20 + Math.random() * 60);
    await page.locator(what).click();
    all.push(await page.evaluate(() => window.next));
  }
  return all;
};
await measure('the words of a voice message as heard, while the index says nothing', clicks('.said .textsign', "document.querySelectorAll('.written.over .fixes li').length", () => page.keyboard.press('Escape')), { whole: 'shown' });
const word = "['.transcript mark', '.written.over .fixes button'].map((x) => document.querySelector(x).textContent).join()";
const saysNow = () => page.evaluate((word) => new Function(`return ${word}`)(), word), was = await saysNow();
await page.locator('.written.over .fixes button').click();
say(was === 'bread,Undo' && (await saysNow()) === 'thread,Redo', `a word in it is taken back in the chat and on the card: ${was} → ${await saysNow()}`);
await measure('and that, too, while the index says nothing', clicks('.written.over .fixes button', word), { whole: 'shown' });

// Dictating: it listens, it writes down. The microphone and the words take longer, and
// it says that they come. Then a voice message: it is being recorded, it waits in the
// field, it stands in the chat. Each with its key.
await start();
const step = async (all, key, seen) => {
  const held = key.split('+'), last = held.pop();
  for (const k of held) await page.keyboard.down(k);
  await page.evaluate((seen) => { window.next = pressing.next('keydown', new Function(`return (${seen}) ? 'seen' : ''`)); }, seen);
  await pause(20 + Math.random() * 60);
  await page.keyboard.press(last);
  all.push(await page.evaluate(() => window.next));
  for (const k of held) await page.keyboard.up(k);
};
const speak = async () => {
  await page.waitForFunction(() => live?.id);
  await page.evaluate(() => { for (let t = 0; t < 1; t += 0.05) listened({ id: live.id, seconds: t, level: 60 }); });
};
const dictated = async () => {
  const all = [];
  for (let i = 0; i < TIMES / 2; i++) {
    await page.focus('#reply');
    await step(all, 'Meta+d', "document.querySelector('#files .recording') && document.getElementById('dictate').textContent.startsWith('Stop')");
    await speak();
    await step(all, 'Meta+d', "document.querySelector('#files .dictated')?.textContent.startsWith('Writing down') && !live");
    await page.waitForFunction(() => document.getElementById('reply').value === 'We still need bread');
    await page.fill('#reply', '');
  }
  return all;
};
await measure('dictating: listening, writing down', dictated, { whole: 'seen' });
await start();
const spoken = async () => {
  const all = [];
  for (let i = 0; i < TIMES / 2; i++) {
    await page.focus('#reply');
    await step(all, 'Meta+Shift+D', "document.querySelector('#files .recording') && document.getElementById('voice').textContent.startsWith('Stop')");
    await speak();
    await page.evaluate(() => { window.had = document.querySelectorAll('#msgs .sound').length; });
    await step(all, 'Meta+Shift+D', "document.querySelector('#files .voice .wave path') && !live");
    await step(all, 'Enter', "document.querySelectorAll('#msgs .sound').length === window.had + 1 && !document.getElementById('files').firstChild");
  }
  return all;
};
await measure('a voice message: recording, listening, sending', spoken, { whole: 'seen' });

// A picture goes on into two of the 300 chats: the choice, what a letter finds, the
// ticks, and then both stand in the list with it, while the index says nothing.
await start();
await page.evaluate(() => { Object.assign(world.messages.at(-1), { from: 'Tom Berger', kind: 'image', text: '', attachment: { name: 'boat.jpg', type: 'image/jpeg', size: 240e3, w: 1600, h: 1200 } }); return refreshMessages(); });
await page.evaluate(() => { world.silent = true; });
const passedOn = async () => {
  const all = [], goals = "document.querySelectorAll('.forward[open] .goal').length";
  for (let i = 0; i < TIMES / 4; i++) {
    await page.focus('#reply');
    const [one, two] = [20 + i, 60 + i], row = (n) => `document.querySelector('.row[data-id="!c${n}:x"]')?.textContent.includes('Photo')`;
    await step(all, 'Meta+l', `${goals} === 40 && document.activeElement.placeholder === 'Forward to…'`);
    for (const n of [one, two]) {
      await page.keyboard.type(String(n).slice(0, 1));
      await step(all, String(n).slice(1), `${goals} && ${goals} < 40 && document.querySelector('.goal.on .name').textContent.endsWith(' ${n}')`);
      await step(all, 'Shift+Enter', `document.querySelectorAll('.goal.on [aria-checked=true]').length === 1`);
    }
    await step(all, 'Meta+Enter', `!document.querySelector('.forward').open && ${row(one)} && ${row(two)}`);
  }
  return all;
};
await measure('a picture for two other chats: choosing them, sending it', passedOn, { whole: 'seen' });

// A chat you lock is gone from the window at once, and so is one in the folder when you
// leave that, while the app says nothing.
const locked = async () => {
  const all = [];
  for (let i = 0; i < TIMES / 6; i++) {
    for (const leave of [false, true]) {
      await start();
      if (leave) await page.evaluate(() => { state.view = 'locked'; state.info.locked = true; document.activeElement.blur(); });
      else await page.locator('#more').click();
      await page.evaluate(() => { world.silent = true; });
      if (leave) { await step(all, 'Escape', "!document.getElementById('msgs') && state.view === 'all'"); continue; }
      await page.evaluate(() => { window.next = pressing.next('click', () => (document.getElementById('msgs') ? '' : 'seen')); });
      await page.getByRole('menuitem', { name: 'Lock chat' }).click();
      all.push(await page.evaluate(() => window.next));
    }
  }
  return all;
};
await measure('locking a chat, leaving the locked ones', locked, { whole: 'seen' });

// It would notice: work that takes three pictures, and one that waits for an answer.
await start();
await page.evaluate(() => { const quick = sendNow; sendNow = (...a) => { const t = performance.now(); while (performance.now() - t < 50); quick(...a); }; });
const heavy = await weigh(() => presses(8));
await start();
await page.evaluate(() => { const quick = sendNow; sendNow = (...a) => { invoke('status').then(() => quick(...a)); }; });
const waits = await weigh(() => presses(8));
say(heavy.is === 'too slow' && waits.is === 'too slow', `slow code fails: 50 ms of work (${heavy.says}), or waiting for an answer (${waits.says})`);

// Also on a busy Mac, where a press that only took longer because of that says nothing.
const on = (times, ms) => verdict({ ok: false, at_once: true }, { all: ms.map((ms) => ({ ms })), half: times, quick: times * 0.8 }, LIMIT);
say(on(2, [30, 45, 60, 75]) === 'no result' && on(2, [80, 95, 110, 125]) === 'too slow' && on(1, [30, 45, 60, 75]) === 'too slow', 'a busy Mac is no excuse for slow code, and no yes either');

await finish();
