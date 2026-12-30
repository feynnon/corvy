// The part of ui-smoke.mjs about how the window answers the hand: hints, presses, menus.
// Why each of it: docs/research/2026-12-30-t3-code-design.md
import { join } from 'node:path';

/** `chats`: the made-up ones, in the order of the list; `open` one by a part of its name. */
export async function hands({ page, check, out, chats, calls, open }) {
  const pause = (ms) => page.waitForTimeout(ms);
  const hint = () => page.evaluate(() => { const b = document.getElementById('hint'); return b?.matches(':popover-open') ? b.innerText.replace(/\s+/g, ' ').trim() : ''; });
  const middle = async (s) => { const b = await (typeof s === 'string' ? page.locator(s) : s).boundingBox(); return [b.x + b.width / 2, b.y + b.height / 2]; };
  const to = async (s) => page.mouse.move(...(await middle(s)));
  const changed = () => page.evaluate(() => window.__heard['index-changed']({}));

  // --- hints
  await open('Lea');
  await page.mouse.move(700, 300);
  await pause(450);
  await to('#filter');
  await pause(350);
  const early = await hint();
  await page.waitForFunction(() => document.getElementById('hint')?.matches(':popover-open'));
  const over = await page.evaluate(() => { const [h, b] = ['hint', 'filter'].map((id) => document.getElementById(id).getBoundingClientRect()); return Math.round(Math.max(h.top - b.bottom, b.top - h.bottom)); });
  check(!early && (await hint()) === 'Filter ⇧⌘F' && (await page.locator('#hint kbd').innerText()) === '⇧⌘F' && over === 4, `a sign says what it does and its key once the pointer has rested on it, 4 beside it (${over})`);
  check(!(await page.locator('#filter').getAttribute('title')), 'and the system’s own hint never comes');
  await to('#sidebar');
  await pause(60);
  check((await hint()) === 'Show or hide the chats ⌘B', 'the next one is there at once: ' + (await hint()));
  await page.screenshot({ path: join(out, 'h1-hint.png') });
  await page.mouse.wheel(0, 5);
  await pause(60);
  check(!(await hint()), 'scrolling takes it away');
  const row = page.locator('#chats .row', { hasText: 'Lea' });
  await to(row);
  await to(row.locator('[data-do=settle]'));
  await page.waitForFunction(() => document.getElementById('hint').matches(':popover-open'));
  check((await hint()) === 'Done for now. The next message brings it back.', 'it doesn’t repeat what is written there: ' + (await hint()));
  await to('#chat .title');
  await pause(700);
  check(!(await hint()), 'nor the name of the chat, if all of it is there');
  await page.locator('#reply').focus();
  await page.mouse.move(700, 300);
  await page.keyboard.press('Alt+Tab'); // ⇥ alone goes only to fields, unless macOS is told otherwise
  await page.waitForFunction(() => document.getElementById('hint').matches(':popover-open'));
  check((await hint()) === 'Attach files ⌘O', 'the keyboard gets it too');
  await page.keyboard.press('Alt+Shift+Tab');

  // --- menus
  const lines = () => page.locator('.menu [role^=menuitem]').count();
  const lit = () => page.evaluate(() => [...document.querySelectorAll('.menu > button')].filter((b) => getComputedStyle(b).backgroundColor !== 'rgba(0, 0, 0, 0)').map((b) => b.innerText.split('\n')[0]).join());
  await to('#more');
  await page.mouse.down();
  check((await lines()) > 0, 'a menu is there with the press');
  await page.mouse.up();
  check((await lines()) > 0, 'and stays when the button is let go');
  await to('.menu > button >> nth=2');
  const third = await page.locator('.menu > button >> nth=2').innerText();
  check((await lit()) === third.split('\n')[0], 'one line is on: the one under the pointer');
  await page.keyboard.press('ArrowDown');
  const fourth = await page.locator('.menu > button >> nth=3').innerText();
  check((await lit()) === fourth.split('\n')[0], 'and after an arrow key the next, not both');
  await to('#more');
  await page.mouse.down();
  await page.mouse.up();
  check(!(await lines()), 'a second press closes it');
  await page.mouse.down();
  await pause(250);
  await page.mouse.move(...(await middle(page.locator('.menu > button', { hasText: 'Pin' }))), { steps: 5 });
  await page.mouse.up();
  check(!(await lines()) && (await page.locator('.toast', { hasText: 'Pinned' }).waitFor({ timeout: 3000 }).then(() => true, () => false)), 'whoever presses, moves to a line and lets go has chosen it');
  await page.keyboard.press('Meta+z');
  await page.waitForFunction(() => !document.querySelector('.row[data-state=pinned]'));

  // --- Undo
  await page.evaluate(() => { window.real = window.setTimeout; window.setTimeout = (f, ms, ...a) => window.real(f, ms === 5000 ? 300 : ms, ...a); });
  await page.keyboard.press('Shift+Meta+p');
  await page.locator('.toast').waitFor();
  await to('.toast');
  await pause(500);
  const waits = await page.locator('.toast').count();
  await page.mouse.move(700, 300);
  await pause(500);
  check(waits === 1 && !(await page.locator('.toast').count()), 'Undo stays while the pointer is on it, and then as long as ever');
  await page.evaluate(() => { window.setTimeout = window.real; });
  await page.keyboard.press('Shift+Meta+p');
  await page.waitForFunction(() => !document.querySelector('.row[data-state=pinned]'));

  // --- the search
  const title = () => page.locator('#chat .title').innerText();
  await page.keyboard.press('Meta+k');
  await page.keyboard.type('jonas');
  await page.keyboard.press('Enter');
  check(await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent.includes('Jonas'), null, { timeout: 3000 }).then(() => true, () => false), '↩ right after the last letter opens what was found, not what stood there: ' + (await title()));
  await page.fill('#q', 'a');
  await page.waitForFunction(() => document.querySelectorAll('#chats .part ~ .row').length > 1);
  const first = await page.evaluate(() => { const g = (r) => getComputedStyle(r).backgroundColor, all = [...document.querySelectorAll('#chats .row')]; return [g(all[0]) !== g(all[1]), document.activeElement.id].join(); });
  check(first === 'true,q', 'what ↩ would open stands out');
  await page.fill('#q', '');
  await page.waitForFunction(() => !document.querySelector('#chats .part'));

  // --- a row that news has moved
  await open('Lea');
  const [top, second] = [page.locator('#chats .row >> nth=0'), page.locator('#chats .row >> nth=1')];
  const [one, two] = [await top.getAttribute('data-id'), await second.getAttribute('data-id')];
  const news = async () => { const c = chats.find((x) => x.chat_id === two), i = chats.indexOf(c); chats.splice(i, 1); chats.unshift(c); c.last_activity = new Date().toISOString(); await changed(); await page.waitForFunction((id) => document.querySelector('#chats .row').dataset.id === id, two); };
  const order = [...chats];
  await to(top);
  await pause(400);
  const read = calls.filter((c) => c === 'mark_read').length;
  await news();
  await page.mouse.down();
  await page.mouse.up();
  await page.waitForFunction(() => state.shown === state.chat);
  check((await page.evaluate(() => state.chat)) === one, 'a click just when news moves the rows opens the chat that stood there');
  chats.splice(0, chats.length, ...order);
  await changed();
  await page.waitForFunction((id) => document.querySelector('#chats .row').dataset.id === id, one);
  await open('Lea');
  await to(top);
  await pause(400);
  await news();
  await to(second);
  await page.mouse.down();
  await page.mouse.up();
  await page.waitForFunction(() => state.shown === state.chat);
  check((await page.evaluate(() => state.chat)) === one, 'whoever moves on to another row in that moment opens that one');
  chats.splice(0, chats.length, ...order);
  await changed();
  await page.waitForFunction((id) => document.querySelector('#chats .row').dataset.id === id, one);
  await open('Lea');
  await to(top);
  await pause(400);
  await news();
  await pause(400);
  await page.mouse.down();
  await page.mouse.up();
  await page.waitForFunction((id) => state.shown === id, two);
  check(calls.filter((c) => c === 'mark_read').length >= read, 'a moment later it opens the one that stands there now');
  chats.splice(0, chats.length, ...order);
  await changed();
  await page.waitForFunction((id) => document.querySelector('#chats .row').dataset.id === id, one);

  // --- the numbers while ⌘ is held
  const numbers = () => page.evaluate(() => Object.fromEntries([...document.querySelectorAll('#chats .row[data-jump]')].map((r) => [r.dataset.jump, r.dataset.id])));
  await page.keyboard.down('Meta');
  await page.waitForFunction(() => document.body.classList.contains('keys'));
  const before = await numbers();
  await news();
  check(JSON.stringify(await numbers()) === JSON.stringify(before) || JSON.stringify(Object.entries(await numbers()).sort()) === JSON.stringify(Object.entries(before).sort()), 'while ⌘ is held the numbers stay with their chats');
  await page.keyboard.press('1');
  check(await page.waitForFunction((id) => state.shown === id, one, { timeout: 3000 }).then(() => true, () => false), 'and ⌘1 opens the one that has it');
  await page.keyboard.up('Meta');
  check((await numbers())['⌘1'] === two, 'let go, they count anew');
  chats.splice(0, chats.length, ...order);
  await changed();
  await page.waitForFunction((id) => document.querySelector('#chats .row').dataset.id === id, one);

  // --- back to the end
  await open('Jonas');
  await page.setViewportSize({ width: 1280, height: 480 });
  const end = page.locator('#toend button');
  await page.evaluate(() => { const m = document.getElementById('msgs'); m.scrollTop = m.scrollHeight; });
  await pause(100);
  const none = await end.count();
  await page.evaluate(() => { document.getElementById('msgs').scrollTop = 0; });
  await end.waitFor();
  check(!none && (await end.innerText()) === 'To the end', 'further up, a button leads back to the end');
  const jonas = chats.find((c) => c.title.startsWith('Jonas'));
  jonas.unread = 2;
  await changed();
  check(await page.locator('#toend .fresh', { hasText: '2 new' }).waitFor({ timeout: 3000 }).then(() => true, () => false), 'and says how much has come there');
  await page.screenshot({ path: join(out, 'h2-end.png') });
  await page.locator('#reply').focus();
  await end.click();
  jonas.unread = 0;
  await page.waitForFunction(() => { const m = document.getElementById('msgs'); return !document.querySelector('#toend button') && m.scrollHeight - m.scrollTop - m.clientHeight < 2; });
  check((await page.evaluate(() => document.activeElement.id)) === 'reply', 'a click goes there, and you can go on writing');
  await page.setViewportSize({ width: 1280, height: 800 });
}
