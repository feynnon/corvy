// The settings in the window, for ui-smoke.mjs: a stand-in for what the app
// knows and does (crates/inbox/src/settings.rs), and the checks.
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { calmDown } from './programs.mjs';

// The real list, read from the code: what is added there has to show here too.
const code = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../../crates/inbox/src/settings.rs'), 'utf8');
const words = Object.fromEntries([...code.matchAll(/^const (\w+): &str = "([^"]+)";/gm)].map(([, name, text]) => [name, text]));
const usual = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../../crates/inbox/src/config.rs'), 'utf8').match(/fn default\(\) -> Settings \{\s*Settings \{([^}]+)\}/)[1];
const LIST = [...code.slice(code.indexOf('pub const SWITCHES')).matchAll(/Switch \{\s*name: "([^"]+)",\s*part: (\w+),\s*title: "([^"]+)",\s*about: "([^"]+)",\s*field: \|s\| &mut s\.(\w+),\s*guard: (None|Some)(?:\(Guard \{\s*tag: (?:(\w+)|"([^"]+)"))?/g)]
  .map(([, name, part, title, about, field, guard, tag, own]) => ({ name, part: words[part], title, about, protects_you: guard === 'Some', tag: own || words[tag] || null, on: usual.includes(`${field}: true`), usually: usual.includes(`${field}: true`), waits: null, helps: null, changed: null, note: null }));
const NETWORKS = ['linkedin', 'signal', 'whatsapp'].map((n) => ({ name: `agents.${n}`, network: n, part: 'Accounts', title: `Agents may read ${n}`, about: '', protects_you: true, on: true, usually: true, waits: null, helps: null, changed: null, note: null }));

const it = { list: [...LIST, ...NETWORKS], offer: null, told: [], terminal: { is: 'missing' }, broken: null, trouble: [] };
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const find = (name) => it.list.find((s) => s.name === name);
export const agentAccess = () => it.list.filter((s) => s.network && !s.on).map((s) => s.network);
export const notices = () => it.told;
export const isOn = (name) => find(name).on;
export const switchTo = (name, on) => { find(name).on = on; };

export function setting(cmd, args) {
  switch (cmd) {
    case 'settings': if (it.late) { const old = structuredClone({ list: it.list, trouble: it.trouble, offer: it.offer }), { late } = it; it.late = 0; return pause(late).then(() => old); }
      return { list: it.trouble.length ? it.list.filter((s) => s.network) : it.list, trouble: it.trouble, offer: it.offer };
    case 'set_setting': if (it.slow) { const { slow } = it; it.slow = 0; return pause(slow).then(() => setting(cmd, args)); }
      if (it.broken) throw it.broken; Object.assign(find(args.name), { on: args.on, changed: null, note: null }); if (it.halfway) throw it.halfway; return {};
    // An answer counts only for the note that was seen, as in the app.
    case 'answer_change': {
      const s = find(args.key), told = it.told.find((n) => n.key === args.key);
      if (typeof args.note !== 'string' || args.note !== (told || s)?.note) return {};
      it.told = it.told.filter((n) => n !== told);
      if (s) Object.assign(s, { on: args.undo ? !s.on : s.on, changed: null, note: null });
      return {};
    }
    case 'settings_seen': for (const s of it.list) if (args.notes.includes(s.note) && !s.protects_you) s.changed = s.note = null; return {};
    case 'terminal_command':
      if (args.setUp) it.terminal = it.terminal.is === 'missing' ? { is: 'unfound', can_add: true } : { is: 'ready' };
      return it.terminal;
    default: return undefined;
  }
}

