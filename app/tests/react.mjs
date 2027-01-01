// The part of ui-smoke.mjs about reactions: a stand-in for the app's commands
// and what has to hold in the window.
import { join } from 'node:path';

const asked = []; // what `react` was called with
let refuse = null, slow = 0, notices = [];

export async function reactor(cmd, args, group) {
  if (cmd === 'reactions') return { reactions: Object.fromEntries(group.filter((m) => m.reactions).map((m) => [m.id, m.reactions])), failed: notices };
  asked.push(args);
  await new Promise((r) => setTimeout(r, slow));
  if (refuse) throw refuse;
  const m = group.find((x) => x.id === args.messageId);
  const others = (m.reactions || []).filter((r) => r.from !== 'me');
  m.reactions = args.on ? [...others, { emoji: args.emoji, from: 'me' }] : others;
  return m.reactions;
}

export async function reacting({ page, check, out, group, family, open, sent }) {
  const msg = (id) => page.locator(`[id="m-${id}"]`);
  const of = (id) => group.find((m) => m.id === id);
  const bar = page.locator('.menu .emojis');
  const pill = (id) => msg(id).locator('.reacts');
  const text = async (l) => (await l.innerText()).replace(/\s+/g, ' ').trim();
  const shows = (id, t) => page.waitForFunction(([i, x]) => (document.getElementById('m-' + i)?.querySelector('.reacts')?.textContent ?? '') === x, [id, t], { timeout: 3000 }).then(() => true, () => false);
  // What was asked for last. It shows before the call has got here.
  const last = async (want) => {
    const is = () => { const a = asked.at(-1); return !!a && [a.messageId, a.emoji, a.on].join(' ') === want; };
    for (let i = 0; i < 60 && !is(); i++) await page.waitForTimeout(50);
    return is();
  };
  const focused = () => page.evaluate(() => document.activeElement.id || document.activeElement.getAttribute('aria-label') || document.activeElement.textContent);
  const inside = (s) => page.evaluate((x) => { const r = document.querySelector(x).getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight; }, s);
  const shot = (name) => page.screenshot({ path: join(out, name) });

  await open('Jonas');
  await page.locator('.msg').last().hover();
  check((await page.locator('.react').count()) === 0 && (await page.locator('.answer').count()) > 0, 'where a network takes no reactions, there is no button for them');
  await page.keyboard.press('Shift+Meta+e');
  check((await page.locator('.menu').count()) === 0, 'and no key');
  await open('Lea');
  await page.keyboard.press('Shift+Meta+e');
  check((await text(bar)) === '❤️ 1 👍 2 👎 3 😂 4 😮 5 😢 6 +', 'Signal has its own six, in its own order');
  await shot('10-signal.png');
  await page.keyboard.press('Escape');
  await open('Family');

  // With the pointer.
  await msg('$g1').hover();
  await page.waitForTimeout(200);
  const [smiley, reply] = [await msg('$g1').locator('.react .act').boundingBox(), await msg('$g1').locator('.answer .act').boundingBox()];
  check(smiley.y === reply.y && reply.x - smiley.x === 32, 'beside a message there are a smiley and Reply');
  await shot('10-smiley.png');
  await msg('$g1').locator('.react').click();
  check((await text(bar)) === '👍 1 ❤️ 2 😂 3 😮 4 😢 5 🙏 6 +', 'the smiley opens WhatsApp’s six and a plus, each with its key');
  await page.mouse.move(5, 5);
  await page.waitForTimeout(200);
  check((await msg('$g1').locator('.react').evaluate((b) => getComputedStyle(b).opacity)) === '1', 'the smiley stays while they are open');
  const cut = () => page.evaluate(() => [...document.querySelectorAll('.menu, .menu *:not(kbd)')].some((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline'));
  check(!(await cut()), 'nothing in it is cut off');
  await shot('10-bar.png');
  await bar.getByRole('menuitemcheckbox', { name: 'thumbs up' }).click();
  check(await shows('$g1', '👍') && await last('$g1 👍 true') && !(await page.locator('.menu').count()), 'a click gives it, and it stands below the message');
  check((await page.locator('[role=status].sr').textContent()) === 'You reacted with 👍', 'and VoiceOver says so');
  of('$g1').reactions[0].emoji = '👍'; // some networks write it without the sign for colour
  await msg('$g1').hover();
  await msg('$g1').locator('.react').click();
  check((await bar.locator('[aria-checked=true]').getAttribute('aria-label')) === 'thumbs up', 'the bar shows which one is yours');
  await page.keyboard.press('2');
  check(await shows('$g1', '❤️') && await last('$g1 ❤️ true'), 'another one takes its place');
  await msg('$g1').hover();
  await msg('$g1').locator('.react').click();
  await bar.getByRole('menuitemcheckbox', { name: 'red heart' }).click();
  check(await shows('$g1', '') && await last('$g1 ❤️ false') && (await pill('$g1').count()) === 0, 'the same one again takes it back');

  // At once, also while the server takes its time and the chat is read again.
  slow = 700;
  await msg('$g4').hover();
  await msg('$g4').locator('.react').click();
  await page.keyboard.press('3');
  await page.evaluate(() => refreshMessages());
  check((await pill('$g4').innerText()) === '😂', 'your own messages take one too, and it shows before the server has answered');
  await page.keyboard.press('Shift+Meta+e');
  await page.keyboard.press('Escape');
  slow = 0;
  await page.waitForTimeout(800);
  await page.evaluate(() => refreshMessages());
  check(await shows('$g4', '😂'), 'and stays');
  refuse = 'Matrix server not reachable: Connection refused';
  await msg('$g4').hover();
  await msg('$g4').locator('.react').click();
  await page.keyboard.press('1');
  await page.locator('#unsent').waitFor();
  check((await page.locator('#unsent').innerText()) === 'That didn’t work. Try again.' && (await page.locator('#unsent div[title]').getAttribute('title')) === refuse && (await page.locator('#unsent').getAttribute('role')) === 'alert' && await shows('$g4', '😂'), 'one that could not be sent says so, and the old one is back');
  // Also when another chat is open by then.
  slow = 400;
  await msg('$g4').hover();
  await msg('$g4').locator('.react').click();
  await page.keyboard.press('1');
  await open('Jonas');
  await page.locator('#notice .bad').waitFor();
  check((await text(page.locator('#notice'))).startsWith(`${family.title}: Your reaction wasn’t sent.`) && !(await page.locator('#unsent').count()), 'also in another chat by then, with the name of the one it was for');
  await page.locator('#notice button').click();
  // And when the settings are in its place.
  await open('Family');
  await msg('$g4').hover();
  await msg('$g4').locator('.react').click();
  await page.keyboard.press('1');
  await page.keyboard.press('Meta+,');
  await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
  check((await text(page.locator('#notice'))).startsWith(`${family.title}: Your reaction wasn’t sent.`), 'and while the settings are open');
  await page.locator('#notice button').click({ timeout: 1000 }).catch(() => {});
  slow = 0;
  refuse = null;
  await open('Family');

  // With the keyboard alone.
  await page.mouse.move(5, 5);
  await page.locator('#reply').focus();
  await page.keyboard.press('Shift+Meta+e');
  check((await page.locator('.msg.framed').getAttribute('id')) === 'm-$g5' && (await focused()) === 'thumbs up', '⇧⌘E is about the last message from someone else, which has a frame');
  check((await page.locator('.msg.framed').evaluate((b) => getComputedStyle(b).outlineStyle)) === 'solid', 'that can be seen');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  check(await shows('$g5', '😂') && (await focused()) === 'reply' && !(await page.locator('.framed').count()), 'the arrow keys and ↩ pick one, and you can go on writing');
  check(!(await page.locator('#unsent').count()), 'the old error is gone');

  // A key held too long goes on in the field below. It must not send or eat what stands there.
  const before = { sent: sent.length, asked: asked.length };
  await page.fill('#reply', 'Half a sentence');
  await page.keyboard.press('Shift+Meta+e');
  for (const key of ['Enter', 'Enter', 'Enter']) await page.keyboard.down(key);
  await page.keyboard.up('Enter');
  check(await shows('$g5', '👍') && sent.length === before.sent && await last('$g5 👍 true') && asked.length === before.asked + 1 && (await page.inputValue('#reply')) === 'Half a sentence', '↩ held too long picks one and sends nothing');
  await page.locator('#q').focus();
  await page.keyboard.down('Enter');
  await page.locator('#reply').focus();
  await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  check(sent.length === before.sent && (await page.inputValue('#reply')) === 'Half a sentence', 'wherever it was pressed first');
  await page.locator('#reply').focus();
  await pill('$g5').evaluate((p) => p.click());
  for (const key of ['Backspace', 'Backspace', 'Backspace']) await page.keyboard.down(key);
  await page.keyboard.up('Backspace');
  check(await shows('$g5', '') && (await focused()) === 'reply' && (await page.inputValue('#reply')) === 'Half a sentence', 'nor does ⌫ eat the draft');
  await page.fill('#reply', '');

  // The bar belongs to its message: also when the chat is drawn again, and only there.
  await page.keyboard.press('Shift+Meta+e');
  await page.evaluate(() => refreshMessages());
  await page.evaluate(() => drawMessages());
  check((await page.locator('.msg.framed.reacting').getAttribute('id')) === 'm-$g5' && (await bar.count()) === 1, 'the frame stays when the chat is drawn again');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.framed, .reacting').count()), 'and goes with the bar');
  await page.keyboard.press('Shift+Meta+e');
  await page.evaluate(() => openChat(state.chat));
  check(!(await page.locator('.menu').count()), 'another chat closes it');
  for (let i = 0; i < 4; i++) await page.keyboard.press('Meta+ArrowUp');
  await page.keyboard.press('Shift+Meta+e');
  check((await page.locator('.msg.framed').getAttribute('id')) === 'm-$g2', 'after ⌘↑ it is about the message picked with it');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.menu, .msg.quoted').count()), 'Esc closes it');

  // In the menu of a message.
  await msg('$g3').click({ button: 'right' });
  check((await bar.count()) === 1 && (await focused()).startsWith('Reply'), 'a right click has the emojis too, and ↩ there still means Reply');
  check(!(await cut()), 'also there nothing is cut off');
  await shot('10-message-menu.png');
  await page.keyboard.press('ArrowUp');
  check((await focused()) === 'thumbs up', 'the arrow keys reach them');
  await page.keyboard.press('ArrowDown');
  check((await focused()).startsWith('Reply'), 'and go on from there');
  await page.keyboard.press('4');
  check(await shows('$g3', '😮'), 'their keys work');

  // All emojis.
  await msg('$g2').hover();
  await msg('$g2').locator('.react').click();
  await page.keyboard.press('+');
  const cells = page.locator('.picker .grid button');
  check((await cells.count()) > 1800 && (await page.locator('.menu').getAttribute('role')) === 'dialog' && (await focused()) === 'Search emojis', `the plus has all ${await cells.count()} emojis`);
  await page.waitForTimeout(200);
  check(!(await cut()), 'none of them is cut off');
  await shot('10-all.png');
  await page.keyboard.type('herz');
  const found = async (n = 8) => (await cells.allTextContents()).slice(0, n).join(' ');
  check((await found(60)).includes('❤️'), 'they are found in German');
  await page.fill('.picker input', 'party pop');
  check((await found()) === '🎉', 'and in English');
  await shot('10-found.png');
  await page.fill('.picker input', 'qqqq');
  check((await text(page.locator('.picker .every'))) === 'Nothing found', 'or not at all');
  await page.keyboard.press('Enter');
  check((await page.locator('.picker').count()) === 1, 'then ↩ does nothing');
  await page.fill('.picker input', 'fire');
  await page.keyboard.press('ArrowDown');
  check((await cells.first().evaluate((c) => c === document.activeElement)) && (await page.locator('.picker .about span').innerText()) === 'fire', '↓ goes into them, and the name stands below');
  await page.keyboard.press('Enter');
  check(await shows('$g2', '🔥') && await last('$g2 🔥 true'), '↩ takes it');
  await page.locator('#reply').focus();
  await msg('$g2').hover();
  await page.keyboard.press('Shift+Meta+e');
  check((await text(bar)).startsWith('👍 1 ❤️ 2 😂 3 😮 4 😢 5 🙏 6 🔥 7') && (await page.locator('.framed').getAttribute('id')) === 'm-$g2', '⇧⌘E is about the message under the pointer; yours is in the bar, whichever it is');
  await page.keyboard.press('+');
  check((await text(page.locator('.picker .part').first())) === 'Recent' && (await cells.first().innerText()) === '🔥', 'the last ones used come first');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  const third = await page.evaluate(() => { const all = [...document.querySelectorAll('.picker .grid')][1].querySelectorAll('button'); return [...all].indexOf(document.activeElement); });
  check(third === 12, 'the arrow keys go through the rows ' + third);
  await page.keyboard.type('🧡');
  await page.fill('.picker input', '👋🏽');
  await page.keyboard.press('Enter');
  check(await shows('$g2', '👋🏽'), 'any emoji can be typed or pasted, with its skin tone');

  // Many people, and values nobody foresaw.
  const names = Array.from({ length: 60 }, (_, i) => `Neighbour ${i + 1}`);
  of('$g1').reactions = [...names.map((from, i) => ({ from, emoji: ['👍', '👍️', '❤️', '😂', '🎉', '🔥', '🙏'][i % 7] })), { from: 'me', emoji: '😢' }];
  const odd = ['<img src=x onerror=alert(1)>', 'z' + '́'.repeat(3000), '‮gnp.exe', 'a\nb\nc', '👨‍👩‍👧‍👦'.repeat(400), '', ':party-parrot:', '1️⃣'];
  of('$g3').reactions = odd.map((emoji, i) => ({ emoji, from: i ? `Guest ${i}` : 'A name that goes on '.repeat(30) }));
  of('$g4').reactions = odd.map((emoji, i) => ({ emoji, from: `Guest ${i}` }));
  const size = await msg('$g3').boundingBox();
  await page.evaluate(() => refreshMessages());
  await page.waitForFunction(() => document.getElementById('m-$g1').querySelector('.reacts')?.textContent.endsWith('61'));
  check((await pill('$g1').locator('.glyph').first().innerText()) === '👍' && (await pill('$g1').locator('.glyph').count()) === 5, 'below a message stand the most frequent ones and how many there are');
  const strange = await page.evaluate(() => {
    const pills = [...document.querySelectorAll('.reacts')].map((p) => ({ h: p.offsetHeight, w: p.offsetWidth, tags: p.querySelectorAll(':not(.glyph, .n)').length }));
    const m = document.getElementById('msgs');
    return { pills, wide: m.scrollWidth - m.clientWidth, turned: [...document.querySelectorAll('.glyph')].some((g) => /[‮\n]/.test(g.textContent)) };
  });
  check(strange.pills.every((p) => p.h === 22 && p.w < 600 && !p.tags) && strange.wide === 0 && !strange.turned, 'long and strange values stay small, and text');
  check(Math.abs((await msg('$g3').boundingBox()).height - size.height) < 1, 'and move nothing');
  await shot('10-many.png');
  await pill('$g1').click();
  const list = page.locator('.menu[aria-label=Reactions]');
  check((await list.getByRole('menuitem').count()) === 61 && (await text(list.getByRole('menuitem').first())) === '😢 You Take back ⌫', 'a click on them shows who, you first');
  await shot('10-who.png');
  const height = await list.evaluate((l) => [l.offsetHeight, l.scrollHeight > l.clientHeight]);
  check(height[0] <= 360 && height[1] && await inside('.menu'), 'a long list scrolls');
  await page.keyboard.press('ArrowUp');
  check((await focused()).includes('Neighbour 60') && await page.evaluate(() => document.querySelector('.menu').scrollTop > 500), 'with the keyboard too');
  await page.keyboard.press('Enter');
  check((await list.count()) === 1, 'nobody else’s can be taken back');
  await page.keyboard.press('Backspace');
  await page.waitForFunction(() => document.getElementById('m-$g1').querySelector('.reacts')?.textContent.endsWith('60'));
  check(await last('$g1 😢 false'), '⌫ takes yours back');
  check(await page.evaluate(() => [...document.querySelectorAll('.msg:has(.reacts)')].every((b) => b.querySelector('.meta').getBoundingClientRect().bottom + 1.5 < b.querySelector('.reacts').getBoundingClientRect().top)), 'and they, with the edge around them, stay clear of the time');
  check(await page.evaluate(() => { const p = document.getElementById('m-$g4').querySelector('.reacts'), r = p.getBoundingClientRect(), n = p.querySelector('.n').getBoundingClientRect(); return n.right <= r.right && n.width > 0; }), 'the number is there below a short message too');
  await pill('$g3').click();
  check((await list.evaluate((l) => l.offsetWidth)) <= 340 && (await list.locator('img').count()) === 0, 'neither do long names');
  await page.keyboard.press('Escape');

  // Scrolled up.
  const more = Array.from({ length: 30 }, (_, i) => ({ id: `$more${i}`, from: 'Ben Weber', at: new Date(Date.now() - 6e6 + i * 1000).toISOString(), text: 'Bring a chair' }));
  group.push(...more);
  of('$g1').reactions = undefined;
  await open('Jonas');
  await open('Family');
  // As with the wheel, and until the window has noticed: a chat just opened goes
  // to its end once more for every picture that loads.
  await page.waitForFunction(() => { const box = document.getElementById('msgs'); box.dispatchEvent(new Event('wheel')); box.scrollTop = 0; return !state.stick; });
  of('$g1').reactions = [{ emoji: '🎉', from: 'Ben Weber' }];
  notices = [{ id: '$n1', text: '⚠️ Your ❤️ didn’t arrive: not connected' }];
  await page.evaluate(() => refreshMessages());
  check(await shows('$g1', '🎉') && (await page.evaluate(() => document.getElementById('msgs').scrollTop)) === 0, 'further up in a chat a reaction shows too, and nothing moves');
  check((await page.locator('#unsent').innerText()) === 'Your ❤️ wasn’t sent.', 'one that did not arrive says so there');
  await page.evaluate(() => { document.getElementById('unsent').remove(); return refreshMessages(); });
  check((await page.locator('#unsent').count()) === 0, 'once');

  // A message of yours that the network refused, and then it is deleted. What the index
  // leaves out then is checked beside it (sync.rs).
  const why = 'It is too long for this chat.', saysIt = (times) => page.waitForFunction(([w, n]) => document.getElementById('chat').innerText.split(w).length - 1 === n, [why, times], { timeout: 3000 }).then(() => true, () => false);
  const end = () => page.evaluate(() => { const box = document.getElementById('msgs'); box.scrollTop = box.scrollHeight; return refreshMessages(); });
  const top = () => page.waitForFunction(() => { const box = document.getElementById('msgs'); box.dispatchEvent(new Event('wheel')); box.scrollTop = 0; return !state.stick; });
  const mine = { id: '$no', from: 'me', at: new Date(Date.now() - 2000).toISOString(), text: 'Seven is fine' };
  const line = { id: '$why', from: 'WhatsApp', kind: 'notice', at: new Date(Date.now() - 1000).toISOString(), text: `⚠️ Your message was not bridged: the message is too long`, reply_to: { id: '$no', from: 'me', text: mine.text } };
  const refused = () => { group.push(mine, line); notices = [{ id: line.id, text: line.text }]; };
  const deleted = () => { group.splice(group.indexOf(mine), 2, { id: '$no', from: 'me', at: mine.at, deleted: true }); notices = []; };
  refused();
  await page.evaluate(() => refreshMessages());
  check(await saysIt(1) && (await page.locator('#unsent').innerText()) === `⚠️ Your message wasn’t sent. ${why}`, 'nor one that the network refused, while you read further up');
  await end();
  check(await saysIt(1) && (await msg('$why').count()) === 1 && (await page.locator('#unsent').count()) === 0, 'at the end it stands in the chat, and not above the field as well');
  deleted();
  await page.evaluate(() => refreshMessages());
  check(await saysIt(0) && (await msg('$why').count()) === 0 && (await msg('$no').innerText()).startsWith('Message deleted'), 'once that message is deleted, nothing says any more why it didn’t go');
  // The same, and you read further up all the time.
  group.pop();
  Object.assign(line, { id: '$why2' });
  refused();
  await top();
  await page.evaluate(() => refreshMessages());
  check(await saysIt(1), 'further up it is said again for the next one');
  await page.evaluate(() => trouble(state.shown, ...troubles.get(state.shown), words('file-gone')));
  deleted();
  await page.evaluate(() => refreshMessages());
  check(await saysIt(0) && (await page.locator('#unsent').innerText()) === 'The file is gone. Add it again.' && (await page.evaluate(() => document.getElementById('msgs').scrollTop)) === 0, 'and goes there too, and nothing else with it');
  await page.evaluate(() => trouble(state.shown));
  group.pop();

  // A chat that takes only some, and the smallest window.
  family.reactions = { each: 1, only: ['👍', '🔥'] };
  await open('Jonas');
  await open('Family');
  await page.setViewportSize({ width: 760, height: 480 });
  await page.keyboard.press('Shift+Meta+e');
  check((await text(bar)) === '👍 1 +' && await inside('.menu'), 'where a chat takes only some, only those are offered');
  await page.keyboard.press('+');
  check([...new Set(await cells.allTextContents())].sort().join() === ['👍', '🔥'].sort().join(), 'also behind the plus');
  await page.keyboard.press('Escape');
  const others = await page.evaluate(() => {
    const info = state.info, row = (network, only) => { state.info = { ...info, network, reactions: { each: 3, only } }; return often().join(' '); };
    const got = [row('telegram', ['🔥', '👎', '❤', '😱', '🥰', '👏', '🎉']), row('slack', null)];
    state.info = info;
    return got;
  });
  check(others.join('|') === '🔥 👎 ❤ 😱 🥰 👏|👍 ❤️ 😂 😮 😢 🙏', 'a network without its own row has the first of its list, or WhatsApp’s');
  family.reactions = { each: 1, only: null };
  await open('Jonas');
  await open('Family');
  const wide = () => page.evaluate(() => { const m = document.getElementById('msgs'); return m.scrollWidth - m.clientWidth; });
  await page.locator('.msg').last().hover();
  await page.keyboard.press('Shift+Meta+e');
  await page.keyboard.press('+');
  check(await inside('.menu') && (await wide()) === 0, 'in the smallest window everything fits');
  await shot('10-small.png');
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 1280, height: 800 });
  group.splice(group.length - more.length);
  for (const m of group) delete m.reactions;
}
