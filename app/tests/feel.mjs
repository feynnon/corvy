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
}
