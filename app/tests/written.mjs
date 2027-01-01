// The part of ui-smoke.mjs about what is written in pictures and was heard in voice
// messages: a sign says so, a click shows it on a card over the chat and takes it away again.
import { join } from 'node:path';

/** A made-up screenshot of a phone: much higher than wide. */
export const tallOne = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 590 1278" width="590" height="1278"><rect width="590" height="1278" fill="#f4f1ea"/><rect x="48" y="280" width="494" height="300" rx="28" fill="#fff"/><g font-family="Helvetica" fill="#22252f"><text x="48" y="180" font-size="46" font-weight="700">Your parcel is here</text><text x="84" y="450" font-size="84">4 7 1 1</text></g></svg>';

const signOf = (b) => b.locator('.textsign');
const cardOf = (page) => page.locator('.written.over');

// On which side of what was clicked the card is, 4 from it; and that it is all there, off the field you write in.
const sideOf = (page) => page.evaluate(() => {
  const by = document.querySelector('[data-card][aria-expanded="true"]');
  const [c, s, v] = [document.querySelector('.written.over'), by, $('msgs')].map((x) => x.getBoundingClientRect());
  const off = { right: c.left - s.right, below: c.top - s.bottom, above: s.top - c.bottom, left: s.left - c.right };
  const level = c.top <= s.top && c.bottom >= s.bottom, flush = Math.abs(by.matches('mark') ? c.left - s.left : c.right - s.right) < 1;
  const at = Object.keys(off).find((x) => Math.abs(off[x] - 4) < 1 && (x === 'below' || x === 'above' ? flush : level));
  return `${at || 'elsewhere'}${c.top >= 8 && c.bottom <= v.bottom && c.left >= 8 && c.right <= innerWidth - 8 ? '' : ', not in the window'}`;
});
const copying = (page) => page.evaluate(() => { window.copied = []; Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { window.copied.push(t); } } }); });

