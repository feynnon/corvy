// Voice messages and dictating, part of ui-smoke.mjs: a stand-in for the
// recorder and for Sokki, and what the window does with them. All made up.
import { join } from 'node:path';

const RATE = 8000;
// Seven seconds that go up and down like someone talking.
function speech(seconds) {
  const n = seconds * RATE, out = Buffer.alloc(44 + 2 * n);
  out.write('RIFF', 0); out.writeUInt32LE(36 + 2 * n, 4); out.write('WAVEfmt ', 8); out.writeUInt32LE(16, 16);
  out.writeUInt16LE(1, 20); out.writeUInt16LE(1, 22); out.writeUInt32LE(RATE, 24); out.writeUInt32LE(2 * RATE, 28);
  out.writeUInt16LE(2, 32); out.writeUInt16LE(16, 34); out.write('data', 36); out.writeUInt32LE(2 * n, 40);
  for (let i = 0; i < n; i++) out.writeInt16LE(Math.round(9000 * loud(i / RATE) * Math.sin(i / 3)), 44 + 2 * i);
  return out;
}
const loud = (t) => Math.max(0, Math.sin(t * 9) * 0.6 + Math.sin(t * 2.3) * 0.4);
export const SPEECH = speech(7);

// What the app's side does. `says` changes it for one check.
export const app = { kept: [], did: [], says: {} };
const wait = (ms, x) => new Promise((r) => setTimeout(r, ms, x));
const RAW = 'Um so the parcel is uh downstairs with the neighbours', TIDY = 'The parcel is downstairs with the neighbours.';
let n = 0;
export async function recorder(cmd, args) {
  const says = app.says[cmd];
  if (cmd in commands) app.did.push([cmd, args]);
  if (typeof says === 'string') throw says;
  return commands[cmd] && ((says && (await says(args))) ?? commands[cmd](args));
}
const commands = {
  record_start: ({ chatId, dictated }) => ({ id: 'a' + ++n, chat_id: chatId, dictated }),
  record_stop: ({ id }) => ({ id, seconds: 7, wave: [] }),
  record_drop: () => null,
  record_keep: () => null,
  recordings: () => app.kept,
  recording_text: () => wait(150, RAW),
  tidy_words: () => wait(400, TIDY),
  send_voice: () => ({ id: '$sent', text_error: null }),
  send_voice_text: () => null,
  open_help: () => null,
};

