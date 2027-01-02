// What was written and not sent yet outlasts a restart, part of ui-smoke.mjs: a
// stand-in for drafts.rs, and what the window does with it. All made up.
import { mayHave } from './locks.mjs';
import { handedOver, server } from './outbox.mjs';
import { mic } from './voice.mjs';

// `kept` is the file; `slow` lets the window wait for it, `held` until the test lets go;
// `taken`: how often the window had it; with `full` nothing can be written. `withheld`: the
// chats it didn't get, as they are locked; there it can't write over anything.
const file = { kept: {}, writes: 0, slow: 0, held: null, taken: 0, full: false, said: null, withheld: [] };
/** What is written down for this chat. */
export const keptIn = (chat) => file.kept[chat]?.text;
/** The file is broken, and another one has taken its place. `said`: who writes next hears so. */
export const breaks = (said = null) => Object.assign(file, { kept: {}, said });
export function drafting(cmd, args) {
  if (cmd === 'post' && !args.stays) delete file.kept[args.chatId]; // the same step in the app
  if (cmd === 'keep_draft') {
    file.writes++;
    if (file.full) return Promise.reject(new Error('No space left on device'));
    if (file.withheld.includes(args.chatId)) return null;
    if (args.text.trim()) file.kept[args.chatId] = { text: args.text, reply_to: args.replyTo }; else delete file.kept[args.chatId];
    const { said } = file;
    file.said = null;
    return said;
  }
  if (cmd === 'drafts_trouble') file.taken++; // asked as soon as what was in the file is in the fields
  if (cmd !== 'drafts') return undefined;
  // The message as it is now; what the app doesn't find is no answer any more.
  const messages = { $2: { id: '$2', from: 'me', text: 'Sounds good. Thursday 15:00?' } };
  const late = file.withheld;
  file.withheld = Object.keys(file.kept).filter((chat) => !mayHave(chat) && (!args.again || late.includes(chat)));
  const was = Object.fromEntries(Object.entries(file.kept).filter(([chat]) => mayHave(chat)).map(([chat, d]) => [chat, { text: d.text, reply_to: messages[d.reply_to] || null, late: late.includes(chat) }]));
  return file.held ? file.held.then(() => was) : new Promise((r) => setTimeout(r, file.slow, was));
}

export async function restarting({ page, check, sent, open }) {
  const field = () => page.inputValue('#reply'), quote = () => page.locator('#quoted').innerText();
  const until = async (is) => { for (let i = 0; i < 100 && !is(); i++) await page.waitForTimeout(20); return is(); };
  const kept = () => Object.values(file.kept).map((d) => d.text).sort().join('|');
  const restart = async () => { await page.reload(); await page.waitForSelector('.row'); };

  await open('Lea');
  await page.fill('#reply', '');
  await open('Jonas');
  await page.fill('#reply', '');
  await until(() => !kept());
  file.writes = 0;
  await page.keyboard.type('Thursday is fine, but', { delay: 15 });
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('later.');
  check(await until(() => kept() === 'Thursday is fine, but\nlater.') && file.writes < 8, `what you write is kept a moment later, not with every letter (${file.writes} times)`);
  await page.locator('[id="m-$2"]').hover();
  await page.locator('[id="m-$2"] .answer').click();
  await until(() => file.kept['!jonas:x']?.reply_to === '$2');
  await open('Lea');
  await page.fill('#reply', 'Hi Lea');
  await page.evaluate(() => dispatchEvent(new Event('blur')));
  await until(() => kept().startsWith('Hi Lea|'));
  const went = sent.length;
  file.writes = 0;
  await restart();
  await open('Jonas');
  check((await field()) === 'Thursday is fine, but\nlater.' && (await quote()).includes('Sounds good. Thursday 15:00?'), 'after a restart it stands in the field again, with the message it answers');
  check((await page.locator('[id="m-$2"].quoted').count()) === 1, 'which has its frame');
  await open('Lea');
  check((await field()) === 'Hi Lea' && !(await quote()), 'each text in its chat');
  await page.waitForTimeout(300);
  check(!file.writes && sent.length === went, 'nothing is sent or written for that');

  // Sent or emptied, it doesn't come back.
  await page.keyboard.press('Enter');
  await handedOver(page);
  await open('Jonas');
  await page.fill('#reply', '');
  check(await until(() => !kept()), 'what is sent or emptied is gone from the file');
  await restart();
  await open('Lea');
  const lea = await field();
  await open('Jonas');
  check(!lea && !(await field()) && !(await quote()), 'and from the fields after a restart');

  // The chat is open and written in before the file is read.
  file.kept = { '!jonas:x': { text: 'Old', reply_to: '$9' }, '!lea:x': { text: 'Hi', reply_to: null } };
  const hold = () => {
    let go;
    file.held = new Promise((done) => { go = done; });
    return () => { const { taken } = file; file.held = null; go(); return until(() => file.taken > taken); };
  };
  let read = hold();
  await restart();
  await open('Lea');
  const empty = !(await field());
  check((await read()) && empty && (await field()) === 'Hi', 'a file that is read late still fills the field of the open chat');
  read = hold();
  await restart();
  await open('Jonas');
  await page.keyboard.type('New');
  await until(() => keptIn('!jonas:x') === 'New');
  check((await read()) && (await field()) === 'New' && keptIn('!jonas:x') === 'New', 'what is written meanwhile counts more than what was there');
  // So does what was dictated before the restart, and is written down only now.
  file.kept = { '!lea:x': { text: 'What I wrote yesterday', reply_to: null } };
  file.slow = 300;
  mic.left = [{ chat_id: '!lea:x', to_text: true, card: { id: 'v1970', name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: 4000 } }];
  mic.words = () => 'and what I said';
  await restart();
  check(await until(() => kept() === 'What I wrote yesterday and what I said'), 'what was dictated before goes behind what was written, not in its place: ' + kept());
  mic.left = [];
  file.slow = 0;
  await open('Lea');
  await page.fill('#reply', '');
  await until(() => !kept());

  // The disk was full for a while.
  await page.fill('#reply', 'Hi Lea, are you');
  await until(() => kept() === 'Hi Lea, are you');
  file.full = true;
  file.writes = 0;
  await page.fill('#reply', 'Hi Lea, are you there?');
  await until(() => file.writes);
  file.full = false;
  await page.waitForTimeout(300);
  check(file.writes === 1 && kept() === 'Hi Lea, are you', 'what can’t be written down isn’t tried again and again');
  await page.evaluate(() => dispatchEvent(new Event('blur')));
  check(await until(() => kept() === 'Hi Lea, are you there?'), 'but when you leave the window');

  // The file is still being written as you press ↩: what was sent doesn't come
  // back as a draft, and it is kept as a message until the server has it.
  await page.fill('#reply', '');
  await until(() => !kept());
  await open('Jonas');
  server.mood = 'silent';
  const before = sent.length;
  await page.fill('#reply', 'See you');
  await until(() => kept() === 'See you');
  await page.keyboard.type(' there');
  await page.waitForTimeout(190);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  check(!kept() && sent.length === before + 1 && sent.at(-1).text === 'See you there', 'what was sent is no draft any more');
  for (const what of ['Corvy is closed', 'only the window is loaded anew']) {
    await restart();
    await open('Jonas');
    await page.waitForTimeout(300);
    check((await page.locator('#msgs .msg').last().innerText()).startsWith('See you there') && !(await field()) && sent.length === before + 1, `${what}: it is still on its way, and stands in the chat, once`);
  }
  server.mood = 'takes';
  server.outs.clear();
  await restart();
}

