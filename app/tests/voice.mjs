// Recording voice messages, part of ui-smoke.mjs: a stand-in for voice.rs and
// recorder.rs, and what the window does with them. All made up, nothing listens.
// What is dictated is recorded in the same way: dictate.mjs.
import { join } from 'node:path';
import { askedFor, recordingWaits } from './files.mjs';
import { switchTo } from './settings.mjs';
import { server, tell as tellSent } from './outbox.mjs';

const RATE = 8000, LONG = 7;
const loud = (t) => Math.max(0, Math.sin(t * 9) * 0.6 + Math.sin(t * 2.3) * 0.4);
// Seven seconds that go up and down like someone talking.
export const SPEECH = (() => {
  const n = LONG * RATE, out = Buffer.alloc(44 + 2 * n);
  out.write('RIFF', 0); out.writeUInt32LE(36 + 2 * n, 4); out.write('WAVEfmt ', 8); out.writeUInt32LE(16, 16);
  out.writeUInt16LE(1, 20); out.writeUInt16LE(1, 22); out.writeUInt32LE(RATE, 24); out.writeUInt32LE(2 * RATE, 28);
  out.writeUInt16LE(2, 32); out.writeUInt16LE(16, 34); out.write('data', 36); out.writeUInt32LE(2 * n, 40);
  for (let i = 0; i < n; i++) out.writeInt16LE(Math.round(9000 * loud(i / RATE) * Math.sin(i / 3)), 44 + 2 * i);
  return out;
})();

// `asks`: macOS asks for the microphone until that is resolved; `fails`: what
// record says instead of a number; `off`: presses that were called off, and
// `late`: that came too late; `slow`: until then it isn't whole; `short`: only a
// slip of the finger; `trouble`: why it can't be sent; `stops`: until then the
// microphone goes on after a recording was discarded; `lost`: how many wait of which
// nobody knows the chat; `words`: what was said, or how it goes when that is written
// down.
export const mic = { asked: [], last: 1000, whole: new Map(), asks: null, off: new Set(), late: false, slow: null, fails: null, short: false, left: [], lost: 0, stops: null, trouble: undefined, words: () => '' };
const cardOf = (id) => ({ id, name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: LONG * 1000 });
export function recorder(cmd, args) {
  if (!['record', 'never_mind', 'recorded', 'write_down', 'recordings_left', 'discard', 'show_lost', 'microphone_settings'].includes(cmd)) return undefined;
  mic.asked.push({ cmd, ...args });
  switch (cmd) {
    case 'record': return (async () => {
      await mic.asks;
      if (mic.fails) throw mic.fails;
      if (mic.off.has(args.press) && !mic.late) throw 'not-wanted';
      const id = `v${++mic.last}`, whole = new Promise((done, no) => { mic.whole.set(id, { done, no }); });
      whole.catch(() => {});
      recordingWaits(id, whole);
      return id;
    })();
    case 'never_mind': mic.off.add(args.press); return null;
    case 'recorded': return (async () => {
      const { short, slow, trouble } = mic, { done, no } = mic.whole.get(args.id) || { done() {} };
      await slow;
      if (short) { no('It was too short to keep.'); return null; }
      done();
      const { duration, ...card } = cardOf(args.id);
      return trouble ? { ...card, trouble } : { ...card, duration, size: 40_000 };
    })();
    case 'write_down': return (async () => (mic.short ? null : mic.words(args.id)))();
    case 'recordings_left': return { waiting: mic.left.map((one) => ({ to_text: false, ...one })), lost: mic.lost };
    case 'discard': return mic.stops;
    default: return null;
  }
}

