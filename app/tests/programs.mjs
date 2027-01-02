// Other programs that write in the user's name, part of ui-smoke.mjs: a stand-in for
// programs.rs, and what the window does with it. All made up.
import { join } from 'node:path';

const it = { list: [], sent: [], broken: null, slow: 0, told: [], below: [] };
export const below = () => it.below; // the card below the question, for `status`
const PAGE = 5; // fifty in the app
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
export const areThere = (...all) => { it.list = all; };

export function programming(cmd, args) {
  switch (cmd) {
    case 'programs': return structuredClone(it.list);
    case 'decide': case 'stop_program': return pause(it.slow).then(() => {
      it.told.push([cmd, args.key, args.yes]);
      if (it.broken) throw it.broken;
      const p = it.list.find((p) => p.key === args.key && (cmd === 'decide' ? ['asks', 'no'] : ['yes']).includes(p.may));
      if (!p) return false;
      Object.assign(p, { may: cmd === 'decide' ? (args.yes ? 'yes' : 'no') : 'ended', at: Date.now(), until: null, instead: false });
      return true;
    });
    case 'sent_by_others': {
      const from = args.id ? it.sent.findIndex((one) => one.id === args.id) + 1 : 0;
      return { list: it.sent.slice(from, from + PAGE), more: it.sent.length > from + PAGE };
    }
    default: return undefined;
  }
}

// Before that a click doesn't count, nor right after something has moved.
export const calmDown = (page) => page.evaluate(() => new Promise((done) => {
  let last, since;
  const look = () => {
    const now = [...document.querySelectorAll('.told, .srow')].map((x) => { const { left, top, width } = x.getBoundingClientRect(); return [left, top, width].join(); }).join(' ');
    if (now !== last) [last, since] = [now, performance.now()];
    if (performance.now() - since > 800) done(); else requestAnimationFrame(look);
  };
  look();
}));

