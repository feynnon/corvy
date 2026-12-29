// Dictating, part of ui-smoke.mjs: a stand-in for Sokki, and what the window does
// with its words. All made up.
import { join } from 'node:path';

export const sokki = { here: true, runs: true, asked: [] };
export function dictating(cmd, args) {
  if (cmd === 'can_dictate') return sokki.here;
  if (cmd !== 'dictate') return undefined;
  if (!sokki.runs) throw 'Sokki isn’t running. Open it to dictate.';
  sokki.asked.push(args.on);
  return null;
}

const WORDS = 'The parcel is downstairs with the neighbours.';

export async function dictate({ page, check, out, sent, open }) {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const asked = async (list) => { for (let i = 0; i < 40 && String(sokki.asked) !== String(list); i++) await wait(50); const got = String(sokki.asked); sokki.asked.length = 0; return got === String(list); };
  const listens = (on) => page.evaluate((on) => window.__heard.dictation({ payload: on }), on);
  // As Sokki does it: ⌘V into whatever has the cursor. With `submit`, ↩ 50 ms later.
  const pastes = (text, submit) => page.evaluate(async ([text, submit]) => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', text);
    if (document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))) document.execCommand('insertText', false, text);
    if (!submit) return;
    await new Promise((r) => setTimeout(r, 50));
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
  }, [text, submit]);
  const button = page.locator('#dictate');
  const says = () => button.innerText().then((t) => t.replace(/\s+/g, ' ').trim());
  const field = () => page.inputValue('#reply');
  const card = (name) => page.locator('.compose').screenshot({ path: join(out, name) });

  await open('Lea');
  const before = sent.length;
  check((await says()) === 'Dictate ⌘D', 'one button for speaking, with its key');
  await card('d0-rest.png');
  await page.fill('#reply', 'Hi Lea, bye');
  await page.evaluate(() => document.getElementById('reply').setSelectionRange(8, 8));
  await page.keyboard.press('Meta+d');
  check(await asked([true]) && (await says()) === 'Dictate ⌘D', '⌘D asks Sokki to listen');
  await listens(true);
  check((await says()) === 'Stop ⌘D', 'and the button stops it once Sokki listens');
  await card('d1-listening.png');
  await page.screenshot({ path: join(out, 'd1-listening-window.png') });
  await page.keyboard.press('Enter');
  check(await asked([false]) && (await says()) === 'Writing… ⌘D', '↩ ends it');
  await listens(false);
  await page.keyboard.press('Enter');
  await pastes(WORDS + ' ', true);
  check((await field()) === `Hi Lea, ${WORDS} bye` && (await says()) === 'Dictate ⌘D', 'the words go where the cursor is');
  await wait(100);
  check(sent.length === before, 'nothing is sent, also if ↩ comes before the words or right with them');
  await wait(500);
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => !document.getElementById('reply').value);
  check(sent.length === before + 1 && sent.at(-1).text === `Hi Lea, ${WORDS} bye`, 'then ↩ sends them');

  // To another chat before the words are there: they stay with the one they are for.
  await page.fill('#reply', 'Hi Lea!');
  await button.click();
  await listens(true);
  await open('Family');
  check(await asked([true, false]), 'going to another chat ends dictating');
  await page.fill('#reply', 'Hi all');
  await pastes(WORDS, true);
  await wait(100);
  check((await field()) === 'Hi all' && sent.length === before + 1 && (await page.locator('.notice').innerText()).includes('waits in the chat it is for'), 'its words don’t get into the other one, nor send what is there');
  await wait(500);
  await page.fill('#reply', '');
  await open('Lea');
  check((await field()) === `Hi Lea! ${WORDS}`, 'they wait in their own');
  await page.fill('#reply', '');

  // With Sokki's own key, started and stopped.
  await listens(true);
  check((await says()) === 'Stop ⌘D', 'started with Sokki’s key, it looks the same');
  await listens(false);
  await open('Family');
  await pastes(WORDS);
  check((await field()) === '', 'and the words stay in their chat as well');
  await open('Lea');
  check((await field()) === WORDS, 'where they are now');
  await page.fill('#reply', '');
  await page.evaluate(() => { document.hasFocus = () => false; });
  await listens(true);
  check((await says()) === 'Dictate ⌘D', 'dictating into another app is none of Corvy’s business');
  await listens(false);
  await page.evaluate(() => { delete document.hasFocus; });
  await pastes('a link');
  check((await field()) === 'a link', 'and an ordinary paste stays one');

  // Nothing was said.
  // Two questions right after each other can overtake one another on their way here.
  const heard = async (n) => { for (let i = 0; i < 100 && sokki.asked.length < n; i++) await wait(20); };
  await wait(500);
  await page.keyboard.press('Meta+d');
  await heard(1);
  await listens(true);
  await page.keyboard.press('Meta+d');
  await heard(2);
  await listens(false);
  await page.keyboard.press('Meta+d');
  check(await asked([true, false, true]), 'if no words come, you can start again at once');
  await listens(true);
  await page.keyboard.press('Enter');
  await listens(false);
  await wait(8200);
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => !document.getElementById('reply').value);
  check(sent.at(-1).text === 'a link', 'and ↩ sends again after a while');

  await page.setViewportSize({ width: 760, height: 480 });
  check(await page.evaluate(() => [...document.querySelectorAll('.compose, .compose button')].every((e) => e.scrollWidth <= e.clientWidth + 1 && e.getBoundingClientRect().right <= document.querySelector('.compose').getBoundingClientRect().right + 1)), 'it fits the smallest window');
  await page.setViewportSize({ width: 1280, height: 800 });

  sokki.asked.length = 0;
  sokki.runs = false;
  await page.keyboard.press('Meta+d');
  await page.waitForFunction(() => document.querySelector('.notice.bad')?.textContent.includes('Sokki isn’t running'));
  check((await says()) === 'Dictate ⌘D', 'it says when Sokki isn’t running');
  await page.locator('.notice .act').click();

  // A Mac without Sokki.
  sokki.here = false;
  await page.reload();
  await open('Lea');
  await page.keyboard.press('Meta+d');
  await wait(200);
  check(!(await button.isVisible()) && !(await page.locator('.notice').count()) && !sokki.asked.length, 'without Sokki there is no button, no key and no complaint');
  await card('d2-no-sokki.png');
  sokki.here = sokki.runs = true;
  await page.evaluate(() => dispatchEvent(new Event('focus')));
  await button.waitFor();
  await page.keyboard.press('Meta+d');
  check(await asked([true]), 'once it is installed, both are there without a restart');
}
