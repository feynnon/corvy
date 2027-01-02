// The part of ui-smoke.mjs about who is typing: what the window says, that nothing that
// stands there moves, and that the message comes where the dots were.
import { join } from 'node:path';

export async function typed({ page, check, out, calls, latest, answers, chats, open }) {
  const family = chats.find((c) => c.chat_id === '!fam:x'), lea = chats.find((c) => c.chat_id === '!lea:x');
  // All of it is from today, also just after midnight: a line with the day would come between.
  const since = Math.min(50 * 60e3, Date.now() - new Date().setHours(0, 0, 0, 0)), start = Date.now() - since, messages = { [family.chat_id]: [], [lea.chat_id]: [] }, was = [family, lea].map((c) => ({ ...c }));
  const say = (chat, id, min, from, text) => { const ts = Math.round(start + min * since / 50), m = { id, from, text, ts, at: new Date(ts).toISOString() }; messages[chat.chat_id].push(m); chat.last_message = { from, at: m.at, text }; };
  for (const c of [family, lea]) answers.set(c.chat_id, () => ({ chat: { ...c, unread: 0, members: ['Paula Weber', 'Ben Weber'] }, messages: messages[c.chat_id], more_before: false }));
  Object.assign(family, { unread: 0 });
  for (let i = 0; i < 30; i++) say(family, `$t${i}`, i, i % 2 ? 'me' : 'Paula Weber', `Number ${i}`);
  say(lea, '$e1', 1, 'Lea Krause', 'Shall we go at eight?');
  say(lea, '$e2', 2, 'me', 'Yes!');

  const tell = (chat, ...names) => page.evaluate(([chat_id, people]) => window.__heard.typing({ payload: { chat_id, people } }), [chat.chat_id, names.map((name) => ({ name, picture: null }))]);
  const frames = (n = 2) => page.evaluate((n) => new Promise((r) => { const next = () => (n-- ? requestAnimationFrame(next) : r()); next(); }), n);
  const line = () => page.locator('#now').textContent();
  const inRow = (name) => page.locator('#chats .row', { hasText: name }).locator('.prev').innerText();
  const dots = () => page.locator('#msgs .typing').count();
  const gone = () => page.waitForFunction(() => !document.querySelector('.typing') && !$('now').textContent && !document.querySelector('.typed'));
  const stands = () => page.evaluate(() => JSON.stringify([...document.querySelectorAll('.crumb > *, .crumb .title, #chats .row, #chats .name, .compose, #reply')].map((e) => { const r = e.getBoundingClientRect(); return [e.className || e.id, r.left, r.top, r.width, r.height]; })));
  const atEnd = () => page.evaluate(() => { const m = $('msgs'); return Math.round(m.scrollHeight - m.scrollTop - m.clientHeight); });

  // --- what the app knows of you: whether you can see it, and the chat in front of you
  const told = async (chat) => { for (let i = 0; i < 50 && latest.in_sight.chat !== chat; i++) await page.waitForTimeout(20); return latest.in_sight.on && latest.in_sight.chat === chat; };
  await open('Family');
  const first = await told(family.chat_id);
  await open('Lea');
  check(first && await told(lea.chat_id), 'the app knows which chat is open');
  await page.evaluate(() => { document.hasFocus = () => false; dispatchEvent(new Event('blur')); });
  const away = await told(null);
  await page.evaluate(() => { delete document.hasFocus; dispatchEvent(new Event('focus')); });
  const back = await told(lea.chat_id);
  await page.evaluate(() => settingsPage.open());
  const inSettings = await told(null);
  await page.evaluate(() => settingsPage.close());
  check(away && back && inSettings && await told(lea.chat_id), 'and that none is while another app or the settings are in front');
  const times = calls.filter((c) => c === 'in_sight').length;
  await page.evaluate(() => refresh());
  await frames(3);
  check(calls.filter((c) => c === 'in_sight').length === times, 'it is told once, not with every change');

  // --- one person
  await open('Lea');
  const before = await stands(), [top, drawn] = await page.evaluate(() => [document.querySelector('[id="m-$e1"]').getBoundingClientRect().top, document.querySelector('[id="m-$e1"]')].map((x) => (typeof x === 'number' ? x : x.textContent)));
  await page.locator('#reply').fill('I am writing too');
  await tell(lea, 'Lea Krause');
  await frames();
  check((await line()) === 'typing…' && (await inRow('Lea')) === 'typing…' && (await dots()) === 1, 'somebody is typing: below the name, in the list and as dots in the chat');
  check((await stands()) === before && (await page.evaluate(() => document.querySelector('[id="m-$e1"]').getBoundingClientRect().top)) === top && !!drawn, 'and nothing that stood there has moved');
  check((await page.locator('#reply').inputValue()) === 'I am writing too' && (await page.evaluate(() => document.activeElement.id)) === 'reply', 'what you are writing stays, and the cursor in it');
  check((await page.locator('.typing').getAttribute('aria-label')) === 'typing…' && !(await page.locator('.typing .avatar').count()), 'VoiceOver says it; with one person there is no face');
  await page.mouse.move(5, 5);
  await page.screenshot({ path: join(out, 't1-typing.png') });

  // The bridge says it is over, and the message is there a moment later: nobody sees the chat without both.
  const at = (what) => page.evaluate((what) => { const r = document.querySelector(what).getBoundingClientRect(); return [r.left, r.top, r.height].join(); }, what);
  const place = await at('.typing');
  await page.evaluate(() => {
    window.seen = [];
    const look = () => { window.seen.push([!!document.querySelector('.typing'), !!document.querySelector('[id="m-$e3"]'), !!$('now').textContent].map(Number).join('')); if (window.seen) window.looks = requestAnimationFrame(look); };
    look();
  });
  await tell(lea);
  await page.waitForTimeout(150);
  say(lea, '$e3', 3, 'Lea Krause', 'Good');
  await page.evaluate(() => changed());
  await page.waitForFunction(() => document.querySelector('[id="m-$e3"]'));
  await frames(3);
  const seen = await page.evaluate(() => { cancelAnimationFrame(window.looks); return [...new Set(window.seen)].join(); });
  check(seen === '101,010', 'the message comes in the frame in which the dots go: ' + seen);
  check((await at('[id="m-$e3"]')) === place, 'and stands exactly where they were: ' + place);
  await page.waitForFunction(() => !document.querySelector('.typed'));
  check((await inRow('Lea')) === 'Good', 'the list says it too');

  // The message is there before the bridge says it is over.
  await tell(lea, 'Lea Krause');
  await frames();
  const next = await at('.typing');
  check((await dots()) === 1 && (await page.locator('.typing.again').count()) === 1, 'they go on typing, right below what they wrote');
  say(lea, '$e4', 4, 'Lea Krause', 'See you there');
  await page.evaluate(() => changed());
  await page.waitForFunction(() => document.querySelector('[id="m-$e4"]'));
  await frames();
  check(!(await dots()) && !(await line()), 'a message ends it, even if the network hasn’t said so yet');
  check((await at('[id="m-$e4"]')) === next, 'and stands where they were: ' + next);
  await tell(lea);

  // They thought better of it, or their phone is off.
  await tell(lea, 'Lea Krause');
  await frames();
  await tell(lea);
  await frames();
  check((await dots()) === 1, 'when it is over, the dots wait a moment for the message');
  const quick = await page.evaluate(() => performance.now());
  await gone();
  check((await page.evaluate((t) => performance.now() - t, quick)) < 2000 && (await inRow('Lea')) === 'See you there', 'and go if none comes; the list has the last message again');
  await page.evaluate(() => { const real = window.setTimeout; window.setTimeout = (f, ms, ...a) => { if (ms > 10e3 && ms < 25e3) { window.forgets = ms; ms = 60; } return real(f, ms, ...a); }; window.asItWas = () => { window.setTimeout = real; }; });
  await tell(lea, 'Lea Krause');
  await gone();
  check((await page.evaluate(() => { asItWas(); return window.forgets; })) > 15e3, 'if nobody ever says it is over, the window forgets it by itself, after the bridge’s 15 seconds');
  await page.locator('#reply').fill('');

  // --- online, or since when not (WhatsApp, if you want it)
  const is = (chat, online, last_seen = 0) => page.evaluate((payload) => window.__heard.person({ payload }), { chat_id: chat?.chat_id ?? null, online, last_seen });
  const clock = '\\d\\d:\\d\\d( [AP]M)?';
  const ago = (days) => new Date(new Date().setHours(12, 0, 0, 0) - days * 864e5).getTime();
  const lastSeen = async (pattern, text) => { const now = await line(); check(new RegExp(`^${pattern}$`).test(now), `${text}: ${now || '(nothing)'}`); };
  const calm = await stands();
  await is(lea, true);
  check((await line()) === 'online' && (await stands()) === calm && !(await dots()), 'who is online: only below the name, and nothing moves');
  check((await inRow('Lea')) === 'See you there', 'the list says nothing about it');
  const colour = () => page.evaluate(() => getComputedStyle($('now')).color), quiet = await colour();
  await page.screenshot({ path: join(out, 't4-online.png') });
  await tell(lea, 'Lea Krause');
  await frames();
  check((await line()) === 'typing…' && (await colour()) !== quiet, 'who is typing is online, so only that is said');
  await tell(lea);
  await page.waitForFunction(() => $('now').textContent === 'online');
  check(!(await dots()) && (await colour()) === quiet, 'and then that they still are');
  await is(lea, false, ago(0));
  await lastSeen(`last seen today at ${clock}`, 'gone since today');
  await is(lea, false, ago(1));
  await lastSeen(`last seen yesterday at ${clock}`, 'yesterday');
  await is(lea, false, ago(3));
  await lastSeen(`last seen [A-Z][a-z]+day at ${clock}`, 'this week');
  await is(lea, false, ago(40));
  await lastSeen(`last seen .*\\d.* at ${clock}`, 'long ago');
  check((await stands()) === calm, 'still nothing has moved');
  await is(lea, false);
  check((await line()) === '', 'who hides it: nothing is shown');
  await is(lea, true);
  await open('Family');
  check((await line()) === '', 'in another chat that is over');
  await open('Lea');
  await is(null, false);
  check((await line()) === '', 'and when WhatsApp isn’t asked any more');

  // --- a group
  await open('Family');
  const wide = await stands();
  await tell(family, 'Ben Weber');
  await frames();
  check((await line()) === 'Ben is typing…' && (await inRow('Family')) === 'Ben is typing…' && (await page.locator('.typing .avatar').innerText()) === 'BW', 'in a group it says who, with their face');
  check((await atEnd()) === 0 && (await stands()) === wide, 'who reads at the end still does, and sees the dots');
  await tell(family, 'Ben Weber', 'Paula Weber');
  await frames();
  check((await line()) === 'Ben and Paula are typing…' && (await dots()) === 1, 'two of them');
  await page.screenshot({ path: join(out, 't2-group.png') });
  await tell(family, 'Ben Weber', 'Paula Weber', 'Mia Sommer');
  await frames();
  check((await line()) === '3 people are typing…', 'or how many');
  await tell(family, null);
  await frames();
  check((await line()) === 'typing…', 'without a name it is only said that somebody does');
  await tell(family, '<b>Ben</b>');
  await frames();
  check((await line()) === '<b>Ben</b> is typing…' && !(await page.locator('#now b').count()), 'a name is text');

  // You send something meanwhile: it stands above the dots.
  await tell(family, 'Ben Weber');
  await page.locator('#reply').fill('I am here');
  await page.keyboard.press('Enter');
  await frames();
  check(await page.evaluate(() => { const d = document.querySelector('.typing'); return d.previousElementSibling.matches('.msg.me') && d.previousElementSibling.textContent.includes('I am here') && !d.nextElementSibling; }) && (await atEnd()) === 0, 'what you send stands above the dots');

  // While you read further up nothing moves.
  await tell(family);
  await gone();
  await page.evaluate(() => { $('msgs').scrollTop = 100; });
  await frames(3);
  const reads = () => page.evaluate(() => [$('msgs').scrollTop, document.querySelector('[id="m-$t4"]').getBoundingClientRect().top].join());
  const there = await reads();
  await tell(family, 'Ben Weber');
  await frames(3);
  check((await reads()) === there && (await line()) === 'Ben is typing…', 'while you read further up, the chat stays where it is');
  await page.evaluate(() => { $('msgs').scrollTop = $('msgs').scrollHeight; });

  // What is under a pressed mouse button isn't drawn anew.
  await tell(family);
  await gone();
  await page.locator('[id="m-$t29"]').hover();
  await page.mouse.down();
  await tell(family, 'Ben Weber');
  await frames(4);
  const held = await dots();
  await page.mouse.up();
  await page.waitForFunction(() => document.querySelector('.typing'));
  check(held === 0, 'it waits while the mouse button is down');

  // --- elsewhere
  await open('Lea');
  check((await line()) === '' && !(await dots()) && (await inRow('Family')) === 'Ben is typing…', 'in another chat it only stands in the list');
  await open('Family');
  check((await line()) === 'Ben is typing…' && (await dots()) === 1, 'and in the chat once that is opened');
  await page.locator('#q').fill('Family');
  await page.waitForFunction(() => document.querySelector('#chats .part'));
  check(!(await page.locator('#chats .typed').count()), 'what was found stays as it was found');
  await page.locator('#q').fill('');
  await page.waitForFunction(() => document.querySelector('#chats .typed'));

  const size = page.viewportSize();
  await tell(family, 'Maximiliana Konstantinopolska', 'Bartholomeus Featherstonehaugh');
  for (const width of [1000, 760, 620]) {
    await page.setViewportSize({ width, height: size.height });
    await frames(3);
    const fits = await page.evaluate(() => { const [n, head, more] = [$('now'), document.querySelector('.chat header'), $('more')].map((e) => e.getBoundingClientRect()); return [n.right <= more.left, n.bottom <= head.bottom, n.width > 0, document.documentElement.scrollWidth <= innerWidth].join(); });
    check(fits === 'true,true,true,true', `it fits into the header at ${width}: ${fits}`);
  }
  await page.screenshot({ path: join(out, 't3-narrow.png') });
  await page.setViewportSize(size);
  const moves = () => page.evaluate(() => getComputedStyle(document.querySelector('.typing i')).animationName);
  const move = await moves();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  check(move === 'typing' && (await moves()) === 'none', 'the dots stand still for who wants less motion');
  await page.emulateMedia({ reducedMotion: null });
  await tell(family);
  await gone();

  for (const [i, c] of [family, lea].entries()) { answers.delete(c.chat_id); for (const k of Object.keys(c)) delete c[k]; Object.assign(c, was[i]); }
  await page.evaluate(() => refresh());
  await open('Jonas');
}
