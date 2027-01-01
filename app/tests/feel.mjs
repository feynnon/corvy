// The part of ui-smoke.mjs about how the window answers the hand: hints, presses, menus,
// the place of the keyboard, what is large enough to hit. `feeling` looks at every view
// the other tests take a picture of, so something new is looked at as soon as it is on
// one. `hands` does it. Why each of it: docs/research/2026-12-30-t3-code-design.md
import { join } from 'node:path';

function look(known) {
  // The rules for the keyboard's place and for a press, for attributes instead: nothing
  // has to be focused or pressed, and no menu closes for it.
  if (!document.getElementById('felt')) {
    const rules = [...document.styleSheets].flatMap((s) => [...s.cssRules]).filter((r) => /:focus|:active/.test(r.selectorText || ''));
    document.head.append(Object.assign(document.createElement('style'), { id: 'felt', textContent: rules.map((r) => r.cssText.replaceAll(':focus-within', '').replace(/:focus(-visible)?/g, '[data-keyed]').replaceAll(':active', '[data-down]')).join('\n') }));
  }
  const paint = (look.canvas ??= Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true }));
  // A colour on what lies under it, as red, green and blue.
  const onto = (under, colour) => { paint.fillStyle = `rgb(${under})`; paint.fillRect(0, 0, 1, 1); paint.fillStyle = colour; paint.fillRect(0, 0, 1, 1); return [...paint.getImageData(0, 0, 1, 1).data].slice(0, 3); };
  const ground = (e) => { const all = []; for (let up = e; up; up = up.parentElement) all.push(getComputedStyle(up).backgroundColor); return all.reverse().reduce(onto, [255, 255, 255]); };
  const light = (c) => c.map((x) => x / 255).map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)).reduce((sum, x, i) => sum + x * [0.2126, 0.7152, 0.0722][i], 0);
  const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };

  const CLICKS = 'button, a[href], a[role=link], summary, select, [role=button], [role=menuitem], [role=switch], mark[tabindex]';
  const PICTURE = '.enlarge, .tile, .look, .ground';
  const APART = 'mark, a[data-opens], .switch, .read'; // inside, the ring would lie on the text or the knob
  const name = (e) => `${e.localName}${/^[a-z-]+$/i.test(e.id) ? '#' + e.id : ''}${[...e.classList].map((c) => '.' + c).join('')}`;
  const out = { kinds: [], small: [], silent: [], ringless: [], still: [], fades: [] };
  for (const e of document.querySelectorAll(CLICKS)) {
    const kind = `${name(e.parentElement).split('.', 2).join('.')} > ${name(e)}`;
    if (known.includes(kind) || out.kinds.includes(kind) || !e.checkVisibility({ visibilityProperty: true }) || e.closest('[inert]')) continue;
    const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
    const at = (dx, dy) => { const hit = document.elementFromPoint(x + dx, y + dy); return !!hit && e.contains(hit); };
    const seen = r.width > 1 && at(0, 0);
    // Out of sight or behind something, it is looked at in another view.
    if (!seen && !e.closest('.acts')) continue;
    out.kinds.push(kind);
    const off = e.disabled || e.ariaDisabled === 'true';

    // A word in a text is as high as the text. What is at the edge of what scrolls is cut off there.
    const words = e.matches('mark, a[data-opens]'), fits = [[-11.5, 0], [11.5, 0], [0, -11.5], [0, 11.5]].every(([dx, dy]) => at(dx, dy));
    if (seen && !words && !fits && Math.min(r.width, r.height) < 24) out.small.push(`${kind}: ${Math.round(r.width)} × ${Math.round(r.height)}`);

    const own = [...e.childNodes].map((n) => (n.nodeName === 'KBD' ? '' : n.textContent)).join('').trim();
    if (!own && !e.matches(PICTURE) && !e.matches('[role=switch]') && !hints.of(e)) out.silent.push(kind);

    if (!off) {
      e.setAttribute('data-keyed', '');
      const s = getComputedStyle(e), after = getComputedStyle(e, '::after'), wide = parseFloat(s.outlineWidth);
      const frame = after.content !== 'none' && parseFloat(after.borderTopWidth) >= 2; // a picture has it on top of it
      const line = e.closest('.menu') && s.backgroundColor !== 'rgba(0, 0, 0, 0)'; // a line of a menu has a ground
      const inner = [...e.children].some((c) => getComputedStyle(c).outlineStyle !== 'none' && getComputedStyle(c).outlineOffset === '-2px');
      if (!frame && !line && !inner) {
        if (s.outlineStyle === 'none' || wide < 2) out.ringless.push(`${kind}: none`);
        else if (parseFloat(s.outlineOffset) > -wide && !e.matches(APART)) out.ringless.push(`${kind}: outside, where it is cut off`);
        else { const on = ground(e.matches(APART) ? e.parentElement : e), c = contrast(onto(on, s.outlineColor), on); if (c < 3) out.ringless.push(`${kind}: ${c.toFixed(1)} to 1`); }
      }
      e.removeAttribute('data-keyed');
    }

    // What opens a menu has it with the press; a line of a menu, a picture and a word have
    // the thing itself.
    if (!off && !words && !e.closest('[aria-current=true]') && !e.matches(`[aria-haspopup], [role^=menuitem], [role=switch], ${PICTURE}`)) {
      const near = [e, e.parentElement, ...e.children], looks = () => near.map((n) => { const s = getComputedStyle(n); return [s.scale, s.backgroundColor, s.textDecorationLine].join(); }).join();
      const before = looks();
      const downs = []; for (let up = e; up; up = up.parentElement) downs.push(up);
      downs.forEach((d) => d.setAttribute('data-down', ''));
      if (looks() === before) out.still.push(kind);
      downs.forEach((d) => d.removeAttribute('data-down'));
    }

    // What the pointer and a press do shows in the same picture.
    for (const part of [e, ...e.querySelectorAll('*')]) {
      const s = getComputedStyle(part), times = s.transitionDuration.split(', ');
      if (s.transitionProperty.split(', ').some((p, i) => /^(all|background|color|opacity|border|text)/.test(p) && parseFloat(times[i % times.length]) > 0)) { out.fades.push(`${kind}: ${s.transitionProperty}`); break; }
    }
  }
  return out;
}

