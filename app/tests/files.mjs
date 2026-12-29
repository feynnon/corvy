// Files, part of ui-smoke.mjs: a stand-in for attach.rs, and what the window does
// with files that are dragged, pasted and picked. All made up.
import { join } from 'node:path';

// `next` comes with the next drag, paste or pick; `asked` is what the window
// wanted. A file waits to be ready for as long as `hold` has its name.
const desk = { next: [], errors: [], asked: [], hold: new Map(), broken: {}, outcome: null, here: new Map(), last: 0 };
export function attaching(cmd, args) {
  if (!['attach', 'make_ready', 'detach', 'send_files'].includes(cmd)) return undefined;
  desk.asked.push({ cmd, ...args });
  switch (cmd) {
    case 'attach': return (async () => {
      await desk.hold.get('coming')?.wait;
      const files = desk.next.map(([name, size, looks, now]) => ({ id: `f${++desk.last}`, name, size, looks, now }));
      for (const f of files) desk.here.set(f.id, { ...f, chat: args.chatId });
      const errors = desk.errors;
      Object.assign(desk, { next: [], errors: [] });
      return { files: files.map(({ now, ...f }) => f), errors };
    })();
    case 'make_ready': return (async () => {
      const f = desk.here.get(args.id);
      await desk.hold.get(f.name)?.wait;
      if (desk.broken[f.name]) throw desk.broken[f.name];
      return { id: f.id, name: f.now || f.name, size: f.size, looks: f.looks, picture: f.looks !== 'file' };
    })();
    case 'detach': desk.here.delete(args.id); return null;
    default: return (async () => {
      await desk.hold.get('sending')?.wait;
      const o = desk.outcome;
      desk.outcome = null;
      return o ? { ...o, sent: args.ids.slice(0, o.sent) } : { sent: args.ids, text_sent: true, error: null };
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
  const dropped = async (files, errors = []) => { Object.assign(desk, { next: files, errors }); await tell({ dropped: true, ...(await middle('#msgs')) }); };

  // A chat that takes none.
  await open('Jonas');
  check(!(await page.locator('#attach').isVisible()), 'where a chat takes no files there is no button for them');
  await page.keyboard.press('Meta+o');
  await tell({ over: true, ...(await middle('#msgs')) });
  check((await page.locator('#drop').innerText()) === 'This chat takes no files' && !desk.asked.length, 'and dragging one there says so');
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
  await tell({ dropped: true, ...(await middle('#chats .row')) });
  check(asked('attach').length === before && !(await page.locator('#drop').count()), 'and what is let go there goes nowhere');
  const film = hold('Boat.MOV');
  await dropped([['Boat.MOV', 38_000_000, 'video', 'Boat.mp4'], ['Beach.jpg', 1_900_000, 'picture']], ['“Trip” is a folder. Compress it first, then send that file.']);
  check(await settled('IMG_1.jpg,Boat.MOV …,Beach.jpg,Offer.pdf') && asked('attach').at(-1).from === 'drop', 'several at once join those that are there');
  check((await wrong()).includes('“Trip” is a folder') && (await page.locator('#unsent').getAttribute('role')) === 'alert', 'what can’t be sent says why, and the others stay');
  await page.evaluate((id) => window.__heard['getting-ready']({ payload: { id, percent: 42 } }), [...desk.here.values()].find((f) => f.name === 'Boat.MOV').id);
  check((await page.locator('#files .video .how').innerText()) === '42 %', 'a long video says how far it is');
  await page.screenshot({ path: join(out, 'f3-files.png') });
  await page.locator('#unsent .act').click();
  check(!(await page.locator('#unsent').count()), 'the reason can be put away');
  await page.getByLabel('Remove Beach.jpg').click();
  check(await settled('IMG_1.jpg,Boat.MOV …,Offer.pdf') && desk.asked.at(-1).cmd === 'detach', 'each can be taken away');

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
  never();
  await page.waitForFunction(() => !document.getElementById('reply').disabled);
  check(asked('send_files').length === 2, 'unless you take it away: then nothing goes');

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
