// Recording voice messages, part of ui-smoke.mjs: a stand-in for voice.rs and
// recorder.rs, and what the window does with them. All made up, nothing listens.
import { join } from 'node:path';
import { askedFor, recordingWaits } from './files.mjs';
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
// record says instead of a number; `slow`: until then it isn't whole; `short`:
// only a slip of the finger.
const mic = { asked: [], last: 1000, whole: new Map(), asks: null, slow: null, fails: null, short: false, left: [], trouble: undefined };
const cardOf = (id) => ({ id, name: 'Voice message', looks: 'voice', type: 'audio/wav', words: 0, duration: LONG * 1000, size: 40_000, trouble: mic.trouble });
export function recorder(cmd, args) {
  if (!['record', 'recorded', 'recordings_left', 'discard', 'microphone_settings'].includes(cmd)) return undefined;
  mic.asked.push({ cmd, ...args });
  switch (cmd) {
    case 'record': return (async () => {
      await mic.asks;
      if (mic.fails) throw mic.fails;
      const id = `v${++mic.last}`, whole = new Promise((done, no) => { mic.whole.set(id, { done, no }); });
      whole.catch(() => {});
      recordingWaits(id, whole);
      return id;
    })();
    case 'recorded': return (async () => {
      const { short, slow } = mic, { done, no } = mic.whole.get(args.id);
      await slow;
      if (short) { no('It was too short to keep.'); return null; }
      done();
      return cardOf(args.id);
    })();
    case 'recordings_left': return mic.left;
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
  const press = () => page.keyboard.press('Meta+d');
  const listens = () => until(() => page.evaluate(() => !!live?.id));
  const record = async () => { await press(); await listens(); await speak(0, 3); };
  // What went: each message once, with its number. What stands in the chat last.
  const went = (id) => sent.filter((s) => s.id === id), posted = () => server.posts.length;
  const said = (n = 1) => page.evaluate((n) => [...document.querySelectorAll('#msgs .msg')].slice(-n).map((b) => (b.querySelector('.sound') ? `sound ${b.querySelector('.sound .time').textContent}` : b.childNodes[0].textContent)).join('|'), n);
  const below = () => page.locator('.unsent').allInnerTexts().then((all) => all.map(plain).join('|'));
  const news = () => page.evaluate(() => refreshMessages());
  const discarded = (id) => asked('discard').filter((a) => a.id === id).at(-1)?.back === false, gone = (id) => askedFor('detach').some((a) => a.id === id);

  // A chat that takes none.
  await open('Jonas');
  await press();
  check(!(await page.locator('#voice').isVisible()) && !asked('record').length, 'where a chat takes no voice messages there is no button for them, and ⌘D does nothing');

  // Record, hear it, send it.
  await open('Lea');
  check((await button()) === 'Voice ⌘D' && (await page.locator('#voice').getAttribute('aria-label')) === 'Record a voice message', 'beside Send is Voice, with its key');
  let [asks, answered] = waits();
  mic.asks = asks;
  const at_once = await page.evaluate(() => { document.getElementById('voice').click(); return document.getElementById('files').innerText + document.getElementById('voice').innerText; }).then(plain);
  check(at_once === 'Recording 0:00 escStop ⌘D', 'it is there with the click, before anyone answers: ' + at_once);
  await there('#files [role=status].how');
  check((await page.locator('#files').innerText()) === 'Waiting for the microphone…', 'if macOS asks whether Corvy may listen, it says so');
  await page.keyboard.press('Enter');
  await press();
  const before = posted();
  answered();
  mic.asks = null;
  check((await there(running)) && asked('record').length === 1 && asked('record')[0].chatId === '!lea:x' && posted() === before, 'and nothing goes or starts twice by the keys you press meanwhile');
  await listens();
  await speak(0, 6.95);
  const strip = plain(await page.locator(running).innerText());
  check(strip === 'Recording 0:06 esc' && (await button()) === 'Stop ⌘D', 'a recording shows its time, and the button ends it: ' + strip);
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
  check(ended === '0:07,true,0,Voice ⌘D' && posted() === before, 'when it ends it waits in the field at once, with its length and its wave, and nothing is sent by itself: ' + ended);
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
  check(await until(() => went('v1001').length === 1) && went('v1001')[0].chatId === '!lea:x' && !went('v1001')[0].text && (await said()) === 'sound 0:07' && !(await page.locator('#files > *').count()), '↩ sends it: it stands in the chat, and the field is empty');
  check(await page.evaluate(() => [...document.querySelectorAll('audio')].every((a) => a.paused) && playing === null), 'and it stops playing');
  await news();
  check(await until(() => page.evaluate(() => { const b = [...document.querySelectorAll('#msgs .msg')].at(-1); return b.id === 'm-$v1001' && b.querySelector('.sound') === window.itsPlayer; })), 'it is the same player all the way, also once the message is there');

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

  // It didn't go.
  server.mood = 'refuses';
  await record();
  await page.keyboard.press('Enter');
  await page.locator('.unsent.bad').waitFor();
  check((await below()).startsWith('Not sent.') && (await said()).startsWith('sound'), 'one that couldn’t be sent stands there, with the reason, and can be heard');
  server.mood = 'takes';
  await page.locator('.unsent').getByText('Try again').click();
  check(await until(async () => !(await below())) && went(last()).length === 1 && server.there.get('!lea:x').filter((m) => m.txn === last()).length === 1, 'another try sends the same one, not a second');
  server.mood = 'refuses';
  await record();
  await page.keyboard.press('Enter');
  await page.locator('.unsent.bad').waitFor();
  server.mood = 'takes';
  await page.locator('.unsent').getByText('Delete').click();
  check((await there('.toast')) && !(await below()) && await until(() => discarded(last())), 'deleted there it is as if you discard it');
  await page.locator('.toast button').click();
  check((await there(card)) && await until(() => !discarded(last())), 'and you can have it back, in the field');
  await page.locator(card + ' .away').click();

  // Discarded, and taken back.
  await record();
  await page.keyboard.press('Escape');
  check(!(await page.locator('#files > *').count()) && (await there('.toast')) && (await page.locator('.toast').innerText()).startsWith('Recording discarded') && !(await wrong()) && await until(() => discarded(last())), 'esc discards it: if Corvy ends now, it is gone');
  await page.locator('.toast button').click();
  check((await there(card)) && await until(() => !discarded(last())), 'which can be taken back');
  await page.locator(card + ' .away').click();
  check(!(await page.locator(card).count()) && (await page.evaluate(() => document.activeElement.id)) === 'reply' && !gone(last()), '× does the same once it is recorded');
  await page.waitForTimeout(6100);
  check(gone(last()) && !(await page.locator('.toast').count()), 'then it is gone from this Mac');

  // Too short.
  mic.short = true;
  await press();
  await listens();
  await press();
  check((await until(async () => (await wrong()).startsWith('That was too short'))) && !(await page.locator('#files > *').count()), 'a slip of the finger is no message, and says so');
  await press();
  await listens();
  check(!(await wrong()), 'until you try again');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(50);
  check(!(await wrong()) && !(await page.locator('#files > *').count()) && !(await page.locator('.toast').count()), 'discarding a short one says nothing');
  await press();
  await listens();
  const chatWas = await said();
  await page.keyboard.press('Enter');
  check(await until(async () => (await wrong()).startsWith('That was too short')) && (await said()) === chatWas && !(await below()), 'and with ↩ it leaves the chat again');
  mic.short = false;

  // Elsewhere meanwhile.
  await record();
  await open('Family');
  check((await until(() => asked('recorded').at(-1).id === last())) && !(await page.locator('#files > *').count()) && (await button()) === 'Voice ⌘D', 'going to another chat ends the recording');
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
  // You leave while macOS asks, or think better of it: nobody listens behind your back.
  for (const how of ['leave', 'esc']) {
    [asks, answered] = waits();
    mic.asks = asks;
    await press();
    await there('#files [role=status].how');
    if (how === 'leave') await open('Family'); else await page.keyboard.press('Escape');
    check(!(await page.locator('#files > *').count()) && (await button()) === 'Voice ⌘D', `if you ${how === 'leave' ? 'leave' : 'press esc'} while macOS asks, that is over`);
    const ends = asked('recorded').length;
    mic.short = true;
    answered();
    mic.asks = null;
    check((await until(() => asked('recorded').length === ends + 1)) && (await page.evaluate(() => live)) === null, 'and nothing is recorded');
    mic.short = false;
    await open('Lea');
    check(!(await page.locator('#files > *').count()) && !(await wrong()), 'nor is anything left of it');
  }

  // The longest there can be, the window closed, the microphone unplugged.
  await record();
  await tell({ ended: true });
  check(await there(card), 'one that ends by itself waits in the field like any other');
  await page.locator(card + ' .away').click();

  // Held too long, the key repeats.
  const starts = asked('record').length;
  await page.evaluate(() => { for (const repeat of [false, true, true, true]) document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'd', metaKey: true, repeat, bubbles: true, cancelable: true })); });
  await listens();
  await page.waitForTimeout(80);
  check(asked('record').length === starts + 1 && (await page.locator(running).count()) === 1, '⌘D held too long starts it, and doesn’t end it');
  await page.keyboard.press('Escape');

  // No microphone.
  mic.fails = 'no-permission';
  await press();
  check(await until(async () => (await wrong()).startsWith('Corvy may not use the microphone. Allow it in System Settings')), 'without the microphone it says where to allow it');
  await shot('v3-no-microphone.png');
  await page.screenshot({ path: join(out, 'v3-no-microphone-window.png') });
  await page.getByRole('button', { name: 'Open System Settings' }).click();
  check(await until(() => asked('microphone_settings').length === 1), 'and opens that place');
  mic.fails = null;
  await record();
  check(!(await wrong()), 'once it is allowed the next try records');
  await page.keyboard.press('Escape');

  // One that the network can't take waits all the same: nobody has it anywhere else.
  mic.trouble = 'This chat takes no voice messages.';
  await record();
  await press();
  check((await there(card)) && await until(async () => (await wrong()) === mic.trouble), 'one that can’t be sent can still be heard, with the reason');
  await page.locator(card + ' .away').click();
  check(!(await wrong()), 'which goes with it');
  mic.trouble = undefined;

  // After a restart.
  recordingWaits('v1970');
  mic.left = [{ chat_id: '!lea:x', card: cardOf('v1970') }];
  await page.evaluate(() => startVoice());
  check(await there(card), 'one that wasn’t sent is there after a restart');
  await page.focus('#reply');
  await page.keyboard.press('Enter');
  check((await there(card, 0)) && await until(() => went('v1970').length === 1), 'and can be sent');
  mic.left = [];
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
