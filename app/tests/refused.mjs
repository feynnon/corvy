// The part of ui-smoke.mjs about what its network didn't take (app/ui/refused.js): the reason
// below the message in place of the bridge's own line, trying again and deleting it. All made up.
import { join } from 'node:path';
import { passes } from './files.mjs';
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

  // Once more: a new message with a number of its own, and only then the old one goes.
  rust.asked = [];
  const many = sent.length;
  check((await click('$f2', 'Try again')) === '$f1 $f3 $f4 new', 'tried again, it stands at the end in the same moment');
  check((await comes(() => rust.asked.length)) && sent.length === many + 1 && [sent.at(-1).text, sent.at(-1).replyTo].join() === 'Yes, the large one,$f1' && sent.at(-1).id !== '$f2' && rust.asked.join() === `$f2,${posts + 1}`, 'it is a new one with what it answers, and the old one goes after it is written down: ' + JSON.stringify([sent.at(-1), rust.asked]));
  await news();
  check((await comes(async () => !(await stands()).includes('new'))) && (await page.locator('#msgs .msg', { hasText: 'Yes, the large one' }).count()) === 1, 'and it is there once');

  // The server isn't there: the new one waits, and the old one goes later by itself.
  rust.no = 'Corvy’s server isn’t running right now.';
  rust.asked = [];
  shows([...talk.slice(0, 1), mine('$f7', 5, 'And water', 'failed')]);
  await anew();
  await page.evaluate(() => { const real = window.setTimeout; window.setTimeout = (run, ms, ...more) => real(run, ms === 10e3 ? 100 : ms, ...more); window.calm = () => { window.setTimeout = real; }; });
  await click('$f7', 'Try again');
  check((await comes(() => rust.asked.length > 1)) && !(await page.locator('#notice').innerText()) && !(await stands()).includes('$f7'), 'if the old one can’t go yet it stays away all the same: ' + (await stands()));
  rust.no = null;
  const tries = rust.asked.length;
  check((await comes(() => rust.asked.length > tries)) && (await page.waitForTimeout(250), rust.asked.length) === tries + 1, 'and goes once that is possible');
  await page.evaluate(() => window.calm());

  // Nothing can be written down: the old one is still there.
  // Nothing is on its way any more. Lea's row may go down by that, and a click on what has just
  // come below the pointer doesn't count (`aimed` in places.js).
  const clear = async () => {
    outbox.there.clear();
    outbox.outs.clear();
    await page.evaluate(() => { going.clear(); lastSent.clear(); return renderList(); });
    await page.waitForTimeout(350);
  };
  await clear();
  rust.asked = [];
  shows([...talk.slice(0, 1), mine('$f8', 5, 'And bread', 'failed')]);
  await anew();
  outbox.hold = Promise.reject('disk I/O error');
  outbox.hold.catch(() => {});
  await click('$f8', 'Try again');
  const back = '$f1 $f8 “Not sent. Try again Delete”';
  check((await comes(async () => (await stands()) === back)) && !rust.asked.length && (await page.locator('#notice').innerText()).includes('Lea Krause: Not sent.'), 'if nothing can be written down the old one is there again, and only that: ' + (await stands()) + (await page.locator('#notice').innerText()));
  outbox.hold = null;
  await page.evaluate(() => $('notice').replaceChildren());

  // The server hangs while the old one is to go: what you write next is at Rust all the same.
  rust.hangs = true;
  for (const [id, how] of [['$h1', 'Delete'], ['$h2', 'Try again']]) {
    await clear();
    shows([...talk.slice(0, 1), mine(id, 5, 'And cheese', 'failed')]);
    await anew();
    rust.asked = [];
    await click(id, how);
    const was = (await comes(() => rust.asked.length)) && outbox.posts.length;
    await page.fill('#reply', 'And wine');
    await page.keyboard.press('Enter');
    check((await comes(() => outbox.posts.length > was)) && sent.at(-1).text === 'And wine', `the server hangs after ${how}: what you write next is at Rust all the same`);
  }
  rust.hangs = false;
  await clear();

  // Pictures shared together of which one was refused: that one stands on its own, and goes with its file.
  const three = [1, 2, 3].map((i) => mine(`$s3${i}`, 3, '', i === 2 ? 'failed' : 'sent', { ...picture(`p${i}.png`), ts: Date.now() - 3 * MIN + i * 1000 }));
  shows([...talk.slice(0, 1), ...three, line('$bp', 2, '$s32', 'was not bridged: failed to upload')]);
  await anew();
  const apart = '$f1 $s31 $s32 “Not sent. Try again Delete” $s33';
  check((await stands()) === apart, 'of pictures shared together the one that was refused stands on its own: ' + (await stands()));
  await page.waitForFunction(() => [...document.querySelectorAll('#msgs .enlarge img')].filter((i) => i.naturalWidth).length === 3);
  await shot('r2-picture.png');
  rust.asked = [];
  passes.no = '“p2.png” isn’t there any more.';
  await click('$s32', 'Try again');
  check((await comes(async () => (await stands()) === apart)) && !rust.asked.length && (await page.locator('#notice').innerText()).includes('p2.png'), 'if its file can’t go any more it stands there again, and it says why: ' + (await page.locator('#notice').innerText()));
  passes.no = null;
  await page.evaluate(() => $('notice').replaceChildren());
  passes.files.set('$s32', ['p2.png', 90_000, 'picture']);
  const now = await click('$s32', 'Try again');
  check(now === '$f1 $s31 new', 'a picture goes again in the same moment, and the others are together: ' + now);
  check((await comes(() => rust.asked.length)) && sent.at(-1).file?.name === 'p2.png' && rust.asked[0].join() === `$s32,${outbox.posts.length}`, 'and the old one goes after its file is taken: ' + JSON.stringify([sent.at(-1), rust.asked, outbox.posts.length]));

  await clear();
  for (const key of Object.keys(lea)) if (!(key in was)) delete lea[key];
  Object.assign(lea, was);
  answers.delete(LEA);
  await page.evaluate(() => refresh());
  await open('Jonas');
  await open('Lea');
}
