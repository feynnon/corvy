// The filter and the spaces in the window, for ui-smoke.mjs: a stand-in for
// what the app knows and does (crates/inbox/src/store.rs), and the checks.
import { join } from 'node:path';

const every = [{ id: 'work', name: 'Work' }, { id: 'private', name: 'Private' }];
const there = () => every.filter((s) => !s.gone);
let slow = 0; // ms until the window hears that a space was renamed
const called = (name) => there().find((s) => s.name.toLowerCase() === name.toLowerCase());

// A chat with the space it is in: Private, if its own was deleted.
export const sorted = (c) => ({ ...c, workspace: there().some((s) => s.id === c.workspace) ? c.workspace : 'private' });
export const spacesOf = (chats) => there().map(({ id, name }) => {
  const all = chats.filter((c) => sorted(c).workspace === id);
  return { id, name, chats: all.length, unread: all.filter((c) => !c.state || c.state === 'pinned').reduce((n, c) => n + c.unread, 0) };
});

// The chats the filter lets through.
export const letThrough = (chats, { view, network, workspace }) => chats.map(sorted).filter((c) => (!workspace || c.workspace === workspace) && (!network || c.network === network)
  && ({ review: !!c.sorted_by_agent, reply: c.last_message.from !== 'me', unread: c.unread > 0, official: ['elster', 'ba', 'gmail'].includes(c.network) }[view] ?? true));

export function space(cmd, args, chats) {
  switch (cmd) {
    case 'add_space': {
      if (called(args.name)) throw `there is a space “${called(args.name).name}” already`;
      const s = { id: args.name.toLowerCase(), name: args.name };
      every.push(s);
      return s;
    }
    case 'rename_space': {
      const s = there().find((x) => x.id === args.id), other = called(args.name);
      if (other && other !== s) throw `there is a space “${other.name}” already`;
      const id = ['work', 'private'].includes(s.id) ? s.id : args.name.toLowerCase();
      for (const c of chats) if (c.workspace === s.id) c.workspace = id;
      const now = { ...Object.assign(s, { id, name: args.name }) };
      return slow ? new Promise((r) => setTimeout(r, slow, now)) : now;
    }
    case 'delete_space': every.find((s) => s.id === args.id).gone = args.on; return null;
    default: return undefined;
  }
}

