// What you send, part of ui-smoke.mjs: a stand-in for outbox.rs, and what the
// window does with a message until it is there. All made up.
import { join } from 'node:path';
import { breaks, keptIn } from './drafts.mjs';
import { mayHave } from './locks.mjs';

// `mood` is what becomes of what is sent: 'takes', 'away' (nobody is there),
// 'refuses', or 'silent' (nothing is heard of it). `outs`: what waits, by chat;
// `there`: what the index has by now; `posts`: each ↩, as it came; `asked`: these and
// what else is asked of it; `full`: nothing can be written down; `parting`: the words
// of this one are parted from their file before the next answer; `keeps`: why nothing can
// be taken back; `gone`: why the file of what is sent anew can't be had; `leaves`: chat → what
// has to leave it, since it was sent anew.
export const server = { mood: 'takes', reason: null, n: 0, outs: new Map(), there: new Map(), posts: [], taken: [], asked: [], known: new Set(), full: false, parting: null, keeps: null, gone: null, leaves: new Map() };
const outsOf = (chat) => server.outs.get(chat) || [];
const said = (chat) => ({ chat_id: chat, n: ++server.n, out: outsOf(chat).map(({ packed, ...o }) => o) });

// `page` is there once the test runs; the events of Rust come through it.
export async function tell(chat, how = {}) {
  outsOf(chat).filter((o) => !o.event_id || !how.failed).forEach((o) => Object.assign(o, how));
  await server.page?.evaluate((payload) => window.__heard?.outbox?.({ payload }), said(chat)).catch(() => {});
}
// The words of this one don't fit below its file: they become a message before it.
export function part(chat, id) {
  const outs = outsOf(chat), i = outs.findIndex((o) => o.id === id), file = outs[i];
  server.outs.set(chat, [...outs.slice(0, i), { ...file, id: id + '-text', file: null }, { ...file, text: '', reply_to: null }, ...outs.slice(i + 1)]);
  return tell(chat);
}
function go(chat, o) {
  if (o.file?.id && !o.packed) {
    const file = o.file;
    server.pack(file).then((now) => { o.packed = true; Object.assign(file, now); if (outsOf(chat).includes(o)) go(chat, o); return tell(chat); }, (e) => { o.failed = e; return tell(chat); });
    return;
  }
  if (server.mood === 'takes' && !o.waits) {
    Object.assign(o, { event_id: '$' + o.id, failed: null, unsure: false });
    const was = server.there.get(chat) || [];
    if (!was.some((m) => m.txn === o.id)) server.there.set(chat, [...was, asIndexed(o)]);
    if (o.replaces) server.leaves.set(chat, [...server.leaves.get(chat) || [], o.replaces]);
  }
  if (server.mood === 'away') Object.assign(o, { failed: server.reason || 'Corvy’s server isn’t running right now.' });
  if (server.mood === 'refuses') Object.assign(o, { failed: server.reason || 'Corvy’s server refused it (too large).' });
}
const KINDS = { picture: 'image', video: 'video', sound: 'audio', voice: 'audio' };
function asIndexed(o) {
  const f = o.file, now = Date.now();
  return { id: '$' + o.id, txn: o.id, from: 'me', at: new Date(now).toISOString(), ts: now, got: 'waiting', ...(o.text ? { text: o.text } : {}), ...(o.quote ? { reply_to: o.quote } : {}),
    ...(f ? { kind: KINDS[f.looks] || 'file', attachment: { name: f.name, size: f.size, type: f.type, w: f.w, h: f.h, duration: f.duration, voice: f.looks === 'voice' } } : {}) };
}

