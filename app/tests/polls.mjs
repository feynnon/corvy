// The part of ui-smoke.mjs about polls: how one stands in the chat, that a click votes at once
// and another takes it back, who chose what, and what happens if a vote doesn't get through.
import { join } from 'node:path';

const asked = []; // what `vote` was called with
let refuse = null, slow = 0, messages = [];
export const votesOn = (...all) => { messages = all; };

export function voting(cmd, args) {
  if (cmd !== 'vote') return undefined;
  asked.push(args.answers.join());
  return new Promise((done, no) => setTimeout(() => {
    if (refuse) { no(refuse); return; }
    const p = messages.find((m) => m.id === args.messageId).poll;
    const before = p.answers.some((a) => a.by.some((v) => v.from === 'me'));
    for (const a of p.answers) {
      a.by = a.by.filter((v) => v.from !== 'me');
      if (args.answers.includes(a.id)) a.by.push({ from: 'me', picture: null, ts: Date.now() });
      a.votes = a.by.length;
    }
    p.voters += (args.answers.length > 0) - before;
    done(structuredClone(p));
  }, slow));
}

export async function polling({ page, check, out, answers, family, open }) {
  const start = new Date((await page.evaluate(() => Date.now())) - 6e5).setMilliseconds(0); // the window's clock may be another by now
  const say = (id, s, more) => ({ id, from: 'Paula Weber', at: new Date(start + s * 1000).toISOString(), ts: start + s * 1000, ...more });
  const by = (...names) => names.map((from, i) => ({ from, picture: from === 'Ben Weber' ? 'mxc://x/ben' : null, ts: start + 6e4 * (i + 1) }));
  const poll = (most, question, ...all) => ({ question, most, voters: new Set(all.flatMap(([, ...names]) => names)).size, answers: all.map(([text, ...names], i) => ({ id: 'abcde'[i], text, votes: names.length, by: by(...names) })) });
  const at = (id) => page.locator(`[id="m-${id}"]`), line = (id, n) => at(id).locator('.choice').nth(n);
  const shows = (id) => at(id).evaluate((b) => [...b.querySelectorAll('.choice')].map((c) => `${c.ariaPressed === 'true' ? '✓' : ''}${c.querySelector('.option').textContent} ${c.querySelector('.count').textContent || 0} ${Math.round(parseFloat(c.querySelector('.share > span').style.width))}%`).join(', '));
  const becomes = (id, want) => page.waitForFunction(([i, n]) => [...document.getElementById('m-' + i).querySelectorAll('.choice')].filter((c) => c.ariaPressed === 'true').map((c) => c.dataset.answer).join() === n, [id, want], { timeout: 3000 }).then(() => true, () => false);
  const calls = async (n) => { for (let i = 0; i < 100 && asked.length < n; i++) await page.waitForTimeout(20); return asked.length === n; };
  // A click as a hand does it. Playwright's own scrolls the button elsewhere first while it still
  // comes back from the last press, and a click on what has just moved there counts for none.
  const middle = (id, n) => line(id, n).evaluate((b) => { const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; });
  const tap = async (id, n) => {
    const away = await line(id, n).evaluate((b) => { const r = b.getBoundingClientRect(), box = $('msgs').getBoundingClientRect(), away = r.top < box.top || r.bottom > box.bottom; if (away) b.scrollIntoView({ block: 'center' }); return away; });
    if (away) await page.waitForTimeout(350);
    await page.mouse.click(...await middle(id, n));
  };
  const chat = { ...family, unread: 0, votes: true, members: ['Ben Weber', 'Paula Weber', 'Tom Berger'] };
  answers.set(family.chat_id, () => ({ chat, messages: structuredClone(messages), more_before: false }));
  const show = async (...all) => {
    messages = all;
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
  };

  await show(
    say('$one', 1, { text: 'Poll: When do we go?', poll: poll(1, 'When do we go to the lake?', ['Friday', 'Ben Weber'], ['Saturday morning, if it doesn’t rain and the boat is ready by then', 'Paula Weber', 'Tom Berger', 'Mira Sommer'], ['Sunday']) }),
    say('$many', 2, { from: 'me', text: 'Poll: Who brings what?', poll: poll(3, 'Who brings what?', ['Bread', 'me'], ['Apples', 'me', 'Ben Weber'], ['<b>Tea</b>']) }),
    say('$over', 3, { text: 'Poll: The blue boat?', poll: { ...poll(1, 'Do we take the blue boat?', ['Yes', 'me', 'Ben Weber'], ['No', 'Paula Weber']), ended: true } }),
    say('$none', 4, { text: 'Poll: Dogs?', poll: poll(1, 'Are dogs allowed?', ['Yes'], ['No']) }));
  check((await shows('$one')) === 'Friday 1 25%, Saturday morning, if it doesn’t rain and the boat is ready by then 3 75%, Sunday 0 0%', 'a poll shows its answers, how many chose each, and a bar: ' + (await shows('$one')));
  const how = await page.evaluate((ids) => ids.map((i) => document.getElementById('m-' + i).querySelector('.how').textContent).join(), ['$one', '$many', '$over']);
  check(how === 'Select one,Select one or more,Final results', 'whether one or more can be chosen, or that it is over: ' + how);
  check((await at('$many').locator('b').count()) === 0 && (await line('$many', 2).innerText()).includes('<b>Tea</b>'), 'an answer is only ever text');
  check((await line('$one', 1).locator('.who3 .avatar').count()) === 3 && (await line('$many', 0).locator('.who3 .avatar').count()) === 0, 'the faces of those who chose it stand beside it, yours doesn’t: there is a tick');
  check((await at('$none').locator('.votes').innerText()) === 'No votes' && (await at('$none').locator('.votes').isDisabled()), 'without votes there is nothing to look at');
  await page.mouse.move(5, 5);
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await page.screenshot({ path: join(out, 'q1-polls.png') });
  const places = () => page.evaluate((ids) => ids.map((i) => { const r = document.getElementById('m-' + i).getBoundingClientRect(); return [document.getElementById('m-' + i).offsetTop, r.width, r.height].map(Math.round).join('/'); }).join(' '), ['$one', '$many', '$none']);
  const was = await places();

  // One answer: another click changes it, the same again takes it back.
  await tap('$one', 0);
  check((await becomes('$one', 'a')) && (await calls(1)) && asked[0] === 'a', 'a click votes');
  check((await shows('$one')).startsWith('✓Friday 2 40%'), 'and the bars follow: ' + (await shows('$one')));
  await tap('$one', 1);
  check((await becomes('$one', 'b')) && (await calls(2)) && asked[1] === 'b', 'where one can be chosen, another takes its place');
  await tap('$one', 1);
  check((await becomes('$one', '')) && (await calls(3)) && asked[2] === '', 'a second click takes it back');
  await line('$many', 2).focus();
  await page.keyboard.press('Space');
  check((await becomes('$many', 'a,b,c')) && (await calls(4)) && asked[3] === 'a,b,c', 'where several can, it joins them, also with the keyboard');
  check((await page.evaluate(() => document.activeElement.dataset.answer)) === 'c', 'and the keyboard stays there');
  await tap('$over', 1);
  await page.waitForTimeout(100);
  check(asked.length === 4 && (await shows('$over')).startsWith('✓Yes 2'), 'one that is over takes no votes');
  check((await places()) === was, 'nothing moves when votes come: ' + was);

  // While one is on its way, only the last of several clicks goes after it.
  slow = 300;
  for (const n of [0, 1, 0]) { await tap('$many', n); await page.waitForTimeout(20); }
  check((await becomes('$many', 'c,a').then((ok) => ok || becomes('$many', 'a,c'))) && (await calls(6)), 'quick clicks show at once and make two votes, not three: ' + asked.slice(4).join(' | '));
  check(asked[5].split(',').sort().join() === 'a,c', 'the last one says all that is chosen');
  await page.waitForTimeout(400);
  await page.evaluate(() => refreshMessages());
  check((await becomes('$many', 'a,c')) && asked.length === 6, 'and so it is when the chat is read again');
  slow = 0;
  refuse = 'WhatsApp isn’t running right now. Try again in a moment.';
  await tap('$one', 2);
  check((await becomes('$one', '')) && (await page.getByText('WhatsApp isn’t connected').count()) > 0, 'one that doesn’t get through is taken out again, and it says so');
  // Its answer got lost: then nobody knows, and it doesn't say that it wasn't sent.
  refuse = '⚠️ Your vote may not have arrived: the Matrix server gave no answer: reset';
  const maybe = 'Your vote may not have been sent. Check on your phone.';
  await tap('$one', 2);
  check((await becomes('$one', '')) && (await page.getByText(maybe).count()) === 1, 'one of which nobody knows whether it was sent says that');
  slow = 1200;
  await tap('$one', 2);
  await open('Jonas');
  await page.locator('#notice', { hasText: 'vote' }).waitFor();
  const said = (await page.locator('#notice').innerText()).split('\n')[0];
  check(said.endsWith(`Family & friends: ${maybe}`), 'also in another chat, and only that: ' + said);
  await page.locator('#notice').getByRole('button', { name: 'Dismiss' }).click();
  await open('Family');
  slow = 0;
  refuse = null;
  await page.evaluate(() => trouble(state.shown));

  // A vote of someone else, while you read further up.
  messages[0].poll = poll(1, messages[0].poll.question, ['Friday', 'Ben Weber', 'Tom Berger'], [messages[0].poll.answers[1].text, 'Paula Weber'], ['Sunday']);
  await page.evaluate(async (polls) => { const { core } = window.__TAURI__, was = core.invoke; core.invoke = (cmd, a) => (cmd === 'reactions' ? Promise.resolve({ reactions: {}, polls, failed: [] }) : was(cmd, a)); await refreshReactions(); core.invoke = was; }, { $one: messages[0].poll });
  check((await shows('$one')).startsWith('Friday 2 67%'), 'the votes of others come, too, while the chat is scrolled up: ' + (await shows('$one')));

  // Who chose what.
  await at('$one').locator('.votes').click();
  const list = page.locator('.menu .voters');
  const names = await list.evaluate((l) => [...l.querySelectorAll('.question, .option, .count, .voter .name')].map((e) => e.textContent).join('|'));
  check(names === `When do we go to the lake?|Friday|2 votes|Tom Berger|Ben Weber|${messages[0].poll.answers[1].text}|1 vote|Paula Weber|Sunday|0 votes` && (await list.locator('.voter .hint').allInnerTexts()).filter(Boolean).length === 3, '“View votes” says who chose what, and when: ' + names);
  await page.screenshot({ path: join(out, 'q2-votes.png') });
  await page.keyboard.press('Escape');
  check(!(await list.count()) && (await page.evaluate(() => state.shown !== null)), 'Esc closes it, and only that');

  // A message comes and moves the answers below a pointer that rests: a click that was on its
  // way then is for none of them. The one after that is.
  const lake = messages;
  const talk = (n) => Array.from({ length: n }, (_, i) => say(`$t${i}`, i, { text: `Let’s see, ${i}` }));
  const which = (x, y) => page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('.choice')?.dataset.answer ?? null, [x, y]);
  const comes = async (n, tall, onItsWay) => {
    const now = await page.evaluate(() => Date.now()); // what is older doesn't glide
    messages.push({ ...say(`$n${n}`, 90 + n, { text: tall ? 'Two\nlines' : 'Me too' }), at: new Date(now).toISOString(), ts: now });
    await page.evaluate(() => refreshMessages());
    await page.waitForFunction((n) => !!document.getElementById(`m-$n${n}`), n);
    if (!onItsWay) await landed();
  };
  const landed = () => page.waitForFunction(() => !glide.isOn()).then(() => page.evaluate(() => new Promise((seen) => requestAnimationFrame(() => requestAnimationFrame(seen)))));
  // For the window no time goes by here, so it can't be too long ago, however busy the Mac is.
  const clock = (stands) => page.evaluate((stands) => { delete performance.now; if (stands) { const now = performance.now(); performance.now = () => now; } }, stands);
  const press = async () => { const n = asked.length; await page.mouse.down(); await page.mouse.up(); await page.evaluate(() => new Promise(requestAnimationFrame)); await page.waitForTimeout(40); return asked.slice(n).map((a) => a || 'none').join('|'); };
  await show(...talk(30), say('$boat', 60, { text: 'Poll: Who rows?', poll: poll(1, 'Who rows?', ['Ada'], ['Ben'], ['Mira'], ['Tom'], ['Paula']) }));
  await page.evaluate(() => { const box = $('msgs'); box.scrollTop = box.scrollHeight; });
  const { x, y, width, height } = await line('$boat', 2).boundingBox();
  const spot = [x + width / 2, y + height / 2];
  await page.mouse.move(...spot);
  await page.waitForTimeout(400);
  const aimed = await which(...spot);
  await clock(true);
  await comes(1, true);
  const moved = await which(...spot);
  const stray = await press();
  await clock(false);
  check(aimed === 'c' && moved !== 'c' && stray === '' && (await becomes('$boat', '')), `a click in the moment in which a message moves another answer there votes for none: ${aimed}, ${moved}, “${stray}”`);
  await page.waitForTimeout(350);
  const next = await press();
  check(next === moved && !!moved, `the next one does: ${moved}, “${next}”`);
  const off = await page.evaluate(() => fromEnd($('msgs')));
  check(off < 1, `and the chat stays at its end: ${off} px`);
  await page.evaluate(() => { $('msgs').scrollTop -= 60; });
  await page.waitForTimeout(400);
  const last = await line('$boat', 1).boundingBox();
  await page.mouse.move(last.x + last.width / 2, last.y + 4);
  await page.waitForTimeout(400);
  await page.evaluate(() => { $('msgs').scrollTop += 8; });
  check((await press()) === 'b', 'what has moved and is still below the pointer is what you meant');
  await page.evaluate(() => { $('msgs').scrollTop += 60; });
  const fresh = await line('$boat', 3).boundingBox();
  await page.mouse.move(fresh.x + fresh.width / 2, fresh.y + fresh.height / 2);
  check((await press()) === 'd', 'and who has moved the pointer since has aimed anew');
  // On the way (glide.js, here so slow that a busy Mac keeps up) what you see is what you click,
  // and it counts for nothing once another stands there than the one you were on.
  const lasts = (time) => page.evaluate((time) => { for (const x of ['--glide', '--glide-most']) document.documentElement.style.setProperty(x, time); }, time);
  await page.evaluate(() => { const box = $('msgs'); box.scrollTop = box.scrollHeight; });
  const top = await middle('$boat', 0);
  await page.mouse.move(...top);
  await page.waitForTimeout(400);
  await lasts('8000ms');
  await comes(3, false, true);
  const sets = await page.evaluate(() => glide.isOn()), first = await press();
  await landed();
  const third = await middle('$boat', 2);
  await page.mouse.move(...third);
  await page.waitForTimeout(400);
  await comes(4, true, true);
  await page.waitForFunction(([x, y]) => glide.isOn() && [y - 8, y].every((y) => document.elementFromPoint(x, y)?.closest('.choice')?.dataset.answer === 'd'), third);
  const halfway = await press();
  await landed();
  await page.waitForTimeout(400);
  const there = await which(...third), after = await press();
  await lasts('');
  await tap('$boat', 'abcde'.indexOf(there));
  await becomes('$boat', '');
  check(sets && first === 'a', `while a message glides in, a click votes for what you see: “${first}”`);
  check(halfway === '' && there !== 'c' && after === there, `not if another has come there by then, and once it stands the next click does: “${halfway}”, ${there}, “${after}”`);
  // Two quick clicks on two answers both count, also where the pointer rested when they moved.
  const two = async (n, move) => {
    const rests = await middle('$boat', n);
    await page.mouse.move(...rests);
    await page.waitForTimeout(400);
    await clock(true);
    await move();
    const now = await which(...rests);
    await page.mouse.move(...await middle('$boat', 4));
    const votes = [await press(), await page.mouse.move(...rests), await press()].filter((v) => v !== undefined).join();
    await clock(false);
    check(!!now && now !== 'abcde'[n] && votes === `e,${now}`, `two quick clicks on two answers both count, ${move === press ? 'also when your own vote' : 'when a message'} has moved them: ${'abcde'[n]}, ${now}, “${votes}”`);
  };
  await page.evaluate(() => { const box = $('msgs'); box.scrollTop = box.scrollHeight; });
  await two(1, () => comes(2, true));
  // Your vote moves them when it takes away the line that says the last one didn't get through.
  refuse = 'WhatsApp isn’t running right now. Try again in a moment.';
  await tap('$boat', 0);
  await page.getByText('WhatsApp isn’t connected').first().waitFor();
  refuse = null;
  await two(2, press);
  await page.evaluate(() => { const over = el('div', { onclick: () => over.remove() }); over.style.cssText = 'position:fixed;inset:0;z-index:99'; document.body.append(over); });
  const twice = [await press(), await press()].join();
  await page.waitForTimeout(400);
  check(twice === ',' && (await press()) === 'none', 'nor does the second click of a double one that closed something above it; the one after that takes the vote back');
  // The same in a chat that is too short to scroll, where something above gets taller. Long
  // after that the first click counts.
  await show(say('$t0', 1, { text: 'Hi' }), say('$boat', 60, { text: 'Poll: Who rows?', poll: poll(1, 'Who rows?', ['Ada'], ['Ben'], ['Mira'], ['Tom'], ['Paula']) }));
  const second = await line('$boat', 1).boundingBox(), here = [second.x + second.width / 2, second.y + second.height / 2];
  const taller = async (text) => { messages[0].text = text; await page.evaluate(() => refreshMessages()); await landed(); return which(...here); };
  await page.mouse.move(...here);
  await page.waitForTimeout(400);
  const short = await page.evaluate(() => $('msgs').scrollHeight <= $('msgs').clientHeight), now = await clock(true).then(() => taller('Hi\nAnd\nmore'));
  const atOnce = await press();
  await clock(false);
  await page.waitForTimeout(400);
  const then = await taller('Hi');
  await page.waitForTimeout(400);
  const later = await press();
  check(short && now !== 'b' && then === 'b' && atOnce === '' && later === 'b', `in a short chat, too, and some time later the first click votes: ${[short, now, atOnce, then, later]}`);
  const sums = asked.length;
  messages = lake;

  // Two of the same name, and a time that can't be.
  const twins = poll(1, 'Who sails?', ['We do', 'Ada Brandt', 'Ada Brandt'], ['We don’t']);
  twins.answers[0].by[0].ts = 9e15;
  const polls = messages;
  await show(say('$twins', 1, { text: 'Poll: Who sails?', poll: twins }));
  check((await line('$twins', 0).locator('.who3 .avatar').count()) === 2, 'two people of the same name have a face each');
  await at('$twins').locator('.votes').click();
  check((await list.locator('.voter .avatar').count()) === 2 && (await list.locator('.voter .hint').evaluateAll((all) => all.map((e) => !!e.textContent).join())) === 'true,false', 'in the list too, and a time that can’t be is left out');
  await page.keyboard.press('Escape');

  // Asked before the chat was copied here: the bridges don't bring who had voted.
  const old = (p) => ({ ...p, votes_missing: 'phone' });
  await show(say('$old', 1, { text: 'Poll: Dogs?', poll: old(poll(1, 'Are dogs allowed?', ['Yes'], ['No'])) }), say('$some', 2, { from: 'me', text: 'Poll: Cats?', poll: old(poll(1, 'And cats?', ['Yes', 'Ben Weber'], ['No'])) }));
  check((await at('$old').innerText()).includes('There may be more votes on your phone.') && !(await at('$old').locator('.votes').isVisible()) && (await at('$some').innerText()).includes('There may be more votes on your phone.') && (await at('$some').locator('.votes').innerText()) === 'View votes', 'a poll whose votes aren’t here doesn’t say that nobody has voted');
  await page.screenshot({ path: join(out, 'q3-old-polls.png') });

  // Where the network has no votes from here.
  chat.votes = false;
  await show(...polls);
  await tap('$one', 0);
  await page.waitForTimeout(80);
  check(asked.length === sums && !(await line('$one', 0).locator('.tick').isVisible()), 'where you can’t vote from here there is nothing to tick');
  answers.delete(family.chat_id);
}