export async function recording({ page, check, out, sent, open }) {
  const asked = (cmd) => mic.asked.filter((a) => a.cmd === cmd), last = () => `v${mic.last}`;
  const waits = () => { let done; const until = new Promise((r) => { done = r; }); return [until, done]; };
  const until = async (is) => { for (let i = 0; i < 300; i++) { if (await is()) return true; await page.waitForTimeout(10); } return false; };
  const there = (what, n = 1) => until(async () => (await page.locator(what).count()) === n);
  const running = '#files .recording', card = '#files .voice';
  const tell = (payload) => page.evaluate((payload) => window.__heard.recording({ payload }), payload);
  const speak = (from, to) => page.evaluate(([from, to, id]) => {
    const loud = (t) => Math.max(0, Math.sin(t * 9) * 0.6 + Math.sin(t * 2.3) * 0.4);
    for (let t = from; t < to; t += 0.05) window.__heard.recording({ payload: { id, seconds: t, level: Math.round(75 * loud(t)) } });
  }, [from, to, last()]);
  const plain = (t) => t.replace(/\s+/g, ' ').trim();
  const wrong = () => page.evaluate(() => document.querySelector('#unsent > div')?.innerText || '');
  const button = () => page.locator('#voice').innerText().then(plain);
  const shot = (name) => page.locator('.compose').screenshot({ path: join(out, name) });
  const press = () => page.keyboard.press('Meta+Shift+d');
  const listens = () => until(() => page.evaluate(() => !!live?.id));
  const record = async () => { await press(); await listens(); await speak(0, 3); };
  // What went: each message once, with its number. What stands in the chat last.
  const went = (id) => sent.filter((s) => s.id === id), posted = () => server.posts.length;
  const said = (n = 1) => page.evaluate((n) => [...document.querySelectorAll('#msgs .msg')].slice(-n).map((b) => (b.querySelector('.sound') ? `sound ${b.querySelector('.sound .time').textContent}` : b.childNodes[0].textContent)).join('|'), n);
  const below = () => page.locator('.unsent').allInnerTexts().then((all) => all.map(plain).join('|'));
  const news = () => page.evaluate(() => refreshMessages());
  const discarded = (id) => asked('discard').filter((a) => a.id === id).at(-1)?.back === false, gone = (id) => askedFor('detach').some((a) => a.id === id);

  mic.asked.length = 0; // dictating came before
  const v1 = `v${mic.last + 1}`;

  // Only if you turned it on, and where the chat takes them.
  const button_of_voice = () => page.locator('#voice').isVisible();
  await open('Lea');
  await press();
  const off = !(await button_of_voice()) && !asked('record').length;
  switchTo('voice-record', true);
  await page.evaluate(() => { window.menusDrawn = 0; const again = menuBar.again; menuBar.again = () => { window.menusDrawn++; again(); }; return refreshStatus(); });
  check(off && (await until(button_of_voice)) && (await page.evaluate(() => window.menusDrawn)) === 1, 'voice messages can’t be recorded until you turn that on; then the button is there, and the menu bar is drawn anew');
  await open('Jonas');
  await press();
  check(!(await button_of_voice()) && !asked('record').length, 'where a chat takes no voice messages there is no button for them, and ⇧⌘D does nothing');

  // Record, hear it, send it.
  await open('Lea');
  check((await button()) === 'Voice ⇧⌘D' && (await page.locator('#voice').getAttribute('aria-label')) === 'Record a voice message', 'beside Send is Voice, with its key');
  let [asks, answered] = waits();
  mic.asks = asks;
  const at_once = await page.evaluate(() => { document.getElementById('voice').click(); return document.getElementById('files').innerText + document.getElementById('voice').innerText; }).then(plain);
  check(at_once === 'Recording 0:00 escStop ⇧⌘D', 'it is there with the click, before anyone answers: ' + at_once);
  await there('#files [role=status].how');
  check((await page.locator('#files').innerText()) === 'Waiting for the microphone…', 'if macOS asks whether Corvy may listen, it says so');
  const before = posted(), [first] = asked('record');
  await page.keyboard.press('Enter');
  const called_off = await page.evaluate(() => live === null && !document.getElementById('files').firstChild);
  await press();
  await until(() => asked('never_mind').some((a) => a.press === first.press)); // a busy Mac tells it later
  answered();
  mic.asks = null;
  check(called_off && (await listens()) && (await there(running)) && asked('never_mind').at(-1).press === first.press && asked('record').length === 2 && last() === v1 && first.chatId === '!lea:x' && posted() === before, '↩ meanwhile calls it off and sends nothing, and the next press starts anew');
  await speak(0, 6.95);
  const strip = plain(await page.locator(running).innerText());
  check(strip === 'Recording 0:06 esc' && (await button()) === 'Stop ⇧⌘D' && !(await page.locator('#dictate').isVisible()), 'a recording shows its time, and the button ends it: ' + strip);
  check(await page.evaluate(() => new Set(document.querySelector('.levels path').getAttribute('d').match(/v[\d.]+/g)).size > 10), 'and how loud it is');
  await tell({ id: 'v999', ended: true });
  check((await page.locator(running).count()) === 1, 'what is said about another one changes nothing');
  await page.keyboard.type('On my way');
  check((await page.inputValue('#reply')) === 'On my way' && (await page.locator(running).count()) === 1, 'you can go on writing meanwhile');
  await page.fill('#reply', '');
  await shot('v1-recording.png');
  await page.screenshot({ path: join(out, 'v1-recording-window.png') });
  await page.setViewportSize({ width: 760, height: 480 });
  const fits = await page.evaluate(() => { const box = document.querySelector('.compose').getBoundingClientRect(); return [...document.querySelectorAll('.compose button, .compose .levels, .compose .time')].filter((e) => { const r = e.getBoundingClientRect(); return r.width && (r.left < box.left || r.right > box.right || r.bottom > innerHeight); }).length === 0; });
  check(fits, 'all of it fits the smallest window');
  await page.setViewportSize({ width: 1280, height: 800 });
  let [slow, whole] = waits();
  mic.slow = slow;
  const ended = await page.evaluate(() => { document.getElementById('voice').click(); return [document.querySelector('#files .voice .time')?.textContent, document.querySelector('#files .voice .wave path')?.getAttribute('d').length > 100, document.querySelectorAll('#files .recording').length, document.getElementById('voice').innerText].join(); }).then(plain);
  check(ended === '0:07,true,0,Voice ⇧⌘D' && posted() === before, 'when it ends it waits in the field at once, with its length and its wave, and nothing is sent by itself: ' + ended);
  const drawn = await page.evaluate(() => document.querySelector('#files .voice .wave path').getAttribute('d'));
  await page.evaluate(() => { document.querySelector('#files .voice audio').muted = true; });
  await page.locator(card + ' .play').click();
  whole();
  mic.slow = null;
  check(await until(() => page.evaluate(() => { const a = document.querySelector('#files .voice audio'); return !a.paused && a.currentTime > 0; })), 'play may be pressed at once, and starts as soon as there is something to play');
  check((await page.evaluate(() => document.querySelector('#files .voice .wave path').getAttribute('d'))) === drawn, 'which stay as they are when it is ready');
  await shot('v2-recorded.png');
  await page.screenshot({ path: join(out, 'v2-recorded-window.png') });
  await page.locator('#reply').focus();
  await page.evaluate(() => { window.itsPlayer = document.querySelector('#files .voice .sound'); });
  await page.keyboard.press('Enter');
  check(await until(() => went(v1).length === 1) && went(v1)[0].chatId === '!lea:x' && !went(v1)[0].text && (await said()) === 'sound 0:07' && !(await page.locator('#files > *').count()), '↩ sends it: it stands in the chat, and the field is empty');
  check(await page.evaluate(() => [...document.querySelectorAll('audio')].every((a) => a.paused) && playing === null), 'and it stops playing');
  await news();
  check(await until(() => page.evaluate((v1) => { const b = [...document.querySelectorAll('#msgs .msg')].at(-1); return b.id === 'm-$' + v1 && b.querySelector('.sound') === window.itsPlayer; }, v1)), 'it is the same player all the way, also once the message is there');

  // ↩ while recording: ends it and sends it, after the words.
  await page.fill('#reply', 'Listen to this');
  await record();
  [slow, whole] = waits();
  mic.slow = slow;
  await page.keyboard.press('Enter');
  check((await said(2)) === 'Listen to this|sound 0:03' && (await page.inputValue('#reply')) === '' && !(await page.locator('#files > *').count()), '↩ while recording ends it, and it stands in the chat at once, after the words');
  await until(() => below().then((b) => b.includes('Preparing')));
  check((await below()) === 'Preparing… Cancel' && server.there.get('!lea:x').every((m) => m.txn !== last()), 'it goes as soon as it is ready; until then it says so');
  whole();
  mic.slow = null;
  check(await until(async () => !(await below())) && went(last()).length === 1 && server.there.get('!lea:x').some((m) => m.txn === last()), 'and then it goes');

  // Cancelled: the field has it again. There is no other copy.
  await record();
  [slow, whole] = waits();
  mic.slow = slow;
  await page.keyboard.press('Enter');
  await page.locator('.unsent').getByText('Cancel').click();
  check((await there(card)) && server.taken.at(-1) === last() && !(await below()) && !gone(last()) && !discarded(last()), 'what is taken back is in the field again');
  whole();
  mic.slow = null;
  await page.focus('#reply');
  await page.keyboard.press('Enter');
  check(await until(() => server.there.get('!lea:x').some((m) => m.txn === last())) && (await said()).startsWith('sound') && !(await page.locator(card).count()), 'and can go after all');

  // It didn't go. What the app made of it comes in the same moment as the no, and draws its
  // bubble anew: a click in between meets no button.
  const refused = () => until(() => page.evaluate((id) => goingIn(here()).some((o) => o.id === id && o.failed && o.file.ready) && !!document.querySelector('.unsent.bad'), last()));
  server.mood = 'refuses';
  await record();
  await page.keyboard.press('Enter');
  await refused();
  check((await below()).startsWith('Not sent.') && (await said()).startsWith('sound'), 'one that couldn’t be sent stands there, with the reason, and can be heard');
  server.mood = 'takes';
  const posts = posted(), inChat = server.there.get('!lea:x').length, tries = () => server.asked.filter((cmd) => cmd === 'again').length, tried = tries();
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  await until(() => server.there.get('!lea:x').some((m) => m.txn === last()));
  check(await until(async () => !(await below())) && tries() === tried + 1 && posted() === posts && went(last()).length === 1 && server.there.get('!lea:x').length === inChat + 1, 'another try sends the same one, not a second');
  server.mood = 'refuses';
  await record();
  await page.keyboard.press('Enter');
  await refused();
  server.mood = 'takes';
  await page.locator('.unsent').getByText('Delete').click();
  check((await there('.toast')) && !(await below()) && await until(() => discarded(last())), 'deleted there it is as if you discard it');
  await page.locator('.toast button').click();
  check((await there(card)) && await until(() => !discarded(last())), 'and you can have it back, in the field');
  await page.locator(card + ' .away').click();

  // Discarded, and taken back. Nobody makes a message of it meanwhile, however long
  // that takes: if Corvy ends now, it is gone.
  await record();
  let makes = asked('recorded').length;
  const undone = await page.evaluate(() => { document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); return document.getElementById('files').childElementCount + document.querySelector('.toast').innerText; }).then(plain);
  check(undone === '0Recording discarded Undo ⌘Z' && !(await wrong()) && await until(() => discarded(last())) && asked('recorded').length === makes, 'esc discards it at once, and offers to take that back: ' + undone);
  await page.locator('.toast button').click();
  check((await there(card)) && await until(() => asked('recorded').length === makes + 1) && !discarded(last()), 'which can be taken back');
  await page.locator(card + ' .away').click();
  await record();
  [slow, whole] = waits();
  mic.slow = slow;
  await press();
  await page.locator(card + ' .away').click();
  check((await there('.toast')) && await until(() => discarded(last())), 'also one that isn’t ready yet');
  mic.trouble = 'recording-gone';
  await page.locator('.toast button').click();
  mic.trouble = undefined;
  whole();
  mic.slow = null;
  await page.waitForTimeout(50);
  check((await there(card)) && await until(() => !discarded(last())) && !(await wrong()), 'and what was said about it meanwhile no longer counts');
  await page.locator(card + ' .away').click();
  check(!(await page.locator(card).count()) && (await page.evaluate(() => document.activeElement.id)) === 'reply' && !gone(last()), '× does the same once it is recorded');
  await page.waitForTimeout(6100);
  check(gone(last()) && !(await page.locator('.toast').count()), 'then it is gone from this Mac');

  // Undo and ↩ while the app is still at it: it goes only once it is there again.
  await page.evaluate(() => { document.getElementById('toast').replaceChildren(); });
  await record();
  const [stops, stopped] = waits();
  mic.stops = stops;
  await page.keyboard.press('Escape');
  await page.locator('.toast button').click();
  await there(card);
  const went_before = posted();
  await page.focus('#reply');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(50);
  const held = posted() === went_before && !(await page.locator('#files > *').count());
  stopped();
  mic.stops = null;
  check(held && await until(() => went(last()).length === 1) && asked('discard').at(-1).back === true && asked('discard').at(-1).id === last() && !(await below()), 'undo and ↩ right after it was discarded send it');

  // Too short.
  mic.short = true;
  await press();
  await listens();
  await press();
  check((await until(async () => (await wrong()).startsWith('Too short.'))) && !(await page.locator('#files > *').count()), 'a slip of the finger is no message, and says so');
  await press();
  await listens();
  check(!(await wrong()), 'until you try again');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(50);
  check(!(await wrong()) && !(await page.locator('#files > *').count()) && !(await page.locator('.toast').count()) && await until(() => discarded(last()) && gone(last())), 'discarding a short one says nothing, and it is gone');
  await press();
  await listens();
  const chatWas = await said();
  // It is still said once Rust has taken the message back.
  const leftWith = async (why) => {
    const gone = await until(() => server.taken.includes(last()));
    await page.waitForTimeout(100);
    return gone && (await wrong()).startsWith(why) && (await said()) === chatWas && !(await below()) && !(await page.locator('.toast').count()) && !(await page.locator('#files > *').count());
  };
  await page.keyboard.press('Enter');
  check(await leftWith('Too short.'), 'and with ↩ it leaves the chat again, and that stays there to be read');
  mic.short = false;
  const [breaks, broke] = waits();
  mic.slow = breaks.then(() => { throw 'recording-gone'; });
  mic.slow.catch(() => {}); // it may break before the window asks
  await record();
  await page.keyboard.press('Enter');
  broke();
  check(await leftWith('The recording is gone.'), 'so does one that can’t be made into a message');
  mic.slow = null;

  // Elsewhere meanwhile.
  await record();
  await open('Family');
  check((await until(() => asked('recorded').at(-1).id === last())) && !(await page.locator('#files > *').count()) && (await button()) === 'Voice ⇧⌘D', 'going to another chat ends the recording');
  await open('Lea');
  check(await there(card), 'which waits in its own');
  await page.keyboard.press('Meta+,');
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check(await there(card), 'also while you are in the settings');
  await page.locator(card + ' .away').click();
  await record();
  await page.keyboard.press('Meta+,');
  check(await until(() => asked('recorded').at(-1).id === last()), 'they end it too');
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check(await there(card), 'and it is there when you are back');
  await page.locator(card + ' .away').click();
  // The other chat can't be shown, the field is taken away or something lies over
  // it: nothing goes on listening without its line in the window.
  await page.evaluate(() => { const { core } = window.__TAURI__, was = core.invoke; core.invoke = (cmd, args) => (cmd === 'read_chat' && window.unreadable ? Promise.reject('The chat can’t be read right now.') : was(cmd, args)); });
  await record();
  await page.evaluate(() => { window.unreadable = true; });
  await page.locator('#chats .row', { hasText: 'Family' }).locator('.main').click();
  await page.locator('#chat > .error').waitFor();
  check((await until(() => asked('recorded').at(-1).id === last())) && (await page.evaluate(() => live)) === null, 'a chat that can’t be opened ends it too');
  await page.evaluate(() => { window.unreadable = false; });
  for (const [how, away] of [['taken away', () => document.getElementById('chat').replaceChildren()], ['hidden', () => { document.getElementById('chat').style.display = 'none'; }]]) {
    await open('Lea');
    await page.locator(card + ' .away').click();
    await record();
    await page.evaluate(away);
    await speak(3, 3.05);
    check((await until(() => asked('recorded').at(-1).id === last())) && (await page.evaluate(() => live)) === null, `and so does whatever else has the field ${how}`);
    await page.evaluate(() => { document.getElementById('chat').style.display = ''; });
  }
  await open('Lea');
  await page.locator(card + ' .away').click();
  await record();
  await page.evaluate(() => { const c = state.info; c.voice = false; drawHead(c); document.body.append(el('dialog', { id: 'over' })); document.getElementById('over').showModal(); });
  const still = await page.locator('#voice').isVisible();
  await press();
  check(still && (await page.evaluate(() => live)) === null, '⇧⌘D ends it whatever lies over the window, and also if the chat takes none any more');
  await page.evaluate(() => { document.getElementById('over').remove(); state.info.voice = true; drawHead(state.info); });
  await page.locator(card + ' .away').click();

  // You leave while macOS asks, or think better of it: nobody listens behind your back.
  for (const [how, act] of [['leave', () => open('Family')], ['press esc', () => page.keyboard.press('Escape')], ['press ⇧⌘D again', press], ['press ↩', async () => { await page.keyboard.type('On my way'); await page.keyboard.press('Enter'); }], ['open the settings', () => page.keyboard.press('Meta+,')]]) {
    for (const late of [false, true]) {
      const chatWas = await said();
      await page.evaluate(() => { document.getElementById('toast').replaceChildren(); });
      [asks, answered] = waits();
      mic.asks = asks;
      mic.late = late;
      await press();
      await there('#files [role=status].how');
      await act();
      const at_once = await page.evaluate(() => live === null && !document.querySelector('#files > *') && !document.querySelector('.listens'));
      const its = asked('record').at(-1).press;
      makes = asked('recorded').length;
      answered();
      mic.asks = null;
      await page.waitForTimeout(30);
      const off = asked('never_mind').at(-1)?.press === its && (await page.evaluate(() => live)) === null && asked('recorded').length === makes;
      check(at_once && off && (!late || await until(() => discarded(last()) && gone(last()))), `if you ${how} while macOS asks, that is over${late ? ', also if it began in the same moment' : ''}`);
      mic.late = false;
      if (how.includes('settings')) { await page.keyboard.press('Escape'); await page.locator('#reply').waitFor(); }
      await open('Lea');
      check(!(await page.locator('#files > *').count()) && !(await wrong()) && !(await page.locator('.toast').count()) && (await said()) === (how.includes('↩') ? 'On my way' : chatWas), how.includes('↩') ? 'and what you wrote goes' : 'nor is anything left of it');
    }
  }

  // It ends by itself.
  for (const [why, says] of [['gone', 'The recording stopped: the microphone was disconnected.'], ['locked', 'The recording stopped when the screen was locked.'], ['slept', 'The recording stopped when the Mac went to sleep.'], ['long', 'The recording stopped. It is as long as this chat allows.'], [null, '']]) {
    await record();
    await tell({ id: last(), ended: true, why });
    check((await there(card)) && (await wrong()) === says, `one that ends by itself (${why || 'the window was closed'}) waits in the field like any other, and says why`);
    await page.locator(card + ' .away').click();
  }
  mic.short = true; // there is nothing in it
  await press();
  await listens();
  await tell({ id: last(), ended: true, why: 'silent' });
  // It says so at once; the card goes when Corvy has said that nothing is in it.
  check(await until(async () => (await wrong()) === 'No sound from the microphone. Choose another one in System Settings under Sound.') && (await there('#files > *', 0)), 'if the microphone never gave anything it says so, and nothing waits');
  mic.short = false;
  // So early that the window doesn't know its number yet.
  [asks, answered] = waits();
  mic.asks = asks;
  await press();
  const early = `v${mic.last + 1}`;
  await tell({ id: early, ended: true, why: 'gone' });
  answered();
  mic.asks = null;
  check((await until(() => asked('recorded').at(-1).id === early)) && (await page.evaluate(() => live)) === null && !(await page.locator(running).count()), 'also if that is said before its number');
  await page.locator(card + ' .away').click();

  // Held too long, the key repeats.
  const starts = asked('record').length;
  await page.evaluate(() => { for (const repeat of [false, true, true, true]) document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'D', shiftKey: true, metaKey: true, repeat, bubbles: true, cancelable: true })); });
  await listens();
  await page.waitForTimeout(80);
  check(asked('record').length === starts + 1 && (await page.locator(running).count()) === 1, '⇧⌘D held too long starts it, and doesn’t end it');
  await page.keyboard.press('Escape');

  // No microphone.
  mic.fails = 'no-microphone';
  await press();
  check(await until(async () => (await wrong()).startsWith('Allow Corvy to use the microphone, then try again.')), 'without the microphone it says where to allow it');
  await shot('v3-no-microphone.png');
  await page.screenshot({ path: join(out, 'v3-no-microphone-window.png') });
  await page.getByRole('button', { name: 'Open System Settings' }).click();
  check(await until(() => asked('microphone_settings').length === 1), 'and opens that place');
  mic.fails = null;
  await record();
  check(!(await wrong()), 'once it is allowed the next try records');
  await page.keyboard.press('Escape');

  // One that the network can't take, or that can't be read right now, waits all the
  // same: nobody has it anywhere else.
  mic.trouble = 'The recording can’t be read: No space left on device.';
  await record();
  await press();
  const full = async () => [await page.locator(card).count(), await page.locator(card + ' .time').allInnerTexts(), await wrong()].join();
  check(await until(async () => (await full()) === '1,0:03,Your disk is full. Make some room, then try again.'), 'one that can’t be sent can still be heard, with the reason: ' + (await full()));
  await page.locator(card + ' .away').click();
  check(!(await wrong()), 'which goes with it');
  mic.trouble = undefined;

  // After a restart: it says where one waits. That it takes long to make a message
  // of it holds up nothing.
  await open('Family');
  recordingWaits('v1970');
  mic.left = [{ chat_id: '!lea:x', card: cardOf('v1970') }];
  [slow, whole] = waits();
  mic.slow = slow;
  await page.evaluate(() => startVoice(Promise.resolve()));
  check(await until(async () => plain(await page.locator('#notice').innerText()) === 'Lea Krause: Your voice message isn’t sent yet. Open the chat to send it.'), 'after a restart it says in which chat one waits that wasn’t sent');
  await page.locator('#notice .act').click();
  await open('Lea');
  check((await there(card)) && await until(() => page.evaluate(() => document.querySelector('#files .voice .wave path').getAttribute('d').length > 100)), 'there it is, and can be heard before it is ready');
  await press();
  check(await listens(), 'and the next one can be recorded');
  await page.keyboard.press('Escape');
  whole();
  mic.slow = null;
  await page.focus('#reply');
  await page.keyboard.press('Enter');
  check((await there(card, 0)) && await until(() => went('v1970').length === 1), 'and can be sent');
  mic.left = [];
  // A long one isn't read for its wave: that would be hundreds of megabytes.
  await page.evaluate(() => { const get = window.fetch; window.read = []; window.fetch = (what, ...more) => { window.read.push(decodeURIComponent(String(what))); return get(what, ...more); }; });
  for (const [id, duration] of [['v1972', 5 * 60_000], ['v1973', 60 * 60_000]]) {
    recordingWaits(id);
    mic.left = [{ chat_id: '!lea:x', card: { ...cardOf(id), duration } }];
    await page.evaluate(() => startVoice(Promise.resolve()));
    await there(card);
    await page.waitForTimeout(150);
    const read = await page.evaluate((id) => window.read.some((what) => what.includes(id)), id), long = duration > 5 * 60_000;
    const flat = await page.evaluate(() => /^(M\d+ [\d.]+v0\.01)+$/.test(document.querySelector('#files .voice .wave path').getAttribute('d')));
    check(read === !long && flat === long, long ? 'one of an hour has a line instead of a wave' : 'the wave of one of five minutes is read');
    await page.locator(card + ' .away').click();
    await there(card, 0);
  }
  mic.left = [];
  // Nobody can say any more which chat it was for.
  for (const [n, says] of [[1, 'A voice message you recorded was never sent.'], [2, '2 voice messages you recorded were never sent.']]) {
    mic.lost = n;
    await page.evaluate(() => startVoice(Promise.resolve()));
    check(await until(async () => plain(await page.locator('#notice span').innerText().catch(() => '')) === says), 'it says if there is one nobody knows the chat of: ' + n);
  }
  await page.screenshot({ path: join(out, 'v4-lost-window.png') });
  await page.getByRole('button', { name: 'Show in Finder' }).click();
  check(await until(() => asked('show_lost').length === 1) && !(await page.locator('#files > *').count()), 'and shows it in the Finder');
  await page.locator('#notice .act').click();
  mic.lost = 0;
  // One that was on its way comes back with the others (outbox.rs), and can be heard.
  await page.evaluate(() => { going.clear(); lastSent.clear(); drawMessages(); });
  recordingWaits('v1971');
  server.outs.set('!lea:x', [{ id: 'v1971', at: Date.now(), text: '', reply_to: null, file: { ...cardOf('v1971') }, waits: false, failed: 'Corvy was closed before it went out.', unsure: false, lost: false, event_id: null }]);
  await tellSent('!lea:x');
  await page.locator('.unsent.bad').waitFor();
  check((await said()).startsWith('sound') && (await below()).startsWith('Not sent. Corvy was closed'), 'one that was on its way stands in the chat');
  await page.locator('.unsent').getByText('Delete').click();
  await there('.toast');
}