/** The picture with the words "from the shop" below it, in the chat with Jonas. */
export async function reading({ page, check, note }) {
  const frame = await note.evaluate((b) => { const r = b.getBoundingClientRect(), p = b.querySelector('.pic').getBoundingClientRect(); return [p.left - r.left, p.top - r.top, r.right - p.right].map(Math.round).join(); });
  check(frame === '0,0,0', 'a picture goes to the edges of its bubble ' + frame);
  const sign = signOf(note), card = cardOf(page), text = card.locator('.read');
  check(!(await note.innerText()).includes('Your parcel') && (await note.getByText('from the shop').isVisible()), 'what is written in a picture waits, what someone wrote about it shows');
  const corner = await note.evaluate((b) => { const p = b.querySelector('.pic').getBoundingClientRect(), s = b.querySelector('.textsign').getBoundingClientRect(); return [p.right - s.right, s.top - p.top, s.width, s.height].map(Math.round).join(); });
  check(corner === '6,6,28,28' && (await sign.getAttribute('aria-label')) === 'Text in the picture' && (await sign.getAttribute('aria-expanded')) === 'false' && (await page.locator('#m-\\$pic .textsign').count()) === 0, 'a sign in the corner of the picture says that there is some, and only there ' + corner);

  // Right after the click, before anything else is drawn.
  const flip = () => note.evaluate((b) => {
    const all = () => JSON.stringify([$('msgs').scrollTop, $('msgs').scrollHeight, [...document.querySelectorAll('#msgs *')].map((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })]);
    const was = all();
    b.querySelector('.textsign').click();
    return { cards: document.querySelectorAll('.written').length, stays: all() === was };
  });
  await note.evaluate((b) => b.scrollIntoView({ block: 'start' }));
  const on = await flip();
  check(on.cards === 1 && on.stays && (await sign.getAttribute('aria-expanded')) === 'true', 'a click shows it at once, and nothing in the chat moves');
  check((await text.innerText()).includes('Line 9') && (await card.locator('.head').innerText()) === 'Text in the picture' && (await card.getAttribute('role')) === 'dialog', 'all of it, and it says what it is');
  const off = await flip();
  check(!off.cards && off.stays && (await sign.getAttribute('aria-expanded')) === 'false', 'another click takes it away');

  const has = () => page.evaluate(() => { const a = document.activeElement; return a.closest('.written') ? 'card' : a.id || a.className; });
  await sign.focus();
  await page.keyboard.press('Space');
  check((await text.isVisible()) && (await has()) === 'card', 'with the space bar it opens too, and has the keyboard');
  await page.keyboard.press('Escape');
  check(!(await card.count()) && (await has()) === 'textsign', 'esc closes it, and the keyboard is back on the sign');

  await page.locator('#reply').focus();
  await sign.click();
  await page.keyboard.type('4711');
  check((await text.isVisible()) && (await has()) === 'reply' && (await page.locator('#reply').inputValue()) === '4711', 'after a click you go on writing while you read it');
  await page.locator('#reply').fill('');

  // A word in it can be selected and has the system's own menu.
  const chosen = await text.evaluate((t) => {
    const r = document.createRange();
    r.setStart(t.firstChild, 5);
    r.setEnd(t.firstChild, 11);
    getSelection().removeAllRanges();
    getSelection().addRange(r);
    const { left, top } = r.getBoundingClientRect(), at = { bubbles: true, cancelable: true, clientX: left + 4, clientY: top + 4 };
    t.dispatchEvent(new PointerEvent('pointerdown', at));
    return [String(getSelection()), t.dispatchEvent(new MouseEvent('contextmenu', at))].join();
  });
  check(chosen === 'parcel,true', 'words in it can be selected, with the menu of the system on them ' + chosen);
  await page.evaluate(() => refreshMessages().then(drawMessages));
  check((await text.isVisible()) && (await page.evaluate(() => String(getSelection()))) === 'parcel' && (await sign.getAttribute('aria-expanded')) === 'true', 'it stays when the chat is drawn anew, with what is selected in it');
  await page.evaluate(() => getSelection().removeAllRanges());

  await copying(page);
  const copy = card.getByRole('button', { name: 'Copy text' });
  check((await card.locator('.act').count()) === 1 && (await copy.locator('[data-kind=copy]').count()) === 1, 'the button to copy it is a sign, with its name for VoiceOver');
  await card.locator('.act').click();
  check((await page.evaluate(() => window.copied[0])).startsWith('Your parcel') && (await card.locator('[data-kind=copied]').count()) === 1, 'it copies the text, and is a tick');
  await card.locator('.act').click();
  check(await page.waitForFunction(() => document.querySelector('.written [data-kind=copy]'), null, { timeout: 4000 }).then(() => true, () => false), 'for a moment, after a second click too');
  await note.getByText('from the shop').click();
  check(!(await card.count()), 'a click anywhere else takes it away');

  await note.click({ button: 'right', position: { x: 60, y: 60 } });
  const lines = await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts();
  await page.getByRole('menuitem', { name: 'Copy text in picture' }).click();
  check(lines.join() === 'Reply,Forward…,Copy text,Copy text in picture,Copy picture,Save' && (await page.evaluate(() => window.copied.at(-1))).startsWith('Your parcel') && !(await card.count()), 'a right click copies it without showing it, beside what someone wrote ' + lines);
}