export async function programsAsk({ page, check, out, calls }) {
  const card = page.locator('#asks .told'), box = page.getByRole('region', { name: 'Settings' });
  const says = page.locator('#notice');
  const button = (name, where = card) => where.getByRole('button', { name, exact: true });
  const until = async (is) => { for (let i = 0; i < 100 && !(await is()); i++) await page.waitForTimeout(20); return is(); };
  const changes = async (change) => { change(); await page.evaluate(() => window.__heard.programs()); };
  const program = (key, name, may, more = {}) => ({ key, name, may, at: Date.now() - 60e3, until: may === 'asks' ? Date.now() + 600e3 : null, instead: false, ...more });
  const calm = () => calmDown(page);

  await page.locator('#chats .row', { hasText: 'Lea' }).locator('.main').click();
  await page.locator('#chat .title', { hasText: 'Lea Krause' }).waitFor();
  await page.fill('#reply', 'half a sent');
  await page.locator('#reply').focus();
  await page.keyboard.press('Meta+,');
  await box.locator('.srow').first().waitFor();
  check(!(await box.getByText('Other programs').count()), 'as long as no other program asks, the settings say nothing of it');
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();

  // The question.
  await changes(() => { it.list = [program('k1', 'Phone', 'asks')]; });
  await card.waitFor();
  check((await card.innerText()).startsWith('Let “Phone” send messages as you?') && (await page.evaluate(() => document.activeElement.id)) === 'reply' && !(await card.locator('kbd').count()), 'a program that wants to write asks below the list, without a key, and what you write goes on');
  await page.screenshot({ path: join(out, '4-program-asks.png') });
  await button('Allow').click();
  check((await card.count()) === 1 && !it.told.length, 'a click that was meant for what stood there before doesn’t count');
  await page.keyboard.press('Meta+b');
  check(await card.isVisible(), 'it is there without the column too');
  await page.keyboard.press('Meta+b');
  await calm();
  it.slow = 400;
  await button('Allow').click();
  check((await card.count()) === 0 && !it.told.length, 'an answer shows at once');
  check((await until(() => it.told.length === 1)) && it.told[0].join() === 'decide,k1,true' && !(await says.innerText()).includes('Phone'), 'it is about exactly this key, and that it worked needs no words');
  it.slow = 0;
  check((await page.inputValue('#reply')) === 'half a sent', 'what stands in the field stays there');

  // Another one with the same name, and one that asks anew while you answer.
  await changes(() => { it.list.unshift(program('k2', 'Phone', 'asks', { instead: true })); });
  await card.waitFor();
  check((await card.innerText()).includes('You already allowed a “Phone”. This one would replace it.'), 'one that takes the place of another says so');
  await calm();
  it.list[0] = program('k3', 'Phone', 'asks', { instead: true });
  await button('Don’t allow').click();
  check((await until(async () => (await says.innerText()).includes('Your answer came too late. “Phone” has asked again.'))) && (await until(async () => (await card.count()) === 1)) && it.list[0].may === 'asks', 'an answer counts only for the key that was asked about');
  it.broken = 'database or disk is full';
  await calm();
  await button('Don’t allow').click();
  check((await until(async () => (await says.innerText()).includes('Your answer wasn’t saved, so “Phone” still can’t send anything. Your disk is full.'))) && (await until(async () => (await card.count()) === 1)), 'one that can’t be written down is said, and the question is there again');
  it.broken = null;
  // It is moved by what stands below it: a double click there would meet it.
  // The window asks for the status every half minute, so the card comes from there.
  it.below = [{ key: 'space:x', title: 'A space was deleted', means: '', at: new Date().toISOString(), note: 'n1' }];
  await page.evaluate(() => refreshStatus());
  await page.evaluate(() => document.querySelector('#told .btn:last-child').addEventListener('click', () => { state.status.notices = []; renderSide(); }));
  await calm();
  const from = await page.locator('#told .btn').last().boundingBox();
  const at = [from.x + 8, from.y + from.height / 2], decided = it.told.length;
  it.below = [];
  await page.mouse.click(...at);
  await page.waitForTimeout(150);
  const under = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('#asks .btn')?.textContent, at);
  await page.mouse.click(...at);
  await page.waitForTimeout(100);
  check(!!under && it.told.length === decided && (await card.count()) === 1, 'a second click after the card below has gone, and the question stands in its place, doesn’t count: on ' + under);
  await calm();
  const clicks = (...all) => page.evaluate((all) => { for (const [where, detail] of all) document.querySelector(where).dispatchEvent(new MouseEvent('click', { bubbles: true, detail })); }, all);
  await clicks(['#chat .title', 1], ['#asks .btn', 2]);
  check(it.told.length === decided && (await card.count()) === 1, 'nor does the second one of a double click that began somewhere else');
  // What is there is moved without getting another size.
  await page.keyboard.press('Meta+b');
  await calm();
  await page.setViewportSize({ width: 1400, height: 800 });
  await calm();
  it.broken = 'not now';
  await button('Don’t allow').click();
  check(await until(() => it.told.length === decided + 1), 'in a wider window without the column the first click counts');
  await until(async () => (await card.count()) === 1);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.keyboard.press('Meta+b');
  await clicks(['#asks .btn', 1]);
  await calm();
  const early = it.told.length;
  await clicks(['#asks .btn', 2]);
  check(early === decided + 1 && await until(() => it.told.length === decided + 2), 'if the first one on it was too early, the second one counts');
  await until(async () => (await card.count()) === 1);
  await calm();
  await clicks(['#chat .title', 1]);
  await page.evaluate(() => dispatchEvent(new Event('blur')));
  await clicks(['#asks .btn', 2]);
  check(await until(() => it.told.length === decided + 3), 'and so does the second click after one that only brought the window to the front');
  await until(async () => (await card.count()) === 1);
  it.broken = null;
  // A name as long and wide as it may be.
  await changes(() => { it.list[0] = program('k5', 'W'.repeat(40), 'asks'); });
  await page.waitForFunction(() => document.querySelector('#asks')?.textContent.includes('WWW'));
  const fits = await card.evaluate((c) => [c.scrollWidth, c.clientWidth]);
  check(fits[0] <= fits[1], 'the longest name is there as a whole ' + fits);
  await changes(() => { it.list[0].until = Date.now() + 300; it.list[0].name = 'Phone 2'; });
  await page.waitForFunction(() => document.querySelector('#asks')?.textContent.includes('Phone 2'));
  check(await until(async () => (await card.count()) === 0), 'after ten minutes it goes by itself');

  // In the settings.
  const others = box.getByRole('region', { name: 'Other programs' }), row = (key) => others.locator(`[data-id="program.${key}"]`);
  await changes(() => { it.list = [program('k3', 'Watch', 'asks', { until: null }), program('k1', 'Phone', 'yes'), program('k4', 'Tablet', 'no')]; });
  check((await card.count()) === 0, 'a question that is over stands only in the settings');
  await page.keyboard.press('Meta+,');
  await row('k1').waitFor();
  const words = async () => (await others.innerText()).replace(/\s+/g, ' ');
  check(/A program you allow can send in every chat as you, mark chats as read, mute them or take them off your list, open pictures and files, and change settings\. Only you decide this: your agents can’t\. Watch Wants to be allowed\. Asked at .+ Allow Don’t allow Phone Allowed at .+ Stop Tablet You said no at .+ Allow What they sent Every message that another program sent as you\. Show$/.test(await words()), 'there it says what a program may that is allowed, and since when each one is');
  check((await box.locator('.say').innerText()).includes('Your agents can change almost all of this too'), 'and agents can’t change that');
  await page.screenshot({ path: join(out, '4-programs.png') });
  await button('Allow', row('k4')).click();
  check((await button('Stop Tablet', row('k4')).count()) === 1 && (await until(() => it.list[2].may === 'yes')), 'after a no you can still say yes');
  await button('Don’t allow', row('k3')).click();
  check((await until(() => it.list[0].may === 'no')) && !(await says.innerText()).includes('Watch'), 'and a no there says nothing more');
  // A question comes above it in this moment, and the page moves.
  await calm();
  const stop = await button('Stop Phone', row('k1')).boundingBox(), maps = await box.locator('[data-id="maps"] .switch').boundingBox();
  const before = it.told.length, set = calls.filter((c) => c === 'set_setting').length;
  await changes(() => { it.list.unshift(program('k6', 'Another', 'asks', { until: null })); });
  await row('k6').waitFor();
  for (const spot of [stop, maps]) await page.mouse.click(spot.x + spot.width / 2, spot.y + spot.height / 2);
  await page.waitForTimeout(50);
  check(it.told.length === before && calls.filter((c) => c === 'set_setting').length === set, 'what was clicked in the settings in the moment they moved doesn’t count');
  await changes(() => { it.list.shift(); });
  await calm();
  await button('Stop Phone', row('k1')).click();
  check((await row('k1').innerText()).includes('Stopped ') && (await row('k1').getByRole('button').count()) === 0 && (await until(() => it.list[1].may === 'ended')), 'one click stops a program at once');
  // What it hadn't sent yet only you can send now, and its line says so as long as there is some.
  const left = (...by) => page.evaluate((by) => window.__heard.outbox({ payload: { chat_id: '!lea:x', n: (lastHeard.get('!lea:x') || 0) + 1, out: by.map((by, i) => ({ id: `left${i}`, at: Date.now(), text: 'Late', reply_to: null, by, asks: by !== null, failed: 'Not now.' })) } }), by);
  const stands = async () => (await row('k1').innerText()).replace(/\s+/g, ' ');
  const plain = await stands();
  check(/^Phone Stopped at [^.]+\.$/.test(plain), 'if nothing of it waits, that is all it says: ' + plain);
  await left('Watch', null);
  check((await stands()) === plain, 'nor does it say so about what somebody else left there');
  await left('PHONE');
  check((await stands()).endsWith('Some of its messages weren’t sent. Send or delete them in your chats.'), 'if something of it waits, it says where: ' + (await stands()));
  await page.screenshot({ path: join(out, '4-programs-left.png') });
  await left();
  check((await stands()) === plain, 'and no longer once that is sent or deleted');

  // What they sent.
  const sent = (id, minutes, more) => ({ id, at: Date.now() - minutes * 60e3, by: 'Phone', chat_id: '!lea:x', chat: 'Lea', network: 'whatsapp', picture: null, text: `Text ${id}`, message_id: null, is: { state: 'sent' }, ...more });
  it.sent = [
    sent('a', 1, { is: { state: 'asks' } }),
    sent('b', 2, { text: '<b>not bold</b>', message_id: '$1' }),
    sent('c', 3, { emoji: '👍', on: true, text: 'Sounds good' }),
    sent('d', 4, { is: { state: 'failed', why: 'The network didn’t take it.' } }),
    sent('e', 5, { text: null, is: { state: 'gone', unsure: true } }),
    ...Array.from({ length: 4 }, (_, i) => sent(`f${i}`, 10 + i, {})),
    sent('g', 20, { chat: null, chat_id: '!gone:x', text: null }),
  ];
  const lines = others.locator('.went');
  check((await lines.count()) === 0 && !calls.includes('sent_by_others'), 'what they sent is asked for only once you want to see it');
  await button('Show', others).click();
  await lines.first().waitFor();
  const all = (await lines.allInnerTexts()).map((t) => t.replace(/\s+/g, ' ').replace(/ \d+:\d\d( [AP]M)? /, ' · ').replace(/^L /, '').trim());
  check((await lines.count()) === 5 && all[0].startsWith('Lea from Phone') && all[0].endsWith('Waits for you') && all[1].includes('<b>not bold</b>') && all[2].includes('👍 to “Sounds good”') && all[3].endsWith('Not sent') && all[4].endsWith('Taken back, may have arrived') && (await lines.locator('.avatar').count()) === 5, 'it says who sent what where, and what became of it ' + all.join(' / '));
  check(await button('Hide', others).evaluate((b) => b === document.activeElement), 'the keyboard stays on the button');
  await lines.last().evaluate((line) => line.scrollIntoView({ block: 'center' }));
  await page.screenshot({ path: join(out, '4-programs-sent.png') });
  await button('Older ones', others).click();
  await until(async () => (await lines.count()) === 10);
  check((await lines.count()) === 10 && (await button('Older ones', others).count()) === 0 && (await lines.last().isDisabled()), 'older ones come when you ask for them');
  it.sent.unshift(sent('new', 0, {}));
  it.sent[1].is = { state: 'gone' };
  await page.evaluate(() => settingsPage.refresh());
  await until(async () => (await lines.count()) === 11);
  check((await lines.count()) === 11 && (await lines.first().innerText()).includes('Text new') && (await lines.nth(1).innerText()).includes('Taken back') && (await lines.last().innerText()).includes('A chat that is gone'), 'what is new comes on top, and the older ones stay');
  await page.setViewportSize({ width: 760, height: 480 });
  const wide = await box.evaluate((b) => [b.scrollWidth, b.clientWidth]);
  check(wide[0] <= wide[1], 'nothing is cut off in the smallest window ' + wide);
  await page.setViewportSize({ width: 1280, height: 800 });
  await lines.nth(2).click();
  await page.locator('#chat .title', { hasText: 'Lea Krause' }).waitFor();
  check(!(await box.count()), 'a click on one opens its chat');
  await page.fill('#reply', '');
  Object.assign(it, { list: [], sent: [], told: [] });
  await changes(() => {});
  if (await says.locator('.act').count()) await says.locator('.act').click();
}
