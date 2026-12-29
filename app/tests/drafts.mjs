// What was written and not sent yet outlasts a restart, part of ui-smoke.mjs: a
// stand-in for drafts.rs, and what the window does with it. All made up.

// `kept` is the file; `slow` lets the window wait for it; with `full` nothing
// can be written. `sends` answers instead of the server, `goes` has the chats
// where the app is still sending, each with the end of that.
const file = { kept: {}, writes: 0, slow: 0, full: false, sends: null, goes: new Map() };
export function drafting(cmd, args) {
  if (cmd === 'send') return file.sends?.(args);
  if (cmd === 'keep_draft') {
    file.writes++;
    if (file.full) return Promise.reject(new Error('No space left on device'));
    if (args.text.trim()) file.kept[args.chatId] = { text: args.text, reply_to: args.replyTo }; else delete file.kept[args.chatId];
    return null;
  }
  if (cmd !== 'drafts') return undefined;
  // The message as it is now; what the app doesn't find is no answer any more.
  const messages = { $2: { id: '$2', from: 'me', text: 'Sounds good. Thursday 15:00?' } };
  const all = () => Object.fromEntries(Object.entries(file.kept).filter(([chat]) => [null, chat].includes(args.chatId)).map(([chat, d]) => [chat, { text: d.text, reply_to: messages[d.reply_to] || null, goes: file.goes.has(chat) }]));
  if (args.chatId) return Promise.resolve(file.goes.get(args.chatId)).then(all);
  return new Promise((r) => setTimeout(r, file.slow, all()));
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
  await page.waitForFunction(() => !document.getElementById('reply').value);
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
  file.slow = 1500;
  await restart();
  await open('Lea');
  await page.waitForFunction(() => document.getElementById('reply').value === 'Hi');
  await restart();
  await open('Jonas');
  await page.keyboard.type('New');
  await page.waitForTimeout(1700);
  check((await field()) === 'New' && file.kept['!jonas:x'].text === 'New', 'what is written meanwhile counts more than what was there');
  file.slow = 0;
  await page.fill('#reply', '');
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

  // While it goes another message is quoted, and then it didn't go: the app has
  // written down what went, the window writes what stands there now.
  await open('Jonas');
  await page.fill('#reply', 'See you');
  const answer = async (id) => { await page.locator(`[id="m-${id}"]`).hover(); await page.locator(`[id="m-${id}"] .answer`).click(); };
  let fails;
  file.sends = ({ chatId, text, replyTo }) => new Promise((_, no) => { fails = () => { file.kept[chatId] = { text, reply_to: replyTo }; no('The text wasn’t sent'); }; });
  await page.focus('#reply');
  await page.keyboard.press('Enter');
  await until(() => fails);
  await answer('$2');
  await until(() => file.kept['!jonas:x']?.reply_to === '$2');
  fails();
  await page.waitForSelector('#unsent');
  check(await until(() => file.kept['!jonas:x']?.reply_to === '$2') && (await field()) === 'See you', 'what was changed while it was sent is kept too if that fails');

  // Only the window is loaded anew, in the middle of sending. Rust goes on.
  file.sends = () => new Promise(() => {});
  const presses = () => sent.map((s) => s.press), before = sent.length;
  for (const arrives of [false, true]) {
    let over;
    const tried = sent.length;
    await page.focus('#reply');
    await page.keyboard.press('Enter');
    await until(() => sent.length > tried);
    file.goes.set('!jonas:x', new Promise((r) => { over = r; }));
    await restart();
    await open('Jonas');
    const button = () => page.locator('.compose [type=submit] span').innerText();
    await page.locator('.compose [type=submit]').click();
    check((await field()) === 'See you' && (await button()) === 'Sending…' && (await page.locator('#reply').isDisabled()) && sent.length === tried + 1, 'loaded anew while it sends, the window says so and sends nothing');
    if (arrives) delete file.kept['!jonas:x'];
    file.goes.clear();
    over();
    await page.waitForSelector('#reply:enabled');
    check((await field()) === (arrives ? '' : 'See you') && !!(await quote()) === !arrives && (await button()) === 'Send', arrives ? 'once it arrived it is gone from the field' : 'if it didn’t go, it stands there again');
  }
  check(new Set(presses()).size === sent.length && sent.length === before + 2, 'each ↩ has a number of its own');
  file.sends = null;
  await open('Lea');
  await page.fill('#reply', '');
  await until(() => !kept());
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
  await page.evaluate(() => { $('reply').disabled = true; });
  const locked = await on('#reply');
  if (locked !== false) open_.push(`the field while it sends (${locked})`);
  await page.evaluate(() => { $('reply').disabled = false; });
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
