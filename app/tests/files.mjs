// Files, part of ui-smoke.mjs: a stand-in for attach.rs, and what the window does
// with files that are dragged, pasted and picked. All made up.
import { join } from 'node:path';

// `next` comes with the next drag, paste or pick; `asked` is what the window
// wanted. A file waits to be ready for as long as `hold` has its name.
const desk = { next: [], errors: [], asked: [], hold: new Map(), broken: {}, outcome: null, here: new Map(), last: 0 };
export function attaching(cmd, args) {
  if (!['attach', 'make_ready', 'detach', 'forget_drop', 'forget_text', 'send_files'].includes(cmd)) return undefined;
  desk.asked.push({ cmd, ...args });
  switch (cmd) {
    case 'attach': return (async () => {
      const { next, errors } = desk;
      Object.assign(desk, { next: [], errors: [] });
      await desk.hold.get('coming')?.wait;
      const files = next.map(([name, size, looks, now]) => ({ id: `f${++desk.last}`, name, size, looks, now }));
      for (const f of files) desk.here.set(f.id, { ...f, chat: args.chatId });
      return { files: files.map(({ now, ...f }) => f), errors };
    })();
    case 'make_ready': return (async () => {
      const f = desk.here.get(args.id);
      await desk.hold.get(f.name)?.wait;
      if (desk.broken[f.name]) throw desk.broken[f.name];
      return { id: f.id, name: f.now || f.name, size: f.size, looks: f.looks, picture: f.looks !== 'file' };
    })();
    case 'detach': desk.here.delete(args.id); return null;
    case 'forget_drop': case 'forget_text': return null;
    default: return (async () => {
      await desk.hold.get('sending')?.wait;
      const o = desk.outcome;
      desk.outcome = null;
      return o ? { ...o, sent: args.ids.slice(0, o.sent) } : { sent: args.ids.filter((id) => desk.here.has(id)), text_sent: true, error: null };
    })();
  }
}
const hold = (name) => { let let_go; const wait = new Promise((r) => { let_go = r; }); desk.hold.set(name, { wait }); return () => { desk.hold.delete(name); let_go(); }; };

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
  const names = () => page.evaluate(() => [...document.querySelectorAll('#files [data-id]')].map((e) => e.title.split('\n')[0] + (/…|%/.test(e.querySelector('.how')?.textContent) ? ' …' : '')).join());
  const settled = (want) => page.waitForFunction((want) => [...document.querySelectorAll('#files [data-id]')].map((e) => e.title.split('\n')[0] + (/…|%/.test(e.querySelector('.how')?.textContent) ? ' …' : '')).join() === want, want, { timeout: 3000 }).then(() => true, async () => { console.log('    there is', await names()); return false; });
  const wrong = () => page.locator('#unsent > div').innerText().catch(() => '');
  const send = () => page.locator('.compose [type=submit] span').innerText();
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
  const free = () => page.waitForFunction(() => !document.getElementById('reply').disabled, null, { timeout: 3000 }).then(() => true, () => false);
  const gone = () => asked('send_files').at(-1).ids.map((id) => desk.here.get(id)?.name);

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

  // Sent, once.
  const words = sent.length;
  let go = hold('sending');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await page.evaluate(() => window.__heard.sending({ payload: { chat_id: '!lea:x', at: 2, of: 3 } }));
  check((await send()) === 'Sending 2 of 3…', 'while they go it says which one');
  await card('f5-sending.png');
  await dropped([['Next.pdf', 2000, 'file']]);
  await settled('IMG_1.jpg,Boat.mp4,Offer.pdf,Next.pdf');
  await open('Family');
  check((await send()) === 'Send' && !(await page.locator('#reply').isDisabled()), 'another chat can be written in');
  await open('Lea');
  await page.evaluate(() => document.querySelector('.compose').requestSubmit());
  check(await page.locator('#reply').isDisabled() && (await send()) === 'Sending 2 of 3…' && asked('send_files').length === 1, 'and back there nothing can be sent twice');
  go();
  await page.waitForFunction(() => !document.getElementById('reply').disabled);
  const one = asked('send_files')[0];
  check(one.ids.map((id) => desk.here.get(id).name).join() === 'IMG_1.HEIC,Boat.MOV,Offer.pdf' && one.text === 'From the lake' && one.chatId === '!lea:x' && !!one.replyTo, 'they go in the order they stand, with the words and what is answered');
  check((await names()) === 'Next.pdf' && (await page.inputValue('#reply')) === '' && !(await page.locator('#quoted .quote').count()) && sent.length === words, 'then only what came meanwhile is there, for the next message');
  await page.getByLabel('Remove Next.pdf').click();

  // Send before everything is ready.
  const slow = hold('Slow.mov');
  await dropped([['Slow.mov', 90_000_000, 'video', 'Slow.mp4']]);
  await settled('Slow.mov …');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  check((await send()) === 'Preparing…' && asked('send_files').length === 1, '↩ waits until a video is ready');
  slow();
  await page.waitForFunction(() => !document.getElementById('reply').disabled);
  check(asked('send_files').length === 2 && (await names()) === '', 'and then it goes, also without words');
  const never = hold('Never.mov');
  await dropped([['Never.mov', 90_000_000, 'video']]);
  await settled('Never.mov …');
  await page.keyboard.press('Enter');
  await page.getByLabel('Remove Never.mov').click();
  check((await free()) && asked('send_files').length === 2, 'unless you take it away: then nothing goes, and you can write again at once');
  never();

  // Before it is even there: Photos fetches one first, or you are quick after ⌘V.
  const fetched = hold('coming');
  await dropped([['Far.jpg', 1000, 'picture']]);
  await page.locator('#files [role=status]').waitFor();
  check((await page.locator('#files').innerText()) === 'Getting the files…', 'what is still on its way to Corvy says so');
  await card('f5-coming.png');
  await page.fill('#reply', 'With a picture');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(100);
  check((await send()) === 'Preparing…' && asked('send_files').length === 2 && sent.length === words, 'the words don’t go without it');
  fetched();
  await page.waitForFunction(() => !document.getElementById('reply').disabled);
  check(asked('send_files').length === 3 && asked('send_files')[2].text === 'With a picture' && asked('send_files')[2].ids.length === 1 && (await page.locator('#files').innerText()) === '', 'but with it');

  // Send takes what is there when you press it, also if it has to wait for that.
  // What you add after it is for the next message.
  const [long, cloud] = [hold('Long.mov'), hold('coming')];
  await dropped([['Cloud.jpg', 1000, 'picture']]);
  desk.hold.delete('coming');
  await dropped([['Long.mov', 90_000_000, 'video', 'Long.mp4']]);
  await settled('Long.mov …');
  await page.fill('#reply', 'The film');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await dropped([['Private.pdf', 1000, 'file']]);
  await settled('Long.mov …,Private.pdf');
  const later = hold('coming');
  await dropped([['Later.jpg', 1000, 'picture']]);
  cloud();
  await settled('Long.mov …,Cloud.jpg,Private.pdf');
  long();
  check((await free()) && gone().join() === 'Long.mov,Cloud.jpg' && (await names()) === 'Private.pdf', 'what is added after Send stays for the next message, also while it still waits ' + gone());
  later();
  check((await settled('Later.jpg,Private.pdf')) && asked('send_files').length === 4, 'also what was only on its way then');
  await page.getByLabel('Remove Later.jpg').click();
  await page.getByLabel('Remove Private.pdf').click();

  // One that doesn't come can be called off.
  const far = hold('coming');
  await dropped([['Cloud.jpg', 1000, 'picture'], ['Cloud.pdf', 1000, 'file']]);
  await page.locator('#files [role=status]').waitFor();
  await page.fill('#reply', 'Never mind');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await page.getByLabel('Stop getting the files').click();
  check((await free()) && (await page.inputValue('#reply')) === 'Never mind' && (await page.locator('#files').innerText()) === '' && asked('send_files').length === 4 && sent.length === words, 'waiting for files can be stopped: nothing goes, and the words stay');
  check((await until('detach', far, 2)) && (await names()) === '', 'and when they come after all, they are let go');

  // Taken away while they go: Rust passes it over, or it is too late.
  await dropped([['Left.jpg', 1000, 'picture'], ['Right.jpg', 1000, 'picture']]);
  await settled('Left.jpg,Right.jpg');
  go = hold('sending');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await until('detach', () => page.getByLabel('Remove Right.jpg').click());
  go();
  check((await free()) && (await names()) === '' && !(await page.locator('#unsent').count()), 'one that is taken away while they go doesn’t go, and that is all there is to say');
  for (const elsewhere of [false, true]) {
    await dropped([['Left.jpg', 1000, 'picture'], ['Right.jpg', 1000, 'picture']]);
    await settled('Left.jpg,Right.jpg');
    go = hold('sending');
    desk.outcome = { sent: 2, text_sent: true, error: null };
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => document.getElementById('reply').disabled);
    await until('detach', () => page.getByLabel('Remove Right.jpg').click());
    if (elsewhere) await open('Family');
    go();
    if (elsewhere) {
      await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
      check((await page.locator('#notice').innerText()).includes('Lea Krause: “Right.jpg” was already sent when you removed it.'), 'also if you are elsewhere by then');
      await page.locator('#notice .act').click();
      await open('Lea');
    } else check((await free()) && (await wrong()) === '“Right.jpg” was already sent when you removed it.', 'if it was too late, it says so');
    await page.locator('#unsent .act').click();
  }

  // Dictated while they go: the words are for the next message.
  await dropped([['Left.jpg', 1000, 'picture']]);
  await settled('Left.jpg');
  await page.fill('#reply', 'One thing');
  go = hold('sending');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await page.evaluate(() => {
    for (const on of [true, false]) window.__heard.dictation({ payload: on });
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'And another');
    document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }));
  });
  go();
  check((await free()) && asked('send_files').at(-1).text === 'One thing' && (await page.inputValue('#reply')) === 'And another', 'what is dictated while they go stays for the next message');
  await page.fill('#reply', '');
  await page.waitForTimeout(600); // so long ↩ waits after dictated words

  // With line breaks as Windows writes them; the field makes its own of them.
  await page.evaluate(() => { drafts.set('!lea:x', 'One\r\nTwo'); });
  await open('Family');
  await open('Lea');
  const lone = sent.length;
  await page.keyboard.press('Enter');
  check((await free()) && sent.length === lone + 1 && sent.at(-1).text === 'One\nTwo' && (await page.inputValue('#reply')) === '', 'a text with other line breaks leaves the field too');

  // What may have arrived is the same message until the field was empty once.
  const forgets = () => asked('forget_text').length;
  const forgot = async (does) => { const before = forgets(); await does(); await page.waitForTimeout(80); return forgets() - before; };
  await page.fill('#reply', '');
  await page.focus('#reply');
  check((await forgot(() => page.keyboard.type('Yes'))) === 0 && (await forgot(() => page.keyboard.press('Backspace'))) === 0, 'writing and correcting change nothing about that');
  check((await forgot(async () => { for (let i = 0; i < 2; i++) await page.keyboard.press('Backspace'); })) === 1 && asked('forget_text').at(-1).chatId === '!lea:x', 'an emptied field is a new beginning');
  await page.keyboard.type('Yes');
  check((await forgot(async () => { await page.keyboard.press('Meta+a'); await page.keyboard.type('Y'); })) === 1 && (await page.inputValue('#reply')) === 'Y', 'and so is one that is written over as a whole');
  await page.fill('#reply', '');

  // It comes to nothing while you are elsewhere: that is said there.
  for (const [what, name, breaks] of [
    ['a video that can’t be converted', 'Torn.mov', () => { desk.broken['Torn.mov'] = '“Torn.mov” can’t be read as a video. To send it as it is, compress it first.'; }],
    ['a photo that never comes', 'coming', () => {}],
  ]) {
    breaks();
    const ends = hold(name), went = asked('send_files').length;
    await dropped(name === 'coming' ? [] : [[name, 1000, 'video']], name === 'coming' ? ['Not every file arrived. Save them first, then drag them from the Finder.'] : []);
    if (name === 'coming') await page.locator('#files [role=status]').waitFor(); else await settled(`${name} …`);
    await page.fill('#reply', 'For you');
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => document.getElementById('reply').disabled);
    await open('Family');
    ends();
    await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
    const says = await page.locator('#notice').innerText();
    check(says.includes('Lea Krause: Nothing was sent. ') && says.includes(name === 'coming' ? 'Not every file arrived' : 'can’t be read as a video') && asked('send_files').length === went, `${what}, while you are elsewhere: a notice says which chat and why`);
    await page.locator('#notice .act').click({ timeout: 1000 }).catch(() => {});
    await open('Lea');
    check((await page.inputValue('#reply')) === 'For you' && !(await page.locator('#reply').isDisabled()) && (await wrong()) !== '', 'and back there the words wait, with the reason');
    await page.fill('#reply', '');
    await page.locator('#unsent .act').click();
  }

  // What goes wrong.
  desk.broken['Torn.jpg'] = '“Torn.jpg” can’t be read as a picture. To send it as it is, compress it first.';
  await dropped([['Torn.jpg', 1000, 'picture'], ['One.jpg', 1000, 'picture'], ['Two.pdf', 1000, 'file']]);
  check(await settled('One.jpg,Two.pdf') && (await wrong()) === desk.broken['Torn.jpg'], 'one that can’t be made ready goes away and says why');
  await page.fill('#reply', 'Both of them');
  desk.outcome = { sent: 0, text_sent: false, error: 'Signal is logged out. Connect it again first' };
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('unsent')?.innerText.startsWith('Signal'));
  check(await settled('One.jpg,Two.pdf') && (await page.inputValue('#reply')) === 'Both of them' && (await page.evaluate(() => document.activeElement.id)) === 'reply', 'when nothing could be sent, files and words stay, with the reason');
  await page.screenshot({ path: join(out, 'f6-failed.png') });
  desk.outcome = { sent: 1, text_sent: true, error: '“Two.pdf” wasn’t sent: Matrix server not reachable' };
  go = hold('sending');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await open('Family');
  go();
  await page.locator('#notice .notice').waitFor();
  check((await page.locator('#notice').innerText()).includes('Lea Krause: “Two.pdf” wasn’t sent') && !(await page.locator('#unsent').count()), 'if you are elsewhere by then, it says which chat it was');
  await page.locator('#notice .act').click();
  await open('Lea');
  check(await settled('Two.pdf') && (await page.inputValue('#reply')) === '' && (await wrong()).startsWith('“Two.pdf”'), 'only what wasn’t sent is left');
  await page.getByLabel('Remove Two.pdf').click();
  check(!(await page.locator('#unsent').count()) && (await names()) === '', 'without it there is nothing to say either');

  // The settings in the place of the chat: a file must not go where you don't see it.
  await dropped([['Plan.pdf', 1000, 'file']]);
  await settled('Plan.pdf');
  await page.fill('#reply', 'The plan');
  desk.outcome = { sent: 0, text_sent: false, error: 'Signal is logged out. Connect it again first' };
  go = hold('sending');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('reply').disabled);
  await page.keyboard.press('Meta+,');
  const [picked, onPage] = [asked('attach').length, await middle('#chat')];
  await tell({ over: true, ...onPage });
  check((await page.locator('#drop').innerText()) === 'Pick a chat first', 'over the settings a file has no chat to go to');
  check((await until('forget_drop', () => tell({ dropped: true, ...onPage }))) && !(await page.locator('#drop').count()), 'and let go there it goes nowhere');
  await page.keyboard.press('Meta+o');
  await page.evaluate(() => { const clipboardData = new DataTransfer(); clipboardData.items.add(new File(['x'], 'image.png', { type: 'image/png' })); document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })); });
  check(asked('attach').length === picked, 'nor do ⌘O and ⌘V take one');
  go();
  await page.locator('#notice .notice').waitFor({ timeout: 3000 }).catch(() => {});
  check((await page.locator('#notice').innerText()).includes('Lea Krause: Signal is logged out.'), 'what isn’t sent meanwhile says so below the list');
  await page.locator('#notice .act').click();
  await page.keyboard.press('Escape');
  await page.locator('#reply').waitFor();
  check(await settled('Plan.pdf') && (await page.inputValue('#reply')) === 'The plan' && (await wrong()).startsWith('Signal is logged out.') && !(await page.locator('#reply').isDisabled()), 'and back in the chat everything is still there, with the reason');
  await page.fill('#reply', '');
  await page.getByLabel('Remove Plan.pdf').click();

  // Pasted.
  const paste = (into, words) => page.evaluate(([into, words]) => {
    const clipboardData = new DataTransfer();
    clipboardData.items.add(new File(['x'], 'image.png', { type: 'image/png' }));
    if (words) clipboardData.setData('text/plain', words);
    return !document.querySelector(into).dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }));
  }, [into, words]);
  desk.next = [['Picture.png', 500_000, 'picture']];
  const count = asked('attach').length;
  check((await paste('#reply')) && (await settled('Picture.png')) && asked('attach').at(-1).from === 'paste', '⌘V puts a screenshot or a copied file there');
  check(!(await paste('#reply', 'A1\tB1')) && !(await paste('#q')) && asked('attach').length === count + 1, 'cells of a spreadsheet stay words, and the search takes no pictures');
  desk.next = [['Second.png', 500_000, 'picture']];
  check((await paste('body')) && (await settled('Picture.png,Second.png')) && asked('attach').length === count + 2, 'also when the field isn’t where you were');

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
  desk.outcome = null;
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => !document.querySelector('#files [data-id]') && !document.getElementById('reply').disabled);
  check((await names()) === '', 'and all of them go');
}