/** The voice message in the chat with Jonas: tidied, one word put right, one that may be wrong. */
export async function hearing({ page, check, out, voice }) {
  const sign = signOf(voice), card = cardOf(page), word = (state) => voice.locator('mark.' + state);
  const size = () => voice.evaluate((b) => [b.offsetWidth, b.offsetHeight].join());
  await voice.evaluate((b) => b.scrollIntoView({ block: 'center' })); // room on every side of it
  // That is the end of the chat, so what came meanwhile is drawn now, and moves it a little. A
  // click that finds its button moving scrolls by itself, to where there is no room.
  await page.evaluate(() => refreshMessages());
  await page.waitForFunction(() => !glide.isOn());
  const said = await voice.innerText(), was = await size();
  check(said.includes('- the agenda\n- the room') && !said.includes('Original') && (await page.locator('.msg').getByText('Save', { exact: true }).count()) === 0, 'what was said stands in the chat, tidied and with its list, and nothing else');
  check((await word('done').innerText()) === 'Thursday' && (await word('maybe').innerText()) === 'agenda', 'words put right and unsure ones are marked');
  const apart = await voice.evaluate((b) => { const [p, s] = ['.sound', '.textsign'].map((x) => b.querySelector(x).getBoundingClientRect()); return [s.left - p.right, (s.top + s.bottom - p.top - p.bottom) / 2].map(Math.round).join(); });
  check(apart === '8,0' && (await sign.getAttribute('aria-label')) === 'As it was heard' && (await page.locator('[id="m-$new"] .textsign').count()) === 0, 'beside the player is the sign for the words as they were heard, once there are any ' + apart);

  await sign.click();
  await card.waitFor();
  // Where the chat still moves, the card follows it in the next frame.
  const sides = [];
  for (let i = 0; i < 20 && sides.at(-1) !== 'right'; i++) { sides.push(await sideOf(page)); await page.waitForTimeout(10); }
  const now = [await card.locator('.read').innerText(), await card.locator('.head').innerText(), await size()].join('|');
  check(now === `um hi just calling about Thursday|As it was heard|${was}` && sides.at(-1) === 'right', `a click shows them on the card, right beside the sign, and the message stays as it is: ${sides} ${now}`);
  const lines = await card.locator('.fixes li').evaluateAll((all) => all.map((l) => l.textContent));
  check(lines.join() === 'Thirsty → ThursdayUndo,agenda → addenda?looked upUse', 'below them what was put right: ' + lines);
  await page.screenshot({ path: join(out, '6-heard.png') });
  await sign.click();
  check(!(await card.count()), 'another click takes it away');

  await word('maybe').click();
  await card.waitFor();
  check((await sideOf(page)) === 'below' && (await card.locator('li.on').innerText()).startsWith('agenda') && (await word('maybe').getAttribute('aria-expanded')) === 'true', 'a click on a marked word shows it right there, with that word’s line marked: ' + await sideOf(page));
  await page.screenshot({ path: join(out, '6-fixes.png') });
  await page.keyboard.press('Escape');
  const ringed = await word('maybe').evaluate((w) => w.matches(':focus'));
  await word('maybe').click();
  await card.waitFor();
  await word('maybe').click();
  const closed = !(await card.count()) && !ringed;
  await word('done').press('Enter');
  await card.waitFor();
  const inCard = await card.evaluate((c) => c.contains(document.activeElement));
  await page.keyboard.press('Escape');
  check(closed && inCard && !(await card.count()) && (await word('done').evaluate((w) => w === document.activeElement)), 'and takes it away, as does esc; with a key it opens too, and the keyboard goes there and back');

  await word('done').click();
  await card.getByText('Undo').click();
  const marks = (t) => page.waitForFunction((x) => [...document.querySelectorAll('[id="m-$voice"] mark')].map((e) => e.textContent).join() === x, t, { timeout: 5000 }).then(() => true, () => false);
  const back = await marks('Thirsty,agenda');
  await card.getByText('Use', { exact: true }).click();
  check(back && (await marks('Thirsty,addenda')) && (await voice.innerText()).includes('Thirsty'), 'one is taken back, the other one taken');
  check((await card.locator('.fixes button').allInnerTexts()).join() === 'Redo,Undo' && (await sideOf(page)) === 'below', 'the card stays there meanwhile and says how it is now: ' + await sideOf(page));
  // Not so much that the word goes out of sight: then the card would close.
  const above = [];
  for (const height of ['150px', '']) {
    await page.evaluate((h) => { document.querySelector('#msgs .msg').style.height = h; }, height);
    await page.waitForTimeout(100);
    above.push(await sideOf(page));
  }
  check(above.every((side) => ['below', 'above'].includes(side)), 'and goes with the word when something above it gets another size: ' + above);
  await page.keyboard.press('Escape');

  // --- the index is busy: what you do shows all the same

  await page.evaluate(() => {
    const { core } = window.__TAURI__, was = core.invoke;
    window.stuck = [];
    core.invoke = (cmd, args) => (['heard', 'set_fix'].includes(cmd) ? new Promise((done, not) => stuck.push({ cmd, go: () => was(cmd, args).then(done, not), not })) : was(cmd, args));
    window.noMore = () => { core.invoke = was; };
  });
  const words = () => voice.locator('mark').allInnerTexts().then((t) => t.join()), buttons = () => card.locator('.fixes button').allInnerTexts().then((t) => t.join());
  // What is there right after a click, before anything can have answered.
  const after = async (e, look) => { await e.scrollIntoViewIfNeeded(); await page.waitForTimeout(50); return e.evaluate((b, look) => { b.click(); return new Function('return ' + look)(); }, look); };
  const at = await after(sign, "[document.querySelectorAll('.written.over .fixes li').length, document.querySelector('.written.over .act').disabled, document.querySelector('.written.over .read').innerText.trim()].join()");
  check(at === '2,true,', 'the card is there at once, with what was put right: ' + at);
  const room = await card.evaluate((c) => c.offsetHeight);
  await card.getByText('Getting the words…').waitFor();
  const side = await sideOf(page);
  await page.evaluate(() => stuck.shift().go());
  await page.waitForFunction(() => document.querySelector('.written.over .read').innerText === 'um hi just calling about Thursday');
  check(side === 'right' && (await sideOf(page)) === 'right' && !(await card.locator('.act').isDisabled()) && room >= (await card.evaluate((c) => c.offsetHeight)), 'the words come when they are read; if that takes long it says so');

  const undone = await after(card.locator('.fixes button').nth(1), "document.querySelector('.written.over .fixes').innerText.match(/Undo|Use|Redo/g).join() + ' ' + [...document.querySelectorAll('[id=\"m-$voice\"] mark')].map((e) => e.textContent).join()");
  check(undone === 'Redo,Redo Thirsty,agenda', 'a word taken back is so at once, in the chat too: ' + undone);
  await page.evaluate(() => refreshMessages());
  await page.waitForTimeout(100);
  check((await words()) === 'Thirsty,agenda', 'also when the chat is read again meanwhile');
  await card.locator('.fixes button').nth(0).click();
  check((await words()) === 'Thursday,agenda' && (await page.evaluate(() => stuck.length)) === 1, 'the next click waits for the first, without you');
  await page.evaluate(() => stuck.shift().go());
  await page.waitForFunction(() => stuck.length === 1);
  check((await words()) === 'Thursday,agenda' && (await buttons()) === 'Undo,Redo', 'whose answer doesn’t take it back');
  await page.evaluate(() => stuck.shift().not('database is locked'));
  check((await marks('Thirsty,agenda')) && (await buttons()) === 'Redo,Redo' && (await page.locator('body').innerText()).includes('That didn’t work. Try again.') && (await page.locator('[title="database is locked"]').count()) === 1, 'if one fails, it is as it was and says so, with the reason in the hint');
  await page.evaluate(() => noMore());
  await page.keyboard.press('Escape');
}

