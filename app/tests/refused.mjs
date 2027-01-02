// The part of ui-smoke.mjs about what its network didn't take (app/ui/refused.js): the reason
// below the message in place of the bridge's own line, trying again and deleting it. All made up.
import { join } from 'node:path';
import { hold, passes } from './files.mjs';
import { server as outbox, withPosted } from './outbox.mjs';

// `asked`: each message that was to go, and how many posts there had been by then; `no`: why it can't;
// `hangs`: there is no answer.
const rust = { asked: [], no: null, hangs: false };
export function refusing(cmd, args) {
  if (cmd !== 'take_out') return undefined;
  rust.asked.push([args.messageId, outbox.posts.length]);
  if (rust.hangs) return new Promise(() => {});
  if (rust.no) throw rust.no;
  return {};
}

export async function refusals({ page, check, out, sent, answers, chats, open, find }) {
  const MIN = 60e3, LEA = '!lea:x', lea = chats.find((c) => c.chat_id === LEA), was = { ...lea };
  const one = (id, min, from, text, more = {}) => ({ id, from, at: new Date(Date.now() - min * MIN).toISOString(), ts: Date.now() - min * MIN, ...(text ? { text } : {}), ...more });
  const mine = (id, min, text, got, more) => one(id, min, 'me', text, { got, ...more });
  const line = (id, min, about, says, text = 'x') => one(id, min, 'Signal bridge bot', `⚠️ Your message ${says}`, { kind: 'notice', reply_to: { id: about, from: 'me', text } });
  const picture = (name) => ({ kind: 'image', attachment: { name, type: 'image/png', w: 900, h: 600, size: 90_000 } });
  let all = [];
  const shows = (now, more = {}) => {
    all = now;
    const last = all.at(-1);
    Object.assign(lea, { unread: 0, ts: last.ts, last_activity: last.at, last_message: { from: last.from, at: last.at, text: last.text || 'Photo', kind: last.kind }, ...more });
    answers.set(LEA, () => ({ chat: { ...lea, member_count: 2 }, messages: withPosted(LEA, structuredClone(all)), more_before: false }));
  };
  const anew = async () => { await page.evaluate(() => renderList()); await open('Jonas'); await open('Lea'); };
  const news = () => page.evaluate(async () => { await refreshMessages(); await renderList(); });
  // What stands in the chat, one after the other: messages by their id, and the lines below them.
  const stands = () => page.evaluate(() => [...document.querySelectorAll('#rows > *')].map((x) => (x.matches('.msg') ? (x.id.startsWith('m-out') ? 'new' : x.id.slice(2)) : x.matches('.new') ? 'New' : x.matches('.unsent') ? `“${x.textContent.replace(/\s+/g, ' ').trim()}”` : '')).filter(Boolean).join(' '));
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const comes = async (is) => { for (let i = 0; i < 300 && !(await is()); i++) await page.waitForTimeout(10); return !!(await is()); };
  // Clicks it, and says what stands there before anything else can happen.
  const click = (id, text) => page.evaluate(([id, text]) => {
    const line = document.getElementById('m-' + id).nextElementSibling;
    [...line.querySelectorAll('button')].find((b) => b.textContent === text).click();
    return [...document.querySelectorAll('#rows > .msg')].map((x) => (x.id.startsWith('m-out') ? 'new' : x.id.slice(2))).join(' ');
  }, [id, text]);

  lea.ticks = true;
  const talk = [one('$f1', 50, 'Lea Krause', 'Shall I bring the map?'), mine('$f2', 48, 'Yes, the large one', 'failed', { reply_to: { id: '$f1', from: 'Lea Krause', text: 'Shall I bring the map?' } }), line('$b2', 48, '$f2', 'was not bridged: not connected to Signal'),
    mine('$f3', 40, 'We start at the mill', 'unsure'), line('$b3', 39, '$f3', 'may not have been bridged: took too long'), one('$f4', 30, 'Lea Krause', 'See you there'),
    mine('$f5', 20, 'All that I know about the way', 'failed'), line('$b5', 20, '$f5', 'was not bridged: message too long')];
  shows(talk);
  await anew();
  const said = '$f1 $f2 “Not sent. There was no connection. Try again Delete” $f3 “This may not have been sent. Look on your phone.” $f4 $f5 “Not sent. It is too long for this chat. Delete”';
  check((await stands()) === said, 'below what the network didn’t take stands why, and not further down once more: ' + (await stands()));
  check((await page.evaluate(() => document.querySelector('#msgs .unsent span').title)) === 'not connected to Signal', 'what the network said is in the hint');
  await shot('r1-refused.png');

  // The bridge's line about what isn't here, or wasn't refused, is the only one.
  shows([line('$b0', 60, '$long ago', 'was not bridged: no'), ...talk.slice(0, 2), one('$b2', 48, 'Lea Krause', '⚠️ Your message made me laugh', { kind: 'notice', reply_to: { id: '$f2', from: 'me', text: 'x' } })]);
  await anew();
  check((await stands()) === '$b0 $f1 $f2 “Not sent. Try again Delete” $b2', 'a line about a message that isn’t loaded stays, and so does what people write: ' + (await stands()));

  // It happens while you look: the sign is there at once, the words once the bridge had time to
  // write why, so that they don't change under your eyes.
  const early = [...talk.slice(0, 1), mine('$f9', 0, 'Who has the key?', 'unsure')];
  shows([early[0], { ...early[1], got: 'waiting' }]);
  await anew();
  shows(early);
  await news();
  check((await stands()) === '$f1 $f9', 'refused just now, it waits a moment for the reason: ' + (await stands()));
  shows([early[0], { ...early[1], got: 'failed' }, line('$b9', 0, '$f9', 'was not bridged: you don\'t have permission to do that in this Signal group')]);
  await news();
  check((await stands()) === '$f1 $f9 “Not sent. You can’t write in this chat. Delete”', 'and says it as soon as it is there: ' + (await stands()));
  const other = mine('$f10', 0, 'And the lamp?', 'failed');
  shows([early[0], { ...other, got: 'waiting' }]);
  await news();
  shows([early[0], other]);
  await news();
  check((await stands()) === '$f1 $f10' && (await comes(async () => (await stands()) === '$f1 $f10 “Not sent. Try again Delete”')), 'without one it says so a moment later: ' + (await stands()));

  // "New" stands above something, and a search that found the bridge's line finds the message.
  shows([...talk, one('$f6', 1, 'Lea Krause', 'Are you there?')], { unread: 2 });
  await anew();
  check((await stands()).endsWith('New $f6'), 'the line “New” is above the next one that is there: ' + (await stands()));
  shows(talk, { unread: 1 });
  await anew();
  check((await stands()) === said, 'and nowhere if only that is new');
  shows(talk);
  find([{ chat_id: LEA, message_id: '$b3', chat: 'Lea Krause', network: 'signal', from: 'Signal bridge bot', at: talk[4].at, text: '«bridged»' }]);
  await page.fill('#q', 'bridged');
  await page.locator('.hit').first().click();
  check(await comes(() => page.evaluate(() => document.querySelector('#msgs .found')?.id === 'm-$f3')), 'who finds the bridge’s line gets to the message');
  find(null);
  await page.fill('#q', '');
  await open('Lea');

  // Its menu has the same.
  const menuOf = async (id) => { await page.locator(`[id="m-${id}"]`).click({ button: 'right' }); const rows = (await page.locator('.menu').innerText()).split('\n').map((t) => t.trim()); await page.keyboard.press('Escape'); return ['Try again', 'Delete'].filter((t) => rows.includes(t)).join(); };
  const menus = [await menuOf('$f2'), await menuOf('$f3'), await menuOf('$f5'), await menuOf('$f1')].join('|');
  check(menus === 'Try again,Delete||Delete|', 'the menu of each message has what stands below it: ' + menus);

  // Deleted: gone at once, and it stays away before the index knows.
  rust.asked = [];
  const posts = outbox.posts.length;
  check((await click('$f5', 'Delete')) === '$f1 $f2 $f3 $f4', 'deleted, it is gone in the same moment');
  await news();
  check((await stands()).endsWith('$f4') && (await comes(() => rust.asked.length)) && rust.asked.join() === `$f5,${posts}` && outbox.posts.length === posts, 'and nothing but that one goes: ' + rust.asked.join());
  // It can't be: then it stands there again.
  rust.no = 'maybe-gone';
  await click('$f2', 'Delete');
  check((await comes(async () => (await stands()).startsWith('$f1 $f2 “Not sent. There was'))) && (await page.locator('#notice').innerText()).includes('may have been sent anyway'), 'what can’t be deleted stands there again, and it says so: ' + (await page.locator('#notice').innerText()));
  await page.evaluate(() => $('notice').replaceChildren());
  rust.no = null;

  // Once more: a new message with a number of its own. Rust gets to know which one it is for, and
  // takes that one out once this one is there (`leaves` in door.rs). Here you see one of the two.
  rust.asked = [];
  const many = sent.length;
  check((await click('$f2', 'Try again')) === '$f1 $f3 $f4 new', 'tried again, it stands at the end in the same moment');
  check((await comes(() => sent.length > many)) && sent.length === many + 1 && [sent.at(-1).text, sent.at(-1).replyTo].join() === 'Yes, the large one,$f1' && sent.at(-1).id !== '$f2' && outbox.posts.at(-1).parts.map((p) => p.replaces).join() === '$f2', 'it is a new one with what it answers, and Rust knows which one it is for: ' + JSON.stringify(sent.at(-1)));
  await news();
  check((await comes(async () => !(await stands()).includes('new'))) && (await page.locator('#msgs .msg', { hasText: 'Yes, the large one' }).count()) === 1 && !rust.asked.length, 'and it is there once, and the window takes nothing out by itself');

  // Nothing is on its way any more. Lea's row may go down by that, and a click on what has just
  // come below the pointer doesn't count (`aimed` in places.js).
  const clear = async () => {
    for (const all of [outbox.there, outbox.outs, outbox.leaves]) all.clear();
    Object.assign(outbox, { mood: 'takes', gone: null });
    Object.assign(passes, { no: null, slow: null });
    Object.assign(rust, { asked: [], no: null, hangs: false });
    await page.evaluate(() => { going.clear(); lastSent.clear(); $('notice').replaceChildren(); return renderList(); });
    await page.waitForTimeout(350);
  };
  const begins = async (...those) => { await clear(); shows([talk[0], ...those]); await anew(); };
  const says = () => page.locator('#notice').innerText();
  const field = () => page.evaluate(() => `${$('reply').value}|${document.querySelectorAll('#files [data-id], #quoted .quote').length}`);
  const words = (id, text) => mine(id, 5, text, 'failed'), file = (id, name, more) => { passes.files.set(id, [name, 90_000, 'picture']); return mine(id, 5, '', 'failed', { ...picture(name), ...more }); };
  const pressed = (id, text) => page.evaluate(([id, text]) => refused.rows([state.messages.find((m) => m.id === id)]).find((r) => r && r.text === text).run(), [id, text]); // in its menu

  // The window is loaded anew: while the new one waits, when it has just gone, and when it has
  // long gone but the old one can't leave yet.
  for (const [n, how] of ['it waits', 'it has gone', 'the old one can’t leave yet'].entries()) {
    await begins(words(`$w${n}`, 'And water'));
    if (!n) outbox.mood = 'silent';
    await click(`$w${n}`, 'Try again');
    await comes(() => sent.at(-1).text === 'And water' && outbox.outs.get(LEA)?.length);
    if (n === 2) outbox.outs.clear();
    await page.reload();
    await page.waitForSelector('.row');
    await open('Lea');
    check((await comes(async () => (await stands()).split(' ').length === 2)) && !(await stands()).includes('$w') && (await page.locator('#msgs .msg', { hasText: 'And water' }).count()) === 1, `loaded anew while ${how}, there is one of the two: ` + (await stands()));
  }

  // The chat was open before Rust could say so.
  await begins(words('$w4', 'And tea'));
  const open_already = await stands();
  await page.evaluate((chat) => heard({ chat_id: chat, n: 0, out: [], leaves: ['$w4'] }), LEA);
  check(open_already.includes('$w4') && (await stands()) === '$f1', 'what has to leave leaves the chat that is open already: ' + (await stands()));

  // Nobody fetches its file any more then: the old one is there again, and there is nothing to say.
  await begins(file('$w3', 'w3.png'));
  passes.slow = new Promise(() => {});
  await click('$w3', 'Try again');
  await comes(() => outbox.outs.get(LEA)?.[0]?.waits);
  await page.reload();
  await page.waitForSelector('.row');
  await open('Lea');
  check((await comes(async () => !outbox.outs.get(LEA)?.length && (await stands()) === '$f1 $w3 “Not sent. Try again Delete”')) && !(await says()) && (await field()) === '|0', 'loaded anew while its file is fetched, the old one is there again: ' + (await stands()) + (await says()) + (await field()));

  // It arrived after all while the new one is on its way: nobody hides that.
  await begins(words('$t1', 'And salt'));
  outbox.mood = 'silent';
  await click('$t1', 'Try again');
  await comes(() => sent.at(-1).text === 'And salt');
  shows([talk[0], { ...words('$t1', 'And salt'), got: 'sent' }]);
  await news();
  check((await stands()) === '$f1 $t1 new', 'if the old one arrived after all it is there: ' + (await stands()));

  // The new one isn't sent either: it stands there in the place of the old one. Deleted, both go.
  await begins(words('$t2', 'And pepper'));
  outbox.mood = 'refuses';
  await click('$t2', 'Try again');
  check(await comes(async () => (await stands()) === '$f1 new “Not sent. Try again Delete”'), 'if the new one isn’t sent either, it stands there instead: ' + (await stands()));
  await page.locator('.unsent button', { hasText: 'Delete' }).click();
  check((await stands()) === '$f1' && (await comes(() => rust.asked.length && !outbox.outs.get(LEA)?.length)) && rust.asked[0][0] === '$t2', 'and deleted, the old one goes with it: ' + (await stands()) + rust.asked);

  // The new one can't be deleted: it stands there again, and nothing has happened to the old one.
  await begins(words('$t6', 'And oil'));
  outbox.mood = 'refuses';
  await click('$t6', 'Try again');
  await comes(async () => (await stands()) === '$f1 new “Not sent. Try again Delete”');
  outbox.keeps = 'disk I/O error';
  await page.locator('.unsent button', { hasText: 'Delete' }).click();
  const deleted = await stands();
  check(deleted === '$f1' && (await comes(async () => (await stands()) === '$f1 new “Not sent. Try again Delete”')) && !!(await says()) && !rust.asked.length, 'if the new one can’t be deleted it stands there again, and the old one isn’t taken out: ' + (await stands()) + rust.asked);
  outbox.keeps = null;
  await page.evaluate(() => takeBack(here(), goingIn(here()).slice(), true));
  check(await comes(async () => (await stands()) === '$f1 $t6 “Not sent. Try again Delete”'), 'so that one is still to be had: ' + (await stands()));

  // Not sent after all: the old one is there again, and nothing of it in the field.
  await begins(words('$t3', 'And sugar'));
  outbox.mood = 'silent';
  await click('$t3', 'Try again');
  await page.locator('#msgs .msg', { hasText: 'And sugar' }).click({ button: 'right' });
  await page.locator('.menu').getByText('Don’t send').click();
  check((await comes(async () => (await stands()) === '$f1 $t3 “Not sent. Try again Delete”')) && (await field()) === '|0' && !rust.asked.length, 'not sent after all, the old one is there again: ' + (await stands()) + (await field()));
  for (const [id, how] of [['$p1', 'fetched'], ['$p2', 'made ready']]) {
    await begins(file(id, `${id}.png`));
    let go, ready = () => {};
    if (how === 'fetched') passes.slow = new Promise((r) => { go = r; }); else ready = hold(`${id}.png`);
    await click(id, 'Try again');
    await page.locator('.unsent button', { hasText: 'Cancel' }).click();
    const back = `$f1 ${id} “Not sent. Try again Delete”`, at_once = await comes(async () => (await stands()) === back);
    go?.();
    ready();
    await page.waitForTimeout(150);
    await news();
    check(at_once && (await stands()) === back && (await field()) === '|0' && !rust.asked.length && !outbox.outs.get(LEA)?.length, `cancelled while its file is ${how}, the old one is there again: ` + (await stands()) + (await field()));
  }

  // A file that isn't ready when it goes: the old one isn't taken out for it.
  await begins(file('$p3', 'p3.png'));
  const ready = hold('p3.png');
  await click('$p3', 'Try again');
  await comes(() => outbox.outs.get(LEA)?.[0]?.file);
  await page.waitForTimeout(100);
  const meanwhile = await stands();
  check(meanwhile.startsWith('$f1 new') && !rust.asked.length && !outbox.leaves.size && outbox.outs.get(LEA)[0].replaces === '$p3', 'as long as its file isn’t ready, nothing takes the old one out: ' + meanwhile + rust.asked);
  ready();
  check((await comes(() => outbox.leaves.size)) && sent.at(-1).file?.name === 'p3.png', 'and then it goes');
  // Its file is gone before Rust has it.
  await begins(file('$p4', 'p4.png'));
  outbox.gone = 'The file isn’t there any more.';
  await click('$p4', 'Try again');
  check((await comes(async () => (await stands()) === '$f1 $p4 “Not sent. Try again Delete”' && !!(await says()))) && (await says()).includes('Lea Krause: Not sent.'), 'if its file is gone meanwhile, the old one is there again, and it says so: ' + (await stands()) + (await says()));

  // One more of an album is refused, and nobody has said why yet. A moment later it belongs to them.
  const ids = () => rust.asked.map(([id]) => id).sort().join();
  for (const [a, b, c, known] of [['$c1', '$c2', '$c3', false], ['$d1', '$d2', '$d3', true]]) {
    const tile = (id, i) => file(id, `${id}.png`, { ts: Date.now() - 5 * MIN + i * 1000 });
    await begins(tile(a, 1), tile(b, 2));
    shows([...all, tile(c, 3)]);
    await news();
    check((await stands()) === `$f1 ${a} “Not sent. Try again Delete”` && (await page.locator('#rows .tile').count()) === 3, 'if another picture joins those that were refused, nothing else is said for a moment: ' + (await stands()));
    if (known) await page.waitForTimeout(1100);
    await click(a, 'Delete');
    const want = known ? [a, b, c] : [a, b];
    check((await comes(() => rust.asked.length === want.length)) && (await page.waitForTimeout(50), ids()) === want.join(), `and ${known ? 'a moment later a button is about all of them' : 'until then a button is about the others'}: ` + ids());
  }

  // What a button or an open menu doesn't know yet: another one of the album is on its way
  // again, it was pressed twice, or the message arrived after all.
  const files = () => sent.slice(had).map((s) => s.file?.name || s.text).join();
  await begins(...[1, 2].map((i) => file(`$a${i}`, `a${i}.png`, { ts: Date.now() - 5 * MIN + i * 1000 })));
  let had = sent.length;
  check((await stands()) === '$f1 $a1 “Not sent. Try again Delete”', 'two that were refused stand there as one album: ' + (await stands()));
  await pressed('$a2', 'Try again');
  await click('$a1', 'Try again');
  check((await comes(() => sent.length === had + 2)) && (await page.waitForTimeout(100), files()) === 'a2.png,a1.png', 'of an album each one goes once: ' + files());
  // They were still on their way up when their files came, and were drawn as others by that (glide.js).
  await page.waitForTimeout(600);
  check(!(await page.evaluate(() => glide.isOn())), 'and then nothing moves any more');
  await begins(words('$t4', 'And rice'));
  had = sent.length;
  await page.evaluate(() => { const [again] = refused.rows([state.messages.find((m) => m.id === '$t4')]); again.run(); again.run(); });
  await comes(() => sent.length > had);
  await page.waitForTimeout(100);
  check(files() === 'And rice', 'pressed twice it goes once: ' + files());
  for (const what of ['Try again', 'Delete']) {
    await begins(words('$t5', 'And beans'));
    had = sent.length;
    await page.locator('[id="m-$t5"]').click({ button: 'right' });
    shows([talk[0], { ...words('$t5', 'And beans'), got: 'sent' }]);
    await news();
    if (await page.locator('.menu').count()) await page.locator('.menu').getByText(what).click();
    await page.waitForTimeout(100);
    check(!files() && !rust.asked.length && (await stands()) === '$f1 $t5', `it arrived while the menu was open, and ${what} does nothing: ` + files() + rust.asked + (await stands()));
  }

  // Only what you wrote goes, not what the index read in a card or heard in a recording; a
  // song keeps what you wrote with it.
  for (const [id, name, looks, type, text, more, goes] of [['$k1', 'Ada.vcf', 'file', 'text/vcard', 'Ada Berg\n+1 555 0100\nMy sister', { words: 1 }, 'My sister'], ['$k2', 'Ben.vcf', 'file', 'text/vcard', 'Ben Berg\n+1 555 0101', { words: 0 }, ''],
    ['$k3', 'song.mp3', 'sound', 'audio/mpeg', 'Listen to the second verse', {}, 'Listen to the second verse'], ['$k4', 'memo.ogg', 'sound', 'audio/ogg', 'What was said', {}, '', 'done']]) {
    passes.files.set(id, [name, 200, looks]);
    await begins(mine(id, 5, text, 'failed', { kind: looks === 'sound' ? 'audio' : 'file', attachment: { name, type, size: 200, ...more }, ...(name === 'memo.ogg' ? { transcript: 'done' } : {}) }));
    had = sent.length;
    await click(id, 'Try again');
    await comes(() => sent.slice(had).some((s) => s.file));
    check(sent.slice(had).map((s) => s.text).join('') === goes && sent.at(-1).file?.name === name, `${name} goes with what you wrote and nothing else: ` + JSON.stringify(sent.slice(had).map((s) => [s.text, s.file?.name])));
  }

  // Nothing can be written down: the old one is still there.
  await begins(words('$f8', 'And bread'));
  outbox.hold = Promise.reject('disk I/O error');
  outbox.hold.catch(() => {});
  await click('$f8', 'Try again');
  const back = '$f1 $f8 “Not sent. Try again Delete”';
  check((await comes(async () => (await stands()) === back)) && !rust.asked.length && (await says()).includes('Lea Krause: Not sent.'), 'if nothing can be written down the old one is there again, and only that: ' + (await stands()) + (await says()));
  outbox.hold = null;

  // The server hangs while one is to go: what you write next is at Rust all the same.
  await begins(words('$h1', 'And cheese'));
  rust.hangs = true;
  await click('$h1', 'Delete');
  const before = (await comes(() => rust.asked.length)) && outbox.posts.length;
  await page.fill('#reply', 'And wine');
  await page.keyboard.press('Enter');
  check((await comes(() => outbox.posts.length > before)) && sent.at(-1).text === 'And wine', 'the server hangs after Delete: what you write next is at Rust all the same');
  await comes(() => page.evaluate(() => goingIn(here()).every((o) => o.posted)));

  // Pictures shared together of which one was refused: that one stands on its own, and goes with its file.
  const three = [1, 2, 3].map((i) => mine(`$s3${i}`, 3, '', i === 2 ? 'failed' : 'sent', { ...picture(`p${i}.png`), ts: Date.now() - 3 * MIN + i * 1000 }));
  await begins(...three, line('$bp', 2, '$s32', 'was not bridged: failed to convert media: no room'));
  const apart = '$f1 $s31 $s32 “Not sent. Try again Delete” $s33';
  check((await stands()) === apart, 'of pictures shared together the one that was refused stands on its own: ' + (await stands()));
  await page.waitForFunction(() => [...document.querySelectorAll('#msgs .enlarge img')].filter((i) => i.naturalWidth).length === 3);
  await shot('r2-picture.png');
  passes.no = '“p2.png” isn’t there any more.';
  await click('$s32', 'Try again');
  check((await comes(async () => (await stands()) === apart)) && !rust.asked.length && (await says()).includes('p2.png'), 'if its file can’t go any more it stands there again, and it says why: ' + (await says()));
  passes.no = null;
  passes.files.set('$s32', ['p2.png', 90_000, 'picture']);
  const now = await click('$s32', 'Try again');
  check(now === '$f1 $s31 new', 'a picture goes again in the same moment, and the others are together: ' + now);
  check((await comes(() => sent.at(-1).file?.name === 'p2.png')) && outbox.posts.at(-1).parts[0].replaces === '$s32' && !rust.asked.length, 'with its file, and Rust knows which one it is for: ' + JSON.stringify(outbox.posts.at(-1).parts));

  await clear();
  for (const key of Object.keys(lea)) if (!(key in was)) delete lea[key];
  Object.assign(lea, was);
  answers.delete(LEA);
  await page.evaluate(() => refresh());
  await open('Jonas');
  await open('Lea');
}
