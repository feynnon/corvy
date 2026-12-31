// Dictating, part of ui-smoke.mjs: what is recorded (voice.mjs has the stand-in for
// that) becomes words in the field. All made up, nothing listens.
import { join } from 'node:path';
import { askedFor } from './files.mjs';
import { server } from './outbox.mjs';
import { mic } from './voice.mjs';
import { switchTo } from './settings.mjs';

export async function dictating({ page, check, out, open }) {
  const asked = (cmd) => mic.asked.filter((a) => a.cmd === cmd), last = () => `v${mic.last}`;
  const waits = () => { let done; const until = new Promise((r) => { done = r; }); return [until, done]; };
  const until = async (is) => { for (let i = 0; i < 300; i++) { if (await is()) return true; await page.waitForTimeout(10); } return false; };
  const plain = (t) => t.replace(/\s+/g, ' ').trim();
  const lines = () => page.locator('#files').innerText().then(plain), button = () => page.locator('#dictate').innerText().then(plain);
  const wrong = () => page.evaluate(() => document.querySelector('#unsent > div')?.innerText || '');
  const field = () => page.inputValue('#reply'), posted = () => server.posts.length;
  const press = () => page.keyboard.press('Meta+d'), listens = () => until(() => page.evaluate(() => !!live?.id));
  const speak = (to) => page.evaluate(([to, id]) => { for (let t = 0; t < to; t += 0.05) window.__heard.recording({ payload: { id, seconds: t, level: Math.round(40 + 35 * Math.sin(t * 9)) } }); }, [to, last()]);
  const tell = (payload) => page.evaluate((payload) => window.__heard.recording({ payload }), payload);
  const say = async (seconds = 3) => { await press(); await listens(); await speak(seconds); };
  const gone = (id) => askedFor('detach').some((a) => a.id === id);
  const discarded = (id) => asked('discard').filter((a) => a.id === id).at(-1)?.back === false;
  const kept = () => page.evaluate(() => drafts.get('!lea:x') || '');
  const read = () => page.waitForTimeout(450); // ↩ counts again
  const says = (words) => { mic.words = () => words; };
  // The words come when `done` is called.
  const later = (words) => { const [held, done] = waits(); mic.words = async () => { await held; return words; }; return done; };

  // In every chat, also where no files and no voice messages are taken.
  await open('Jonas');
  check((await button()) === 'Dictate ⌘D' && (await page.locator('#dictate').getAttribute('aria-label')) === 'Dictate' && !(await page.locator('#voice').isVisible()), 'beside Send is Dictate, with its key, and nothing else to record');

  // Speak, and read what you said.
  await open('Lea');
  const before = posted();
  let done = later('Shall we meet at the lake on Sunday?');
  const at_once = await page.evaluate(() => { document.getElementById('dictate').click(); return document.getElementById('files').innerText + document.getElementById('dictate').innerText; }).then(plain);
  check(at_once === 'Dictating 0:00 escStop ⌘D', 'it is there with the click, before anyone answers: ' + at_once);
  await listens();
  check(asked('record').at(-1).toText === true && asked('record').at(-1).chatId === '!lea:x', 'the app knows that only the words are wanted');
  await speak(6.95);
  await page.locator('.compose').screenshot({ path: join(out, 'd1-dictating.png') });
  await page.screenshot({ path: join(out, 'd1-dictating-window.png') });
  const ended = await page.evaluate(() => { document.getElementById('dictate').click(); return document.getElementById('files').innerText + '|' + document.getElementById('dictate').innerText; }).then(plain);
  check(ended === 'Writing down what you said… esc|Dictate ⌘D', 'as it ends it says at once that the words are on their way: ' + ended);
  await page.locator('.compose').screenshot({ path: join(out, 'd2-writing.png') });
  done();
  check((await until(async () => (await field()) === 'Shall we meet at the lake on Sunday?')) && !(await lines()) && posted() === before, 'then they are in the field, and nothing is sent');
  await page.screenshot({ path: join(out, 'd3-words-window.png') });
  check(await until(() => gone(last())) && (await kept()).startsWith('Shall we') && askedFor('keep_draft').at(-1)?.text !== '', 'the sound is gone once the words are kept');
  await read();
  await page.keyboard.press('Enter');
  check(await until(() => posted() === before + 1) && !(await field()), '↩ sends them, when you have read them');

  // Where the cursor is, without a space too many or too few.
  await page.fill('#reply', 'Hi Lea, see you.');
  await page.evaluate(() => document.getElementById('reply').setSelectionRange(7, 7));
  says('on Sunday at ten');
  await say();
  await press();
  check(await until(async () => (await field()) === 'Hi Lea, on Sunday at ten see you.'), 'the words go where the cursor is: ' + (await field()));
  // That ⌘Z takes out these words alone is tested in the built app (main.rs): without
  // events of the system, as here, everything is one step.
  await page.fill('#reply', 'Hi Lea, see you.');
  await page.evaluate(() => document.getElementById('reply').setSelectionRange(3, 6));
  await say();
  await press();
  check(await until(async () => (await field()) === 'Hi Lea on Sunday at ten, see you.'), 'nothing that is selected is written over: ' + (await field()));
  await page.fill('#reply', 'We could meet, too');
  await page.evaluate(() => document.getElementById('reply').setSelectionRange(5, 5));
  await say();
  await press();
  check(await until(async () => (await field()) === 'We could on Sunday at ten meet, too'), 'nor is a word cut in two: ' + (await field()));

  // The keyboard is somewhere else when they come: it stays there, and ⌘Z can still take
  // them back. After a click on the button nobody has it, and it comes back to the field.
  const takesBack = () => page.evaluate(() => { document.execCommand('undo'); return document.getElementById('reply').value.includes('on Sunday'); });
  await page.fill('#reply', '');
  await page.evaluate(() => document.getElementById('dictate').click());
  await listens();
  await page.fill('#q', 'Lea');
  await page.evaluate(() => document.getElementById('q').setSelectionRange(1, 1));
  await press();
  await until(async () => !!(await field()));
  const [stays, mark] = await page.evaluate(() => [document.activeElement.id, document.activeElement.selectionStart]);
  check((await field()) === 'on Sunday at ten' && (await page.inputValue('#q')) === 'Lea' && stays === 'q' && mark === 1, `also if the keyboard is somewhere else, where it stays: ${stays} ${mark}`);
  check(!(await takesBack()), 'and they can be taken back all the same');
  await page.fill('#q', '');
  await page.fill('#reply', '');
  await page.locator('#dictate').click();
  await listens();
  await speak(3);
  await page.locator('#dictate').click();
  await until(async () => !!(await field()));
  check((await field()) === 'on Sunday at ten' && (await page.evaluate(() => document.activeElement.id)) === 'reply', 'after a click you can go on writing');
  check(!(await takesBack()), 'or take them back');
  await page.fill('#reply', '');

  // You type while they come: they wait until you pause, in the order they were said.
  done = later('Shall I bring bread?');
  await say();
  await press();
  await page.keyboard.type('See you reall');
  done();
  const seen = [];
  for (const letter of 'y soon.') { await page.waitForTimeout(120); seen.push(await field()); await page.keyboard.type(letter); }
  check(seen.every((t) => 'See you really soon.'.startsWith(t)) && (await lines()).startsWith('Writing down'), 'they never come into the middle of what you type: ' + seen.at(-1));
  says('Or wine?');
  await say();
  await press();
  check(await until(async () => (await field()) === 'See you really soon. Shall I bring bread? Or wine?'), 'but behind it, once you pause, in the order they were said: ' + (await field()));
  await page.fill('#reply', '');

  // ↩ never sends what you haven't read.
  done = later('That is what I said');
  const sentBefore = posted();
  await say();
  await page.keyboard.press('Enter');
  check((await page.evaluate(() => live)) === null && (await lines()) === 'Writing down what you said… esc', '↩ ends it, too');
  await page.keyboard.press('Enter');
  const eager = await lines();
  await page.locator('.compose').screenshot({ path: join(out, 'd4-eager.png') });
  done();
  await until(async () => !!(await field()));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(50);
  check(eager === 'Not sent yet: your words are still being written down… esc' && posted() === sentBefore && (await field()) === 'That is what I said', '↩ meanwhile, or in the moment they come, sends nothing, and it says so: ' + eager);
  await read();
  await page.fill('#reply', '');

  // You can go on writing, and on speaking: the words come in the order they were said.
  const [first, done1] = waits();
  mic.words = async (id) => { if (id === one) await first; return id === one ? 'One.' : 'Two.'; };
  await press();
  await listens();
  const one = last();
  await speak(2);
  await press();
  await page.keyboard.type('Zero.');
  await say(2);
  check((await lines()).startsWith('Writing down what you said… esc Dictating 0:01'), 'the next one can begin while the last one is written down');
  done1();
  await until(async () => (await field()) === 'Zero. One.');
  await press();
  check(await until(async () => (await field()) === 'Zero. One. Two.'), 'and you can write meanwhile: ' + (await field()));
  await page.fill('#reply', '');

  // Elsewhere meanwhile: it ends, and the words wait where they were said.
  says('For Lea alone');
  await page.fill('#reply', 'So:');
  await say();
  await open('Family');
  check((await until(async () => (await page.locator('#notice').innerText()).startsWith('Lea Krause: what you dictated waits there. It isn’t sent.'))) && !(await field()) && !(await lines()) && await until(() => gone(last())), 'going to another chat ends it, and says where the words are');
  await page.locator('#notice .act').click();
  await open('Lea');
  check((await field()) === 'So: For Lea alone', 'there they are: ' + (await field()));
  await page.fill('#reply', '');
  await say();
  await page.keyboard.press('Meta+,');
  await until(() => gone(last()));
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check((await field()) === 'For Lea alone', 'the settings end it too');
  await page.fill('#reply', '');
  await page.evaluate(() => document.getElementById('notice').replaceChildren());

  // Discarded, while you speak and while it is written down, and taken back.
  await say();
  await page.keyboard.press('Escape');
  check(plain(await page.locator('.toast').innerText()) === 'Dictation discarded Undo ⌘Z' && !(await lines()) && await until(() => discarded(last())), 'esc discards it');
  await page.locator('.toast button').click();
  check((await until(async () => (await field()) === 'For Lea alone')) && !discarded(last()), 'and Undo writes it down after all');
  await page.fill('#reply', '');
  done = later('Not wanted');
  await say();
  await press();
  await page.keyboard.press('Escape');
  const off = !(await lines()) && await until(() => discarded(last()));
  done();
  await page.waitForTimeout(50);
  check(off && !(await field()), 'also while it is written down: then its words no longer count');
  await page.waitForTimeout(6100);
  check(gone(last()), 'after a moment its sound is gone, too');

  // It can't be written down now: nothing is lost, and you can try again.
  mic.words = () => { throw 'Sokki couldn’t write it down. Open Sokki to see whether it needs an update or is still loading something.'; };
  await say(7);
  await press();
  await page.getByRole('button', { name: 'Try again' }).waitFor();
  check((await lines()).startsWith('What you said, 0:06 Try again') && (await wrong()).startsWith('Sokki couldn’t write it down.') && !gone(last()), 'if it can’t be written down it waits, with the reason: ' + (await lines()));
  await page.locator('.compose').screenshot({ path: join(out, 'd5-failed.png') });
  await page.screenshot({ path: join(out, 'd5-failed-window.png') });
  await page.fill('#reply', 'Later');
  await page.keyboard.press('Enter');
  check((await until(() => posted() === sentBefore + 1)) && (await lines()).startsWith('What you said'), 'what you wrote can go without it, and it stays');
  says('');
  await page.getByRole('button', { name: 'Try again' }).click();
  check(await until(async () => (await wrong()).startsWith('No words were heard.')), 'if nobody heard a word in it, it says that');
  says('At last');
  await page.getByRole('button', { name: 'Try again' }).click();
  check((await until(async () => (await field()) === 'At last')) && !(await wrong()) && !(await lines()) && await until(() => gone(last())), 'another try can work');
  await page.fill('#reply', '');
  mic.words = () => { throw 'no-model'; };
  await say();
  await press();
  check(await until(async () => (await wrong()).startsWith('Dictating needs a speech model, 550 MB')) && await page.getByRole('button', { name: 'Open the Setting' }).isVisible(), 'if what it takes went away in between, it says how to get it back');
  await page.getByRole('button', { name: 'Discard what you said' }).click();
  mic.words = () => { throw 'It couldn’t be written down.'; };
  await say();
  await open('Family');
  check(await until(async () => (await page.locator('#notice').innerText()).startsWith('Lea Krause: what you dictated isn’t written down yet. It couldn’t be')), 'if you are elsewhere by then, it says where it waits');
  await page.locator('#notice .act').click();
  await open('Lea');
  await page.getByRole('button', { name: 'Discard what you said' }).click();
  check(!(await lines()) && await until(() => discarded(last())), 'and can be thrown away');
  await page.evaluate(() => { document.getElementById('toast').replaceChildren(); });

  // Nobody could write it down: then nobody listens.
  mic.fails = 'Corvy is still loading what it takes to understand speech: 120 of 550 MB are here. Dictate once it is.';
  await press();
  check((await until(async () => (await wrong()) === mic.fails)) && !(await lines()) && (await button()) === 'Dictate ⌘D', 'while the speech model isn’t there yet it says so, and doesn’t listen');
  await page.screenshot({ path: join(out, 'd6-loading-window.png') });
  mic.fails = 'You can’t dictate yet: it takes a speech model of 550 MB, too much for a phone’s hotspot or Low Data Mode. Corvy loads it by itself on the next Wi-Fi.';
  await press();
  check((await until(async () => (await wrong()) === mic.fails)) && !(await lines()), 'over a phone’s hotspot it says when it will work');
  await page.screenshot({ path: join(out, 'd6-hotspot-window.png') });
  mic.fails = 'no-model';
  await press();
  await until(async () => (await wrong()).startsWith('Dictating needs a speech model, 550 MB'));
  await page.getByRole('button', { name: 'Open the Setting' }).click();
  check(await until(() => page.evaluate(() => document.activeElement.closest('[data-id="voice-text"]') !== null)), 'if it isn’t to be loaded, it leads to the setting');
  mic.fails = null;
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();

  // It ends by itself, or was a slip.
  says('As far as I got');
  await say();
  await tell({ id: last(), ended: true, why: 'long' });
  check((await until(async () => (await field()) === 'As far as I got')) && (await wrong()).endsWith('ten minutes is the longest you can dictate at once.'), 'one that ends by itself is written down as far as it got, and says why');
  await page.fill('#reply', '');
  mic.short = true;
  await press();
  await listens();
  await press();
  check(await until(async () => (await wrong()).startsWith('That was too short')) && !(await lines()), 'a slip of the finger is nothing, and says so');
  mic.short = false;

  // After a restart: what wasn't written down yet is now.
  says('What I had said');
  await open('Family');
  mic.left = [{ chat_id: '!lea:x', to_text: true, card: { id: 'v1980', name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: 4000 } }];
  await page.evaluate(() => startVoice(Promise.resolve()));
  check(await until(async () => plain(await page.locator('#notice').innerText()).startsWith('Lea Krause: what you dictated waits there. It isn’t sent.')) && await until(() => gone('v1980')), 'what was left from before a restart is written down');
  mic.left = [];
  await page.locator('#notice .act').click();
  await open('Lea');
  check((await field()) === 'What I had said' && !(await page.locator('#files > *').count()), 'and waits in its chat, as words and not as a sound');
  await page.fill('#reply', '');

  // With voice messages turned on there are two buttons, and either key ends what runs.
  switchTo('voice-record', true);
  await page.evaluate(() => refreshStatus());
  const buttons = () => page.locator('.compose button:visible').evaluateAll((all) => all.map((b) => b.innerText.replace(/\s+/g, ' ').trim()).join());
  await until(async () => (await buttons()).includes('Voice'));
  const both = await buttons();
  await page.locator('.compose').screenshot({ path: join(out, 'd7-both.png') });
  says('Two keys');
  await say();
  const one_of_them = await buttons();
  await page.keyboard.press('Meta+Shift+d');
  check(both.endsWith('Voice ⇧⌘D,Dictate ⌘D,Send ↩') && one_of_them.endsWith(',Stop ⌘D,Send ↩') && await until(async () => (await field()) === 'Two keys'), `with voice messages on both are there, and only Stop while one runs: ${both} → ${one_of_them}`);
  await page.fill('#reply', '');
  switchTo('voice-record', false);
  await page.evaluate(() => refreshStatus());
  await read();
}
