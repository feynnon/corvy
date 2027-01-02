// The locked chats in the window, for ui-smoke.mjs: a stand-in for what the app knows and
// does (app/src-tauri/src/locked.rs, crates/inbox/src/locks.rs), and the checks.
import { join } from 'node:path';
import { keptIn } from './drafts.mjs';
import { askedFor } from './files.mjs';
import { mic } from './voice.mjs';

const locked = new Set();
let isOpen = false;
let says = true; // what Touch ID answers; a text is an error
let slow = 0; // ms until the app has locked a chat

export const asLocked = (c) => (locked.has(c.chat_id) ? { ...c, locked: true } : c);
const unread = (all) => all.filter((c) => c.state !== 'muted').reduce((n, c) => n + c.unread, 0);
// The chats a list or a search may have: the locked ones only in their folder.
export function inSight(chats, { view } = {}) {
  if (view !== 'locked') return chats.filter((c) => !locked.has(c.chat_id));
  if (!isOpen) throw 'the locked chats are shut';
  return chats.filter((c) => locked.has(c.chat_id)).map(asLocked);
}
// What is written down for a locked chat the window gets only with its folder.
export const mayHave = (chat) => isOpen || !locked.has(chat);
export const shut = (chats) => { const all = chats.filter((c) => locked.has(c.chat_id)); return { chats: all.length, unread: unread(all) }; };

const ask = () => { if (typeof says === 'string') throw says; return says; };
export function lockable(cmd, args) {
  switch (cmd) {
    case 'chat': return locked.has(args.chatId) && !isOpen ? { shut: true } : undefined;
    case 'read_chat': if (locked.has(args.chatId) && !isOpen) throw `no chat ${args.chatId}`; return undefined;
    case 'open_locked': return (isOpen = ask());
    case 'close_locked': isOpen = false; return null;
    case 'lock_chat': {
      if (args.on && typeof says === 'string') throw says;
      if (!args.on && !isOpen && !ask()) return false;
      locked[args.on ? 'add' : 'delete'](args.chatId);
      return slow ? new Promise((r) => setTimeout(r, slow, true)) : true;
    }
    default: return undefined;
  }
}