export async function settingUp({ page, check, out, calls, latest, accounts, kept }) {
  const bar = page.locator('#settings'), box = page.getByRole('region', { name: 'Settings' });
  const row = (id) => box.locator(`[data-id="${id}"]`), knob = (id) => row(id).getByRole('switch');
  const on = (id) => knob(id).getAttribute('aria-checked').then((v) => v === 'true');
  const count = (cmd) => calls.filter((c) => c === cmd).length;
  const told = page.locator('.told');
  // As the app says it when a command changed something.
  const byCommand = async (change) => { change(); await page.evaluate(() => refreshStatus().then(() => settingsPage.refresh())); };

  // Opening it, and back to where you were.
  await page.locator('.row', { hasText: 'Lea' }).click();
  await page.locator('#chat .title', { hasText: 'Lea' }).waitFor(); // until then the field is the one of the chat before
  await page.locator('#reply').fill('half a sent');
  const read = count('mark_read');
  check((await page.locator('.foot button').count()) === 1 && (await bar.innerText()).replace(/\s+/g, ' ') === 'Settings ⌘,', 'at the lower left there is one thing: the settings, with their key');
  await bar.click();
  await box.waitFor();
  check((await page.locator('#reply').count()) === 0 && (await bar.getAttribute('aria-current')) === 'true' && !(await page.locator('.row[aria-current=true]').count()), 'the settings are in the place of the open chat, and the list stays');
  await page.keyboard.press('Meta+e');
  check((await page.locator('.toast').count()) === 0, 'the keys for the open chat do nothing meanwhile');
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check((await page.locator('#reply').inputValue()) === 'half a sent' && count('mark_read') === read, 'esc leads back to the chat, with what was written');
  await page.locator('#reply').fill('');
  await page.keyboard.press('Meta+,');
  await box.waitFor();
  await row('sort-chats').waitFor();

  // Everything in the app's own list, under its heading.
  check(LIST.length >= 4 && LIST.every((s) => s.part && s.about), `the app has a list of ${LIST.length} settings`);
  for (const s of LIST) {
    const inPart = box.getByRole('region', { name: s.part }).locator(`[data-id="${s.name}"]`);
    check((await inPart.innerText()).includes(s.title) && (await on(s.name)) === s.usually, `${s.name} is there, under ${s.part}`);
  }
  check((await box.locator('h2').allInnerTexts()).join() === 'Accounts,Voice messages and pictures,Chats,This app', 'the headings are in the order of the list');
  check((await bar.evaluate((b) => { b.style.transition = 'none'; return getComputedStyle(b).backgroundColor; })) === (await page.evaluate(() => { const p = document.body.appendChild(el('div', { style: { background: 'var(--active)' } })), c = getComputedStyle(p).backgroundColor; p.remove(); return c; })), 'the bar shows that it is open');
  check((await row('voice-check').innerText()).includes('Leaves this Mac') && !(await on('voice-check')), 'nothing goes to Claude unless the user turns it on, and it says what leaves the Mac');
  check((await row('maps').innerText()).includes('Leaves this Mac') && (await on('maps')), 'maps are on from the start, and say the same');
  check((await row('whatsapp-online').innerText()).includes('Others see you online') && (await on('whatsapp-online')), 'who is online on WhatsApp shows from the start, and it says that others see you online too');
  await page.screenshot({ path: join(out, '4-settings.png') });
  await row('whatsapp-online').scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(out, '4-settings-chats.png') });
  await box.getByText('Write down voice messages').scrollIntoViewIfNeeded();

  // A switch, with the pointer and with the keyboard, which stays on it.
  // It moves at once, before the app has heard of it, so wait for that too.
  const heard = async (n) => { for (let i = 0; i < 100 && count('set_setting') < n; i++) await page.waitForTimeout(20); };
  await knob('sort-chats').click();
  await page.waitForFunction(() => document.querySelector('[data-id="sort-chats"] .switch').ariaChecked === 'false');
  await heard(1);
  await knob('sort-chats').focus();
  await page.keyboard.press('Space');
  await heard(2);
  await page.waitForFunction(() => document.activeElement.matches('[data-id="sort-chats"] .switch[aria-checked=true]'));
  check(count('set_setting') === 2 && find('sort-chats').on, 'a switch works with a click and with the space bar, and keeps the keyboard');
  it.broken = 'the disk is full';
  await knob('sort-chats').click();
  await row('sort-chats').getByRole('alert').waitFor();
  check((await on('sort-chats')) && (await row('sort-chats').innerText()).includes('Not saved. It is still on. Your disk is full.'), 'what could not be saved goes back and says so');
  it.broken = null;
  it.halfway = 'the maps on this Mac could not be deleted: Permission denied';
  await knob('sort-chats').click();
  await page.waitForFunction(() => document.querySelector('[data-id="sort-chats"] [role=alert]')?.textContent.startsWith('It is off, but the maps'));
  check(!(await on('sort-chats')), 'what was saved isn’t said not to be, even if something after it failed');
  it.halfway = null;
  await knob('sort-chats').click();
  await page.waitForFunction(() => document.querySelector('[data-id="sort-chats"] .switch').ariaChecked === 'true');
  await knob('sort-chats').click();
  await page.waitForFunction(() => !document.querySelector('[data-id="sort-chats"] [role=alert]'));
  await knob('sort-chats').click();
  await page.waitForFunction(() => document.querySelector('[data-id="sort-chats"] .switch').ariaChecked === 'true');

  // What the app said before a change can arrive after it.
  const until = async (done) => { for (let i = 0; i < 100 && !done(); i++) await page.waitForTimeout(20); };
  const moves = () => page.evaluate(() => window.moved.join());
  await page.evaluate(() => {
    const knob = document.querySelector('[data-id="sort-chats"] .switch');
    window.moved = [knob.ariaChecked];
    new MutationObserver(() => { if (window.moved.at(-1) !== knob.ariaChecked) window.moved.push(knob.ariaChecked); }).observe(knob, { attributes: true, attributeFilter: ['aria-checked'] });
  });
  const lists = count('settings');
  it.late = 400;
  await page.evaluate(() => { settingsPage.refresh(); });
  await until(() => count('settings') > lists);
  it.slow = 600;
  await knob('sort-chats').click();
  await page.evaluate(() => settingsPage.draw());
  await until(() => !find('sort-chats').on);
  await page.waitForTimeout(200);
  check((await moves()) === 'true,false' && !find('sort-chats').on, 'a switch stays where it was put, also if an older answer comes late');
  it.slow = 200;
  await knob('sort-chats').click();
  await knob('sort-chats').click();
  await knob('sort-chats').click();
  await page.waitForTimeout(500);
  check((await moves()) === 'true,false,true,false,true' && find('sort-chats').on, 'of several clicks the last one counts');

  // Accounts, and whether agents may read them.
  await page.waitForFunction(() => document.querySelector('[data-id="agents.telegram"]'));
  const says = async (n) => (await row(`agents.${n}`).innerText()).split('\n').filter(Boolean);
  check((await says('whatsapp'))[1] === 'Connected' && (await says('signal'))[1] === 'Not connected right now. It tries again by itself.' && (await says('telegram')).join('|').includes('Not connected|Connect'), 'the accounts say how they are, and one that does not answer is not offered as "Connect"');
  check((await knob('agents.telegram').count()) === 0 && (await knob('agents.whatsapp').getAttribute('aria-label')) === 'WhatsApp' && (await box.getByText('Agents may read', { exact: true }).count()) === 1, 'one without chats has no switch for agents');
  await knob('agents.whatsapp').click();
  await row('agents.whatsapp').getByText('Connected. Agents can’t see it.').waitFor();
  check(agentAccess().join() === 'whatsapp', 'a network is kept from agents with its switch');
  await knob('agents.whatsapp').click();
  await row('agents.whatsapp').getByText('Connected', { exact: true }).waitFor();
  kept.add('!lea:x').add('!jonas:x');
  await byCommand(() => {});
  await box.getByText('2 more chats are kept from agents on their own, whatever is set here.').waitFor();
  kept.clear();
  await byCommand(() => {});
  check((await box.getByText('on their own').count()) === 0, 'and it says how many chats are kept from them on their own');
  accounts.whatsapp = { connected: false, login_ended: true };
  await page.evaluate(() => refreshAccounts());
  await row('agents.whatsapp').getByText('Logged out. New messages don’t arrive.').waitFor();
  await page.screenshot({ path: join(out, '4-settings-logged-out.png') });
  const logins = count('connect');
  await row('agents.whatsapp').getByRole('button', { name: 'Connect WhatsApp' }).click();
  await page.waitForSelector('.notice.bad');
  await page.waitForFunction(() => !document.querySelector('[data-id="agents.whatsapp"] .btn').disabled);
  check(count('connect') === logins + 1, 'a login is started from here, and can be tried again');
  accounts.whatsapp = { connected: true };
  await page.evaluate(() => refreshAccounts());
  await page.locator('#notice button').click();

  // The user should know that agents can do this too.
  const line = box.locator('.say');
  check(/Your agents can change this too, once the command corvy is set up/.test(await line.innerText()), 'it says that agents can change all of this, and that the command is missing');
  await line.getByRole('button', { name: 'Set up' }).click();
  await line.getByRole('button', { name: 'Add it to the PATH' }).click();
  await line.getByText('corvy settings', { exact: true }).waitFor();
  check(/Ask them, or type it yourself/.test(await line.innerText()) && (await line.getByRole('button', { name: 'Copy the command' }).count()) === 1, 'once it works, the command is there to copy');
  for (const [is, text] of [[{ is: 'taken', by: '/usr/local/bin/corvy' }, 'Another program is called corvy too'], [{ is: 'unfound', can_add: false }, 'Add ~/.local/bin to your PATH.'], [{ is: 'ready' }, 'Ask them']]) {
    it.terminal = is;
    await page.keyboard.press('Meta+,');
    await page.keyboard.press('Meta+,');
    await line.getByText(text).waitFor();
  }
  check(true, 'and what is in its way is said');

  // What a command changes shows at once, and goes when the page is closed.
  const changed = (note) => ({ changed: new Date().toISOString(), note });
  await byCommand(() => Object.assign(find('picture-text'), { on: false, ...changed('1') }));
  await row('picture-text').getByText(/^You or an agent changed this .+\.$/).waitFor();
  check(!(await on('picture-text')) && (await told.count()) === 0, 'what a command changed shows in the open window, with when');
  await page.screenshot({ path: join(out, '4-settings-changed.png') });
  await row('picture-text').getByRole('button', { name: 'Undo' }).click();
  await page.waitForFunction(() => document.querySelector('[data-id="picture-text"] .switch').ariaChecked === 'true');
  check((await row('picture-text').locator('.changed').count()) === 0, 'and can be taken back there');
  await byCommand(() => Object.assign(find('picture-text'), changed('2')));
  await row('picture-text').locator('.changed').waitFor();
  Object.assign(find('sort-chats'), changed('3')); // the page hasn't heard of this one
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check(find('picture-text').changed === null && find('sort-chats').note === '3', 'once the page was closed it is no news any more, but only what stood there');
  Object.assign(find('sort-chats'), { changed: null, note: null });
  // Another program of the user, by its name, whatever that is.
  await bar.click();
  await byCommand(() => Object.assign(find('maps'), { on: false, by: '<b>Phone</b>', ...changed('p') }));
  await row('maps').locator('.changed').waitFor();
  check(/^“<b>Phone<\/b>” changed this .+\.\s*Undo$/.test((await row('maps').locator('.changed').innerText()).trim()), 'what another program changed says which one it was');
  await row('maps').getByText('Undo').click();
  await page.waitForFunction(() => !document.querySelector('[data-id="maps"] .changed'));
  check(await on('maps'), 'and can be taken back in the same way');
  delete find('maps').by;
  await bar.click();

  // What lets others see more is said without opening anything.
  const at = new Date().toISOString();
  await byCommand(() => {
    Object.assign(find('voice-check'), { on: true, changed: at, note: '4' });
    it.told = [{ key: 'voice-check', title: 'Voice messages are now checked with Claude', means: 'Their text leaves this Mac.', at, until: null, note: '4' },
      { key: 'agents.signal', title: 'Agents could read Signal', means: '', at, until: at, by: 'Phone', note: '5' }];
  });
  await told.first().waitFor();
  check(/Their text leaves this Mac\. You or an agent changed this .+\./.test(await told.first().innerText()) && /From .+ to .+\. “Phone” changed this .+\./.test(await told.nth(1).innerText()), 'what a command let others see is said in the column, also when it is over');
  await page.screenshot({ path: join(out, '4-told.png') });
  await page.keyboard.press('Meta+b');
  check(await told.first().isVisible(), 'also without the column');
  await page.keyboard.press('Meta+b');
  await told.nth(1).getByRole('button', { name: 'OK' }).click();
  await page.waitForTimeout(100);
  check(it.told.length === 2, 'a click that was meant for what stood there before doesn’t count');
  await calmDown(page);
  await told.nth(1).getByRole('button', { name: 'OK' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.told').length === 1);
  await calmDown(page);
  // A command was faster than the click: that is a change they haven't seen.
  it.told = [{ ...it.told[0], title: 'Voice messages were checked with Claude', until: at, note: '6' }];
  Object.assign(find('voice-check'), { on: false, changed: null, note: null });
  await told.getByRole('button', { name: 'Undo' }).click();
  await told.getByText('Voice messages were checked with Claude').waitFor();
  check(!find('voice-check').on && (await told.getByRole('button').allInnerTexts()).join() === 'OK', 'an answer counts only for what stood there; what is new is shown');
  await byCommand(() => {
    Object.assign(find('voice-check'), { on: true, changed: at, note: '7' });
    it.told = [{ ...it.told[0], title: 'Voice messages are now checked with Claude', until: null, note: '7' }];
  });
  await calmDown(page);
  await told.getByRole('button', { name: 'Undo' }).click();
  await page.waitForFunction(() => !document.querySelector('.told'));
  check(!find('voice-check').on, 'it is taken back with one click');
  // A double click answers one of them: then another stands where it stood.
  const [title, rows] = await page.evaluate(() => [document.querySelector('#chat').innerText, document.querySelectorAll('#chats .row').length]);
  for (const [name, which, all] of [['Keep it', 0, '123'], ['Undo', 1, '123'], ['Keep it', 0, '1'], ['Undo', 0, '1']]) {
    await byCommand(() => { it.told = [...all].map((n) => ({ key: `made-up.${n}`, title: `Agents can now read chat ${n}`, means: '', at, until: null, note: n })); });
    await told.nth(all.length - 1).waitFor();
    await calmDown(page);
    const spot = await told.nth(which).getByRole('button', { name }).boundingBox(), [x, y] = [spot.x + 9, spot.y + spot.height / 2];
    const gone = it.told[which].note;
    await page.mouse.click(x, y);
    await page.waitForFunction((left) => document.querySelectorAll('.told').length === left, all.length - 1);
    const under = await page.evaluate(([x, y]) => { const x0 = document.elementFromPoint(x, y)?.closest('.told .btn, .row, button'); return x0?.className || x0?.tagName; }, [x, y]);
    await page.mouse.move(x, y); await page.mouse.down({ clickCount: 2 }); await page.mouse.up({ clickCount: 2 });
    await page.waitForTimeout(150);
    const now = await page.evaluate(() => [document.querySelector('#chat').innerText, document.querySelectorAll('#chats .row').length]);
    check(it.told.length === all.length - 1 && !it.told.some((n) => n.note === gone) && now.join() === [title, rows].join(), `a double click on ${name} is for that one alone, not for what then stands there: ${under}`);
  }
  await byCommand(() => { it.told = []; });
  await byCommand(() => { it.told = [{ key: 'space:climbing', title: '“Climbing” was deleted', means: 'Its chats are in Private now.', at, until: null, note: '8' }]; });
  await told.getByText('“Climbing” was deleted').waitFor();
  check((await told.getByRole('button').allInnerTexts()).join() === 'Undo,OK' && /Its chats are in Private now\. You or an agent changed this /.test(await told.innerText()), 'so is a space that a command deleted');
  await page.screenshot({ path: join(out, '4-told-space.png') });
  await calmDown(page);
  await told.getByRole('button', { name: 'Undo' }).click();
  await page.waitForFunction(() => !document.querySelector('.told'));
  const { key, note, undo } = latest.answer_change;
  check(key === 'space:climbing' && note === '8' && undo === true, 'and its Undo asks for it back');

  // What it takes to understand speech is on its way: the page counts along.
  find('voice-text').waits = 'Downloading what it needs: 120 of 550 MB.';
  await bar.click();
  await row('voice-text').getByText('120 of 550 MB').waitFor();
  check((await on('voice-text')) && !(await knob('voice-text').isDisabled()) && !(await row('voice-text').innerText()).includes('Sokki'), 'the speech model that is being loaded can be turned off, and nobody needs Sokki');
  await page.screenshot({ path: join(out, '4-settings-speech.png') });
  find('voice-text').waits = 'Downloading what it needs: 310 of 550 MB.';
  await row('voice-text').getByText('310 of 550 MB').waitFor({ timeout: 5000 });
  find('voice-text').waits = null;
  await row('voice-text').getByText('The words show below the sound').waitFor({ timeout: 5000 });
  const asked = count('settings');
  await page.waitForTimeout(2500);
  check(count('settings') === asked, 'and once it is there, the page asks no more');
  await bar.click();

  // What is on but can't happen says so, and what helps.
  Object.assign(find('sort-chats'), { waits: 'Needs the language model Sokki uses for meetings. Load it there.', helps: 'open-sokki' });
  await bar.click();
  const sokki = box.getByRole('region', { name: 'More with Sokki' });
  await row('sort-chats').getByRole('button', { name: 'Open Sokki' }).click();
  await page.waitForTimeout(100);
  check(latest.show_sokki?.page === false && (await row('sort-chats').innerText()).includes('Needs the language model') && !(await sokki.count()), 'whoever has Sokki is told what helps there, and nobody tells them that it exists');

  // Without Sokki: said once, at the end. The app is seen to be there or gone when the
  // user comes back to the window.
  const back = () => page.evaluate(() => dispatchEvent(new Event('focus')));
  Object.assign(find('sort-chats'), { waits: 'Needs Sokki, a free app, and its language model on this Mac.', helps: 'get-sokki' });
  Object.assign(find('voice-check'), { waits: 'Needs Sokki, a free app that looks for such words with your Claude.' });
  it.offer = { model: true };
  await back();
  await sokki.waitFor();
  check((await box.locator('h2').allInnerTexts()).at(-1) === 'More with Sokki' && (await box.getByRole('button', { name: 'Get Sokki' }).count()) === 1, 'without Sokki the last section says what it adds, with the only button for it');
  check((await sokki.locator('li').count()) === 3 && /from the makers of this one/.test(await sokki.innerText()) && /sokki\.org.*6\sGB/.test(await sokki.innerText()), 'whose app it is, where the button leads and how much it loads');
  check((await row('sort-chats').innerText()).includes('With Sokki') && (await knob('sort-chats').count()) === 0 && !(await row('sort-chats').getByRole('button').count()) && !(await row('sort-chats').innerText()).includes('Needs'), 'what takes Sokki says only that');
  check((await knob('voice-check').isDisabled()) && (await row('voice-check').innerText()).includes('Anthropic'), 'and the check still says what it would send');
  const shown = calls.length;
  await sokki.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(out, '4-settings-sokki.png') });
  check(!calls.slice(shown).includes('show_sokki') && !(await sokki.locator('a, img[src^="http"]').count()), 'looking at it asks nobody');
  await sokki.getByRole('button', { name: 'Get Sokki' }).click();
  await page.waitForTimeout(100);
  check(latest.show_sokki.page === true, 'only a click opens its page');
  it.offer = null;
  Object.assign(find('sort-chats'), { waits: null, helps: null });
  await back();
  await sokki.waitFor({ state: 'detached' });
  check(await on('sort-chats'), 'back with Sokki, the section is gone and the switch is there');
  // On a Mac that can't have its language model it promises only the rest.
  it.offer = { model: false };
  await bar.click();
  await bar.click();
  await sokki.waitFor();
  check((await sokki.locator('li').allInnerTexts()).join() === 'Dictating in every other app.' && !/6\sGB/.test(await sokki.innerText()), 'where its language model can’t run, nothing is said of what takes it');
  await byCommand(() => { find('voice-check').on = true; });
  await page.waitForFunction(() => !document.querySelector('[data-id="voice-check"] .switch').disabled);
  check(true, 'what protects the user can always be turned off');
  await byCommand(() => { it.offer = null; Object.assign(find('voice-check'), { on: false, waits: null }); });

  // A file that can't be read takes only its own settings away, and says so.
  await byCommand(() => { it.trouble = ['/data/settings.json can\'t be read. Move it away to go back to the usual settings: expected value at line 1 column 1. Until then voice messages and pictures aren’t read, new chats aren’t sorted, and places have no map.']; });
  await box.getByRole('alert').getByText('Your settings can’t be read, so most of them are off. Delete this file to start again: /data/settings.json').waitFor();
  check((await row('voice-text').count()) === 0 && (await knob('agents.whatsapp').isEnabled()), 'a broken file is named, and the other settings still work');
  await page.screenshot({ path: join(out, '4-settings-trouble.png') });
  await byCommand(() => { it.trouble = []; });
  await row('voice-text').waitFor();

  // Small, and closed by another chat.
  await page.setViewportSize({ width: 760, height: 480 });
  const wide = await box.evaluate((b) => [b.scrollWidth, b.clientWidth]);
  check(wide[0] <= wide[1], 'nothing is cut off in the smallest window ' + wide);
  await page.screenshot({ path: join(out, '4-settings-small.png') });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.row', { hasText: 'Jonas' }).click();
  await page.waitForSelector('#reply');
  check((await box.count()) === 0 && (await bar.getAttribute('aria-current')) === 'false', 'a click on a chat leaves the settings');
}
