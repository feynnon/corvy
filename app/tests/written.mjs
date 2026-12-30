// The part of ui-smoke.mjs about what is written in pictures: a sign on the picture
// says so, a click shows it and takes it away again.
import { join } from 'node:path';

/** A made-up screenshot of a phone: much higher than wide. */
export const tallOne = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 590 1278" width="590" height="1278"><rect width="590" height="1278" fill="#f4f1ea"/><rect x="48" y="280" width="494" height="300" rx="28" fill="#fff"/><g font-family="Helvetica" fill="#22252f"><text x="48" y="180" font-size="46" font-weight="700">Your parcel is here</text><text x="84" y="450" font-size="84">4 7 1 1</text></g></svg>';

const signOf = (b) => b.locator('.textsign');
const textOf = (b) => b.locator('.written .read');

const copying = (page) => page.evaluate(() => { window.copied = []; Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { window.copied.push(t); } } }); });

/** The picture with the words "from the shop" below it, in the chat with Jonas. */
export async function reading({ page, check, note }) {
  const frame = await note.evaluate((b) => { const r = b.getBoundingClientRect(), p = b.querySelector('.pic').getBoundingClientRect(); return [p.left - r.left, p.top - r.top, r.right - p.right].map(Math.round).join(); });
  check(frame === '4,4,4', 'a picture fills its bubble but for 4 at the edges ' + frame);
  const [sign, text] = [signOf(note), textOf(note)];
  check(!(await note.innerText()).includes('Your parcel') && (await note.getByText('from the shop').isVisible()), 'what is written in a picture waits, what someone wrote about it shows');
  const corner = await note.evaluate((b) => { const p = b.querySelector('.pic').getBoundingClientRect(), s = b.querySelector('.textsign').getBoundingClientRect(); return [p.right - s.right, p.bottom - s.bottom, s.width, s.height].map(Math.round).join(); });
  check(corner === '4,4,28,28' && (await sign.getAttribute('aria-label')) === 'Text in the picture' && (await sign.getAttribute('aria-expanded')) === 'false' && (await page.locator('#m-\\$pic .textsign').count()) === 0, 'a sign in the corner of the picture says that there is some, and only there ' + corner);

  // Right after the click, before anything else is drawn.
  const flip = () => note.evaluate((b) => {
    const at = () => { const p = b.querySelector('.pic').getBoundingClientRect(); return [p.left, p.top].map(Math.round).join(); };
    const all = () => [$('msgs').scrollHeight, b.offsetHeight].join();
    const was = [at(), all()];
    b.querySelector('.textsign').click();
    const [read, words] = [b.querySelector('.written'), [...b.children].find((x) => x.textContent === 'from the shop')];
    return { shows: read.offsetHeight > 0, stays: at() === was[0], was: was[1], is: all(), between: read.offsetTop > b.querySelector('.holds').offsetTop && read.offsetTop < words.offsetTop };
  });
  await note.evaluate((b) => b.scrollIntoView({ block: 'start' }));
  const on = await flip();
  check(on.shows && on.stays && on.between && (await sign.getAttribute('aria-expanded')) === 'true', 'a click shows it at once, between the picture and what someone wrote, and the picture stays where it is');
  check((await textOf(note).innerText()).includes('Line 9') && (await note.locator('.head').innerText()) === 'Text in the picture', 'all of it, and it says what it is');
  const off = await flip();
  check(!off.shows && off.stays && off.is === on.was, 'another click takes it away, and everything is as before');

  await sign.focus();
  await page.keyboard.press('Space');
  check((await text.isVisible()) && (await sign.evaluate((s) => s === document.activeElement)), 'the space bar does the same, and the keyboard stays there');
  await page.evaluate(() => refreshMessages().then(drawMessages));
  check(await text.isVisible(), 'it stays when the chat is drawn anew');

  await copying(page);
  const copy = note.getByRole('button', { name: 'Copy text' });
  check((await note.locator('.written .act').count()) === 1 && (await copy.locator('[data-kind=copy]').count()) === 1, 'the button to copy it is a sign, with its name for VoiceOver');
  await note.locator('.written .act').click();
  check((await page.evaluate(() => window.copied[0])).startsWith('Your parcel') && (await note.locator('.written [data-kind=copied]').count()) === 1, 'it copies the text, and is a tick');
  await note.locator('.written .act').click();
  check(await page.waitForFunction(() => document.querySelector('[id="m-$note"] .written [data-kind=copy]'), null, { timeout: 4000 }).then(() => true, () => false), 'for a moment, after a second click too');

  // A word in it can be selected and has the system's own menu.
  const chosen = await text.evaluate((t) => {
    getSelection().setBaseAndExtent(t.firstChild, 5, t.firstChild, 11);
    const r = getSelection().getRangeAt(0).getBoundingClientRect(), at = { bubbles: true, cancelable: true, clientX: r.left + 4, clientY: r.top + 4 };
    t.dispatchEvent(new PointerEvent('pointerdown', at));
    return [String(getSelection()), t.dispatchEvent(new MouseEvent('contextmenu', at))].join();
  });
  check(chosen === 'parcel,true', 'words in it can be selected, with the menu of the system on them ' + chosen);
  await page.evaluate(() => getSelection().removeAllRanges());
  await sign.click();

  await note.click({ button: 'right', position: { x: 60, y: 60 } });
  const lines = await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts();
  await page.getByRole('menuitem', { name: 'Copy text in picture' }).click();
  check(lines.join() === 'Reply,Copy text,Copy text in picture,Save' && (await page.evaluate(() => window.copied.at(-1))).startsWith('Your parcel') && !(await text.isVisible()), 'a right click copies it without showing it, beside what someone wrote ' + lines);
}