export function posting(cmd, args, sent) {
  const { chatId: chat } = args;
  if (['post', 'again', 'take_back'].includes(cmd)) server.asked.push(cmd);
  if (cmd === 'post' && server.hold) return server.hold.then(() => posting(cmd, args, sent));
  switch (cmd) {
    case 'post': {
      server.posts.push(args);
      if (args.parts.some((p) => server.known.has(p.id))) return said(chat);
      const place = args.instead ? outsOf(chat).findIndex((o) => o.id === args.instead) : -1;
      if (args.instead && place < 0) return said(chat);
      const left = Object.fromEntries(args.parts.filter((p) => server.gone && p.file && p.replaces).map((p) => [p.id, server.gone]));
      const parts = args.parts.filter((p) => !left[p.id]).map((p) => ({ failed: null, unsure: false, lost: false, event_id: null, ...p }));
      parts.forEach((p) => { server.known.add(p.id); if (!p.waits) sent.push({ chatId: chat, text: p.text, replyTo: p.reply_to, id: p.id, file: p.file }); });
      const outs = [...outsOf(chat)];
      outs.splice(place < 0 ? outs.length : place, place < 0 ? 0 : 1, ...parts);
      server.outs.set(chat, outs);
      parts.forEach((p) => go(chat, p));
      return { ...said(chat), left };
    }
    case 'again': {
      const it = outsOf(chat).find((o) => o.id === args.id);
      if (it && !it.lost && !!it.cut === args.cut) outsOf(chat).filter((o) => o === it || (o.failed && !o.lost)).forEach((o) => { Object.assign(o, { failed: null, cut: false }); go(chat, o); });
      return said(chat);
    }
    case 'take_back': {
      if (server.parting) {
        const { parting } = server;
        server.parting = null;
        return part(chat, parting).then(() => posting(cmd, args, sent));
      }
      const it = outsOf(chat).find((o) => o.id === args.id);
      if (server.keeps) throw server.keeps;
      if (!it || it.event_id) throw 'It has been sent already.';
      server.taken.push(args.id);
      server.takenText = args.text;
      if (server.full) server.page.evaluate(() => window.__heard.outbox({ payload: { back: true, trouble: '{"no":"cant-take-back","because":"disk I/O error"}' } }));
      // A recording has one number for good, and may go again.
      if (it?.file?.id === args.id && server.known.delete(args.id)) sent.splice(sent.findLastIndex((s) => s.id === args.id), 1);
      server.outs.set(chat, outsOf(chat).filter((o) => o !== it && !(args.text && !it.text && o.id === it.id + '-text')));
      return { unsure: !!(it.unsure || it.tried) };
    }
    case 'drafts_trouble': return server.lost || null;
    case 'outbox': return [...new Set([...server.outs.keys(), ...server.leaves.keys()])].filter((c) => (outsOf(c).length || server.leaves.has(c)) && mayHave(c)).map((c) => ({ ...said(c), leaves: server.leaves.get(c) }));
    default: return undefined;
  }
}
// The field is empty at once; this is when Rust has it too.
export const handedOver = (page) => page.waitForFunction(() => !document.getElementById('reply').value && [...going.values()].flat().every((o) => o.posted));
// As if nothing had been sent.
export async function forget(page) {
  server.outs.clear();
  server.there.clear();
  server.leaves.clear();
  await page.evaluate(() => { going.clear(); lastSent.clear(); return refresh().then(refreshMessages); });
}
// The messages the index gives for a chat, with what was sent there.
export const withPosted = (chat, messages) => [...messages, ...(server.there.get(chat) || [])];

