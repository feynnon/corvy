// The part of ui-smoke.mjs about what you do while something can't be drawn: Rust gets it all
// the same, and the console has the error. What you wrote would be gone else: it stands in the
// chat, the field is empty, and nobody was told to send it. All made up.
import { passes } from './files.mjs';
import { forget, server as outbox } from './outbox.mjs';
import { votesOn } from './polls.mjs';
import { areThere, calmDown } from './programs.mjs';
import { isOn, switchTo } from './settings.mjs';

const CANT = 'made up: this can’t be drawn';
export const meantTo = (e) => String(e).includes(CANT); // no error of the window

export async function goesAllTheSame({ page, check, answers, family, open, calls }) {
  const LEA = '!lea:x';
  let heard = 0;
  page.on('pageerror', (e) => { if (meantTo(e)) heard++; });
  await page.evaluate((CANT) => {
    const broken = [];
    window.breaks = (on, name) => { broken.push([on, name, on[name]]); on[name] = () => { throw new Error(CANT); }; };
    window.mends = () => { for (const [on, name, was] of broken.splice(0)) on[name] = was; };
  }, CANT);
  const comes = async (is) => { for (let i = 0; i < 200 && !(await is()); i++) await page.waitForTimeout(10); return !!(await is()); };
  // `does` breaks something and then does it. Rust has to hear of `cmd`, `n` times.
  const goes = async (what, cmd, does, n = 1) => {
    const before = calls.length, had = heard;
    const has = () => calls.slice(before).filter((c) => c === cmd).length;
    await page.evaluate(does).catch(() => {});
    const went = await comes(() => has() >= n), said = await comes(() => heard > had);
    await page.evaluate(() => mends());
    check(went && said && has() === n, `${what} goes also if something can’t be drawn, and the console says so: ${has()} ${cmd}, ${heard - had} errors`);
  };
  const waits = async () => { outbox.mood = 'silent'; await page.evaluate(() => { for (const t of ['One', 'Two']) { $('reply').value = t; $('reply').form.requestSubmit(); } }); await comes(() => page.evaluate(() => goingIn(here()).filter((o) => o.posted).length === 2)); };

  // What moves, moves for so long that something can happen meanwhile.
  await forget(page);
  const messages = [1, 2, 3].map((i) => ({ id: `$w${i}`, from: 'Lea Krause', at: new Date(Date.now() - (9 - i) * 60e3).toISOString(), ts: Date.now() - (9 - i) * 60e3, text: `Number ${i}` }));
  const lea = await page.evaluate((id) => state.chats.find((c) => c.chat_id === id), LEA);
  answers.set(LEA, () => ({ chat: { ...lea, unread: 0, member_count: 2 }, messages: [...messages, ...(outbox.there.get(LEA) || [])], more_before: false }));
  await open('Jonas');
  await open('Lea');

  await goes('what you write', 'post', () => { breaks(glide, 'to'); $('reply').value = 'Hello'; $('reply').form.requestSubmit(); });
  await goes('what you write, before the first picture of it,', 'post', () => { breaks(glide, 'from'); $('reply').value = 'Hello'; $('reply').form.requestSubmit(); });
  await goes('what you write, with the list,', 'post', () => { breaks(window, 'drawList'); $('reply').value = 'Hello'; $('reply').form.requestSubmit(); });
  check(await page.evaluate(() => !$('reply').value), 'and the field is empty');
  await goes('what you pass on to two chats', 'post', () => { breaks(glide, 'to'); breaks(window, 'drawList'); sendPast(['!lea:x', '!jonas:x'], 'For both', () => []); }, 2);
  await page.evaluate(() => { forward.open([state.messages[0]]); });
  await goes('what you pass on in the chooser', 'post', () => {
    breaks(viewer, 'close');
    document.querySelector('dialog.forward .goal .tick').click();
    document.querySelector('dialog.forward .foot .fill').click();
  });

  await forget(page);
  outbox.mood = 'refuses';
  await page.evaluate(() => { $('reply').value = 'Once more'; $('reply').form.requestSubmit(); });
  await comes(() => page.evaluate(() => goingIn(here()).some((o) => o.failed)));
  await goes('another try', 'again', () => { breaks(glide, 'to'); breaks(window, 'drawList'); [...document.querySelectorAll('#msgs .unsent button')].find((b) => b.textContent === 'Try again').click(); });
  await forget(page);
  await waits();
  await goes('that two aren’t sent after all', 'take_back', () => { breaks(window, 'drawFiles'); takeBack('!lea:x', goingIn('!lea:x').slice(), true); }, 2);
  await forget(page);
  outbox.mood = 'takes';
  passes.files.set('$late', ['late.pdf', 2_000, 'file']);
  await goes('a file that came after ↩', 'post', () => {
    attach('!lea:x', 'message', [{ id: 'of $late', of: '$late', name: 'late.pdf', size: 2000, looks: 'file' }]);
    $('reply').form.requestSubmit();
    breaks(window, 'drawFiles');
  }, 2);

  // What you say.
  const voice = isOn('voice-record');
  switchTo('voice-record', true);
  await page.evaluate(() => refreshStatus());
  const speaks = async () => { await comes(() => page.evaluate(() => !!live?.id)); await page.evaluate(() => { for (let t = 0; t < 3; t += 0.1) window.__heard.recording({ payload: { id: live.id, seconds: t, level: 50 } }); }); };
  await goes('the microphone', 'record', () => { breaks(window, 'drawTrouble'); breaks(window, 'drawVoice'); record(false); });
  await speaks();
  await goes('a voice message', 'post', () => { breaks(window, 'drawVoice'); breaks(window, 'drawFiles'); $('reply').form.requestSubmit(); });
  await page.evaluate(() => { record(false); });
  await speaks();
  await goes('that you throw one away', 'discard', () => { breaks(window, 'drawFiles'); stopRecording(true); });
  await page.evaluate(() => { record(true); });
  await speaks();
  await goes('what you dictate', 'write_down', () => { breaks(window, 'drawFiles'); stopRecording(); });
  await page.evaluate(() => { dictated.clear(); record(true); });
  await speaks();
  await goes('that you throw away what you dictate', 'discard', () => { breaks(window, 'drawFiles'); stopRecording(true); });
  await page.evaluate(() => { writeDown(here(), { id: 'again', duration: 2000, toText: true }); });
  await goes('that you throw it away later', 'discard', () => { breaks(window, 'drawFiles'); throwAway(here(), dictatedIn(here())[0]); });
  switchTo('voice-record', voice);
  await page.evaluate(() => { dictated.clear(); attached.clear(); $('toast').replaceChildren(); drawFiles(); return refreshStatus(); });

  // Under a message.
  const poll = { question: 'When?', most: 1, voters: 0, answers: [{ id: 'a', text: 'Friday', votes: 0, by: [] }, { id: 'b', text: 'Sunday', votes: 0, by: [] }] };
  votesOn({ id: '$poll', poll: structuredClone(poll) });
  answers.set(family.chat_id, () => ({ chat: { ...family, unread: 0, votes: true, member_count: 3 }, messages: [...messages, { ...messages[0], id: '$poll', text: 'Poll: When?', poll }], more_before: false }));
  await open('Family');
  await comes(() => page.evaluate(() => !!document.getElementById('m-$poll')));
  await goes('a reaction', 'react', () => { breaks(viewer, 'about'); give(state.messages[0], '👍'); });
  await page.waitForTimeout(400); // a click on what has just moved counts for nothing
  await goes('a vote', 'vote', () => { breaks(document.querySelector('[id="m-$poll"] .poll'), 'querySelector'); document.querySelector('[id="m-$poll"] .choice').click(); });

  // Another program that asks whether it may write as you.
  const asks = (...all) => { areThere(...all); return page.evaluate(() => window.__heard.programs()); };
  await asks({ key: 'k9', name: 'Phone', may: 'asks', at: Date.now(), until: Date.now() + 600e3, instead: false });
  await page.locator('#asks .told').waitFor();
  await calmDown(page);
  await goes('that a program may not write as you', 'decide', () => { breaks($('asks'), 'replaceChildren'); [...document.querySelectorAll('#asks button')].at(-1).click(); });
  await asks();
  await page.evaluate(() => $('asks').replaceChildren());

  await open('Jonas');
  const fix = (on) => page.evaluate((on) => { window.onIt = on; }, on);
  await fix(false);
  await goes('a word put right', 'set_fix', () => { breaks(window, 'drawSaid'); setFix(state.messages.find((m) => m.id === '$voice'), 0, window.onIt); });
  await fix(true);
  await page.evaluate(() => setFix(state.messages.find((m) => m.id === '$voice'), 0, window.onIt));

  // A glide that had nothing left to move never ended, and the next ↩ threw (glide.js). Lea's
  // chat is so short that nothing moves in it but what comes below something that leaves.
  await forget(page);
  outbox.mood = 'refuses';
  await open('Lea');
  await page.evaluate(() => { $('reply').value = 'This one leaves'; $('reply').form.requestSubmit(); });
  await comes(() => page.evaluate(() => goingIn(here()).some((o) => o.failed) && !glide.isOn()));
  outbox.mood = 'silent';
  let fileComes;
  passes.slow = new Promise((r) => { fileComes = r; });
  passes.files.set('$lake', ['lake.pdf', 2_000, 'file']);
  await page.evaluate(() => { const s = document.documentElement.style; s.setProperty('--glide', '3000ms'); s.setProperty('--glide-most', '3000ms'); sendPast([here()], '', () => [{ id: 'of $lake', of: '$lake', name: 'lake.pdf', size: 2000, looks: 'file' }]); glide.land(); });
  await comes(() => page.evaluate(() => goingIn(here()).every((o) => o.posted)));
  await page.evaluate(() => { takeBack(here(), [goingIn(here())[0]]); });
  const moved = await page.evaluate(() => glide.isOn());
  const posts = outbox.posts.length;
  fileComes();
  passes.slow = null;
  await comes(() => outbox.posts.length > posts);
  await page.waitForTimeout(200);
  await page.evaluate(() => { document.documentElement.style = ''; });
  await comes(() => page.evaluate(() => !glide.isOn()));
  check(moved && !(await page.evaluate(() => glide.isOn())), 'a glide ends also if what moved was drawn as another one meanwhile');
  const before = outbox.posts.length;
  await page.evaluate(() => { for (const t of ['First', 'Second']) { $('reply').value = t; $('reply').form.requestSubmit(); } }).catch(() => {});
  check(await comes(() => outbox.posts.length === before + 2), 'and what you write after that goes');

  // The answer about them comes a moment later. After "forget" it would put them back into the chat.
  await comes(() => page.evaluate(() => goingIn(here()).every((o) => o.posted)));
  await forget(page);
  outbox.mood = 'takes';
  for (const id of [LEA, family.chat_id]) answers.delete(id);
  await open('Jonas');
}
