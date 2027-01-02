// The part of ui-smoke.mjs about how far what you wrote got (app/ui/ticks.js): sent,
// delivered, read, who has read it, and that nothing moves for it. All made up.
import { join } from 'node:path';

let people = [], slow = 0, refuses = null;
const asked = [], got = new Map();
/** What a chat that is scrolled up hears of its messages. */
export const howFar = (chat) => got.get(chat) || {};
export function reads(cmd, args) {
  if (cmd !== 'read_by') return undefined;
  asked.push(args);
  return new Promise((done, no) => setTimeout(() => (refuses ? no(refuses) : done(structuredClone(people))), slow));
}

export async function ticking({ page, check, out, answers, chats, open }) {
  const MIN = 60e3, lea = chats.find((c) => c.title.startsWith('Lea')), family = chats.find((c) => c.title.includes('Family'));
  const was = [lea, family].map((c) => [c, { ...c }]);
  const mine = (id, min, text, far, more = {}) => ({ id, from: 'me', at: new Date(Date.now() - min * MIN).toISOString(), ts: Date.now() - min * MIN, text, ...(far ? { got: far } : {}), ...more });
  const theirs = (id, min, from, text, more = {}) => ({ id, from, at: new Date(Date.now() - min * MIN).toISOString(), ts: Date.now() - min * MIN, text, ...more });
  const picture = (name) => ({ kind: 'image', attachment: { name, type: 'image/png', w: 900, h: 600 } });
  const shows = (c, all, more = {}) => {
    const last = all.at(-1);
    Object.assign(c, { unread: 0, ts: last.ts, last_activity: last.at, last_message: { from: last.from, at: last.at, text: last.text || 'Photo', ...(last.kind ? { kind: last.kind } : {}), ...(last.got ? { got: last.got } : {}) } });
    got.set(c.chat_id, Object.fromEntries(all.filter((m) => m.got).map((m) => [m.id, { got: m.got, readers: m.readers }])));
    answers.set(c.chat_id, () => ({ chat: { ...c, member_count: 2, ...more }, messages: structuredClone(all), more_before: false }));
  };
  const sign = (id) => page.evaluate((x) => { const t = document.querySelector(`[id="m-${x}"] .ticks`) || document.getElementById('m-' + x)?.closest('.msg').querySelector('.ticks'); return t ? [t.querySelector('.kind')?.dataset.kind || '', t.ariaLabel || '', t.querySelector('.n')?.textContent ?? '-'].join() : 'none'; }, id);
  const row = (name) => page.locator('#chats .row', { hasText: name });
  const inList = (name) => row(name).locator('.prev').evaluate((p) => [p.querySelector('.ticks .kind')?.dataset.kind || (p.querySelector('.ticks') ? 'room' : 'none'), p.textContent].join());
  const news = () => page.evaluate(async () => { await refreshMessages(); await renderList(); });
  const places = () => page.evaluate(() => JSON.stringify([...document.querySelectorAll('#msgs .msg')].map((b) => [b, b.querySelector('.meta'), ...b.querySelectorAll('.reacts')].map((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map((x) => Math.round(x * 4) / 4); }))));
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const settled = () => page.waitForFunction(() => !glide.isOn());

  // --- with one person -------------------------------------------------------------------------
  lea.ticks = true;
  const all = [theirs('$k1', 40, 'Lea Krause', 'Are you coming on Friday?'), mine('$k2', 38, 'Yes, at seven. I’ll bring bread.', 'read'), mine('$s91', 37, '', 'read', picture('lake.png')),
    mine('$s92', 36, 'That’s where we swim', 'delivered', picture('shore.png')), mine('$k5', 20, 'Start without me', 'delivered'), mine('$k6', 12, 'And the blue bowl, if I find it', 'sent'), mine('$k7', 11, 'This one is from before', null), mine('$k8', 0, 'On my way', 'waiting')];
  shows(lea, all);
  await page.evaluate(() => renderList());
  await open('Jonas');
  await open('Lea');
  await page.waitForFunction(() => [...document.querySelectorAll('#msgs .enlarge img')].filter((i) => i.naturalWidth).length === 2);
  const said = []; for (const m of all.slice(1)) said.push(await sign(m.id));
  check(said.join('|') === 'read,Read,-|read,Read,-|read,Delivered,-|read,Delivered,-|sent,Sent,-|none|,,-', 'each message of yours says how far it got, and nothing if nobody said so: ' + said.join('|'));
  check((await sign('$k1')) === 'none', 'those of others don’t');
  const looks = await page.evaluate(() => ['$k2', '$k5', '$s91'].map((id) => getComputedStyle(document.getElementById('m-' + id).querySelector('.ticks .kind')).color));
  check(new Set(looks).size === 2 && looks[0] === looks[2], 'read has a colour of its own, on a picture too: ' + looks.join(' '));
  check((await inList('Lea')) === 'room,On my way', 'in the list there is room for it in place of “You:” ' + (await inList('Lea')));
  await shot('t1-ticks.png');

  // One after the other, and nothing moves: not the bubble, not its time, and it is the same one.
  await settled();
  const before = await places(), same = () => page.evaluate(() => [window.stays === document.getElementById('m-$k8'), window.line === document.querySelector('#chats .row[data-id="!lea:x"]'), String(getSelection())].join());
  await page.evaluate(() => { window.stays = document.getElementById('m-$k8'); window.line = document.querySelector('#chats .row[data-id="!lea:x"]'); getSelection().selectAllChildren(window.stays.firstChild.nodeType === 3 ? window.stays : window.stays); getSelection().collapseToStart(); getSelection().modify('extend', 'forward', 'word'); });
  const way = [];
  for (const far of ['sent', 'delivered', 'read']) {
    Object.assign(all.at(-1), { got: far });
    shows(lea, all);
    await news();
    way.push([await sign('$k8'), await inList('Lea'), (await places()) === before, await same()].join());
  }
  check(way.join('|') === 'sent,Sent,-,sent,On my way,true,true,true,On|read,Delivered,-,read,On my way,true,true,true,On|read,Read,-,read,On my way,true,true,true,On', 'sent, delivered, read: only the sign changes, in the chat and in the list ' + way.join('|'));
  await page.evaluate(() => getSelection().removeAllRanges());

  // It takes longer than a moment: a clock, and no message is drawn anew for it.
  all.push(mine('$k9', 0, 'Is the oven on?', 'waiting'));
  shows(lea, all);
  await news();
  await settled();
  const at = await places(), none = await sign('$k9');
  await page.waitForFunction(() => document.querySelector('[id="m-$k9"] [data-kind=going]'));
  check(none === ',,-' && (await sign('$k9')) === 'going,On its way,-' && (await inList('Lea')) === 'going,Is the oven on?' && (await places()) === at, 'on its way for longer than a moment it has a clock there');

  // The bridge couldn't send it.
  await page.evaluate(() => { window.stays = document.getElementById('m-$k9'); });
  Object.assign(all.at(-1), { got: 'failed' });
  shows(lea, all);
  await news();
  const under = () => page.evaluate(() => { const b = document.getElementById('m-$k9'), next = b.nextElementSibling; return [b === window.stays, next?.matches('.unsent.bad') ? next.textContent : next?.querySelector('.text')?.textContent || ''].join(); });
  check((await sign('$k9')) === 'failed,Not sent,-' && (await inList('Lea')) === 'none,Not sent: Is the oven on?' && (await under()) === 'true,Not sent.', 'not sent is said at once, in words in the list and below it ' + [await inList('Lea'), await under()].join('|'));
  await shot('t2-not-sent.png');
  // Where the bridge writes why, that is enough.
  shows(lea, [...all, theirs('$k10', 0, 'Signal bridge bot', '⚠️ Your message was not bridged: message too long', { kind: 'notice', reply_to: { id: '$k9', from: 'me', text: 'Is the oven on?' } })]);
  await news();
  check((await page.locator('#msgs .unsent').count()) === 0 && (await sign('$k9')) === 'failed,Not sent,-' && (await page.locator('#msgs').innerText()).includes('It is too long for this chat.'), 'it isn’t said twice where the bridge writes why ' + (await under()));
  shows(lea, all);
  await news();

  // While you read further up it goes on too.
  const long = [...Array.from({ length: 40 }, (_, i) => mine(`$l${i}`, 200 - i, `Line ${i + 1}`, 'delivered')), ...all];
  shows(lea, long);
  await open('Jonas');
  await open('Lea');
  await page.mouse.move(800, 400);
  await page.mouse.wheel(0, -900);
  await page.waitForFunction(() => !state.stick);
  const up = await page.evaluate(() => $('msgs').scrollTop);
  for (const m of long) if (m.got === 'delivered') m.got = 'read';
  shows(lea, long);
  await news();
  await page.waitForFunction(() => document.querySelector('[id="m-$l20"] .ticks').ariaLabel === 'Read');
  check((await page.evaluate(() => $('msgs').scrollTop)) === up, 'a chat that is scrolled up hears of it as well, and stays where it is');

  // Pictures shared together: as far as the last of them.
  const shared = ['read', 'delivered', 'read'].map((far, i) => mine(`$s${95 + i}`, 5, '', far, { ...picture(`a${i}.png`), ts: Date.now() - 5 * MIN + i }));
  shows(lea, shared);
  await open('Jonas');
  await open('Lea');
  check((await page.locator('#msgs .msg').count()) === 1 && (await sign('$s95')) === 'read,Delivered,-', 'pictures shared together have one sign, for the one that got least far ' + (await sign('$s95')));

  // A network that says nothing of the kind: no room for it, and "You:" as ever.
  lea.ticks = false;
  shows(lea, [mine('$n1', 3, 'The draft is in the folder')]);
  await page.evaluate(() => renderList());
  await open('Jonas');
  await open('Lea');
  check((await sign('$n1')) === 'none' && (await inList('Lea')) === 'none,You: The draft is in the folder', 'where a network says nothing of it there is no room either, and the list says “You:”');
  const sends = (more) => page.evaluate((more) => { setGoing('!lea:x', [{ id: 'slow-1', at: Date.now(), text: 'A moment', to: null, since: performance.now() - 3000, ...more }]); redrawSent('!lea:x'); const b = document.getElementById('m-out-slow-1'), t = b.querySelector('.meta'); return [t.matches('.going') ? t.ariaLabel : '', b.querySelector('.ticks')?.ariaLabel, document.querySelector('.unsent')?.textContent.split('.')[0]].join(); }, more);
  const clock = await sends({}), refused = await sends({ failed: 'No.' });
  check(clock === 'On its way,,' && refused === ',Not sent,Not sent', 'what is on its way there has its clock in the place of the time, and what wasn’t sent the same sign as everywhere ' + [clock, refused].join('|'));
  await page.evaluate(() => { going.clear(); lastSent.clear(); redrawSent('!lea:x'); });

  // --- in a group ------------------------------------------------------------------------------
  family.ticks = true;
  const count = (n) => ({ member_count: n, members: ['Paula Weber', 'Ben Weber'] });
  const group = [theirs('$q1', 30, 'Paula Weber', 'Who has the key?'), mine('$q2', 29, 'I have it', 'read', { readers: 4 }), theirs('$q3', 25, 'Ben Weber', 'Then I’ll pack the car'), mine('$q4', 20, 'We meet at nine', 'read', { readers: 2 }), mine('$q5', 1, 'Parking is behind the house', 'sent')];
  shows(family, group, count(5));
  await page.evaluate(() => renderList());
  await open('Family');
  const ours = []; for (const m of group) ours.push(await sign(m.id));
  check(ours.join('|') === 'none|read,Read by 4,4|none|read,Read by 2,2|sent,Sent,', 'in a group a number says how many have read it ' + ours.join('|'));
  check((await inList('Family')) === 'sent,Parking is behind the house', 'in the list the tick is enough');
  await settled();
  const here = await places();
  await shot('t3-group.png');
  Object.assign(group[4], { got: 'read', readers: 1 });
  shows(family, group, count(5));
  await news();
  check((await sign('$q5')) === 'read,Read by 1,1' && (await places()) === here, 'there is room for the number before anybody has read it');

  // Who: at once a card with room for them, then their names.
  const tick = (id) => page.locator(`[id="m-${id}"] .ticks`), card = page.locator('.menu .readby');
  const box = () => page.locator('.menu').evaluate((m) => { const r = m.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round).join(); });
  const filled = (n) => page.waitForFunction((x) => document.querySelectorAll('.readby .person').length === x, n, { timeout: 3000 }).then(() => true, () => false);
  [people, slow] = [[{ name: 'Lea <b>Krause</b>' }, { name: 'Paula Weber', picture: 'mxc://x/2' }], 200];
  await tick('$q4').click();
  const empty = [await card.innerText(), await box()];
  check(empty[0].trim() === 'Read by' && (await filled(2)) && (await box()) === empty[1], 'a click says who has read it; the card is there before the names are, and doesn’t move for them');
  check((await card.locator('.name').allInnerTexts()).join() === 'Lea <b>Krause</b>,Paula Weber' && !(await card.locator('b').count()) && JSON.stringify(asked.at(-1)) === JSON.stringify({ chatId: family.chat_id, messageId: '$q4' }), 'names are text');
  await shot('t3-read-by.png');
  // Another one has read it meanwhile: the card stays, and a second click closes it.
  Object.assign(group[3], { readers: 3 });
  shows(family, group, count(5));
  await news();
  check((await sign('$q4')) === 'read,Read by 3,3' && (await card.count()) === 1, 'it stays open while somebody else reads the message');
  await tick('$q4').click();
  check(!(await card.count()), 'a second click closes it');
  const aloud = (b) => { for (const what of ['mousedown', 'mouseup', 'click']) b.dispatchEvent(new MouseEvent(what, { bubbles: true, cancelable: true })); };
  await tick('$q4').evaluate(aloud);
  check((await card.count()) === 1, 'VoiceOver, which presses and clicks at once, opens it too');
  await tick('$q4').evaluate(aloud);
  check(!(await card.count()), 'and closes it');
  await tick('$q4').focus();
  await page.keyboard.press('Enter');
  check((await page.evaluate(() => [document.activeElement.matches('.people:focus-visible'), getComputedStyle(document.activeElement).outlineStyle].join())) === 'true,none', 'the keyboard is in it, without a second frame in the card');
  await page.keyboard.press('Escape');
  // On a picture and in a poll it is a button as well, as large to hit, and has the hand.
  const poll = { question: 'Who drives?', most: 1, voters: 0, answers: [{ id: '1', text: 'Me', votes: 0, by: [] }, { id: '2', text: 'Not me', votes: 0, by: [] }] };
  shows(family, [mine('$s93', 9, '', 'read', { ...picture('lake.png'), attachment: { name: 'lake.png', type: 'image/png', w: 900, h: 420 }, readers: 3 }), mine('$q6', 8, '', 'read', { kind: 'poll', poll, readers: 12 })], count(40));
  await news();
  await settled();
  await shot('t4-picture-poll.png');
  const sizes = []; for (const id of ['$s93', '$q6']) { const b = await tick(id).boundingBox(); await tick(id).click(); sizes.push([b.height >= 24, (await card.count()) === 1, await sign(id)].join()); await page.keyboard.press('Escape'); }
  check(sizes.join('|') === 'true,true,read,Read by 3,3|true,true,read,Read by 12,12', 'on a picture and in a poll the number can be clicked too ' + sizes.join('|'));
  shows(family, group, count(5));
  await news();
  // At the very end of the chat it stands above the message, not on it.
  [people, slow] = [Array.from({ length: 90 }, (_, i) => ({ name: `Member ${i + 1}` })), 0];
  Object.assign(group[4], { readers: 90 });
  shows(family, group, count(200));
  await news();
  await tick('$q5').click();
  check((await filled(60)) && (await page.evaluate(() => { const c = document.querySelector('.menu').getBoundingClientRect(), t = document.querySelector('[id="m-$q5"] .ticks').getBoundingClientRect(); return c.top >= 8 && (c.bottom <= t.top || c.top >= t.bottom) && c.bottom <= innerHeight - 8; })), 'of very many the first ones, and it never covers the message');
  await card.locator('.people').evaluate((p) => { p.scrollTop = p.scrollHeight; });
  check(await filled(90), 'more of them when you scroll');
  await page.keyboard.press('Escape');
  refuses = 'this chat is locked';
  await tick('$q5').click();
  await page.waitForFunction(() => document.querySelector('.readby .people')?.textContent === 'That didn’t work. Try again.');
  check(true, 'if it can’t be read, the card says so');
  refuses = null;
  await page.keyboard.press('Escape');

  for (const [c, old] of was) { for (const k of Object.keys(c)) delete c[k]; Object.assign(c, old); answers.delete(c.chat_id); got.delete(c.chat_id); }
  await page.evaluate(() => renderList());
  await open('Jonas');
}