export async function written({ page, check, out, answers, family, open, find }) {
  const start = new Date(Date.now() - 36e5).setMilliseconds(0);
  const at = (s, more) => ({ at: new Date(start + s * 1000).toISOString(), ts: start + s * 1000, ...more });
  const words = (id, s, text, more) => ({ id, from: 'Paula Weber', text, ...at(s, more) });
  const photo = (id, s, picture_text, more) => ({ id, from: 'Paula Weber', kind: 'image', attachment: { name: 'IMG.jpg', type: 'image/jpeg' }, ...(picture_text && { picture_text }), ...at(s, more) });
  const tall = (s, more) => photo('$tall', s, 'Your parcel is here\n4711', { from: 'me', attachment: { name: 'parcel.png', type: 'image/png', w: 590, h: 1278 }, ...more });
  const talk = (n, from) => Array.from({ length: n }, (_, i) => words('$w' + (from + i), from + i, 'And then we went on, number ' + i, { from: i % 2 ? 'me' : 'Paula Weber' }));
  let messages = [];
  answers.set(family.chat_id, () => ({ chat: { ...family, unread: 0, members: ['Paula Weber'] }, messages, more_before: false }));
  const show = async (...all) => {
    messages = all.flat();
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
    await page.waitForFunction(() => [...document.querySelectorAll('#msgs img')].every((i) => i.complete));
  };
  const bubble = (id) => page.locator(`[id="m-${id}"]`);
  const card = cardOf(page), text = card.locator('.read');
  const where = () => sideOf(page);
  const gone = () => page.waitForFunction(() => !document.querySelector('.written.over'), null, { timeout: 2000 }).then(() => true, () => false);

  await copying(page);

  // --- the last message, and one with others below it

  await show(talk(20, 0), tall(3000, { text: 'For you' }));
  const last = bubble('$tall');
  await signOf(last).click();
  check((await where()) === 'below', 'the card of your last picture is right below the sign, off the field you write in: ' + await where());
  await page.screenshot({ path: join(out, '13-written.png') });
  messages = [...messages, ...talk(2, 3200)];
  await page.evaluate(() => refreshMessages());
  await page.locator('[id="m-$w3201"]').waitFor();
  await page.waitForTimeout(100);
  check((await card.count()) === 1 && (await where()) === 'below', 'a new message pushes the picture up, and the card with it: ' + await where());

  const long = Array.from({ length: 40 }, (_, i) => `Line ${i + 1} of a long letter`).join('\n');
  await show(talk(20, 0), tall(3000), talk(14, 3100));
  check(!(await card.count()), 'it closes with the chat');
  await last.evaluate((b) => b.scrollIntoView({ block: 'start' }));
  await signOf(last).click();
  check((await where()) === 'below', 'with room there it is below the sign: ' + await where());
  await page.evaluate(() => { $('msgs').scrollTop -= 40; });
  await page.waitForTimeout(100);
  check((await where()) === 'below', 'and goes with the picture when you scroll: ' + await where());
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  check(await gone(), 'out of sight, it closes');

  await show(talk(20, 0), tall(3000, { picture_text: long }), talk(3, 3100));
  await signOf(last).click();
  const high = await text.evaluate((t) => [t.offsetHeight, t.scrollHeight > t.offsetHeight, t.tabIndex].join());
  check(high === '225,true,0' && !(await where()).includes('not'), 'a long text has twelve lines and a half and scrolls ' + [high, await where()]);
  await text.evaluate((t) => { t.scrollTop = 200; });
  await page.evaluate(() => drawMessages());
  check((await text.evaluate((t) => t.scrollTop)) === 200, 'and is still where you were in it when the chat is drawn anew');
  await page.keyboard.press('Meta+,');
  check(await gone(), 'the settings take it away');
  await page.keyboard.press('Escape');

  // --- a picture whose file is missing

  await show(photo('$lost', 0, 'Closed on Monday'));
  await page.locator('[id="m-$lost"] .file').waitFor();
  const apart = await bubble('$lost').evaluate((b) => { const [f, s] = ['.file', '.textsign'].map((x) => b.querySelector(x).getBoundingClientRect()); return Math.round(s.left - f.right); });
  await signOf(bubble('$lost')).click();
  check((await text.innerText()) === 'Closed on Monday' && apart === 8 && (await where()) === 'right', 'the text of a picture that is missing can still be read, with the sign beside its name');

  // --- an album

  const menuCard = 'Today\nPumpkin soup 6.50', ferry = 'Ferry to the island\nLast one back 17:40';
  const tiles = page.locator('#msgs .tile'), signs = page.locator('#msgs .tiles .textsign');
  const corners = () => page.evaluate(() => [...document.querySelectorAll('#msgs .textsign')].map((s) => { const a = s.getBoundingClientRect(), t = s.previousSibling.getBoundingClientRect(); return [t.right - a.right, a.top - t.top].map(Math.round).join(' '); }).join());
  for (const n of [2, 3, 4]) {
    await show(Array.from({ length: n }, (_, i) => photo('$s' + (i + 1), i, menuCard)));
    const all = await corners();
    check(all === Array(n).fill('6 6').join() && (await tiles.count()) === n, `of ${n} pictures each has the sign in its own corner ${all}`);
  }
  await show(photo('$s1', 0, null, { text: 'Lunch at the lake' }), photo('$s2', 1, menuCard), photo('$s3', 2), photo('$s4', 3, ferry));
  check((await signs.count()) === 2 && (await signs.evaluateAll((all) => all.map((s) => s.ariaLabel).join())) === 'Text in photo 2,Text in photo 4', 'in an album only the pictures with text have it, and it says which one it is');
  const size = () => page.evaluate(() => JSON.stringify(document.querySelector('.album').getBoundingClientRect()));
  const square = await size();
  await signs.nth(0).click();
  const one = await card.locator('.head').innerText();
  await signs.nth(1).click();
  check(one === 'Text in photo 2' && (await card.count()) === 1 && (await text.innerText()) === ferry && (await card.locator('.head').innerText()) === 'Text in photo 4' && (await where()) === 'right', 'one card at a time, and it says which picture it is about');
  check((await size()) === square && (await signs.nth(0).getAttribute('aria-expanded')) === 'false', 'the album stays as it is');
  await page.screenshot({ path: join(out, '13-written-album.png') });
  await tiles.nth(3).click({ button: 'right' });
  check((await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts()).join() === 'Reply,Forward all 4…,Forward this photo…,Copy text in picture,Copy picture,Save' && (await page.locator('.menu [data-key="⌘C"]').innerText()).includes('Copy text in picture'), 'a right click on one of them copies its text');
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
  const inSight = await card.locator('mark').evaluate((x) => { const [r, t] = [x, x.parentElement].map((e) => e.getBoundingClientRect()); return r.top >= t.top && r.bottom <= t.bottom; });
  check(inSight && (await card.locator('mark').allInnerTexts()).join() === 'Thursday' && (await signOf(last).getAttribute('aria-expanded')) === 'true' && !(await where()).includes('not'), 'found by a word in the picture, its text is open and the word is marked in sight');
  await signOf(last).click();
  check(!(await card.count()), 'and closes like any other');
  await search('$w-2000', 'And «then»', {});
  check((await page.locator('.found').getAttribute('id')) === 'm-$w-2000' && !(await card.count()), 'a hit in what someone wrote opens no picture');
  await open('Jonas');
  messages = seven;
  await search('$s6', 'Last one «back» 17:40');
  const under = await page.evaluate(() => { const [c, t] = [document.querySelector('.written.over'), document.querySelectorAll('.tile')[3]].map((e) => e.getBoundingClientRect()); return [c.left - t.right, c.top - t.top].map(Math.round).join(); });
  check((await card.locator('.head').innerText()) === 'Text in photo 6' && under === '4,0' && (await signs.count()) === 1 && !(await tiles.nth(3).locator('+ .textsign').count()), 'that of a picture behind the last one shows too, beside that one ' + under);
  await page.keyboard.press('Escape');
  check(!(await card.count()) && (await page.locator('.album').count()) === 1, 'and esc closes it');

  // --- as large as the window

  await tiles.nth(1).click();
  const large = page.locator('.viewer .on img'), below = page.locator('.viewer .on .written');
  await page.waitForFunction(() => document.querySelector('.viewer .on img')?.offsetWidth > 100);
  const tallness = () => large.evaluate((i) => i.offsetHeight), whole = await tallness();
  check(!(await below.isVisible()), 'large, a picture is alone at first');
  await page.keyboard.press('Meta+t');
  const smaller = await tallness();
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
  check(!(await where()).includes('not') && (await page.evaluate(() => { const [s, c] = [document.querySelector('.textsign'), document.querySelector('.written')].map((e) => e.getBoundingClientRect()); return s.bottom <= c.top || s.top >= c.bottom || s.right <= c.left || s.left >= c.right; })), 'it fits the smallest window, off its sign: ' + await where());
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 1280, height: 800 });
  answers.delete(family.chat_id);
}