/** Looks at the page before each picture of it. What it found: `found()`. */
export function feeling(page) {
  const all = {}, shoot = page.screenshot.bind(page);
  page.screenshot = async (...how) => {
    for (const [what, list] of Object.entries(await page.evaluate(look, [...(all.kinds || [])]))) for (const x of list) (all[what] ??= new Set()).add(x);
    return shoot(...how);
  };
  return () => Object.fromEntries(Object.entries(all).map(([k, v]) => [k, [...v]]));
}

export function felt(found, check) {
  const { kinds = [], ...wrong } = found;
  const says = (what, list) => { check(!list?.length, what); for (const x of list || []) console.log('     ' + x); };
  check(kinds.length > 60, `${kinds.length} kinds of buttons were looked at for how they answer the hand`);
  says('none is smaller than 24 to hit', wrong.small);
  says('what is only a sign says what it does', wrong.silent);
  says('each shows the place of the keyboard, inside its edge and at 3 to 1', wrong.ringless);
  says('each answers a press', wrong.still);
  says('and none fades', wrong.fades);
}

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

  // --- a press
  const send = page.locator('.compose [type=submit]'), edge = await send.boundingBox();
  await page.fill('#reply', '');
  await page.evaluate(() => { window.pressedSend = 0; document.querySelector('.compose [type=submit]').addEventListener('click', () => { window.pressedSend++; }); });
  for (const [x, y] of [[0.3, edge.height / 2], [edge.width - 0.4, edge.height / 2], [edge.width / 2, 0.3]]) { await page.mouse.move(edge.x + x, edge.y + y); await page.mouse.down(); await page.mouse.up(); }
  await to(send);
  await page.mouse.down();
  const size = () => send.evaluate((b) => getComputedStyle(b).scale), down = await size();
  await pause(250);
  check(down === '0.97' && (await size()) === down && (await page.evaluate(() => window.pressedSend)) === 3, 'a button gives way at once and as long as it is held, and a click on its very edge still counts');
  await page.mouse.up();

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
  // The pointer still rests on that row: until then a click is for the chat that stood there.
  await pause(400);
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