export async function written({ page, check, out, answers, family, open, find }) {
  const start = new Date(Date.now() - 36e5).setMilliseconds(0);
  const at = (s, more) => ({ at: new Date(start + s * 1000).toISOString(), ts: start + s * 1000, ...more });
  const words = (id, s, text, more) => ({ id, from: 'Paula Weber', text, ...at(s, more) });
  const photo = (id, s, picture_text, more) => ({ id, from: 'Paula Weber', kind: 'image', attachment: { name: 'IMG.jpg', type: 'image/jpeg' }, ...(picture_text && { picture_text }), ...at(s, more) });
  const tall = (s, more) => photo('$tall', s, 'Your parcel is here\n4711', { from: 'me', attachment: { name: 'parcel.png', type: 'image/png', w: 590, h: 1278 }, ...more });
  const talk = (n, from) => Array.from({ length: n }, (_, i) => words('$w' + (from + i), from + i, 'And then we went on, number ' + i, { from: i % 2 ? 'me' : 'Paula Weber' }));
  let messages = [], older = [];
  answers.set(family.chat_id, ({ before }) => ({ chat: { ...family, unread: 0, members: ['Paula Weber'] }, messages: before ? older : messages, more_before: !before && older.length > 0 }));
  const show = async (...all) => {
    messages = all.flat();
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
    await page.waitForFunction(() => [...document.querySelectorAll('#msgs img')].every((i) => i.complete));
  };
  const bubble = (id) => page.locator(`[id="m-${id}"]`);
  const sees = () => page.evaluate(() => { const m = $('msgs'), p = document.querySelector('.holds').getBoundingClientRect(); return { left: Math.round(p.left), top: Math.round(p.top), end: Math.round(m.scrollHeight - m.scrollTop - m.clientHeight), stick: state.stick }; });
  const inSight = (e) => e.evaluate((x) => { const r = x.getBoundingClientRect(), m = $('msgs').getBoundingClientRect(); return r.height > 0 && r.top >= m.top && r.bottom <= m.bottom; });

  await copying(page);

  // --- the last message, and a picture less wide than its text

  await show(talk(20, 0), tall(3000, { text: 'For you' }));
  const last = bubble('$tall'), was = await sees();
  await signOf(last).click();
  const is = await sees();
  check(is.left === was.left && is.end <= 1 && is.stick && (await inSight(last.locator('.written'))) && (await last.evaluate((b) => b.offsetWidth)) === 248, `below a small picture of yours it has room, and the picture keeps its place at the side (${was.left}, ${is.left})`);
  await page.evaluate(() => refreshMessages().then(drawMessages));
  check((await sees()).left === was.left, 'also when the chat is drawn anew');
  await page.screenshot({ path: join(out, '13-written.png') });
  await signOf(last).click();
  check(JSON.stringify(await sees()) === JSON.stringify(was), 'closed again, the chat is where it was');

  // --- with messages below it, and a long text

  const long = Array.from({ length: 40 }, (_, i) => `Line ${i + 1} of a long letter`).join('\n');
  await show(talk(20, 0), tall(3000, { picture_text: long }), talk(3, 3100));
  const before = await sees();
  await signOf(last).click();
  const after = await sees(), high = await textOf(last).evaluate((t) => [t.offsetHeight, t.scrollHeight > t.offsetHeight, t.tabIndex].join());
  check(after.left === before.left && (await inSight(last.locator('.written'))) && (await inSight(signOf(last))) && high === '225,true,0', 'a long text has twelve lines and a half and scrolls, with its picture’s sign still in sight ' + high);
  await textOf(last).evaluate((t) => { t.scrollTop = 200; });
  await page.waitForTimeout(100);
  await page.evaluate(() => drawMessages());
  check((await textOf(last).evaluate((t) => t.scrollTop)) === 200, 'and is still where you were in it when the chat is drawn anew');
  older = talk(5, -100);
  messages = [...messages];
  await page.evaluate(() => { state.more = true; drawMessages(); });
  await page.getByText('Older messages').click();
  await page.waitForFunction(() => document.getElementById('m-$w-100'));
  check(await textOf(last).isVisible(), 'and with older messages');
  older = [];
  await open('Jonas');
  await open('Family');
  check(!(await textOf(last).isVisible()), 'it closes with the chat');

  // --- a picture whose file is missing

  await show(photo('$lost', 0, 'Closed on Monday'));
  await page.locator('[id="m-$lost"] .file').waitFor();
  await signOf(bubble('$lost')).click();
  check((await textOf(bubble('$lost')).innerText()) === 'Closed on Monday', 'the text of a picture that is missing can still be read');
  const apart = await bubble('$lost').evaluate((b) => { const [f, s, t] = ['.file', '.textsign', '.written'].map((x) => b.querySelector(x).getBoundingClientRect()); return [t.top - f.bottom, s.left - f.right].map(Math.round).join(); });
  check(apart === '8,12', 'with the sign beside its name and some room between the two ' + apart);

  // --- an album

  const menuCard = 'Today\nPumpkin soup 6.50', ferry = 'Ferry to the island\nLast one back 17:40';
  const tiles = page.locator('#msgs .tile'), signs = page.locator('#msgs .tiles .textsign');
  const corners = () => page.evaluate(() => [...document.querySelectorAll('#msgs .textsign')].map((s) => { const a = s.getBoundingClientRect(), t = s.previousSibling.getBoundingClientRect(); return [t.right - a.right, t.bottom - a.bottom].map(Math.round).join(' '); }).join());
  for (const n of [2, 3, 4]) {
    await show(Array.from({ length: n }, (_, i) => photo('$s' + (i + 1), i, menuCard)));
    const all = await corners();
    check(all === Array(n).fill('4 4').join() && (await tiles.count()) === n, `of ${n} pictures each has the sign in its own corner ${all}`);
  }
  await show(photo('$s1', 0, null, { text: 'Lunch at the lake' }), photo('$s2', 1, menuCard), photo('$s3', 2), photo('$s4', 3, ferry));
  check((await signs.count()) === 2 && (await signs.evaluateAll((all) => all.map((s) => s.ariaLabel).join())) === 'Text in photo 2,Text in photo 4', 'in an album only the pictures with text have it, and it says which one it is');
  const square = await page.locator('.album .tiles').boundingBox();
  await signs.nth(1).click();
  await signs.nth(0).click();
  check((await page.locator('.album .written:visible').evaluateAll((all) => all.map((t) => t.innerText.split('\n')[0]).join())) === 'Text in photo 2,Text in photo 4' && (await page.locator('.album .written + .words').innerText()) === 'Lunch at the lake', 'their texts stand below, in the order of the pictures, then what was said about them');
  const now = await page.locator('.album .tiles').boundingBox();
  check(now.width === square.width && now.x === square.x, 'the album keeps its size');
  await page.screenshot({ path: join(out, '13-written-album.png') });
  await signs.nth(0).click();
  check((await page.locator('.album .written:visible').count()) === 1, 'each closes on its own');
  await tiles.nth(3).click({ button: 'right' });
  check((await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts()).join() === 'Reply,Copy text in picture,Save' && (await page.locator('.menu [data-key="⌘C"]').innerText()).includes('Copy text in picture'), 'a right click on one of them copies its text');
  await page.keyboard.press('Meta+c');
  check((await page.evaluate(() => window.copied.at(-1))) === ferry, 'with ⌘C, if nobody wrote anything about it');

  // --- found by the search

  const seven = [photo('$s1', 0, null, { text: 'Our trip' }), photo('$s2', 1, menuCard), ...[3, 4, 5].map((n) => photo('$s' + n, n - 1, n === 4 && menuCard)), photo('$s6', 5, ferry), photo('$s7', 6)];
  const search = async (id, text, more = { in_picture: true }) => {
    find([{ chat_id: family.chat_id, message_id: id, chat: 'Family', network: 'whatsapp', from: 'Paula Weber', at: new Date(start).toISOString(), text, ...more }]);
    await page.fill('#q', 'found');
    await page.evaluate(() => document.querySelector('.found')?.classList.remove('found'));
    await page.locator('.row .hit').click();
    await page.locator('.found').waitFor();
    await page.fill('#q', '');
    await page.locator('.row .hit').waitFor({ state: 'detached' });
    find(null);
  };
  messages = [tall(-3000, { picture_text: long.replace('Line 30', 'The Thursday') }), ...talk(30, -2000)];
  await search('$tall', 'Line 29 of a long letter The «Thursday» of a');
  check((await inSight(last.locator('.written mark'))) && (await last.locator('.written mark').allInnerTexts()).join() === 'Thursday' && (await signOf(last).getAttribute('aria-expanded')) === 'true', 'found by a word in the picture, its text is open and the word is marked in sight');
  const scrolled = () => textOf(last).evaluate((t) => t.scrollTop), there = await scrolled();
  await last.locator('.pic').click();
  await page.keyboard.press('Meta+t');
  const big = page.locator('.viewer .on .written');
  check(await big.locator('mark').evaluate((x) => { const like = x.parentElement.appendChild(el('i', { style: { background: 'var(--hit)' } })), [is, be] = [x, like].map((e) => getComputedStyle(e).backgroundColor); like.remove(); return is === be; }), 'it is marked below the large picture too');
  await big.locator('.read').evaluate((t) => { t.scrollTop = 10; });
  await page.waitForTimeout(100);
  await page.keyboard.press('Escape');
  await page.evaluate(() => drawMessages());
  check(there > 100 && (await scrolled()) === there, `how far you scroll there changes nothing in the chat (${there})`);
  await signOf(last).click();
  check(!(await textOf(last).isVisible()), 'and closes like any other');
  await search('$w-2000', 'And «then»', {});
  check((await page.locator('.found').getAttribute('id')) === 'm-$w-2000' && !(await page.locator('.written:visible').count()), 'a hit in what someone wrote opens no picture');
  await open('Jonas');
  messages = seven;
  await search('$s6', 'Last one «back» 17:40');
  check((await page.locator('.album .written:visible .head').innerText()) === 'Text in photo 6' && (await signs.count()) === 1 && !(await tiles.nth(3).locator('+ .textsign').count()), 'that of a picture behind the last one shows too');
  await page.locator('.album .written:visible').getByRole('button', { name: 'Close' }).click();
  check(!(await page.locator('.album .written:visible').count()), 'and has a cross of its own, as there is no sign for it');

  // --- as large as the window

  await tiles.nth(1).click();
  const large = page.locator('.viewer .on img'), below = page.locator('.viewer .on .written');
  await page.waitForFunction(() => document.querySelector('.viewer .on img')?.offsetWidth > 100);
  const size = () => large.evaluate((i) => i.offsetHeight), whole = await size();
  check(!(await below.isVisible()), 'large, a picture is alone at first');
  await page.keyboard.press('Meta+t');
  const smaller = await size();
  check((await below.locator('.read').innerText()) === menuCard && smaller < whole && (await page.locator('.viewer .tools [aria-label="Text in the picture"]').getAttribute('aria-expanded')) === 'true' && (await page.evaluate(() => { const [p, t] = ['img', '.written'].map((s) => document.querySelector('.viewer .on ' + s).getBoundingClientRect()); return p.bottom <= t.top; })), '⌘T shows its text below it, and it is still whole');
  await page.screenshot({ path: join(out, '13-written-large.png') });
  await page.evaluate(() => { const t = document.querySelector('.viewer .on .read'); getSelection().setBaseAndExtent(t.firstChild, 0, t.firstChild, 5); window.copied = []; });
  await page.keyboard.press('Meta+c');
  const part = await page.evaluate(() => { const n = window.copied.length; getSelection().removeAllRanges(); return n; });
  await page.keyboard.press('Meta+c');
  check(part === 0 && (await page.evaluate(() => window.copied.join())) === menuCard, '⌘C copies all of it, but not if some of it is selected');
  await page.keyboard.press('ArrowRight');
  check(!(await below.count()) && !(await page.locator('.viewer .tools [data-key="⌘T"]').count()), 'a picture without text has neither');
  await page.keyboard.press('ArrowRight');
  check(await below.isVisible(), 'the next one with text shows it');
  await page.keyboard.press('Meta+t');
  check(!(await below.isVisible()), 'until ⌘T takes it away');
  await page.keyboard.press('Escape');

  // --- the smallest window

  await page.setViewportSize({ width: 760, height: 480 });
  await show(photo('$s1', 0, long, { text: 'Look!' }));
  await signOf(bubble('$s1')).click();
  check(await page.evaluate(() => { const m = $('msgs'), [t, s] = ['.written', '.textsign'].map((x) => document.querySelector(x).getBoundingClientRect()), v = m.getBoundingClientRect(); return m.scrollWidth <= m.clientWidth && s.top >= v.top && s.bottom <= v.bottom && t.right <= v.right; }), 'it fits the smallest window');
  await page.setViewportSize({ width: 1280, height: 800 });
  answers.delete(family.chat_id);
}
