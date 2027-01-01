// The part of ui-smoke.mjs about what a group is about and who is in it: the card shows at once,
// the people a moment later and nothing moves, a long description is cut off, and of a large
// group only some people are drawn until you scroll.
import { join } from 'node:path';

let now = null, slow = 0, asked = 0, info = null;
/** What is known about the chat these tests are about, without its messages. */
export const known = (id) => (info?.chat_id === id ? info : undefined);
export function groups(cmd) {
  if (cmd !== 'group') return undefined;
  asked++;
  return new Promise((done, no) => setTimeout(() => (now ? done(structuredClone(now)) : no('This chat is gone')), slow));
}

export async function grouping({ page, check, out, answers, family, open }) {
  const person = (name, admin = false) => ({ name, admin, picture: name === 'Ben Weber' ? 'mxc://x/ben' : null });
  const group = (topic, ...others) => ({ topic, member_count: others.length + 1, people: [person('me', true), ...others] });
  const show = async (g) => {
    now = g;
    info = { ...family, unread: 0, topic: g.topic, member_count: g.member_count, members: g.people.slice(1, 51).map((p) => p.name) };
    answers.set(family.chat_id, () => ({ chat: info, messages: [], more_before: false }));
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((n) => $('sub')?.textContent === (n > 1 ? `${n} people` : ''), g.member_count);
  };
  const card = page.locator('.groupinfo'), sub = page.locator('#sub');
  const filled = (n) => page.waitForFunction((x) => document.querySelectorAll('.groupinfo .person').length === x, n, { timeout: 3000 }).then(() => true, () => false);
  const at = () => card.evaluate((c) => [c.parentElement.offsetTop, c.offsetHeight, c.querySelector('.people').offsetTop].join());
  const gone = async () => { await page.keyboard.press('Escape'); await card.waitFor({ state: 'detached' }); };

  const long = 'We meet every Sunday at one.\nWhat to bring: https://example.com/list\n<b>Dogs</b> are welcome, in the garden too.\nIf you can’t come, say so by Friday.\nThe key is at the neighbours’.\nIn winter we start at twelve.';
  await show(group(long, person('Ben Weber', true), person('Mira Sommer'), person('Paula Weber'), person('Tom <i>Berger</i>'), person('+1 202 555 0103')));
  slow = 300;
  await sub.click();
  const first = await card.evaluate((c) => [c.querySelector('.how').textContent, c.querySelector('.words').textContent.startsWith('We meet'), c.querySelectorAll('.person').length].join());
  const before = await at();
  check(first === 'Group · 6 people,true,0', 'a click on the people says at once what the group is about: ' + first);
  check((await filled(6)) && (await at()) === before, `then who is in it, and nothing moves for that: ${before}, ${await at()}`);
  slow = 0;
  check((await card.locator('.person .name').allInnerTexts()).join() === 'You,Ben Weber,Mira Sommer,Paula Weber,Tom <i>Berger</i>,+1 202 555 0103', 'you first, then who runs it, then the others');
  check((await card.locator('.person:has(.tag)').count()) === 2 && (await card.locator('.person').nth(1).locator('.tag').innerText()) === 'Admin', 'whoever runs it has that beside the name');
  check((await card.locator('b, i').count()) === 0 && (await card.locator('.words a').count()) === 1, 'what somebody wrote about it is text, with its links');
  await page.screenshot({ path: join(out, 'r1-group.png') });
  const cut = await card.locator('.words').evaluate((w) => w.scrollHeight > w.clientHeight);
  await card.getByRole('button', { name: 'Read more' }).click();
  check(cut && (await card.locator('.words').evaluate((w) => w.scrollHeight <= w.clientHeight)) && !(await card.locator('.rest').count()), '“Read more” shows the rest of a long one');
  await sub.click();
  check(!(await card.count()), 'a second click on the people closes it');

  // With the keyboard, and from the menu.
  await page.keyboard.press('Meta+i');
  check(await filled(6), '⌘I opens it as well');
  await gone();
  await page.locator('#more').click();
  const line = (await page.locator('.menu [role=menuitem]').first().innerText()).replace(/\s+/g, ' ').trim();
  check(line === 'Group info 6 people ⌘I', 'and the chat’s menu, where its key stands: ' + line);
  await page.getByRole('menuitem', { name: 'Group info' }).click();
  check(await filled(6), 'from there it opens too');
  await gone();

  // Short, without a description, and a large one.
  await show(group('Chess'));
  check((await sub.innerText()) === '', 'nobody else in it: nothing to say');
  await show(group('Chess, every Tuesday.', person('Ben Weber')));
  await sub.click();
  await filled(2);
  check(!(await card.getByRole('button', { name: 'Read more' }).isVisible()), 'a short description has no more to read');
  await gone();
  await show(group(null, ...Array.from({ length: 499 }, (_, i) => person(`Member ${i + 1}`))));
  await sub.click();
  check((await filled(60)) && (await card.locator('.about').evaluate((a) => a.offsetHeight)) === 0, 'a large group without a description: some people first');
  const edge = await card.evaluate((c) => { const r = c.parentElement.getBoundingClientRect(); return r.top >= 8 && r.bottom <= innerHeight - 8; });
  await card.evaluate((c) => { c.scrollTop = c.scrollHeight; });
  check((await filled(120)) && edge, 'more of them when you scroll, and it stays inside the window');
  await gone();

  // A chat that isn't open has no count yet; one that is gone says so.
  asked = 0;
  await open('Jonas');
  await page.keyboard.press('Meta+i');
  check(!asked && !(await card.count()), 'a chat with one person has no such card');
  await page.locator('#chats .row', { hasText: 'Family' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Group info' }).click();
  check((await filled(60)) && (await card.locator('.how').innerText()) === 'Group · 500 people', 'a right click in the list opens it for any group');
  await gone();
  now = null;
  await page.locator('#chats .row', { hasText: 'Family' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Group info' }).click();
  await page.waitForFunction(() => document.querySelector('.groupinfo .people')?.textContent === 'That didn’t work. Try again.');
  check(true, 'if it can’t be read, the card says so');
  await gone();
  answers.delete(family.chat_id);
  info = null;
}
