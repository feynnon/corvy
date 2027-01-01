// Files, part of ui-smoke.mjs: a stand-in for attach.rs, and what the window does
// with files that are dragged, pasted and picked. All made up.
import { join } from 'node:path';
import { server, tell as tellSent } from './outbox.mjs';

// `next` comes with the next drag, paste or pick; `asked` is what the window
// wanted. A file waits to be ready for as long as `hold` has its name.
const desk = { next: [], errors: [], asked: [], hold: new Map(), broken: {}, here: new Map(), last: 0 };
const LONGEST = 1000; // so many letters go along with a file here
const TYPES = { picture: 'image/jpeg', video: 'video/mp4', file: 'application/pdf', voice: 'audio/wav', sound: 'audio/aac' };
// A recording is a file from its first moment (voice.mjs), whole once `ready` is there.
export const recordingWaits = (id, ready) => desk.here.set(id, { id, name: 'Voice message', looks: 'voice', size: 40_000, ready });
// The files of messages that are passed on: message → name, size, how it looks once it
// is ready. `no`: why one can't go; `refuses`: chat → why it doesn't take it; `slow`: a
// promise to wait for first.
export const passes = { files: new Map(), no: null, refuses: {}, slow: null };
export const askedFor = (cmd) => desk.asked.filter((a) => a.cmd === cmd);
export function attaching(cmd, args) {
  if (cmd === 'save_attachment') desk.asked.push({ cmd, ...args });
  if (!['attach', 'make_ready', 'detach', 'forget_drop', 'pass_on', 'refusals', 'copy_picture'].includes(cmd)) return undefined;
  desk.asked.push({ cmd, ...args });
  switch (cmd) {
    case 'attach': return (async () => {
      const { next, errors } = desk;
      Object.assign(desk, { next: [], errors: [] });
      await desk.hold.get('coming')?.wait;
      const files = next.map(([name, size, looks, now]) => ({ id: `f${++desk.last}`, name, size, looks, now, words: LONGEST }));
      for (const f of files) desk.here.set(f.id, { ...f, chat: args.chatId, ready: desk.hold.get(f.name)?.wait });
      return { files: files.map(({ now, ...f }) => f), errors };
    })();
    case 'pass_on': return (async () => {
      await passes.slow;
      if (passes.no) return { files: [], errors: [passes.no] };
      return { errors: [], files: args.messageIds.map((of) => {
        const [name, size, looks] = passes.files.get(of), id = `f${++desk.last}`;
        desk.here.set(id, { id, of, name, size, looks, chat: args.chatId, ready: desk.hold.get(name)?.wait });
        return { id, of, name, size, looks: looks === 'sound' ? 'file' : looks, words: LONGEST };
      }) };
    })();
    case 'refusals': return passes.refuses;
    case 'make_ready': return (async () => {
      const f = desk.here.get(args.id);
      await f.ready;
      if (desk.broken[f.name]) throw desk.broken[f.name];
      return about(f);
    })();
    case 'detach': desk.here.delete(args.id); return null;
    default: return null;
  }
}
const flat = (f) => ['picture', 'video'].includes(f.looks);
const about = (f) => ({ id: f.id, name: f.now || f.name, size: f.size, looks: f.looks, picture: flat(f), type: TYPES[f.looks], words: ['voice', 'sound'].includes(f.looks) ? 0 : LONGEST, ...(!flat(f) ? {} : { w: 1200, h: 900 }), ...(f.looks === 'video' ? { duration: 83_000 } : {}) });
// A message waits for its file, as in Rust.
server.pack = async ({ id }) => { const f = desk.here.get(id); await f?.ready; if (desk.broken[f?.name]) throw desk.broken[f.name]; return about(f); };
export const hold = (name) => { let let_go; const wait = new Promise((r) => { let_go = r; }); desk.hold.set(name, { wait }); return () => { desk.hold.delete(name); let_go(); }; };