export async function sending({ page, check, out, sent, chats, open, calls }) {
  const LEA = '!lea:x', lea = chats.find((c) => c.chat_id === LEA);
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const comes = async (is) => { for (let i = 0; i < 300 && !(await is()); i++) await page.waitForTimeout(10); return !!(await is()); };
  const press = async (text) => { if (text) await page.fill('#reply', text); await page.focus('#reply'); await page.keyboard.press('Enter'); };
  const plain = (t) => t.replace(/\s+/g, ' ').trim();
  const last = async (n = 1) => page.evaluate((n) => [...document.querySelectorAll('#msgs .msg')].slice(-n).map((b) => [...b.childNodes].filter((x) => x.nodeType === 3 || x.matches('div:not(.who, .avatar)')).map((x) => (x.querySelector?.('.words') || x).textContent).join('')).join('|'), n);
  const below = () => page.locator('.unsent').allInnerTexts().then((all) => all.map(plain).join('|'));
  const top = async () => plain(await page.locator('#chats .row').first().innerText());
  const news = async () => { await page.evaluate(() => refreshMessages()); await page.evaluate(() => renderList()); };
  await forget(page);
  lea.ticks = true; // as on Signal (ticks.js)
  await page.evaluate(() => renderList());
  await open('Lea');

  // Nothing answers, and still everything is there before the next picture.
  server.mood = 'silent';
  server.hold = new Promise((r) => { server.let_go = r; });
  await page.fill('#reply', 'Is the kettle on?');
  await page.keyboard.press('Meta+ArrowUp');
  const at_once = await page.evaluate(() => {
    const said = document.querySelector('#quoted .quote span').textContent.trim();
    document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const b = [...document.querySelectorAll('#msgs .msg')].at(-1), msgs = document.getElementById('msgs'), row = document.querySelector('#chats .row');
    return [b.textContent.includes('Is the kettle on?') && b.className.replace(' above', ''), b.querySelector('.quote').textContent.includes(said), document.getElementById('reply').value + document.getElementById('quoted').textContent, document.getElementById('reply').disabled,
      msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 2, row.dataset.id, row.querySelector('.prev').textContent, document.querySelectorAll('.unsent, .ticks .kind').length, !!b.querySelector('.ticks')].join();
  });
  check(at_once === 'msg me,true,,false,true,!lea:x,Is the kettle on?,0,true', '↩: the message stands in the chat with room for its tick, the field is empty and the chat on top, before anyone answers ' + at_once);
  for (const t of ['One', 'Two', 'Three']) { await page.keyboard.type(t); await page.keyboard.press('Enter'); }
  check((await last(4)).endsWith('|One|Two|Three') && !(await below()), 'several in a row stand in their order');
  server.let_go();
  server.hold = null;
  check(await comes(() => sent.slice(-3).map((s) => s.text).join() === 'One,Two,Three') && new Set(sent.map((s) => s.id)).size === sent.length, 'and go in it, each once');

  // It takes longer: a clock where the tick will be, and nothing moves for it.
  const places = () => page.evaluate(() => JSON.stringify([...document.querySelectorAll('#msgs .msg')].map((b) => { const r = b.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round); })));
  await page.waitForFunction(() => !glide.isOn());
  const was = await places();
  const clocks = page.locator('#msgs .ticks:has([data-kind=going])');
  await clocks.nth(3).waitFor();
  check((await places()) === was && (await clocks.count()) === 4 && (await clocks.first().getAttribute('aria-label')) === 'On its way', 'if it takes longer, a clock says so, and nothing moves');
  await shot('13-on-its-way.png');

  // It is there: the real one takes its place, and nobody sees it.
  await page.evaluate(() => {
    window.seen = [];
    window.looking = true;
    const look = () => { const b = [...document.querySelectorAll('#msgs .msg')].slice(-6); window.seen.push(b.map((x) => { const r = x.getBoundingClientRect(); return [x.textContent.slice(0, 5), Math.round(r.y), Math.round(r.height), Math.round(r.x)].join(' '); }).join() + document.getElementById('msgs').scrollTop); if (window.looking) requestAnimationFrame(look); };
    look();
  });
  server.mood = 'takes';
  for (const o of outsOf(LEA)) {
    Object.assign(o, { event_id: '$' + o.id, quote: await page.evaluate((id) => { const m = going.get('!lea:x').find((x) => x.id === id).to; return m && { id: m.id, from: m.from, text: m.text }; }, o.id) });
    server.there.set(LEA, [...(server.there.get(LEA) || []), asIndexed(o)]);
    await tell(LEA);
    await news();
    await page.waitForTimeout(30);
  }
  const still = await clocks.count();
  for (const got of ['sent', 'delivered', 'read']) {
    for (const m of server.there.get(LEA)) m.got = got;
    await news();
    await page.waitForTimeout(30);
  }
  const seen = await page.evaluate(() => { window.looking = false; return [...new Set(window.seen)]; });
  check(seen.length === 1 && still === 4 && !(await clocks.count()) && (await page.locator('#msgs .ticks[aria-label=Read]').count()) === 4 && (await page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].slice(-4).every((b) => b.id.startsWith('m-$')))) && !(await page.evaluate(() => going.size)), `when it is there it takes the same place, its clock becomes the ticks, and nothing twitches ${seen.length > 1 ? seen.join(' then ') : ''}`);
  await page.locator('#msgs .msg').last().hover();
  check((await page.locator('#msgs .msg').last().locator('.answer, .react').count()) === 2, 'and now it can be answered');
  server.outs.clear();

  // Refused: only that one stays, with the reason; the next ones go.
  server.mood = 'refuses';
  await press('Too much for them');
  await page.locator('.unsent.bad').waitFor();
  server.mood = 'takes';
  await press('This one is fine');
  check(await comes(async () => (await page.evaluate(() => goingIn('!lea:x').some((o) => o.event_id)))) && (await below()) === 'Not sent. Try again Delete' && (await page.locator('.unsent span').getAttribute('title')) === 'Corvy’s server refused it (too large).' && (await page.locator('.unsent').getAttribute('role')) === 'alert', 'what is refused stays, has the reason in its hint, and offers to try again or to delete it');
  await news();
  check((await last(2)) === 'This one is fine|Too much for them' && (await top()).includes('Not sent: Too much for them'), 'the ones after it go; it waits at the end, and the list says so ' + (await last(2)));
  await shot('13-not-sent.png');
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  check(plain(await page.locator('.menu').innerText()) === 'Try again Copy text ⌘C Delete', 'its menu offers the same');
  await page.keyboard.press('Escape');
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  check(await comes(async () => !(await below())) && sent.filter((s) => s.text === 'Too much for them').length === 1, 'another try sends the same one, not a second');
  await news();
  check((await last()) === 'Too much for them' && !(await top()).includes('Not sent'), 'and then it is a message like any other');

  // ↩ hasn't reached Rust yet when you press Try again: it doesn't overtake it.
  server.mood = 'refuses';
  await press('Once more');
  await page.locator('.unsent.bad').waitFor();
  server.mood = 'takes';
  server.hold = new Promise((r) => { server.let_go = r; });
  server.asked = [];
  await press('Before that');
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  await page.waitForTimeout(100);
  const early = server.asked.join();
  server.let_go();
  server.hold = null;
  check(await comes(() => server.asked.at(-1) === 'again') && early === 'post', 'Try again waits for the ↩ that was pressed before it ' + early);
  await comes(async () => !(await below()));
  await news();

  // Nobody is there: all wait, in their order, and one try is for all.
  server.mood = 'away';
  for (const t of ['First', 'Second']) await press(t);
  check(await comes(async () => (await page.locator('.unsent.bad').count()) === 2) && (await below()).startsWith('Not sent. Corvy isn’t working right now. If this lasts, restart your Mac. Try again Delete|'), 'while nobody is there, each says so');
  server.mood = 'takes';
  await page.locator('.unsent').first().getByRole('button', { name: 'Try again' }).click();
  check(await comes(async () => !(await below())), 'one try is for all of them');
  await news();
  check((await last(2)) === 'First|Second', 'and they stay in their order');

  // It may have arrived: that is said, also when you delete it.
  server.mood = 'silent';
  await press('Did you get this?');
  await comes(() => outsOf(LEA).some((o) => o.text.startsWith('Did')));
  await tell(LEA, { failed: 'Corvy’s server gave no answer.', unsure: true });
  check(await comes(async () => (await below()).startsWith('This may not have been sent. Look in Signal before you try again.')) && (await top()).includes('Maybe not sent: Did you get this?'), 'what may have arrived isn’t called not sent, in the list neither');
  await page.locator('.unsent').getByText('Delete').click();
  check(!(await below()) && !(await last()).startsWith('Did you') && (await page.locator('#notice').innerText()).startsWith('Your message may have been sent anyway.') && await comes(() => !outsOf(LEA).some((o) => o.text.startsWith('Did'))), 'and when you delete it, that it may be there all the same');
  await page.locator('#notice .act').click();
  // The answer was lost, and it is about to be tried again: the same goes for that.
  await press('See you at 7');
  await comes(() => outsOf(LEA).some((o) => o.text === 'See you at 7'));
  outsOf(LEA).at(-1).tried = true;
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Don’t send' }).click();
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('Your message may have been sent anyway.')) && (await page.inputValue('#reply')) === 'See you at 7', 'what comes back into the field says so too, if it may have arrived');
  await page.locator('#notice .act').click();
  // Rust looks whether that is still all of it: the words may be parted from their file.
  check(server.takenText === 'See you at 7', 'Rust hears which words you saw when you took it back');
  // The disk is full: it may go at the next start, and that is what you read then.
  await press('See you at 8');
  await comes(() => outsOf(LEA).some((o) => o.text === 'See you at 8'));
  outsOf(LEA).at(-1).tried = server.full = true;
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Don’t send' }).click();
  await comes(async () => (await page.inputValue('#reply')) === 'See you at 8');
  await page.waitForTimeout(100);
  check((await page.locator('#notice').innerText()).startsWith('Don’t quit Corvy yet, or the message you took back may still be sent.'), 'if that can’t be written down, it says so, whatever else there is to say');
  server.full = false;
  await page.locator('#notice .act').click();
  await page.fill('#reply', '');
  // The words of a song go before it. They are parted from it while you take it back,
  // and the window hears that first: they come back all the same, with what they answer.
  server.asked = [];
  const quote = await page.evaluate(() => state.messages.find((m) => m.from !== 'me' && m.text).id);
  const songs = (...all) => { server.outs.set(LEA, all.map((o, i) => ({ at: Date.now() + i, text: '', reply_to: null, failed: null, unsure: false, lost: false, event_id: null, ...o, file: { id: 's' + i, name: `Song ${i}.mp3`, size: 1e6, looks: 'file' } }))); return tell(LEA); };
  const inField = () => page.evaluate(() => [document.getElementById('reply').value, !!document.querySelector('#quoted .quote'), going.size, lastSent.get('!lea:x')?.text || ''].join());
  await songs({ id: 'song', text: 'Listen to this', reply_to: quote });
  server.parting = 'song';
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Don’t send' }).click();
  await comes(() => server.asked.length === 1 && !outsOf(LEA).length);
  check(await comes(async () => (await inField()) === 'Listen to this,true,0,') && !outsOf(LEA).length, 'words that are parted from their file while you take it back are in the field, with what they answer ' + (await inField()));
  await page.evaluate(() => { quoted.delete('!lea:x'); drawQuoted(); });
  await page.fill('#reply', '');
  // Several files: the last one is asked for first, and meanwhile it happens to the first.
  await songs({ id: 'one', text: 'Both of them' }, { id: 'two' });
  server.parting = 'one';
  await page.evaluate(() => takeBack('!lea:x', [...going.get('!lea:x')], true));
  check((await inField()) === 'Both of them,false,0,' && !outsOf(LEA).length, 'so are those of the first of several files, and nothing of them goes ' + (await inField()) + outsOf(LEA).map((o) => o.text));
  await page.fill('#reply', '');
  await forget(page);
  // It goes while the menu is still open.
  await press('Just gone');
  await comes(() => outsOf(LEA).some((o) => o.text === 'Just gone'));
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  outsOf(LEA).at(-1).event_id = '$gone';
  await page.getByRole('menuitem', { name: 'Don’t send' }).click();
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('That message is already on its way, so it can’t be taken back.')) && !(await page.inputValue('#reply')) && (await last()) === 'Just gone', 'what has gone meanwhile can’t be taken back: it stays, and the field stays empty');
  await page.locator('#notice .act').click();
  server.outs.clear();
  await page.evaluate(() => { going.clear(); lastSent.clear(); return refreshMessages(); });
  const thoughts = 'On second thoughts\nnot today\nand not tomorrow';
  await page.fill('#reply', thoughts);
  await press();
  await comes(() => outsOf(LEA).length);
  await page.evaluate(() => { const [o] = going.get('!lea:x'); takeBack('!lea:x', [o], true); takeBack('!lea:x', [o], true); });
  check(await comes(async () => (await page.inputValue('#reply')) === thoughts) && !(await last()).startsWith('On second') && !(await page.locator('#notice .notice').count()), 'what hasn’t gone yet can be taken back into the field, once');
  check(await page.evaluate(() => { const box = document.getElementById('reply'); return box.clientHeight >= box.scrollHeight && box.clientHeight > 50; }), 'and all its lines are to be seen there');
  await page.fill('#reply', '');

  // In another chat you hear of it below the list; back there it stands in the chat.
  await press('From another chat');
  await comes(() => outsOf(LEA).length);
  await open('Family');
  await tell(LEA, { failed: 'Signal is logged out. Connect it again first.' });
  await page.locator('#notice .notice').waitFor();
  check(plain(await page.locator('#notice').innerText()).startsWith('Lea Krause: Not sent. Signal is logged out. Connect it again first.') && !(await below()), 'if you are elsewhere by then, it says which chat it was');
  await page.locator('#notice .act').click();
  await page.reload();
  await page.waitForSelector('.row');
  check(await comes(async () => (await top()).includes('Not sent: From another chat')), 'after a restart the list still says it');
  await open('Lea');
  check((await last()) === 'From another chat' && (await below()).startsWith('Not sent. Signal is logged out.'), 'and so does the chat');
  // It can't be deleted: it goes in the same frame, and then it stands there again, in its place.
  await tell(LEA);
  server.outs.set(LEA, [...outsOf(LEA), { ...outsOf(LEA)[0], id: 'second', at: Date.now(), text: 'And another', reply_to: null }]);
  await tell(LEA);
  server.keeps = 'Corvy can’t write anything down right now. Try again in a moment.';
  const gone = await page.evaluate(async () => { const el = [...document.querySelectorAll('.unsent button')].find((b) => b.textContent === 'Delete'); el.click(); return [...document.querySelectorAll('#msgs .msg')].at(-1).textContent.includes('And another') && !document.getElementById('msgs').textContent.includes('From another chat'); });
  check(gone && await comes(async () => (await page.locator('#notice').innerText()).startsWith('Corvy can’t save anything right now.')) && await comes(async () => (await last(2)) === 'From another chat|And another') && (await below()).startsWith('Not sent. Signal is logged out.'), 'what can’t be deleted says why, and stands there again in its place ' + (await last(2)));
  server.keeps = null;
  await page.locator('#notice .act').click();
  // Meanwhile it was sent all the same, and the index is past it.
  await page.evaluate(() => { window.was = going.get('!lea:x')[1]; });
  server.outs.set(LEA, outsOf(LEA).slice(0, 1));
  await page.locator('.unsent').last().getByText('Delete').click();
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('That message is already on its way, so it can’t be taken back.')) && await comes(async () => (await last()) === 'From another chat') && (await page.evaluate(() => going.get('!lea:x').length)) === 1, 'and if it is long gone, it doesn’t come back');
  await page.locator('#notice .act').click();
  // From a program that may no longer send messages as you: it waits for you.
  await tell(LEA, { asks: true, failed: '“Phone” may no longer send messages as you.' });
  check((await below()) === 'Not sent. “Phone” isn’t allowed to send messages as you any more. Send Delete', 'what a program without a key has left there only you can send ' + (await below()));
  await page.fill('#reply', 'Half a thought');
  await comes(() => keptIn(LEA) === 'Half a thought');
  await page.locator('.unsent').getByText('Send', { exact: true }).click();
  check(await comes(() => server.asked.at(-1) === 'again') && !(await below()) && keptIn(LEA) === 'Half a thought', 'and what stands in the field stays');
  // Corvy never got this one: trying it again leaves the field alone, too.
  await page.evaluate(() => { const o = { id: 'never', at: Date.now(), text: 'Never got there', to: null, failed: 'No.' }; setGoing('!lea:x', [o]); redrawSent('!lea:x'); });
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  check(await comes(() => server.posts.at(-1).parts[0].id === 'never') && server.posts.at(-1).stays && keptIn(LEA) === 'Half a thought', 'nor does what is tried again take the draft with it');
  // Files that another program handed in are with Corvy's server already, and there is no copy
  // here: they show what they are, as soon as they are heard of.
  const handed = (id, looks, name, type) => ({ id, at: Date.now(), text: '', reply_to: null, by: 'Phone', failed: null, unsure: false, event_id: null, file: { id: '', name, size: 4000, looks, type, duration: looks === 'voice' ? 7000 : null } });
  const thrown = calls.filter((c) => c === 'discard').length;
  await page.evaluate(() => going.clear());
  server.outs.set(LEA, [handed('photo', 'picture', 'lake.jpg', 'image/jpeg'), handed('voice', 'voice', 'Voice message.ogg', 'audio/ogg')]);
  await tell(LEA);
  const drawn = () => page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].slice(-2).map((m) => m.textContent).join('|'));
  check(/lake\.jpg.*\|.*Voice/.test(await drawn()) && !(await below()), 'a file from another program shows its name until it has gone, and nothing is being prepared ' + (await drawn()));
  await tell(LEA, { failed: 'WhatsApp is logged out. Connect it again first.' });
  await page.locator('.unsent').last().getByText('Delete').click();
  check(await comes(() => server.taken.at(-1) === 'voice') && calls.filter((c) => c === 'discard').length === thrown && keptIn(LEA) === 'Half a thought', 'and to delete one throws none of your own recordings away');
  await page.evaluate(() => going.clear());
  server.outs.delete(LEA);
  // The program that always runs has found that what was written down is broken.
  server.lost = '{"no":"drafts-lost","because":"as it was, it is in outbox.sqlite"}';
  breaks();
  await page.evaluate(() => window.__heard.outbox({ payload: { trouble: true } }));
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('Some drafts are lost, and your last messages may not have been sent.')) && await comes(() => keptIn(LEA) === 'Half a thought'), 'what another program finds broken the window says, and writes down again what stands in the field');
  server.lost = null;
  await page.locator('#notice .act').click();
  // Here the window finds it out itself, by what is written in another chat.
  await open('Jonas');
  breaks('{"no":"drafts-lost","because":"as it was, it is in outbox-2.sqlite"}');
  await page.fill('#reply', 'The other half');
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('Some drafts are lost, and your last messages may not have been sent.')) && await comes(() => keptIn('!jonas:x') === 'The other half' && keptIn(LEA) === 'Half a thought'), 'and so does what stands in the fields of all other chats ' + keptIn(LEA));
  await page.fill('#reply', '');
  await comes(() => !keptIn('!jonas:x'));
  await page.locator('#notice .act').click();
  await open('Lea');
  // Whatever time another program gives a message, it is drawn, and what you send goes.
  await page.evaluate(() => going.clear());
  server.outs.set(LEA, [-9223372036854775808, 1e300, null, 'soon'].map((at, i) => ({ id: `odd${i}`, at, text: `Odd ${i}`, reply_to: null, failed: null, unsure: false, event_id: null })));
  await tell(LEA);
  const odd = await last(4);
  const posted = server.posts.length;
  await press('After the odd ones');
  check(odd === 'Odd 0|Odd 1|Odd 2|Odd 3' && await comes(async () => (await last()) === 'After the odd ones') && await comes(() => server.posts.length === posted + 1) && (await page.inputValue('#reply')) === '' && (await top()).includes('After the odd ones'), 'a message with a time that can’t be stops nothing ' + odd);
  await page.fill('#reply', '');
  await comes(() => !keptIn(LEA));
  await forget(page);

  // After a restart the files are gone. What is left says so, and what it would send.
  const closed = { posted: true, failed: 'Corvy was closed before its files were here.', unsure: false, event_id: null };
  server.outs.set(LEA, [{ ...closed, id: 'a', at: Date.now(), text: 'From the lake', cut: true }, { ...closed, id: 'b', at: Date.now(), text: '', lost: true }]);
  server.lost = '{"no":"drafts-lost","because":"as it was, it is in outbox.sqlite"}';
  await page.reload();
  await page.waitForSelector('.row');
  check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('Some drafts are lost, and your last messages may not have been sent.')), 'if some of what was written can’t be read, it says so');
  server.lost = null;
  await page.locator('#notice .act').click();
  await open('Lea');
  check((await below()) === 'Not sent. The files weren’t ready when Corvy was closed. Send only the words Delete|Not sent. The files weren’t ready when Corvy was closed. Delete' && (await last(2)) === 'From the lake|Files', 'files that a restart took are said to be gone, and that only the words would go ' + (await last(2)));
  await shot('13-files-gone.png');
  // Pressed as it still said "Try again": the words don't go without the file unasked.
  await page.evaluate((chat) => { going.get(chat)[0].cut = false; redrawSent(chat); }, LEA);
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  check(await comes(async () => (await below()).includes('Send only the words')) && !outsOf(LEA)[0].event_id, 'if its file is gone since, it says so before anything goes ' + (await below()));
  await page.locator('.unsent').getByText('Send only the words').click();
  check(await comes(async () => (await below()) === 'Not sent. The files weren’t ready when Corvy was closed. Delete') && outsOf(LEA)[0].failed === null, 'and then the words go');
  await page.evaluate(() => { going.clear(); });
  // Only the window was loaded anew: nobody fetches the files any more.
  server.outs.set(LEA, ['And these', 'And those'].map((text, i) => ({ id: 'c' + i, at: Date.now() + i, text, waits: true, failed: null, event_id: null })));
  const went = sent.length;
  await page.reload();
  await page.waitForSelector('.row');
  const told = await comes(async () => (await page.locator('#notice').innerText()).includes('Lea Krause: Not sent, the files weren’t ready. Send it again.'));
  await open('Lea');
  check(told && (await page.inputValue('#reply')) === 'And these\nAnd those' && !outsOf(LEA).length && sent.length === went, 'what waited for files when the window was loaded anew is back in the field, in its order');
  await page.locator('#notice .act').click();
  await page.fill('#reply', '');

  // Rust can't write down what waits: it would be lost with Corvy.
  await page.evaluate(() => window.__heard.outbox({ payload: { trouble: '{"no":"cant-save","because":"disk I/O error"}' } }));
  check((await page.locator('#notice').innerText()).startsWith('Corvy can’t save what you send. Don’t quit until it is sent.'), 'if nothing can be written down, it says so');
  await page.locator('#notice .act').click();

  // Someone reads further up when a message comes: it is there once they are back.
  const theirs = (text) => { const now = Date.now(); server.there.set(LEA, [...(server.there.get(LEA) || []), { id: '$' + now, from: 'Lea Krause', at: new Date(now).toISOString(), ts: now, text }]); };
  await page.setViewportSize({ width: 1280, height: 420 });
  await page.waitForTimeout(100); // it stays at the end while the window changes
  await page.evaluate(() => { document.getElementById('msgs').scrollTop = 0; });
  await page.waitForTimeout(50);
  theirs('Kettle is on');
  await news();
  const up = await last();
  // Or goes up while it is still being read.
  const stays = await page.evaluate(async () => {
    const m = document.getElementById('msgs'), wait = () => new Promise((r) => setTimeout(r, 50));
    m.scrollTop = m.scrollHeight;
    // A sound that can't be loaded gets another height, and the end stays in sight then: not
    // in the moment between scrolling up and the window hearing of it.
    do await wait(); while ([...m.querySelectorAll('.sound')].some((s) => !s.audio.readyState));
    const read = refreshMessages();
    m.scrollTop = 0;
    await read;
    return m.scrollTop === 0;
  });
  check(stays, 'who scrolls up isn’t thrown back to the end by what comes in that moment');
  await page.evaluate(() => { const m = document.getElementById('msgs'); m.scrollTop = m.scrollHeight; });
  check(up !== 'Kettle is on' && await comes(async () => (await last()) === 'Kettle is on'), 'what came while you read further up is there when you are back');
  // ↩ brings you back too.
  await page.evaluate(() => { document.getElementById('msgs').scrollTop = 0; });
  await page.waitForTimeout(50);
  server.mood = 'silent';
  await press('Coming');
  check(await page.evaluate(() => { const m = document.getElementById('msgs'); return m.scrollHeight - m.scrollTop - m.clientHeight < 2; }) && (await last()) === 'Coming', '↩ brings you to the end of the chat');
  await page.setViewportSize({ width: 1280, height: 800 });

  // A chat that settled by itself is back in front; one you settled stays there.
  server.mood = 'takes';
  Object.assign(lea, { state: 'settled', settled_itself: true });
  await page.evaluate(() => renderList());
  await press('Back again');
  check((await page.locator('#chats .row').first().getAttribute('data-id')) === LEA && (await page.locator('#chats .row').first().getAttribute('data-state')) === 'active', 'a chat that had settled by itself is back in front with ↩');
  delete lea.settled_itself;
  await page.evaluate(() => renderList());
  check(!(await page.locator(`#chats > .group ~ .row[data-id="${LEA}"]`).count()) && (await page.locator('#chats .row').first().getAttribute('data-id')) !== LEA, 'one that you settled stays settled');
  lea.state = 'active';
  // What didn't change is the same element as before: nothing is drawn anew.
  const same = await page.evaluate(async () => { const all = () => [...document.querySelectorAll('#chats .row, #msgs .msg, #msgs .day')]; const before = all(); await renderList(); const mid = all(); await refreshMessages(); return [mid.filter((x) => before.includes(x)).length, all().filter((x) => mid.includes(x)).length, mid.length, all().length]; });
  check(same[2] - same[0] <= 1 && same[3] - same[1] <= 2, 'what is as it was isn’t drawn anew ' + same);
  delete lea.ticks;
  await forget(page);
}