export async function filtering({ page, check, out, chats, calls, latest }) {
  const flat = (all) => all.map((t) => t.replace(/\s+/g, ' ').trim()).join();
  const names = () => page.locator('#chats .row .name').allInnerTexts().then(flat);
  const shows = (want) => page.waitForFunction((x) => [...document.querySelectorAll('#chats .row .name')].map((n) => n.textContent).join() === x, want, { timeout: 3000 }).then(() => true, () => false);
  const chips = () => page.locator('.chip').allInnerTexts().then(flat);
  const line = (n) => page.locator('.menu').getByRole('menuitemradio', { name: n });
  const item = (n) => page.locator('.menu').getByRole('menuitem', { name: n });
  const ticked = () => page.locator('.menu [aria-checked=true]').evaluateAll((all) => all.map((b) => b.ariaLabel || b.querySelector('span:not(.network)').textContent).join());
  const tags = () => page.locator('#chats .tag').allInnerTexts().then(flat);
  const filter = async () => { await page.keyboard.press('Shift+Meta+f'); await page.locator('.menu[aria-label=Filter]').waitFor(); };
  const all = 'Jonas Weber,🏡 Family & friends,Lea Krause';
  const lea = chats[2];

  // Nothing is left out until you say so.
  check((await names()) === all && !(await page.locator('.chip').count()) && (await page.locator('#filter').getAttribute('aria-pressed')) === 'false', 'the list has all chats');
  check((await tags()) === 'Work', 'a chat that isn’t in Private says where it is');
  await page.locator('#filter').click();
  const lines = flat(await page.locator('.menu > button').allInnerTexts());
  check(lines === 'All chats ⇧⌘A,Work 1 new ⌥⌘2,Private 2 new ⌥⌘3,New space…,Needs reply ⇧⌘R,Unread ⇧⌘U,Official mail ⇧⌘O', 'the filter has the spaces with what is new, and their keys: ' + lines);
  check((await page.locator('.menu .logos button').evaluateAll((b) => b.map((x) => x.ariaLabel).join())) === 'LinkedIn,WhatsApp,Signal' && (await ticked()) === 'All chats', 'and the networks in one row');
  await page.screenshot({ path: join(out, '4-filter.png') });

  // It stays open, so things can be put together.
  await line('Private').click();
  check(await shows('🏡 Family & friends,Lea Krause') && (await ticked()) === 'Private' && !(await tags()), 'a space shows only its chats, without saying it on each');
  await line('Signal').click();
  check(await shows('Lea Krause') && (await ticked()) === 'Private,Signal', 'a network goes with it');
  await line('Signal').click();
  await line('Unread').click();
  check(await shows('🏡 Family & friends') && (await ticked()) === 'Private,Unread', 'a second click takes it away, and Unread goes with it too');
  check((await page.evaluate(() => document.activeElement.dataset.id)) === 'view unread', 'and the keyboard stays where it was');
  await page.keyboard.press('Alt+Meta+2');
  check(await shows('Jonas Weber') && (await ticked()) === 'Work,Unread', 'the keys on it work while it is open');
  await page.screenshot({ path: join(out, '4-filter-on.png') });
  await page.locator('#filter').click();
  check(!(await page.locator('.menu').count()) && (await chips()) === 'Work,Unread' && (await page.locator('#filter').getAttribute('aria-pressed')) === 'true', 'what is on stands below the search');

  // A search looks only there too, and says so.
  check((await page.locator('#q').getAttribute('placeholder')) === 'Search in Work', 'the search says where it looks');
  await page.fill('#q', 'thursday');
  await page.locator('.hit').first().waitFor();
  const { view, network, workspace } = latest.search;
  check((await page.locator('.hit').count()) === 2 && view === 'unread' && !network && workspace === 'work', 'messages are found there, and nowhere else');
  await page.fill('#q', 'family');
  await page.getByText('Nothing found here.').waitFor();
  await page.screenshot({ path: join(out, '4-nothing-here.png') });
  await page.getByRole('button', { name: 'Search all chats' }).click();
  check(await page.locator('#chats .row', { hasText: 'Family' }).waitFor().then(() => true, () => false) && !(await page.locator('.chip').count()), 'what isn’t there is one click away');
  await page.fill('#q', '');
  await shows(all);

  // Keys, and the crosses.
  await page.keyboard.press('Alt+Meta+3');
  await page.keyboard.press('Shift+Meta+r');
  await shows('🏡 Family & friends');
  check((await chips()) === 'Private,Needs reply', 'the keys put a space and a view together');
  await page.getByRole('button', { name: 'Without Needs reply' }).click();
  check(await shows('🏡 Family & friends,Lea Krause') && (await chips()) === 'Private', 'a cross takes one of them off');
  await page.keyboard.press('Shift+Meta+a');
  check(await shows(all) && !(await page.locator('.chip').count()), '⇧⌘A shows all chats');

  // A space of your own.
  await filter();
  await item('New space…').click();
  await page.keyboard.type('Climbing');
  await page.screenshot({ path: join(out, '4-new-space.png') });
  await page.keyboard.press('Enter');
  await page.getByText('No chats here yet.').waitFor();
  check((await chips()) === 'Climbing', 'a new space is shown at once');
  await page.screenshot({ path: join(out, '4-empty-space.png') });
  await page.getByRole('button', { name: 'Show all chats' }).click();
  await shows(all);
  const row = page.locator('.row', { hasText: 'Lea Krause' });
  await row.click();
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause');
  const says = (t) => page.waitForFunction((x) => document.querySelector('#marks')?.textContent === x, t, { timeout: 3000 }).then(() => true, () => false);
  await row.click({ button: 'right' });
  await item('Move to…').click();
  const places = flat(await page.locator('.menu > button').allInnerTexts());
  check(places === 'Work 1,Private 2,Climbing 3,New space… N' && (await ticked()) === 'Private', 'a chat can go into each of them, with a digit: ' + places);
  await page.screenshot({ path: join(out, '4-move.png') });
  await page.keyboard.press('3');
  check(await says('Climbing') && lea.workspace === 'climbing' && (await page.locator('.toast span').first().innerText()) === 'Moved to Climbing' && (await tags()) === 'Work,Climbing', 'the header and the list say where it is');
  await page.keyboard.press('Meta+z');
  check(await says('') && lea.workspace === 'private', '⌘Z takes it back');
  const moves = () => calls.filter((c) => c === 'set_workspace').length, before = moves();
  await page.keyboard.press('Alt+Meta+m');
  await page.keyboard.press('2');
  await page.waitForTimeout(200);
  check(moves() === before + 1 && latest.set_workspace.workspace === 'private' && !(await page.locator('.toast').count()), 'where it is already is an answer too, that agents keep to');
  await page.keyboard.press('Alt+Meta+m');
  await page.keyboard.press('n');
  await page.keyboard.type('Bo <b>&</b> Co');
  await page.keyboard.press('Enter');
  check(await says('Bo <b>&</b> Co') && lea.workspace === 'bo <b>&</b> co' && !(await page.locator('#marks b, #chats .tag b').count()), 'or into a new one, whose name is only text');
  await page.keyboard.press('Alt+Meta+m');
  await page.keyboard.press('n');
  await page.keyboard.type('climbing');
  await page.keyboard.press('Enter');
  check(await says('Climbing') && there().length === 4, 'a name that is there already means that one');

  // Its name, and its end.
  const spaceMenu = async (name) => { await filter(); await line(name).click({ button: 'right' }); };
  await page.keyboard.press('Alt+Meta+4');
  await spaceMenu('Climbing');
  await item('Rename…').click();
  await page.keyboard.type('Climbing on Thursdays with all');
  await page.keyboard.press('Enter');
  check(await says('Climbing on Thursdays with all') && await shows('Lea Krause') && (await chips()) === 'Climbing on Thursdays with all', 'a space gets another name and keeps its chats, also while the filter shows it');
  await page.keyboard.press('Shift+Meta+a');
  await shows(all);
  const wide = await page.locator('.row', { hasText: 'Lea Krause' }).evaluate((r) => [r.querySelector('.tag').offsetWidth <= 84, r.querySelector('.name').scrollWidth <= r.querySelector('.name').clientWidth, r.scrollWidth <= r.clientWidth].join());
  check(wide === 'true,true,true', 'a long one leaves room for the chat’s name ' + wide);
  await page.screenshot({ path: join(out, '4-long-name.png') });
  await spaceMenu('Climbing');
  await item('Rename…').click();
  await page.keyboard.type('work');
  await page.keyboard.press('Enter');
  check((await page.locator('.notice.bad').innerText()).includes('There is already a space called “Work”.'), 'no two have the same name');
  await page.locator('#notice button').click();
  await spaceMenu('Climbing');
  await item('Rename…').click();
  await page.keyboard.type('Climbing');
  await page.keyboard.press('Enter');
  await says('Climbing');
  await page.keyboard.press('Alt+Meta+4');
  await spaceMenu('Climbing');
  check((await item('Delete space').innerText()).replace(/\s+/g, ' ').trim() === 'Delete space Chats go to Private', 'before it is deleted, it says where its chats go');
  await page.screenshot({ path: join(out, '4-space-menu.png') });
  await item('Delete space').click();
  check(await says('') && await shows(all) && !(await page.locator('.chip').count()), 'its chats are in Private then, and the list has all again');
  await page.keyboard.press('Meta+z');
  check(await says('Climbing') && (await tags()) === 'Work,Climbing', '⌘Z brings it back with them');
  await spaceMenu('Private');
  check(flat(await page.locator('.menu > button').allInnerTexts()) === 'Rename…', 'Private can have another name, but it stays');
  await page.keyboard.press('Escape');

  // A command can do all of it as well, while you look at one.
  await page.keyboard.press('Alt+Meta+4');
  await shows('Lea Krause');
  space('rename_space', { id: 'climbing', name: 'Boulders' }, chats);
  await page.evaluate(() => changed());
  check(await says('Boulders') && await shows(all) && (await tags()) === 'Work,Boulders', 'what a command renames is drawn anew');
  // Also with the filter open: its lines are from before.
  await filter();
  space('rename_space', { id: 'boulders', name: 'Climbing' }, chats);
  await page.evaluate(() => refreshStatus());
  await line('Boulders').click();
  // The list is still the old one until the answer is there; the chip goes with it.
  const off = await page.locator('.chip').waitFor({ state: 'detached', timeout: 3000 }).then(() => true, () => false);
  check(off && await shows(all), 'a space that is gone leaves no empty list behind');
  await page.keyboard.press('Escape');
  // The window hears of its own renaming before the answer is there.
  await page.keyboard.press('Alt+Meta+4');
  await shows('Lea Krause');
  await spaceMenu('Climbing');
  await item('Rename…').click();
  await page.keyboard.type('Boulders');
  slow = 400;
  await page.keyboard.press('Enter');
  await page.waitForTimeout(150);
  await page.evaluate(() => refreshStatus());
  await page.waitForTimeout(400);
  slow = 0;
  check(await shows('Lea Krause') && (await chips()) === 'Boulders', 'renaming keeps the filter, whoever is first with the news');
  await page.keyboard.press('Shift+Meta+a');
  await shows(all);
  space('rename_space', { id: 'boulders', name: 'Climbing' }, chats);
  space('delete_space', { id: 'bo <b>&</b> co', on: true }, chats);
  lea.workspace = 'private';
  await page.evaluate(() => refresh().then(refreshHead));
  await says('');
}