// Made-up pictures for the tiles: hills under a sky, by day or in the evening.
const SKIES = [['#8fc3ea', '#f3e3c3', '#5d8a5a', '#3f6d4b'], ['#5b4a8a', '#f2a65e', '#40435f', '#2a2c44'], ['#cfe6ef', '#ffffff', '#7da0a8', '#4c737e']];
export function waitingPicture(path) {
  const id = /^attached\/(f\d+)/.exec(path)?.[1], f = desk.here.get(id);
  if (!f || f.looks === 'file') return null;
  const [top, low, far, near] = SKIES[Number(id.slice(1)) % SKIES.length];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="${top}"/><stop offset="1" stop-color="${low}"/></linearGradient></defs><rect width="1200" height="900" fill="url(#g)"/><circle cx="880" cy="330" r="80" fill="#fff" opacity=".8"/><path d="M0 620Q300 380 620 600T1200 520V900H0z" fill="${far}"/><path d="M0 760Q380 560 760 740T1200 700V900H0z" fill="${near}"/></svg>`;
}

export async function filing({ page, check, out, sent, open }) {
  const tell = (payload) => page.evaluate((payload) => window.__heard.dragged({ payload }), payload);
  const asked = (cmd) => desk.asked.filter((a) => a.cmd === cmd);
  const names = () => page.evaluate(() => [...document.querySelectorAll('#files [data-id]')].map((e) => (e.title || e.dataset.hint).split('\n')[0] + (/…|%/.test(e.querySelector('.how')?.textContent) ? ' …' : '')).join());
  const settled = (want) => page.waitForFunction((want) => [...document.querySelectorAll('#files [data-id]')].map((e) => (e.title || e.dataset.hint).split('\n')[0] + (/…|%/.test(e.querySelector('.how')?.textContent) ? ' …' : '')).join() === want, want, { timeout: 3000 }).then(() => true, async () => { console.log('    there is', await names()); return false; });
  const wrong = () => page.locator('#unsent > div').innerText().catch(() => '');
  const card = (name) => page.locator('.compose').screenshot({ path: join(out, name) });
  const middle = async (s) => { const r = await page.locator(s).first().boundingBox(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; };
  // Does something and waits until Corvy has been asked for it: that comes after
  // what the window shows.
  const until = async (cmd, does, times = 1) => {
    const wanted = asked(cmd).length + times;
    await does();
    for (let i = 0; i < 200 && asked(cmd).length < wanted; i++) await page.waitForTimeout(10);
    return asked(cmd).length >= wanted;
  };
  const dropped = async (files, errors = []) => {
    Object.assign(desk, { next: files, errors });
    const at = await middle('#msgs');
    return until('attach', () => tell({ dropped: true, ...at }));
  };
  // What was handed over, as "name" or "name: text"; and what stands at the end of the chat.
  const went = () => sent.slice(-server.posts.at(-1).parts.length).map((s) => (s.file ? desk.here.get(s.file.id)?.name || s.file.name : '') + (s.text ? `: ${s.text}` : '')).join();
  const last = () => page.evaluate(() => [...document.querySelectorAll('#msgs .msg.me')].at(-1)?.innerText.replace(/\s+/g, ' ').trim());
  const below = () => page.locator('.unsent').innerText().then((t) => t.replace(/\s+/g, ' ').trim(), () => '');
  const empty = async () => (await names()) === '' && (await page.inputValue('#reply')) === '' && !(await page.locator('#quoted .quote').count());
  const posts = () => server.posts.length;
  const comes = async (is) => { for (let i = 0; i < 200 && !(await is()); i++) await page.waitForTimeout(10); return is(); };

  // A chat that takes none.
  await open('Jonas');
  check(!(await page.locator('#attach').isVisible()), 'where a chat takes no files there is no button for them');
  await page.keyboard.press('Meta+o');
  await tell({ over: true, ...(await middle('#msgs')) });
  check((await page.locator('#drop').innerText()) === 'This chat takes no files' && !asked('attach').length, 'and dragging one there says so');
  await tell({ over: false });

  // Picked.
  await open('Lea');
  const button = page.locator('#attach');
  check((await button.getAttribute('aria-label')) === 'Attach files' && (await button.getAttribute('title')) === 'Attach files (⌘O)' && (await button.locator('kbd').textContent()) === '⌘O', 'a sign at the left of the field, with its name and its key');
  const [at, field] = [await button.boundingBox(), await page.locator('.compose').boundingBox()];
  check(at.x - field.x < 12 && at.width === 28, 'where the hand finds it');
  const ready = hold('IMG_1.HEIC');
  desk.next = [['Offer.pdf', 248_000, 'file'], ['IMG_1.HEIC', 2_400_000, 'picture', 'IMG_1.jpg']];
  await page.keyboard.press('Meta+o');
  check(await settled('IMG_1.HEIC …,Offer.pdf') && asked('attach')[0].from === 'pick' && asked('attach')[0].chatId === '!lea:x', '⌘O picks files; pictures stand first, and one that isn’t ready says so');
  await card('f1-preparing.png');
  ready();
  check(await settled('IMG_1.jpg,Offer.pdf') && (await page.locator('#files .line').innerText()).replace(/\s+/g, ' ') === 'Offer.pdf 248 KB', 'a file has its name and its size, a picture shows itself');
  check(await page.waitForFunction(() => document.querySelector('#files .tile img')?.naturalWidth > 0, null, { timeout: 3000 }).then(() => true, () => false) && (await page.evaluate(() => document.activeElement.id)) === 'reply', 'and you go on writing');
  await page.locator('#files .tile .look').click();
  check((await page.locator('.viewer .about').innerText()) === 'IMG_1.jpg' && (await page.locator('.viewer .tools button').count()) === 1 && (await page.locator('.viewer img').getAttribute('src')).includes('large'), 'a click shows it large, with nothing to save or to go on to');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');

  // Dragged.
  await tell({ over: true, ...(await middle('#msgs')) });
  const covers = await page.evaluate(() => { const d = document.getElementById('drop').getBoundingClientRect(), c = document.getElementById('chat').getBoundingClientRect(); return d.width > c.width - 20 && d.height > c.height - 20; });
  check(covers && (await page.locator('#drop').innerText()) === 'Drop files to attach', 'the whole chat takes what is dragged over it, and says so');
  await page.screenshot({ path: join(out, 'f2-drag.png') });
  await tell({ over: true, ...(await middle('#chats')) });
  check(!(await page.locator('#drop').count()), 'the list doesn’t');
  const before = asked('attach').length;
  const row = await middle('#chats .row');
  check((await until('forget_drop', () => tell({ dropped: true, ...row }))) && asked('attach').length === before && !(await page.locator('#drop').count()), 'and what is let go there goes nowhere, and Corvy keeps nothing of it');
  const film = hold('Boat.MOV');
  await dropped([['Boat.MOV', 38_000_000, 'video', 'Boat.mp4'], ['Beach.jpg', 1_900_000, 'picture']], ['“Trip” is a folder. Compress it first, then send that file.']);
  check(await settled('IMG_1.jpg,Boat.MOV …,Beach.jpg,Offer.pdf') && asked('attach').at(-1).from === 'drop', 'several at once join those that are there');
  check((await wrong()).includes('“Trip” is a folder') && (await page.locator('#unsent').getAttribute('role')) === 'alert', 'what can’t be sent says why, and the others stay');
  await page.evaluate((id) => window.__heard['getting-ready']({ payload: { id, percent: 42 } }), [...desk.here.values()].find((f) => f.name === 'Boat.MOV').id);
  check((await page.locator('#files .video .how').innerText()) === '42 %', 'a long video says how far it is');
  await page.screenshot({ path: join(out, 'f3-files.png') });
  await page.locator('#unsent .act').click();
  check(!(await page.locator('#unsent').count()), 'the reason can be put away');
  const beach = [...desk.here.values()].find((f) => f.name === 'Beach.jpg').id;
  check((await until('detach', () => page.getByLabel('Remove Beach.jpg').click())) && asked('detach').at(-1).id === beach && await settled('IMG_1.jpg,Boat.MOV …,Offer.pdf'), 'each can be taken away');

  // Elsewhere meanwhile: they wait where they are.
  await page.fill('#reply', 'From the lake');
  await page.keyboard.press('Meta+ArrowUp');
  const about = await page.locator('#quoted .quote').innerText();
  await open('Family');
  check((await names()) === '' && (await page.inputValue('#reply')) === '', 'they belong to their chat, not to the next one');
  film();
  await page.waitForTimeout(100);
  await open('Lea');
  check(await settled('IMG_1.jpg,Boat.mp4,Offer.pdf') && (await page.inputValue('#reply')) === 'From the lake' && (await page.locator('#quoted .quote').innerText()) === about, 'and wait there with the words and what is answered');
  await card('f4-ready.png');

  // Sent: they are in the chat at once, with the words and what they answer.
  let count = posts();
  const drawn = await page.evaluate(() => {
    const said = document.querySelector('#quoted .quote span').textContent;
    document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const bubbles = [...document.querySelectorAll('#msgs .msg.me')].slice(-2);
    return { field: document.getElementById('reply').value + document.querySelectorAll('#files *, #quoted *').length, album: bubbles[0].className, pictures: [...bubbles[0].querySelectorAll('img')].map((i) => i.naturalWidth > 0).join(),
      words: bubbles[0].querySelector('.words').textContent, quote: bubbles[0].querySelector('.quote').textContent.includes(said), file: bubbles[1].innerText.replace(/\s+/g, ' ') };
  });
  check(drawn.field === '0' && drawn.album.includes('album') && drawn.pictures === 'true,true' && drawn.words === 'From the lake' && drawn.quote && drawn.file.startsWith('Offer.pdf PDF, 248 KB'), '↩ shows pictures, words and files in the chat at once, and the field is empty ' + JSON.stringify(drawn));
  await comes(() => posts() > count);
  check(posts() === count + 1 && went() === 'IMG_1.HEIC: From the lake,Boat.MOV,Offer.pdf' && !!sent.at(-3).replyTo && !sent.at(-1).replyTo, 'they go in the order they stand, the words and what is answered with the first ' + went());
  await page.screenshot({ path: join(out, 'f5-sent.png') });
  await dropped([['Next.pdf', 2000, 'file']]);
  check(await settled('Next.pdf'), 'and the field is free for the next message');
  await page.getByLabel('Remove Next.pdf').click();

  // One picture on its own has all its room in the first moment, and keeps it: once it is
  // drawn large, and once the index has it.
  await dropped([['Alone.jpg', 1000, 'picture']]);
  await settled('Alone.jpg');
  const room = () => page.evaluate(() => { const b = [...document.querySelectorAll('#msgs .msg')].at(-1), r = b.querySelector('.enlarge').getBoundingClientRect(); return [b.id.startsWith('m-out-') ? 'yours' : 'index', b.offsetWidth, r.width, r.height].map((x) => (x > 0 ? Math.round(x) : x)).join(' '); });
  await page.evaluate(() => document.getElementById('reply').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })) && 0);
  const rooms = [await room()];
  await comes(async () => { await page.evaluate(() => refreshMessages()); return (await room()).startsWith('index'); });
  rooms.push(await room());
  check(rooms.join() === 'yours 480 480 360,index 480 480 360', 'a picture you send has its room at once, and keeps it ' + rooms);

  // Words that are too long for a caption go first, on their own.
  await dropped([['Lake.jpg', 1000, 'picture']]);
  await settled('Lake.jpg');
  await page.fill('#reply', 'long '.repeat(300));
  await page.keyboard.press('Meta+ArrowUp');
  count = posts();
  await page.keyboard.press('Enter');
  await comes(() => posts() > count);
  check(server.posts.at(-1).parts.length === 2 && sent.at(-2).text.startsWith('long') && !sent.at(-2).file && !!sent.at(-2).replyTo && sent.at(-1).file && !sent.at(-1).text, 'a text that is too long for a picture goes before it');

  // Send before everything is ready.
  const slow = hold('Slow.mov');
  await dropped([['Slow.mov', 90_000_000, 'video', 'Slow.mp4']]);
  await settled('Slow.mov …');
  await page.fill('#reply', 'The film');
  count = posts();
  await page.keyboard.press('Enter');
  await page.locator('.unsent').waitFor();
  check((await last()).startsWith('The film') && (await empty()) && (await below()) === 'Preparing… Cancel' && posts() === count + 1, '↩ doesn’t wait until a video is ready: it stands in the chat and says so ' + JSON.stringify([await last(), await empty(), await below(), posts() - count]));
  await page.evaluate((id) => window.__heard['getting-ready']({ payload: { id, percent: 42 } }), sent.at(-1).file.id);
  check((await below()) === 'Preparing… 42 % Cancel', 'and how far it is ' + await below());
  await page.screenshot({ path: join(out, 'f5-preparing.png') });
  await page.fill('#reply', 'And something else');
  await page.keyboard.press('Enter');
  slow();
  await comes(async () => !(await below()));
  check((await below()) === '' && (await last()).startsWith('And something else'), 'then it goes, and what you wrote meanwhile stands after it');
  const never = hold('Never.mov');
  await dropped([['Never.mov', 90_000_000, 'video']]);
  await settled('Never.mov …');
  await page.fill('#reply', 'Not this one');
  await page.keyboard.press('Enter');
  await page.locator('.unsent').getByText('Cancel').click();
  check(await comes(async () => (await page.inputValue('#reply')) === 'Not this one') && !(await page.locator('.unsent').count()) && server.taken.at(-1) === sent.at(-1).id && !(await last()).includes('Not this one'), 'unless you call it off: then the words are in the field again');
  never();
  await page.fill('#reply', '');

  // Before it is even there: Photos fetches one first, or you are quick after ⌘V.
  const fetched = hold('coming');
  await dropped([['Far.jpg', 1000, 'picture']]);
  await page.locator('#files [role=status]').waitFor();
  check((await page.locator('#files').innerText()) === 'Getting the files…', 'what is still on its way to Corvy says so');
  await card('f5-coming.png');
  await page.fill('#reply', 'With a picture');
  const texts = sent.length;
  await page.keyboard.press('Enter');
  await page.locator('.unsent').waitFor();
  check((await last()).includes('With a picture') && (await empty()) && (await below()) === 'Getting the files… Cancel' && sent.length === texts && server.posts.at(-1).parts[0].waits, 'the words stand in the chat, but don’t go without it ' + JSON.stringify([await last(), await empty(), await below(), sent.length - texts]));
  await page.screenshot({ path: join(out, 'f5-waits.png') });
  fetched();
  await comes(() => sent.length > texts);
  check(sent.length === texts + 1 && went() === 'Far.jpg: With a picture' && server.posts.at(-1).instead === server.posts.at(-2).parts[0].id && !(await page.locator('.unsent').count()) && (await empty()), 'but with it, in the place that was kept for it');

  // The menu was open already when its files came.
  const [slowly, prepares] = [hold('coming'), hold('Slow.jpg')];
  await dropped([['Slow.jpg', 1000, 'picture']]);
  await page.locator('#files [role=status]').waitFor();
  await page.fill('#reply', 'Rather not');
  await page.keyboard.press('Enter');
  await page.locator('.unsent').waitFor();
  await page.locator('#msgs .msg').last().click({ button: 'right' });
  const { length: placed } = server.posts;
  slowly();
  await comes(() => server.posts.length > placed);
  await page.getByRole('menuitem', { name: 'Don’t send' }).click();
  check(await comes(async () => (await page.inputValue('#reply')) === 'Rather not') && server.taken.at(-1) === server.posts.at(-1).parts[0].id && !(await page.evaluate(() => goingIn(here()).some((o) => !o.event_id))), '“Don’t send” in a menu that was open before the files were here takes them back');
  prepares();
  await page.fill('#reply', '');

  // Send takes what is there when you press it, also if it has to wait for that.
  // What you add after it is for the next message.
  const [long, cloud] = [hold('Long.mov'), hold('coming')];
  await dropped([['Cloud.jpg', 1000, 'picture']]);
  desk.hold.delete('coming');
  await dropped([['Long.mov', 90_000_000, 'video', 'Long.mp4']]);
  await settled('Long.mov …');
  await page.fill('#reply', 'The film');
  count = sent.length;
  await page.keyboard.press('Enter');
  await dropped([['Private.pdf', 1000, 'file']]);
  await settled('Private.pdf');
  const later = hold('coming');
  await dropped([['Later.jpg', 1000, 'picture']]);
  cloud();
  long();
  await comes(() => sent.length > count);
  check(went() === 'Long.mov: The film,Cloud.jpg' && (await names()) === 'Private.pdf', 'what is added after Send stays for the next message, also while it still waits ' + went());
  later();
  check((await settled('Later.jpg,Private.pdf')) && sent.length === count + 2, 'also what was only on its way then');
  await page.getByLabel('Remove Later.jpg').click();
  await page.getByLabel('Remove Private.pdf').click();

  // One that doesn't come can be called off, before Send and after it.
  for (const after of [false, true]) {
    const far = hold('coming');
    await dropped([['Cloud.jpg', 1000, 'picture'], ['Cloud.pdf', 1000, 'file']]);
    await page.locator('#files [role=status]').waitFor();
    await page.fill('#reply', 'Never mind');
    count = sent.length;
    if (after) await page.keyboard.press('Enter');
    if (after) await page.locator('.unsent').getByText('Cancel').click();
    else {
      // Something is drawn in the middle of the click.
      await page.getByLabel('Stop getting the files').hover();
      await page.mouse.down();
      await page.evaluate(() => drawFiles());
      await page.mouse.up();
    }
    check((await comes(async () => (await page.inputValue('#reply')) === 'Never mind')) && (await names()) === '' && !(await page.locator('.unsent').count()) && sent.length === count, `waiting for files can be stopped${after ? ', also after ↩' : ''}: nothing goes, and the words stay ${JSON.stringify([await page.inputValue('#reply'), await names(), await below(), sent.length - count])}`);
    const [let_go, left] = [await until('detach', far, 2), await names()];
    check(let_go && left === '', `and when they come after all, they are let go ${let_go} ${left}`);
  }
  await page.fill('#reply', '');

  // Sokki and other programs that write what you say paste it, as they do in any app.
  const taken = await page.evaluate(() => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'What I said');
    return ['reply', 'q'].map((id) => !document.getElementById(id).dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })));
  });
  check(taken.join() === 'false,false', 'pasted words go where the cursor is, whoever pastes them');

  // With line breaks as Windows writes them; the field makes its own of them.
  await page.evaluate(() => { drafts.set('!lea:x', 'One\r\nTwo'); });
  await open('Family');
  await open('Lea');
  const lone = sent.length;
  await page.keyboard.press('Enter');
  await comes(() => sent.length > lone);
  check(sent.length === lone + 1 && sent.at(-1).text === 'One\nTwo' && (await empty()), 'a text with other line breaks leaves the field too');

  // It comes to nothing, here or while you are elsewhere: a video that can't be
  // converted stays with its words, a photo that never comes gives them back.
  desk.broken['Torn.mov'] = '“Torn.mov” can’t be read as a video. To send it as it is, compress it first.';
  for (const elsewhere of [false, true]) {
    for (const coming of [false, true]) {
      const ends = hold(coming ? 'coming' : 'Torn.mov');
      await dropped(coming ? [] : [['Torn.mov', 1000, 'video']], coming ? ['files-missing'] : []);
      if (coming) await page.locator('#files [role=status]').waitFor(); else await settled('Torn.mov …');
      await page.fill('#reply', 'For you');
      await page.keyboard.press('Enter');
      if (elsewhere) await open('Family');
      ends();
      if (elsewhere) {
        await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
        const says = await page.locator('#notice').innerText();
        check(says.includes('Lea Krause: ') && says.includes(coming ? 'Not every file arrived' : 'Not sent. “Torn.mov” can’t be opened as a video'), `${coming ? 'a photo that never comes' : 'a video that can’t be converted'}, while you are elsewhere: a notice says which chat and why ${says}`);
        await page.locator('#notice .act').click({ timeout: 1000 }).catch(() => {});
        await open('Lea');
      }
      if (coming) {
        check(await comes(async () => (await page.inputValue('#reply')) === 'For you') && (await wrong()).startsWith('Not every file arrived') && !(await page.locator('.unsent').count()), 'the words are in the field again, with the reason');
        await page.fill('#reply', '');
        await page.locator('#unsent .act').click();
      } else {
        await page.locator('.unsent.bad').waitFor();
        check((await last()).startsWith('For you') && (await below()).startsWith('Not sent. “Torn.mov” can’t be opened as a video') && (await empty()), 'the words stand in the chat with the video, as not sent, with the reason');
        await page.locator('.unsent').getByText('Delete').click();
        check(!(await page.locator('.unsent').count()) && !(await last()).startsWith('For you'), 'and can be deleted');
      }
    }
  }

  // One that can't be made ready before you send it.
  desk.broken['Torn.jpg'] = '“Torn.jpg” can’t be read as a picture. To send it as it is, compress it first.';
  await dropped([['Torn.jpg', 1000, 'picture'], ['Two.pdf', 1000, 'file']]);
  check(await settled('Two.pdf') && (await wrong()) === '“Torn.jpg” can’t be opened as a picture. To send it anyway, right-click it in Finder and choose Compress.' && asked('detach').at(-1).id !== undefined, 'one that can’t be made ready goes away and says why');
  await page.getByLabel('Remove Two.pdf').click();
  check(!(await page.locator('#unsent').count()) && (await names()) === '', 'without the others there is nothing to say either');

  // The settings in the place of the chat: a file must not go where you don't see it.
  await dropped([['Plan.pdf', 1000, 'file']]);
  await settled('Plan.pdf');
  await page.fill('#reply', 'The plan');
  Object.assign(server, { mood: 'silent' });
  count = sent.length;
  await page.keyboard.press('Enter');
  await comes(() => sent.length > count);
  await page.keyboard.press('Meta+,');
  const [picked, onPage] = [asked('attach').length, await middle('#chat')];
  await tell({ over: true, ...onPage });
  check((await page.locator('#drop').innerText()) === 'Pick a chat first', 'over the settings a file has no chat to go to');
  check((await until('forget_drop', () => tell({ dropped: true, ...onPage }))) && !(await page.locator('#drop').count()), 'and let go there it goes nowhere');
  await page.keyboard.press('Meta+o');
  await page.evaluate(() => { const clipboardData = new DataTransfer(); clipboardData.items.add(new File(['x'], 'image.png', { type: 'image/png' })); document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })); });
  check(asked('attach').length === picked, 'nor do ⌘O and ⌘V take one');
  await tellSent('!lea:x', { failed: 'Signal is logged out. Connect it again first.' });
  await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
  check((await page.locator('#notice').innerText()).includes('Lea Krause: Not sent. Signal is logged out.'), 'what isn’t sent meanwhile says so below the list');
  await page.locator('#notice .act').click();
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check((await page.locator('#msgs .msg').last().innerText()).startsWith('Plan.pdf') && (await below()).startsWith('Not sent. Signal is logged out.'), 'and back in the chat it stands there, with the reason');
  server.mood = 'takes';
  await page.locator('.unsent').getByRole('button', { name: 'Try again' }).click();
  check(await comes(async () => !(await page.locator('.unsent').count())), 'and goes with another try');

  // Pasted.
  const paste = (into, words) => page.evaluate(([into, words]) => {
    const clipboardData = new DataTransfer();
    clipboardData.items.add(new File(['x'], 'image.png', { type: 'image/png' }));
    if (words) clipboardData.setData('text/plain', words);
    return !document.querySelector(into).dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }));
  }, [into, words]);
  desk.next = [['Picture.png', 500_000, 'picture']];
  const pasted = asked('attach').length;
  check((await paste('#reply')) && (await settled('Picture.png')) && asked('attach').at(-1).from === 'paste', '⌘V puts a screenshot or a copied file there');
  check(!(await paste('#reply', 'A1\tB1')) && !(await paste('#q')) && asked('attach').length === pasted + 1, 'cells of a spreadsheet stay words, and the search takes no pictures');
  desk.next = [['Second.png', 500_000, 'picture']];
  check((await paste('body')) && (await settled('Picture.png,Second.png')) && asked('attach').length === pasted + 2, 'also when the field isn’t where you were');

  // Many, in the smallest window.
  await dropped(Array.from({ length: 14 }, (_, i) => [`A photo with a rather long name, number ${i}.jpg`, 1000, 'picture']).concat([['A letter with a name that is much too long for the smallest window there is, second version, final.pdf', 1e6, 'file']]));
  await page.waitForFunction(() => document.querySelectorAll('#files [data-id]').length === 17);
  await page.setViewportSize({ width: 760, height: 480 });
  await page.waitForTimeout(100);
  const fitting = await page.evaluate(() => { const r = (s) => document.querySelector(s).getBoundingClientRect(); return { below: r('.compose').bottom <= innerHeight, wide: document.getElementById('files').scrollWidth <= document.getElementById('files').clientWidth, room: r('#msgs').height, away: r('.line .away').right <= r('.line').right }; });
  check(fitting.below && fitting.wide && fitting.away && fitting.room > 60, 'many files leave room for the messages in the smallest window ' + JSON.stringify(fitting));
  await page.screenshot({ path: join(out, 'f7-small.png') });
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.screenshot({ path: join(out, 'f8-many.png') });
  count = sent.length;
  await page.keyboard.press('Enter');
  await comes(() => sent.length > count);
  check((await names()) === '' && sent.length === count + 17 && (await page.locator('#msgs .album .rest').last().innerText()) === '+12', 'and all of them go, sixteen pictures as one');
}