// The system's own menu has Reload in it wherever there is nothing else.
export async function reloading({ page, check, open }) {
  await open('Jonas');
  await page.evaluate(() => addEventListener('contextmenu', (e) => { window.__system = !e.defaultPrevented; e.preventDefault(); }));
  const system = async (x, y) => {
    await page.evaluate(() => { window.__system = 'nothing'; });
    await page.mouse.click(x, y, { button: 'right' });
    const is = await page.evaluate(() => window.__system);
    await page.evaluate(() => closeMenu());
    return is;
  };
  const on = async (what, dx = 0.5, dy = 0.5) => { const r = await page.locator(what).first().boundingBox(); return system(r.x + r.width * dx, r.y + r.height * dy); };
  const none = () => page.evaluate(() => getSelection().removeAllRanges());
  const places = { 'the chat': ['#msgs', 0.5, 0.004], 'the list': ['.side', 0.5, 0.995], 'the frame of the field': ['.compose', 0.5, 0.97], 'the header': ['#chat header', 0.7], 'a message': ['[id="m-$1"]', 0.02, 0.1] };
  const open_ = [];
  for (const [name, at] of Object.entries(places)) { await none(); const is = await on(...at); if (is !== false) open_.push(`${name} (${is}, ${await page.evaluate(() => String(getSelection()))})`); }
  check(!open_.length, 'the system’s menu, which could load the window anew, comes nowhere by itself' + (open_.length ? ': but on ' + open_ : ''));
  check((await on('#reply')) === true && (await on('#q')) === true, 'where you write it comes, with Paste');
  // Three words of a message.
  const words = await page.evaluate(() => {
    const walk = document.createTreeWalker(document.getElementById('m-$3'), NodeFilter.SHOW_TEXT);
    let text; while ((text = walk.nextNode()) && !text.data.startsWith('Perfect')) ;
    const range = document.createRange();
    range.setStart(text, 9); range.setEnd(text, 28);
    getSelection().removeAllRanges(); getSelection().addRange(range);
    const r = range.getClientRects()[0];
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  });
  const chosen = () => page.evaluate(() => String(getSelection()));
  const had = await chosen();
  check(had && (await on('#msgs', 0.5, 0.004)) === false, 'beside selected words it doesn’t');
  await page.evaluate(([x, y]) => { const r = document.caretRangeFromPoint(x, y); getSelection().selectAllChildren(r.startContainer.parentElement); }, [words.x, words.y]);
  check((await system(words.x, words.y)) === true, 'on them it comes, with Copy');
  await none();
}