export async function voice({ page, check, out, open }) {
  const strip = () => page.locator('#take').innerText().then((t) => t.replace(/\s+/g, ' ').trim());
  const says = (text) => page.waitForFunction((t) => document.getElementById('take')?.innerText.includes(t), text).then(() => true, () => false);
  const field = (text) => page.waitForFunction((t) => document.getElementById('reply').value === t, text).then(() => true, () => false);
  const last = (cmd) => app.did.filter(([c]) => c === cmd).at(-1)?.[1];
  const count = (cmd) => app.did.filter(([c]) => c === cmd).length;
  const called = async (cmd, before) => { for (let i = 0; i < 80 && count(cmd) === before; i++) await wait(50); return count(cmd) > before; };
  const speak = (from, to) => page.evaluate(([from, to, id]) => {
    for (let t = from; t < to; t += 0.05) window.__heard.recording({ payload: { id, seconds: t, level: Math.round(75 * Math.max(0, Math.sin(t * 9) * 0.6 + Math.sin(t * 2.3) * 0.4)) } });
  }, [from, to, 'a' + n]);
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const card = (name) => page.locator('.compose').screenshot({ path: join(out, name) });
  // The same in the smallest window: nothing cut off, and messages above it.
  const small = async (name) => {
    await page.setViewportSize({ width: 760, height: 480 });
    await wait(100);
    const [cut, room] = await page.evaluate(() => {
      const box = document.querySelector('.compose').getBoundingClientRect();
      const parts = [...document.querySelectorAll('.compose, .compose :is(button, label, .time, .on, .sound, .levels)')].filter((e) => e.offsetWidth || e.getBoundingClientRect().width);
      const cut = parts.filter((e) => { const r = e.getBoundingClientRect(); return r.left < box.left - 1 || r.right > box.right + 1 || r.bottom > innerHeight || (e.scrollWidth > e.clientWidth + 1 && e.matches('.compose, button')); });
      return [cut.map((e) => e.className.baseVal ?? (e.className || e.innerText)), document.getElementById('msgs').clientHeight];
    });
    check(!cut.length && room > 150, `it fits the smallest window (${room} left for the messages) ` + cut);
    await shot(name);
    await page.setViewportSize({ width: 1280, height: 800 });
  };
  const empty = async () => { await page.waitForFunction(() => !document.querySelector('#take *') && !document.getElementById('reply').value); };

  await open('Lea');
  await card('v0-rest.png');
  check((await page.locator('.compose :is(.speak, [type=submit]) kbd').allInnerTexts()).join(' ') === '⌘D ⇧⌘D ↩', 'the buttons for speaking show their keys');

  // Record, look at it, send it.
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await speak(0, 7);
  check((await strip()).startsWith('Recording 0:06 Discard esc Stop ⌘D') && last('record_start').dictated === false, 'a recording shows its time and how to end it: ' + await strip());
  check(await page.evaluate(() => new Set(document.querySelector('.levels path').getAttribute('d').match(/v[\d.]+/g)).size > 10), 'and how loud it is');
  await card('v1-recording.png');
  await shot('v1-recording-window.png');
  await small('v1-recording-small.png');
  await page.keyboard.press('Meta+d');
  check(await says('Writing down') && (await page.locator('#take .sound').count()) === 1, 'after the end it can be played while its text is being written');
  check(await field(RAW), 'the text comes into the field');
  check(await field(TIDY), 'and then a tidier one');
  await page.waitForFunction(() => document.querySelector('#take .time')?.textContent === '0:07');
  await card('v2-kept.png');
  await shot('v2-kept-window.png');
  await small('v2-kept-small.png');
  const original = page.locator('#take').getByRole('button', { name: 'Original' });
  await original.click();
  check(await field(RAW), 'the words as they were heard are one click away');
  await original.click();
  await field(TIDY);
  await page.keyboard.type(' See you!');
  check((await original.count()) === 0, 'until you change them yourself');
  await page.keyboard.press('Meta+ArrowUp');
  await page.keyboard.press('Enter');
  await empty();
  const it = last('send_voice');
  check(it.text === TIDY + ' See you!' && it.replyTo && !it.textFollows && !(await page.locator('#quoted *').count()), 'both are sent, with the changes and as an answer');

  // Sending right away; the text is there within two seconds.
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('.compose [type=submit]').innerText.startsWith('Sending'));
  await empty();
  check(last('send_voice').text === RAW && last('send_voice').textFollows === false, '↩ while recording ends it and sends both');

  // The text takes longer than that.
  app.says.recording_text = () => wait(2600, RAW);
  await page.keyboard.press('Meta+d');
  await says('Recording');
  const began = Date.now(), before = count('send_voice_text');
  await page.keyboard.press('Enter');
  await empty();
  check(Date.now() - began < 2500 && last('send_voice').textFollows && last('send_voice').text === null, 'a slow text doesn’t hold the voice message up');
  check(await called('send_voice_text', before) && last('send_voice_text').text === RAW && last('send_voice_text').voiceId === '$sent', 'it follows as an answer to it');

  // Neither goes, and the words come while it is tried.
  app.says = { recording_text: () => wait(2300, RAW), send_voice: () => wait(600).then(() => { throw 'the server is gone'; }) };
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Enter');
  await page.waitForSelector('#unsent');
  app.says = {};
  check(await field(TIDY) && (await page.locator('#take .sound').count()) === 1, 'if the voice message can’t go, both are still there, once');
  await page.keyboard.press('Enter');
  await empty();

  // Without the text.
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Meta+d');
  await field(TIDY);
  await page.locator('#take .with input').uncheck();
  await card('v3-voice-only.png');
  await page.keyboard.press('Enter');
  await empty();
  check(last('send_voice').text === null && !last('send_voice').textFollows, 'the text can stay here');

  // To another chat and back.
  await page.keyboard.press('Meta+d');
  await says('Recording');
  const stops = count('record_stop');
  await open('Family');
  check(await called('record_stop', stops) && !(await strip()), 'going to another chat ends the recording');
  await wait(700);
  await open('Lea');
  check((await page.locator('#take .sound').count()) === 1 && (await page.inputValue('#reply')) === TIDY, 'which waits in its chat with its text');

  // Discarding, and taking that back.
  const drops = () => app.did.filter(([c, a]) => c === 'record_drop' && !a.undoable).length, had = drops();
  await page.keyboard.press('Escape');
  check(!(await strip()) && (await page.locator('.toast').innerText()).startsWith('Recording discarded, its text is still here') && drops() === had && last('record_drop').undoable, 'esc discards it, for five seconds only from the screen');
  await page.locator('.toast button').click();
  await page.waitForSelector('#take .sound');
  await wait(700);
  check(count('record_keep') === 1 && (await page.inputValue('#reply')) === TIDY, 'taken back, it is there again, its text not twice');
  await page.keyboard.press('Escape');
  for (let i = 0; i < 120 && drops() === had; i++) await wait(50);
  check(drops() > had, 'then it is deleted');
  await page.fill('#reply', '');

  // The voice message goes, its text doesn't.
  app.says.send_voice = () => ({ id: '$sent', text_error: 'the server is gone' });
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('.notice')?.textContent.includes('its text didn’t'));
  check((await page.inputValue('#reply')) === RAW && (await page.locator('#quoted .quote').innerText()).includes('Voice message') && !(await strip()), 'a text that didn’t go is in the field again, as an answer to its voice message');
  await page.keyboard.press('Escape');
  await page.fill('#reply', '');
  app.says = { send_voice: 'the server is gone' };
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Enter');
  await page.waitForSelector('#unsent');
  check((await page.locator('#take .sound').count()) === 1 && (await page.inputValue('#reply')).length > 0, 'and nothing is lost if neither goes');
  app.says = {};
  await page.keyboard.press('Enter');
  await empty();

  // Dictating: only the words, where the cursor is.
  await page.fill('#reply', 'Hi Lea, bye');
  await page.evaluate(() => document.getElementById('reply').setSelectionRange(7, 7));
  const sends = count('send_voice');
  await page.keyboard.press('Shift+Meta+d');
  await says('Listening');
  await speak(0, 4);
  await card('v4-listening.png');
  check((await page.locator('.compose [type=submit]').innerText()).startsWith('Done'), '↩ says that it only ends dictating');
  await page.keyboard.press('Enter');
  check(await field(`Hi Lea, ${RAW} bye`) || await field(`Hi Lea, ${TIDY} bye`), 'dictated words go where the cursor is');
  check(await field(`Hi Lea, ${TIDY} bye`) && last('record_start').dictated && count('send_voice') === sends && last('record_drop').id === 'a' + n, 'they are tidied, the sound is deleted and nothing is sent by itself');
  await page.keyboard.press('Shift+Meta+d');
  check(await says('Listening'), 'the next words can follow at once');
  await page.keyboard.press('Escape');
  await page.fill('#reply', '');
  await page.waitForFunction(() => !document.querySelector('#take *'));

  // What can be missing.
  app.says = { record_start: 'no-permission' };
  await page.keyboard.press('Meta+d');
  check(await says('may not use the microphone'), 'without the microphone it says where to allow it');
  await card('v5-no-permission.png');
  await page.getByRole('button', { name: 'Open System Settings' }).click();
  await wait(100);
  check(last('open_help')?.what === 'no-permission', 'and opens that place');
  app.says = { record_start: 'no-sokki' };
  await page.keyboard.press('Shift+Meta+d');
  check(await says('Get Sokki'), 'dictating without Sokki says so before you speak');
  await page.locator('#reply').press('Escape');
  check(!(await strip()), 'esc puts that away');
  app.says = { recording_text: 'meeting' };
  await page.keyboard.press('Meta+d');
  await says('Recording');
  await page.keyboard.press('Meta+d');
  check(await says('Sokki is in a meeting') && (await page.locator('#take .sound').count()) === 1, 'during a meeting the recording is there, the text not');
  await card('v6-no-text.png');
  await page.keyboard.press('Enter');
  await empty();
  check(last('send_voice').text === null, 'and goes without it');
  app.says = { record_stop: () => null };
  app.says.record_stop = null;
  app.says = {};

  // After a restart.
  app.kept = [{ id: 'b1', chat_id: '!lea:x', dictated: false, seconds: 7 }];
  await page.reload();
  await page.waitForFunction(() => document.querySelector('.notice')?.textContent.includes('Lea Krause'));
  await open('Lea');
  check(await field(TIDY) && (await page.locator('#take .sound').count()) === 1, 'a recording that wasn’t sent is there after a restart');
  await page.keyboard.press('Enter');
  await empty();
  app.kept = [];

  // As two messages on the network, as one thing here.
  const said = await page.evaluate(() => {
    const voice = { id: '$v', from: 'me', at: new Date().toISOString(), kind: 'audio', transcript: 'done', text: 'On my way', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' } };
    const text = { id: '$t', from: 'me', at: new Date().toISOString(), text: 'On my way', reply_to: { id: '$v', from: 'me', kind: 'audio', text: 'On my way' } };
    const words = (msgs) => withDays(msgs).filter((b) => b.matches('.msg')).map((b) => b.textContent.split('On my way').length - 1).join();
    return [words([voice, text]), words([voice]), words([voice, { ...text, text: 'On my way!' }])];
  });
  check(said.join(' ') === '0,1 1 1,2', 'a voice message and its text show the words once: ' + said.join(' '));
}
