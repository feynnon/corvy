// What was written and not sent yet outlasts a restart, part of ui-smoke.mjs: a
// stand-in for drafts.rs, and what the window does with it. All made up.

// `kept` is the file; `slow` lets the window wait for it.
const file = { kept: {}, writes: 0, slow: 0 };
export function drafting(cmd, args) {
  if (cmd === 'keep_draft') {
    file.writes++;
    if (args.text.trim()) file.kept[args.chatId] = { text: args.text, reply_to: args.replyTo }; else delete file.kept[args.chatId];
    return null;
  }
  if (cmd !== 'drafts') return undefined;
  // The message as it is now; what the app doesn't find is no answer any more.
  const messages = { $2: { id: '$2', from: 'me', text: 'Sounds good. Thursday 15:00?' } };
  const all = Object.fromEntries(Object.entries(file.kept).map(([chat, d]) => [chat, { text: d.text, reply_to: messages[d.reply_to] || null }]));
  return new Promise((r) => setTimeout(r, file.slow, all));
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
  await until(() => file.kept['!jonas:x'].reply_to === '$2');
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
}