export async function locking({ page, check, out, chats, calls, open }) {
  const [jonas, family, lea] = chats, all = [jonas, family, lea].map((c) => c.title).join();
  const names = () => page.locator('#chats .row .name').allInnerTexts().then((t) => t.join());
  const shows = (want) => page.waitForFunction((x) => [...document.querySelectorAll('#chats .row .name')].map((n) => n.textContent).join() === x, want, { timeout: 3000 }).then(() => true, () => false);
  const folder = page.locator('#chats .folder'), line = async () => (await folder.count()) ? (await folder.innerText()).replace(/\s+/g, ' ').trim() : null;
  const row = (c) => page.locator('#chats .row', { hasText: c.title });
  const menu = async (c, name) => { await row(c).click({ button: 'right' }); await page.getByRole('menuitem', { name }).click(); };
  const nothing = () => page.locator('#chat').innerText().then((t) => t.trim() === 'Pick a chat.');
  const undo = () => page.locator('.toast').getByRole('button', { name: 'Undo' }).click();
  // Anything that scrolls puts a hint off until the pointer comes back.
  const hint = async (name, says) => {
    for (let n = 0; n < 4; n++) {
      await page.mouse.move(600, 600);
      await page.getByRole('menuitem', { name }).hover();
      if (await page.locator('#hint', { hasText: says }).waitFor({ timeout: 1500 }).then(() => true, () => false)) return true;
    }
    return false;
  };
  // How often the window has told the app to shut the folder, which it hears a little later.
  const told = () => calls.filter((c) => c === 'close_locked').length;
  const hears = async (was) => { for (let i = 0; i < 100 && told() === was; i++) await page.waitForTimeout(20); return told() > was; };
  const before = await names();

  check((await line()) === null, 'while no chat is locked, nothing says that chats can be');
  family.unread = 2;
  await open(family.title);
  await page.fill('#reply', 'half a sentence');
  slow = 300;
  await page.getByRole('button', { name: 'More for this chat' }).click();
  check(await hint('Lock chat', 'Opens with Touch ID'), 'before you lock one, it says what that means');
  await page.screenshot({ path: join(out, '4-lock-hint.png') });
  await page.getByRole('menuitem', { name: 'Lock chat' }).click();
  check(await nothing(), 'locked, a chat that is open is gone at once, before the app has answered');
  check(await shows([jonas, lea].map((c) => c.title).join()), 'and from the list: ' + (await names()));
  slow = 0;
  await page.locator('.toast', { hasText: 'Chat locked' }).waitFor();
  check((await line()) === 'Locked chats 2 new' && (await page.evaluate(() => $('chats').firstElementChild.matches('.folder'))), 'above all others one line stands for it, with what is new there: ' + (await line()));
  await page.screenshot({ path: join(out, '4-locked-line.png') });

  // Nowhere else.
  await page.fill('#q', 'Family');
  await page.locator('#chats .empty').waitFor();
  check(!(await names()).includes('Family') && (await line()) === null, 'a search doesn’t find it');
  await page.fill('#q', '');
  await shows([jonas, lea].map((c) => c.title).join());
  await page.keyboard.press('Meta+Shift+u');
  check(!(await shows(family.title)) && (await line()) === null, 'no filter shows it');
  await page.keyboard.press('Meta+Shift+a');
  await shows([jonas, lea].map((c) => c.title).join());

  // Who isn't the user stays outside, and hears nothing that the dialog hasn't said.
  says = false;
  await folder.click();
  await page.waitForTimeout(50);
  check((await names()) === [jonas, lea].map((c) => c.title).join() && !(await page.locator('#notice').innerText()), 'without Touch ID or the password it stays shut');
  says = '{"no":"no-password-to-lock","because":"Passcode not set."}';
  await menu(lea, 'Lock chat');
  await page.locator('#notice .bad').waitFor();
  check((await page.locator('#notice').innerText()).startsWith('Chat not locked. First set a password') && await shows([jonas, lea].map((c) => c.title).join()) && (await line()) === 'Locked chats 2 new', 'a Mac without a password locks none, and the chat is back');
  await page.screenshot({ path: join(out, '4-lock-no-password.png') });
  await page.locator('#notice').getByRole('button', { name: 'Dismiss' }).click();
  says = '{"no":"no-password-to-open","because":"Passcode not set."}';
  await folder.click();
  await page.locator('#notice .bad').waitFor();
  check((await page.locator('#notice').innerText()).startsWith('To open locked chats, set a password') && await shows([jonas, lea].map((c) => c.title).join()), 'nor does one whose password is gone open them');
  await page.locator('#notice').getByRole('button', { name: 'Dismiss' }).click();

  says = true;
  await open(lea.title);
  await folder.click();
  check(await shows(family.title), 'with it, the folder shows its chats and no other');
  check((await line()) === 'Locked chats esc' && (await page.locator('#q').getAttribute('placeholder')) === 'Search locked chats' && !(await page.locator('.chip').count()), 'its name leads back, and the search looks only there');
  check((await page.locator('#chat .title').innerText()) === lea.title, 'the chat that was open stays');
  await open(family.title);
  check((await page.inputValue('#reply')) === 'half a sentence', 'what you began to write there has waited');
  await page.fill('#reply', '');
  await page.screenshot({ path: join(out, '4-locked-open.png') });
  await page.getByRole('button', { name: 'More for this chat' }).click();
  const lines = (await page.locator('.menu [role=menuitem]').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ').trim());
  check(lines.slice(-2).join() === 'Unlock chat,Kept from agents While locked', 'its menu takes it out again, and says that agents don’t read it: ' + lines);
  check(await hint('Unlock chat', 'Back to your other chats'), 'and before you unlock one, too');
  await page.screenshot({ path: join(out, '4-locked-menu.png') });
  await page.keyboard.press('Escape');
  check(await shows(family.title), 'esc closes the menu first');

  // Each way out.
  const ways = [
    ['esc', () => page.keyboard.press('Escape')],
    ['its name', () => folder.click()],
    ['a closed window or a locked screen', () => page.evaluate(() => window.__heard['locked-shut']())],
    ['the filter', async () => { await page.keyboard.press('Meta+Shift+a'); }],
  ];
  for (const [how, leave] of ways) {
    if (!(await shows(family.title))) { await folder.click(); await shows(family.title); await open(family.title); }
    const was = told();
    await leave();
    const left = await page.evaluate(() => ({ text: document.body.innerText, messages: state.messages, info: state.info, view: state.view }));
    const gone = [!left.text.includes('Paula'), !left.text.includes('Family'), !left.messages, !left.info, left.view === 'all', await nothing(), await hears(was)];
    check(gone.every(Boolean), `${how} leaves it, and nothing of it is left in the window: ${gone}`);
    check(await shows([jonas, lea].map((c) => c.title).join()) && (await line()) === 'Locked chats 2 new', 'the other chats are back');
  }

  // What is large, what is on its way and what is said somewhere else.
  await folder.click();
  await shows(family.title);
  await open(family.title);
  await page.evaluate(() => {
    notice(words('not-sent-in', { chat: titleOf(state.shown) }), true);
    window.__heard.typing({ payload: { chat_id: state.shown, people: [{ name: 'Paula Weber', picture: null }] } });
    window.__heard.person({ payload: { chat_id: state.shown, online: true, last_seen: 0 } });
    locations.open({ id: '$far', from: 'Paula', at: new Date().toISOString(), place: { at: [52.5, 13.4], name: 'Paula’s garden' } });
  });
  check((await page.locator('#notice').innerText()).startsWith('In a locked chat: Not sent.'), 'what went wrong in a locked chat doesn’t say in which');
  await page.locator('.atlas[open]').waitFor();
  const types = () => page.evaluate((id) => typing.line({ chat_id: id, kind: 'group' }), family.chat_id);
  const is = () => page.evaluate((id) => online.line(id), family.chat_id);
  const typed = await types(), here = await is();
  await page.evaluate(() => window.__heard['locked-shut']());
  check(typed === 'Paula is typing…' && (await types()) === '', 'who was typing in one is forgotten: ' + typed);
  check(here === 'online' && (await is()) === '', 'and who was online: ' + here);
  check(!(await page.locator('.atlas[open]').count()) && !(await page.locator('.atlas').textContent()).includes('garden'), 'a large map goes with the folder');
  await page.evaluate(() => $('notice').replaceChildren());
  await open(lea.title);
  await folder.click();
  await shows(family.title);
  for (const how of ['comes', 'is refused']) { // it is shut before the chat is there
    const was = told();
    const late = await page.evaluate(async ([id, how]) => {
      const { core } = window.__TAURI__, real = core.invoke, was = state.shown, seen = $('chat').textContent, c = state.chats[0];
      let now;
      core.invoke = (cmd, args) => (cmd !== 'read_chat' || args.chatId !== id ? real(cmd, args) : new Promise((done, no) => { now = () => (how === 'comes' ? done({ chat: { ...c, chat_id: id, title: 'Family', locked: true }, messages: [], more_before: false }) : no('no chat')); }));
      const coming = openChat(id);
      window.__heard['locked-shut']();
      now();
      await coming;
      core.invoke = real;
      return [!!was && state.shown === was, state.chat === was, $('chat').textContent === seen].join();
    }, [family.chat_id, how]);
    check(late === 'true,true,true', `a chat that ${how} when the folder is shut already leaves the one before in its place: ${late}`);
    await hears(was);
    await folder.click();
    await shows(family.title);
  }
  await page.keyboard.press('Escape');
  await shows([jonas, lea].map((c) => c.title).join());
  await page.evaluate(() => { closeChat(); });
  const offered = await page.evaluate((id) => { forward.knows([{ chat_id: id, title: 'Family' }, { chat_id: '!other:x', title: 'Other' }]); forward.forget(id); return [forward.name(id), forward.name('!other:x')].join(); }, family.chat_id);
  check(offered === ',Other', 'nothing is offered to be forwarded to it');
  await page.evaluate(() => changed());

  // Settings lead back to the chat before, but not into the folder.
  await folder.click();
  await shows(family.title);
  await open(family.title);
  await page.keyboard.press('Meta+,');
  await page.locator('.srow').first().waitFor();
  await page.evaluate(() => window.__heard['locked-shut']());
  await page.keyboard.press('Escape');
  check(await nothing() && !(await page.locator('.error').count()), 'nor do the settings lead back into it');

  // Locked on the phone while it is open here.
  await open(lea.title);
  locked.add(lea.chat_id);
  await page.evaluate(() => changed());
  await page.waitForFunction(() => !state.info);
  check(await nothing() && await shows(jonas.title), 'locked on the phone, an open chat goes here, too');

  // What you had begun to write there before Corvy was started again comes with the folder.
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  await open(family.title);
  await page.fill('#reply', 'the other half');
  for (let i = 0; i < 100 && keptIn(family.chat_id) !== 'the other half'; i++) await page.waitForTimeout(20);
  isOpen = false;
  await page.reload();
  await shows(jonas.title);
  const has = () => page.evaluate((id) => drafts.get(id) ?? null, family.chat_id);
  const early = await has();
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  await open(family.title);
  check(early === null && (await page.waitForFunction(() => $('reply').value === 'the other half', null, { timeout: 3000 }).then(() => true, () => false)), 'a draft in a locked chat comes with the folder, not before');
  // Taken out, it doesn't come back with the next time, however fast that is.
  await page.fill('#reply', '');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await shows(jonas.title);
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  check((await has()) !== 'the other half', 'and what you took out of it stays out');
  // Nor is it lost if you had dictated something there that isn't written down yet.
  const until = async (is) => { for (let i = 0; i < 100 && !is(); i++) await page.waitForTimeout(20); return is(); };
  await open(family.title);
  await page.fill('#reply', 'What I wrote');
  await until(() => keptIn(family.chat_id) === 'What I wrote');
  const written = () => mic.asked.some((a) => a.cmd === 'write_down' && a.id === 'v1960'), gone = () => askedFor('detach').some((a) => a.id === 'v1960');
  mic.left = [{ chat_id: family.chat_id, to_text: true, card: { id: 'v1960', name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: 4000 } }];
  mic.words = () => 'and what I said';
  isOpen = false;
  await page.reload();
  await shows(jonas.title);
  await page.waitForTimeout(400);
  check(!written() && !gone() && keptIn(family.chat_id) === 'What I wrote', 'what was dictated in a locked chat before a restart waits for the folder, and changes nothing there: ' + keptIn(family.chat_id));
  mic.left = [];
  await folder.click();
  check(await until(() => keptIn(family.chat_id) === 'What I wrote and what I said') && await until(gone), 'then it goes behind what was written, and only then is its sound gone: ' + keptIn(family.chat_id));
  mic.words = () => '';
  await shows([family, lea].map((c) => c.title).join());
  await open(family.title);
  check((await page.inputValue('#reply')) === 'What I wrote and what I said', 'and stands in the field');
  // What the window hears about a message of a shut chat comes without its words.
  const still = await page.evaluate((id) => {
    setGoing(id, [{ id: 'half', at: Date.now(), text: 'Half', to: null }]);
    heard({ chat_id: id, n: (lastHeard.get(id) || 0) + 1, out: [{ id: 'half', at: Date.now(), reply_to: null, waits: false, failed: 'no-network', event_id: null }] });
    const [o] = goingIn(id), now = [o.text, !!o.failed, o.posted].join();
    setGoing(id, []);
    return now;
  }, family.chat_id);
  check(still === 'Half,true,true', 'what becomes of a message there is heard without its words, and doesn’t take them away: ' + still);
  await page.fill('#reply', 'From the folder');
  await until(() => keptIn(family.chat_id) === 'From the folder');
  isOpen = false;
  await page.reload();
  await shows(jonas.title);
  // However the window comes to have a text there by then: neither goes.
  await page.evaluate((id) => { drafts.set(id, 'and something else'); }, family.chat_id);
  await page.waitForTimeout(400);
  const before_it = keptIn(family.chat_id);
  locked.delete(family.chat_id); // on the phone
  await page.evaluate(() => changed());
  check(await shows([jonas, family].map((c) => c.title).join()) && await until(() => keptIn(family.chat_id) === 'From the folder\nand something else') && before_it === 'From the folder', 'taken out on the phone, a chat brings what you had begun there, and nothing is written over: ' + JSON.stringify([before_it, keptIn(family.chat_id)]));
  locked.add(family.chat_id);
  await page.evaluate(() => changed());
  await shows(jonas.title);
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  await open(family.title);
  await page.fill('#reply', '');
  await until(() => !keptIn(family.chat_id));
  await page.evaluate(() => $('notice').replaceChildren());
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await shows(jonas.title);

  // Out again: only from the folder, or with Touch ID.
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  await menu(family, 'Unlock chat');
  check(await shows(lea.title), 'unlocked, it leaves the folder');
  await menu(lea, 'Unlock chat');
  check(await shows(before) && (await line()) === null, 'with the last one the folder goes: ' + (await names()));
  await undo();
  check(await shows([jonas, family].map((c) => c.title).join()), 'Undo locks it again');
  await menu(family, 'Lock chat');
  await page.locator('.toast', { hasText: 'Chat locked' }).waitFor();
  says = false;
  await undo();
  await page.waitForTimeout(50);
  check(await shows(jonas.title), 'undoing a lock asks who you are');
  says = true;
  await folder.click();
  await shows([family, lea].map((c) => c.title).join());
  for (const c of [family, lea]) await menu(c, 'Unlock chat');
  check(await shows(all) || (await names()) === before, 'and all is as it was');

  // While you look at what an agent sorted, with its reasons.
  await open(jonas.title);
  for (const c of [jonas, lea]) c.sorted_by_agent = { reason: `Writes about ${c.title}`, reviewed: false };
  await page.evaluate(() => changed());
  await page.locator('#review button', { hasText: 'Check sorting' }).click();
  await shows([jonas, lea].map((c) => c.title).join());
  const space = lea.workspace;
  await row(lea).locator('.where').click();
  await page.locator('.menu').getByRole('menuitemradio', { name: 'Work' }).click();
  await page.waitForSelector('.row.decided');
  locked.add(lea.chat_id); // on the phone
  await page.evaluate(() => changed());
  check(await shows(jonas.title) && !(await page.locator('#chats').innerText()).includes('Writes about Lea'), 'a chat you have sorted goes from that list too when it is locked');
  await page.getByRole('button', { name: 'More for this chat' }).click();
  slow = 1500;
  await page.getByRole('menuitem', { name: 'Lock chat' }).click();
  check(await page.waitForFunction(() => !$('chats').textContent.includes('Jonas'), null, { timeout: 1000 }).then(() => true, () => false), 'and if you lock it there, before the app has answered');
  slow = 0;
  await page.locator('.toast', { hasText: 'Chat locked' }).waitFor();
  locked.clear();
  for (const c of [jonas, lea]) delete c.sorted_by_agent;
  lea.workspace = space;
  await page.keyboard.press('Meta+Shift+a');
  await shows(before);
  await open(jonas.title);
}
