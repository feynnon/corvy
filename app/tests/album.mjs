// The part of ui-smoke.mjs about pictures that were shared together: a stand-in
// for their files and what has to hold in the window.
import { forget, handedOver } from './outbox.mjs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';

// One has its first picture only at 0.08 s, as some from WhatsApp, the other begins with 0.7 s of black.
const [late, fade] = await Promise.all(['film-late.mp4', 'film-fade.mp4'].map((f) => readFile(new URL(f, import.meta.url))));
const stills = new Map(); // a video's message → its first picture, as the window gave it to the app
const SKIES = [['#f6d7b0', '#e58f6b', '#6d4a63', '#3b2b45'], ['#bfe0f2', '#7fb4d6', '#4b7a68', '#2f5247'], ['#efe3f6', '#b9a3d8', '#6a5a94', '#40386a'], ['#ffe9c2', '#f3bd6b', '#a3643c', '#5b3a2a'], ['#cfeee0', '#86c8ad', '#3f7f77', '#24504f']];
const wanted = []; // the files the window asked for
let held = null; // while set, pictures wait for it

// A made-up view with a number in it; every third one stands upright.
function view(n) {
  const [top, low, far, near] = SKIES[n % SKIES.length], [w, h] = n % 3 ? [1600, 1200] : [1200, 1600];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="${top}"/><stop offset="1" stop-color="${low}"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#g)"/><circle cx="${w * (0.25 + (n % 4) * 0.17)}" cy="${h * 0.32}" r="90" fill="#fff" opacity=".8"/><path d="M0 ${h * 0.62}Q${w * 0.25} ${h * 0.42} ${w * 0.5} ${h * 0.6}T${w} ${h * 0.55}V${h}H0z" fill="${far}"/><path d="M0 ${h * 0.8}Q${w * 0.35} ${h * 0.62} ${w * 0.66} ${h * 0.78}T${w} ${h * 0.74}V${h}H0z" fill="${near}"/></svg>`;
}

export function keeping(cmd, { messageId, picture, ms }) {
  if (cmd !== 'keep_still') return undefined;
  stills.set(messageId, { jpeg: Buffer.from(picture), ms });
  return null;
}

/** Answers for `media://localhost/<id>`: $s7 is a view, $z80x60 a picture of that size, $v7 a video, $v7fade one that begins black, $v7cut one that says what it is and then ends, the ones with "gone" are missing; `link/<id>` the same for the page a link leads to. */
export async function shared(id, req, res) {
  const [, w, h] = /^(?:link\/)?\$z(\d+)x(\d+)/.exec(id) || [];
  if (w) {
    await held;
    res.setHeader('content-type', 'image/svg+xml');
    res.end(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="100%" height="100%" fill="#fff"/><circle cx="50%" cy="50%" r="30" fill="#c33"/></svg>`);
    return true;
  }
  const [, kind, n, how = ''] = /^(?:still\/|link\/)?\$(s|v)(\d+)(gone|fade|cut)?$/.exec(id) || [];
  if (!kind) return false;
  wanted.push(id);
  if (id.startsWith('still/')) {
    const { jpeg } = stills.get(id.slice('still/'.length)) || {};
    if (!jpeg) res.statusCode = 404; else res.setHeader('content-type', 'image/jpeg');
    res.end(jpeg);
    return true;
  }
  const film = how === 'fade' ? fade : how === 'cut' ? late.subarray(0, late.indexOf('mdat') + 40) : late;
  if (how === 'gone') { res.statusCode = 404; res.end(); return true; }
  if (kind === 's') {
    await held;
    res.setHeader('content-type', 'image/svg+xml');
    res.end(view(Number(n)));
    return true;
  }
  const [from, to] = (req.headers.range || 'bytes=0-').slice(6).split('-').map((x) => (x ? Number(x) : film.length - 1));
  res.writeHead(206, { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-range': `bytes ${from}-${to}/${film.length}` });
  res.end(film.subarray(from, to + 1));
  return true;
}

// The same picture with a third of its sides.
const smaller = async (page, jpeg) => Buffer.from(await page.evaluate(async (all) => {
  const i = await createImageBitmap(new Blob([new Uint8Array(all)])), c = document.createElement('canvas');
  Object.assign(c, { width: i.width / 3, height: i.height / 3 }).getContext('2d').drawImage(i, 0, 0, c.width, c.height);
  return [...new Uint8Array(await (await new Promise((r) => c.toBlob(r, 'image/jpeg'))).arrayBuffer())];
}, [...jpeg]));

export async function sharing({ page, check, out, sent, answers, family, open }) {
  const start = new Date(Date.now() - 36e5).setMilliseconds(0);
  // As the app gives them: the time in seconds, and in milliseconds beside it.
  const at = (s, more) => ({ at: new Date(start + Math.floor(s) * 1000).toISOString(), ts: start + Math.round(s * 1000), ...more });
  const photo = (n, s, more) => ({ id: '$s' + n, from: 'Paula Weber', kind: 'image', attachment: { name: `IMG_${n}.jpg`, type: 'image/jpeg' }, ...at(s, more) });
  const video = (n, s, more) => ({ id: '$v' + n, from: 'Paula Weber', kind: 'video', attachment: { name: `VID_${n}.mp4`, type: 'video/mp4' }, ...at(s, more) });
  const text = (id, s, t, more) => ({ id, from: 'Paula Weber', text: t, ...at(s, more) });
  const some = (from, n, s, more) => Array.from({ length: n }, (_, i) => photo(from + i, s + i, more));
  let messages = [], older = [];
  answers.set(family.chat_id, ({ before }) => ({ chat: { ...family, unread: 0, members: ['Paula Weber', 'Ben Weber'] }, messages: before ? older : messages, more_before: !before && older.length > 0 }));
  // The chat as if it had just been opened with these messages.
  const show = async (...all) => {
    messages = all.flat();
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
  };
  // What stands in the chat: "4 of 7" for an album, the id of any other message.
  const chat = () => page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].map((b) => (b.matches('.album') ? `${b.querySelectorAll('.tile').length} of ${b.querySelector('.tile').ariaLabel.match(/of (\d+)/)[1]}` : b.id.slice(2))).join(', '));
  const tiles = page.locator('#msgs .tile');
  const boxes = () => tiles.evaluateAll((all) => { const g = all[0].closest('.tiles').getBoundingClientRect(); return `${Math.round(g.width)}×${Math.round(g.height)}: ` + all.map((t) => { const r = t.getBoundingClientRect(); return [r.left - g.left, r.top - g.top, r.width, r.height].map((x) => Math.round(x / g.width * 10)).join(' '); }).join(', '); });
  const shaped = (w, h, s, more) => ({ id: `$z${w}x${h}`, from: 'Paula Weber', kind: 'image', attachment: { name: 'IMG.jpg', type: 'image/jpeg', w, h }, ...at(s, more) });
  const loaded = () => page.waitForFunction(() => [...document.querySelectorAll('#msgs .tile img')].every((i) => i.naturalWidth));
  const about = async () => (await page.locator('.viewer .about').innerText()).replace(/\s+/g, ' ');
  const count = async () => /(\d+ of \d+)/.exec(await about())?.[1];
  const becomes = (n) => page.waitForFunction((n) => document.querySelector('.viewer .about').innerText.includes(n), n, { timeout: 3000 }).then(() => true, () => false);
  const shown = () => page.evaluate(() => { const [stage, on] = ['.stage', '.slide.on'].map((s) => document.querySelector('.viewer ' + s).getBoundingClientRect()); return Math.abs(stage.left - on.left) < 1; });
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const menu = () => page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts();
  await page.setViewportSize({ width: 1280, height: 800 });

  // --- the grid

  const upright = (n) => ({ attachment: { name: 'IMG.jpg', type: 'image/jpeg', w: n % 2 ? 1600 : 1200, h: n % 2 ? 1200 : 1600 } });
  await show(some(1, 2, 0));
  check((await chat()) === '2 of 2' && (await boxes()) === '420×210: 0 0 5 5, 5 0 5 5', 'two pictures shared together stand side by side');
  await show(some(1, 2, 0, upright(2)));
  check((await boxes()) === '420×273: 0 0 5 7, 5 0 5 7', 'two that are upright have more room above and below ' + (await boxes()));
  await show(some(1, 3, 0));
  check((await chat()) === '3 of 3' && (await boxes()) === '420×420: 0 0 10 6, 0 6 5 4, 5 6 5 4', 'of three the first is the large one, above the others ' + (await boxes()));
  await show(photo(1, 0, upright(2)), photo(2, 1), photo(3, 2));
  check((await boxes()) === '420×378: 0 0 6 9, 6 0 4 4, 6 5 4 4', 'or at their left if it is upright ' + (await boxes()));
  await show(some(1, 4, 0));
  check((await chat()) === '4 of 4' && (await boxes()) === '420×420: 0 0 5 5, 5 0 5 5, 0 5 5 5, 5 5 5 5' && !(await page.locator('.rest').count()), 'four are a square');
  held = new Promise((r) => { held = null; setTimeout(r, 400); });
  await show(some(1, 7, 0));
  const early = await page.locator('.album').boundingBox();
  await loaded();
  const late = await page.locator('.album').boundingBox();
  check(JSON.stringify(early) === JSON.stringify(late) && late.width === 420, 'the album has its size before its pictures are there');
  check((await chat()) === '4 of 7' && (await page.locator('.rest').innerText()) === '+3' && (await tiles.last().getAttribute('aria-label')) === 'Photo 4 of 7, and 3 more', 'of seven the last one says that there are three more');
  const edge = await page.evaluate(() => { const r = (s) => document.querySelector(s).getBoundingClientRect(), [b, g] = [r('.album'), r('.album .tiles')]; return [g.left - b.left, b.right - g.right].map(Math.round).join(); });
  check(edge === '0,0', 'it goes to the edges of its bubble ' + edge);
  await shot('12-album.png');
  const same = await page.evaluate(async () => { const was = [...document.querySelectorAll('.tile img')]; await refreshMessages(); const is = [...document.querySelectorAll('.tile img')]; return was[0].isConnected && was.every((i, k) => i === is[k]); });
  check(same, 'a new message leaves the pictures as they are, nothing flickers');
  await show(some(1, 5, 0, { from: 'me' }));
  check((await chat()) === '4 of 5' && (await page.locator('.msg.me.album').count()) === 1, 'your own pictures are one thing too');
  await page.setViewportSize({ width: 760, height: 480 });
  check(await page.evaluate(() => { const m = document.getElementById('msgs'), r = document.querySelector('.album').getBoundingClientRect(); return m.scrollWidth <= m.clientWidth && r.width <= m.clientWidth * 0.75; }), 'it fits the smallest window');
  await page.setViewportSize({ width: 1280, height: 800 });

  // --- what belongs together

  await show(photo(1, 0), photo(2, 9), photo(3, 30));
  check((await chat()) === '2 of 2, $s3', 'a picture half a minute later stands on its own');
  await show(photo(1, 0), photo(2, 1, { from: 'Ben Weber' }), photo(3, 2, { from: 'Ben Weber' }));
  check((await chat()) === '$s1, 2 of 2', 'and so does one from somebody else');
  await show(photo(1, 0), text('$t1', 1, 'Look!'), photo(2, 2), photo(3, 3));
  check((await chat()) === '$s1, $t1, 2 of 2', 'words in between part them');
  await show(photo(1, 0, { text: 'Look!' }), photo(2, 1), photo(3, 2, { text: 'And this' }), photo(4, 3));
  check((await chat()) === '2 of 2, 2 of 2' && (await page.locator('.album .words').allInnerTexts()).join() === 'Look!,And this', 'an album has one text, below it; a second text starts another');
  await show(photo(1, 0.123), photo(2, 0.123, { text: 'One' }), photo(3, 0.123, { text: 'Two' }), text('$t1', 0.123, 'Three'), photo(4, 1.5), photo(5, 2.5));
  check((await chat()) === '3 of 3, 2 of 2' && (await page.locator('.album .words').allInnerTexts()).join() === 'One,Two,Three', 'what came as one message stays together, with all its words, and alone');
  await show(photo(1, 0), photo(2, 0), text('$t1', 0, 'Look!'));
  check((await chat()) === '2 of 2, $t1', 'a text in the same second is another message: WhatsApp says no more than seconds');
  await show(photo(1, 0), { id: '$gone', from: 'Paula Weber', kind: 'image', deleted: true, ...at(1) }, photo(2, 2));
  check((await chat()) === '2 of 2' && (await page.locator('.album .att').innerText()) === 'Photo deleted', 'a deleted one is missing, and it says so');
  await show(photo(1, 0), { id: '$gone', from: 'Paula Weber', kind: 'image', deleted: true, ...at(1) });
  check((await chat()) === '$s1, $gone' && (await page.locator('[id="m-$gone"] .att').innerText()) === 'Message deleted', 'one that is left alone is no album');
  await show(photo(1, 0), { ...photo(2, 1), attachment: { name: 'plan.svg', type: 'image/svg+xml' } }, { ...photo(3, 2), kind: 'file' });
  check((await chat()) === '$s1, $s2, $s3', 'what the window can’t show, and a picture sent as a file, stay out of it');
  await page.evaluate(() => { state.newFrom = '$s3'; });
  await show(some(1, 4, 0));
  await page.evaluate(() => { state.newFrom = '$s3'; drawMessages(); });
  check((await chat()) === '2 of 2, 2 of 2' && (await page.locator('.new + .album').count()) === 1, 'the line "New" parts them too');
  await show([1, 2, 3].map((n) => photo(n, 0.5)));
  await page.evaluate(() => { state.newFrom = '$s2'; drawMessages(); });
  check((await chat()) === '3 of 3' && (await page.locator('.new + .album').count()) === 1, 'but not one message: there it stands above');
  // Read in parts: the oldest page ends in the middle of an album.
  older = [text('$t0', -60, 'Back from the sea'), ...some(1, 3, 0)];
  await show(some(4, 3, 3));
  check((await chat()) === '3 of 3', 'the part of an album that is loaded shows');
  await page.getByText('Older messages').click();
  await page.waitForFunction(() => document.querySelector('.rest'));
  check((await chat()) === '$t0, 4 of 6', 'with the older messages it is whole');
  older = [];

  // --- one of them

  const quoting = { id: '$s6', from: 'Paula Weber', text: 'Photo', kind: 'image' };
  await show(some(1, 6, 0), text('$t1', 60, 'Where is that?', { from: 'Ben Weber', reply_to: { ...quoting, id: '$s2' } }), text('$t2', 70, 'And that?', { from: 'Ben Weber', reply_to: quoting }));
  await loaded();
  await page.locator('[id="m-$t1"] .quote').click();
  check((await page.locator('.found').getAttribute('id')) === 'm-$s2', 'an answer to one picture leads to that picture');
  await shot('12-album-found.png');
  await page.locator('[id="m-$t2"] .quote').click();
  check((await page.locator('.found').count()) === 1 && (await page.locator('.found').getAttribute('id')) === 'm-$s4', 'to one that is behind the last: to the last');
  await tiles.nth(1).click({ button: 'right' });
  check((await menu()).join() === 'Reply,Forward all 6…,Forward this photo…,Copy picture,Save', 'a right click is about the picture below it');
  await page.keyboard.press('Meta+r');
  check((await page.locator('.quoted').getAttribute('id')) === 'm-$s2' && (await page.locator('#quoted').innerText()).includes('Photo'), 'answering one frames that one');
  await page.evaluate(() => drawMessages());
  check((await page.locator('.quoted').getAttribute('id')) === 'm-$s2', 'also when the chat is drawn again');
  await page.keyboard.press('Meta+ArrowDown');
  check((await page.locator('.quoted').getAttribute('id')) === 'm-$t1', '⌘↓ goes on below the album');
  await page.keyboard.press('Meta+ArrowUp');
  check((await page.locator('.quoted').getAttribute('id')) === 'm-$s1', 'and ⌘↑ takes it as one');
  await page.fill('#reply', 'Lovely');
  await page.keyboard.press('Enter');
  await handedOver(page);
  check(sent.at(-1).replyTo === '$s1', 'what is sent answers its first picture');
  await forget(page);

  // --- reactions

  await show(some(1, 4, 0), text('$t1', 60, 'Hm'));
  await page.evaluate(() => { state.messages[1].reactions = [{ emoji: '😂', from: 'me' }]; state.messages[3].reactions = [{ emoji: '👍', from: 'Ben Weber' }, { emoji: '😂', from: 'Paula Weber' }]; drawMessages(); });
  check((await page.locator('.album .reacts').innerText()).replace(/\s+/g, ' ') === '😂 👍 3', 'the reactions on all its pictures stand below the album');
  await page.locator('.album .reacts').click();
  check((await page.locator('.menu [role=menuitem]').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ')).join() === '😂 You, photo 2 Take back ⌫,👍 Ben Weber Photo 4,😂 Paula Weber Photo 4', 'and a click says who gave which to what');
  await shot('12-album-reactions.png');
  await page.locator('.menu [role=menuitem]', { hasText: 'Ben' }).click();
  check((await count()) === '4 of 4' && (await page.locator('.viewer .given').innerText()).replace(/\s+/g, '') === '👍😂', 'from there it goes to that picture');
  await page.keyboard.press('Escape');

  // --- large

  wanted.length = 0;
  await show(photo(20, -100), some(1, 7, 0), photo(21, 100), photo(22, 200));
  await loaded();
  check(![5, 6, 7].some((n) => wanted.includes('$s' + n)), 'only what shows is loaded');
  await tiles.nth(1).click();
  check((await count()) === '2 of 7' && (await about()).startsWith('Paula Weber'), 'a click shows the picture large, and which one of the album it is');
  await page.waitForFunction(() => document.querySelector('.viewer .on img')?.offsetWidth > 500);
  await shot('12-large.png');
  const there = () => page.evaluate(() => [...document.querySelectorAll('.viewer .slide')].map((s, i) => (s.querySelector('img') ? i + 1 : '')).join(''));
  check((await there()) === '123', 'of the others only its neighbours are loaded');
  await page.keyboard.press('ArrowRight');
  check((await count()) === '3 of 7' && (await shown()) && (await there()) === '1234', '→ goes on');
  await page.waitForTimeout(400);
  check((await there()) === '234', 'the one left behind goes a moment later');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  const first = await page.locator('.viewer [aria-label=Previous]').isDisabled();
  await page.keyboard.press('ArrowLeft');
  check((await count()) === '1 of 7' && first && (await shown()), '← goes back, and stops at the first');
  await page.locator('.viewer [aria-label=Next]').click();
  await page.locator('.viewer [aria-label=Next]').click();
  check((await count()) === '3 of 7' && (await shown()), 'the buttons do the same');
  await page.locator('.viewer [aria-label=Next]').focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowRight');
  check((await count()) === '5 of 7', 'and the keyboard stays with them');
  // Two fingers on the trackpad. All of it is on its way at once: with a gap of 300 ms, as on a
  // busy Mac, WebKit takes one push for two.
  await page.mouse.move(640, 400);
  const swipe = async (x, y = 0) => { await Promise.all(Array.from({ length: 10 }, () => page.mouse.wheel(x / 10, y / 10))); await page.waitForTimeout(900); };
  await swipe(900);
  check((await becomes('6 of 7')) && (await shown()), 'two fingers push it aside, one at a time ' + (await count()));
  await swipe(-900);
  check((await becomes('5 of 7')) && (await shown()), 'and back ' + (await count()));
  await page.locator('.viewer .on img').click({ position: { x: 300, y: 300 } });
  check((await page.locator('.viewer .on .room.near').count()) === 1, 'a click shows it in its own size');
  await page.mouse.move(600, 420);
  await page.waitForTimeout(1500); // for WebKit it is one push until then
  await swipe(200);
  check((await count()) === '5 of 7' && (await page.locator('.viewer .on .room').evaluate((r) => r.scrollLeft)) > 0, 'there two fingers move the picture');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  check((await page.locator('.viewer .room.near').count()) === 0, 'coming back it is whole again');
  await page.setViewportSize({ width: 900, height: 600 });
  await page.waitForTimeout(100);
  check((await count()) === '5 of 7' && (await shown()) && (await page.locator('.viewer .on img').evaluate((i) => i.offsetHeight <= i.parentElement.clientHeight)), 'another size of the window leaves it where it is');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.viewer .on img').click({ button: 'right' });
  check((await menu()).join() === 'Reply,Forward…,Copy picture,Save' && (await page.locator('.menu .emojis').isVisible()), 'a right click opens the menu of the message over it');
  await page.keyboard.press('ArrowRight');
  check((await count()) === '5 of 7', 'its keys are its own');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.menu').count()) && (await page.locator('.viewer').isVisible()), 'esc closes the menu first');
  await page.keyboard.press('Meta+r');
  check(!(await page.locator('.viewer').isVisible()) && (await page.locator('.quoted').getAttribute('id')) === 'm-$s4' && (await page.evaluate(() => quoted.get(here()).id + ' ' + document.activeElement.id)) === '$s5 reply', '⌘R answers the one that shows, also one that has no tile');
  await page.evaluate(() => drawMessages());
  await page.evaluate(() => { const { core } = window.__TAURI__, was = core.invoke; core.invoke = (cmd, args) => { if (cmd !== 'react') return was(cmd, args); window.given = args.messageId; core.invoke = was; return Promise.resolve([]); }; });
  await page.keyboard.press('Shift+Meta+e');
  await page.keyboard.press('1');
  check((await page.waitForFunction(() => window.given).then((h) => h.jsonValue())) === '$s5', 'and ⇧⌘E reacts to that one, not to the tile in front of it');
  await page.keyboard.press('Escape');
  await tiles.last().click();
  check((await count()) === '4 of 7', 'the last tile opens at its own picture');
  await page.keyboard.press('Escape');
  check(!(await page.locator('.viewer').isVisible()) && (await page.locator('.viewer .slide').count()) === 0, 'esc closes it');
  await page.locator('[id="m-$s21"] .enlarge').click();
  check((await count()) === '9 of 10', 'from a picture on its own it goes through all of the chat');
  await page.keyboard.press('Escape');

  // One that arrives when it is no longer wanted: the viewer went on, or is closed.
  const wrong = [], hears = (e) => wrong.push(String(e));
  page.on('pageerror', hears);
  for (const [first, how, leave] of [
    [31, 'went on', async () => { await page.keyboard.press('ArrowLeft'); await page.keyboard.press('ArrowLeft'); await page.waitForFunction(() => !window.late.isConnected); }],
    [41, 'was closed', () => page.keyboard.press('Escape')],
  ]) {
    await show(some(first, 7, 0));
    await loaded();
    let arrives;
    held = new Promise((r) => { arrives = r; });
    await tiles.last().click();
    const waits = await page.evaluate(() => {
      window.late = document.querySelectorAll('.viewer .slide')[4].querySelector('img'); // 5 of 7, beside the one that shows
      window.came = new Promise((r) => late.addEventListener('load', () => setTimeout(r, 0, true)));
      return !late.complete;
    });
    await leave();
    held = null;
    arrives();
    check(waits && (await page.evaluate(() => Promise.race([came, new Promise((r) => setTimeout(r, 3000, false))]))) && !wrong.length, `a picture that arrives after the viewer ${how} is left alone ${wrong}`);
    await page.keyboard.press('Escape');
  }
  await page.evaluate(() => document.querySelector('.viewer').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })));
  await page.waitForTimeout(50);
  check(!wrong.length, `so is a key that still reaches the closed one ${wrong}`);
  page.off('pageerror', hears);

  // --- videos, and what is missing

  await show(photo(1, 0), video(2, 1), { ...photo(3, 2), id: '$s3gone' }, text('$t1', 60, 'Hm'));
  await page.waitForFunction(() => document.querySelector('.tile canvas') && document.querySelector('.tile .how'));
  const cursor = (what) => what.evaluate((e) => getComputedStyle(e).cursor);
  check((await tiles.nth(1).getAttribute('aria-label')) === 'Video 2 of 3' && /^0:0\d$/.test(await tiles.nth(1).innerText()) && (await tiles.nth(1).locator('[data-kind=play]').count()) === 1, 'a video shows its first picture, a triangle and how long it is ' + (await tiles.nth(1).innerText()));
  // As it is seen: 0 is an empty one, up to 16 has one colour all over (contrast in album.js).
  const seen = () => page.evaluate(() => [...document.querySelectorAll('#msgs .film')].map((f) => { const p = f.querySelector('canvas, .still'); return p ? contrast(p) : 0; }));
  const painted = (all) => all.length > 0 && all.every((x) => x > 16);
  check(painted(await seen()), 'which is no empty one ' + (await seen()));
  check((await tiles.nth(2).locator('[data-kind=image]').count()) === 1, 'a picture that is missing leaves a sign');
  await shot('12-album-video.png');
  check((await cursor(tiles.nth(1))) === 'default' && (await cursor(tiles.nth(1).locator('.plays'))) === 'pointer' && (await cursor(tiles.first())) === 'zoom-in', 'over a video the pointer stays as it is, and is a hand only over the triangle; a picture has its magnifier');
  await tiles.nth(1).click({ position: { x: 6, y: 6 } });
  const plays = () => page.waitForFunction(() => { const v = document.querySelector('.viewer .on video'); return v && !v.paused && v.currentTime > 0; }, null, { timeout: 15000 }).then(() => true, () => false);
  check(await plays(), 'a click on a video plays it, wherever it is');
  await page.keyboard.press(' ');
  check(await page.locator('.viewer .on video').evaluate((v) => v.paused), 'the space bar stops it');
  await page.keyboard.press(' ');
  await page.keyboard.press('ArrowLeft');
  check((await count()) === '1 of 3' && (await page.locator('.viewer video').evaluate((v) => v.paused)), 'going on stops it too');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.waitForFunction(() => document.querySelector('.viewer .on .att'));
  check((await page.locator('.viewer .on').innerText()) === 'This picture can’t be shown.' && (await count()) === '3 of 3', 'one that is missing says so');
  await page.keyboard.press('Escape');
  await tiles.nth(1).focus();
  await page.keyboard.press('Enter');
  check(await plays(), 'so does ↩');
  await page.keyboard.press('Escape');

  // A video on its own.
  wanted.length = 0;
  const words = (n, s) => Array.from({ length: n }, (_, i) => text(`$w${s}-${i}`, s + i, 'A few words'));
  await show(video(1, 0), text('$t1', 60, 'Hm'), words(40, 100), video(4, 200), { ...video(5, 300), id: '$v5gone' }, { ...video(6, 400), attachment: { name: 'old.avi', type: 'video/x-msvideo' } }, { ...video(7, 500, { text: 'Our first dive' }), from: 'me' });
  await page.waitForFunction(() => document.querySelectorAll('.enlarge canvas').length === 2 && document.querySelectorAll('.enlarge .film').length === 3);
  const lone = page.locator('[id="m-$v7"]');
  const looks = await lone.evaluate((b) => { const [m, c] = [b, b.querySelector('canvas')].map((e) => e.getBoundingClientRect()); return { edge: [c.left - m.left, c.top - m.top, m.right - c.right].map(Math.round).join(), high: c.height, shape: (c.width / c.height).toFixed(2), whole: (b.querySelector('canvas').width / b.querySelector('canvas').height).toFixed(2) }; });
  check(looks.edge === '0,0,0' && looks.high === 270 && looks.shape === looks.whole && /0:0\d/.test(await lone.innerText()) && (await lone.innerText()).includes('Our first dive'), 'a video on its own shows its first picture, whole, with a triangle and how long it is ' + JSON.stringify(looks));
  check((await page.locator('.file .name').allInnerTexts()).join() === 'VID_5.mp4,old.avi', 'one that can’t be played stays a file to save');
  check(!wanted.includes('$v1') && wanted.includes('$v7'), 'one that is far above is not read');
  await shot('12-video.png');
  await page.locator('[id="m-$v1"]').evaluate(() => { document.getElementById('msgs').scrollTop = 0; });
  await page.waitForFunction(() => document.querySelector('[id="m-$v1"] canvas'));
  check(wanted.includes('$v1'), 'until it comes into view');
  const kept = await page.evaluate(async () => {
    // One that is half above the edge gets its picture: what is below stays.
    looks.clear(); drawMessages(); state.fresh = false;
    const box = document.getElementById('msgs'), below = document.getElementById('m-$t1');
    box.scrollTop = 120;
    const was = below.getBoundingClientRect().top;
    for (let i = 0; i < 80 && !document.querySelector('[id="m-$v1"] canvas'); i++) await new Promise((r) => setTimeout(r, 50));
    return [was, below.getBoundingClientRect().top, document.querySelector('[id="m-$v1"]').offsetHeight].map(Math.round);
  });
  check(Math.abs(kept[0] - kept[1]) <= 1 && kept[2] > 0, 'what you read stays in its place when a video above it gets its picture ' + kept);
  await page.evaluate(() => { document.getElementById('msgs').scrollTop = 1e6; });
  const box = lone.locator('.enlarge');
  check((await cursor(box)) === 'default' && (await cursor(box.locator('.plays'))) === 'pointer', 'on its own it has the same pointer');
  await box.focus();
  await page.keyboard.press('Enter');
  check(await plays(), '↩ plays it');
  await page.keyboard.press('Escape');
  await box.click({ position: { x: 6, y: 6 } });
  check(await plays(), 'and a click, wherever it is');
  const video7 = page.locator('.viewer .on video');
  await video7.evaluate((v) => { v.pause(); v.currentTime = v.duration - 0.1; });
  check((await page.waitForFunction(() => { const v = document.querySelector('.viewer .on video'); return !v.seeking && v.currentTime > v.duration - 0.2; }).then(() => true, () => false)) && (await video7.evaluate((v) => v.controls && !v.muted)), 'with its sound, and it can be wound on');
  check((await count()) === '3 of 3' && (await page.locator('.viewer .on .words').innerText()) === 'Our first dive', 'from there it goes on to the others in the chat');
  await shot('12-video-large.png');
  await page.keyboard.press('Escape');

  // What is said about a picture goes on below it: the bubble is as wide as the picture.
  const said = 'That is what I would like to try tomorrow, as a greeting for the new year to send to everybody';
  await show(photo(3, 0, { text: said }), photo(1, 60, { text: said }), photo(6, 120, { text: 'Look' }), photo(9, 180, { text: said, picture_text: 'On a sign' }));
  await page.waitForFunction(() => [...document.querySelectorAll('#msgs .pic')].filter((i) => i.naturalWidth).length === 4);
  const beside = await page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].map((b) => [b, b.querySelector('.pic')].map((e) => e.getBoundingClientRect().width)).map(([b, p]) => Math.round(b - p)).join());
  check(beside === '0,0,0,0', 'words below a picture make its bubble no wider than the picture ' + beside);
  await shot('12-words-below.png');
  // A link in them too: a long one breaks where the picture ends, and with an album it is one as well.
  const far = 'https://example.org/' + 'greetings-for-the-new-year/'.repeat(4);
  await show(shaped(300, 240, 0, { text: 'From ' + far }), some(60, 3, 600), photo(63, 603, { text: 'All of them: ' + far }));
  const linked = await page.evaluate(() => [...document.querySelectorAll('#msgs .msg.pictured')].map((b) => { const r = b.getBoundingClientRect(), a = b.querySelector('.words a'), l = a?.getBoundingClientRect(); return [Math.round(r.width - b.querySelector('.enlarge, .tiles').getBoundingClientRect().width), !!a && l.left >= r.left && l.right <= r.right, a?.dataset.opens].join(' '); }).join());
  check(linked === `0 true ${far},0 true ${far}`, 'a long link below a picture or an album makes it no wider and can be clicked ' + linked);
  await shot('12-links-below.png');

  // --- the room a picture has

  // From its size in the index, before it is there; and no place in the chat moves when it comes.
  const SIZES = { '1600x1200': '480×360', '1200x1600': '375×500', '1170x2532': '231×500', '4000x400': '480×96', '1000x5000': '200×500', '300x240': '300×240', '170x90': '200×96', '80x60': '200×96' };
  const rooms = () => page.evaluate(() => [...document.querySelectorAll('#msgs .msg.pictured')].map((b) => { const r = b.querySelector('.enlarge, .tiles').getBoundingClientRect(); return [r.width, r.height].map(Math.round).join('×'); }).join());
  const places = () => page.evaluate(() => JSON.stringify([...document.querySelectorAll('#msgs .msg')].map((b) => { const r = b.getBoundingClientRect(); return [r.top, r.width, r.height].map(Math.round); })));
  const allHere = () => page.waitForFunction(() => [...document.querySelectorAll('#msgs :is(.enlarge, .tile) img')].every((i) => i.naturalWidth));
  const letGo = () => { let arrives; held = new Promise((r) => { arrives = () => { held = null; r(); }; }); return arrives; };
  let arrive = letGo();
  await show(Object.keys(SIZES).map((k, i) => shaped(...k.split('x').map(Number), i * 60)), text('$t1', 900, 'Hm'));
  const before1 = [await rooms(), await places()];
  arrive();
  await allHere();
  check(before1[0] === Object.values(SIZES).join() && before1[0] === (await rooms()) && before1[1] === (await places()), 'a picture is as large as it is, up to 480 × 500, and has that room before it is there ' + before1[0]);
  const fits = await page.evaluate(() => [...document.querySelectorAll('#msgs .pic')].map((i) => getComputedStyle(i).objectFit).join());
  check(fits === 'cover,cover,cover,cover,cover,cover,cover,none', 'a small one isn’t blown up ' + fits);
  // What lies on the smallest one: whatever the time says, each has its place.
  await show(shaped(160, 80, 0, { picture_text: 'On a sign', edited: true }), video(8, 600, { edited: true, attachment: { name: 'a.mp4', type: 'video/mp4', w: 128, h: 72, duration: 5_025_000 } }));
  const on = await page.evaluate(() => [...document.querySelectorAll('#msgs .alone')].map((b) => {
    b.querySelector(':scope > .meta').textContent = '10:45 PM, edited';
    const p = b.querySelector('.enlarge').getBoundingClientRect(), all = [...b.querySelectorAll(':scope > .meta, .how, .textsign')].map((e) => e.getBoundingClientRect());
    const apart = all.every((a, i) => all.slice(i + 1).every((c) => a.right < c.left || c.right < a.left || a.bottom < c.top || c.bottom < a.top));
    return [all.length, apart, all.every((a) => Math.min(a.left - p.left, a.top - p.top, p.right - a.right, p.bottom - a.bottom) >= 6 - 0.01)].join(' ');
  }).join());
  check(on === '2 true true,2 true true', 'the time, the length of a video and the sign for text lie on it side by side, 6 from the edges ' + on);
  const ground = await page.evaluate(() => getComputedStyle(document.querySelector('.alone > .meta')).backgroundColor + getComputedStyle(document.querySelector('.alone > .meta')).color);
  check(ground === 'rgba(0, 0, 0, 0.55)rgb(255, 255, 255)', 'the time is white on a dark ground, so it can be read on every picture ' + ground);
  // With words the time stands in their last line, below the picture.
  await show(shaped(1600, 1200, 0, { text: 'Hi' }), shaped(1200, 1600, 60), shaped(1170, 2532, 120, { text: said }));
  const line = await page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].map((b) => { const [p, t, w] = ['.enlarge', '.meta', '.words'].map((s) => b.querySelector(s)?.getBoundingClientRect()); return w ? `below ${w.top > p.bottom && t.bottom > w.bottom - 6 && t.top < w.bottom + 6}` : `on it ${t.bottom < p.bottom}`; }).join());
  check(line === 'below true,on it true,below true', 'without words the time lies on the picture, else in their last line ' + line);
  await shot('12-words-and-time.png');
  // The index knows no size, or the one from before it was turned: it gets its own, and what you read stays.
  arrive = letGo();
  await show({ ...shaped(900, 1200, 0), attachment: { name: 'IMG.jpg', type: 'image/jpeg', w: 1200, h: 900 } }, { ...shaped(1600, 1201, 60), attachment: { name: 'IMG.jpg', type: 'image/jpeg' } }, text('$t1', 120, 'Hm'), words(40, 200));
  const turned = [await rooms()], below1 = () => page.evaluate(() => Math.round(document.getElementById('m-$t1').getBoundingClientRect().top));
  await page.evaluate(() => { state.stick = state.fresh = false; const box = document.getElementById('msgs'); box.scrollTop = document.getElementById('m-$t1').offsetTop - box.offsetTop - 20; });
  turned.push(await below1());
  arrive();
  await allHere();
  await page.waitForTimeout(50);
  turned.push(await rooms(), await below1());
  check(turned[0] === '480×360,240×180' && turned[2] === '375×500,480×360' && Math.abs(turned[1] - turned[3]) <= 1, 'one whose size nobody knew gets its own, and what you read stays in its place ' + turned.join(' '));
  // Older ones above what you read.
  older = [words(3, -900), shaped(1500, 1100, -600), shaped(1100, 2532, -500, { text: said }), some(51, 5, -400)].flat();
  arrive = letGo();
  await show(words(40, 0));
  await page.evaluate(() => { state.stick = state.fresh = false; document.getElementById('msgs').scrollTop = 0; });
  const mark = () => page.evaluate(() => Math.round(document.getElementById('m-$w0-0').getBoundingClientRect().bottom));
  const was1 = await mark();
  await page.evaluate(() => loadOlder());
  const then = await mark();
  arrive();
  await allHere();
  check(Math.abs(was1 - then) <= 1 && then === (await mark()) && (await page.locator('.pictured').count()) === 3, 'older pictures come in above, and what you read stays, before and after they are there ' + [was1, then, await mark()]);
  older = [];
  // A low window: still whole. And one that can't be shown is a file like any other.
  await page.setViewportSize({ width: 760, height: 480 });
  await show(shaped(1200, 1600, 0), shaped(1600, 1200, 60), { ...photo(3, 120, { text: 'Look' }), id: '$s3gone' });
  const low = await page.evaluate(() => { const m = document.getElementById('msgs'); return [m.scrollWidth <= m.clientWidth, [...document.querySelectorAll('.enlarge')].map((e) => { const r = e.getBoundingClientRect(), b = e.closest('.msg').getBoundingClientRect(); return [r.height <= m.clientHeight, r.width === b.width, (r.width / r.height).toFixed(2)].join(' '); })].join(); });
  check(low === 'true,true true 0.75,true true 1.33', 'in the smallest window a picture is still seen as a whole ' + low);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.file').waitFor();
  const lost = await page.evaluate(() => { const b = document.querySelector('.msg:has(.file)'); return [b.matches('.pictured'), getComputedStyle(b).padding, b.textContent.includes('Look'), getComputedStyle(b.querySelector('.meta')).position].join(); });
  check(lost === 'false,8px 12px,true,static', 'one that can’t be shown has the bubble of any other file ' + lost);

  // The first picture isn't where one would look for it: only after 0.08 s, or black.
  const films = ['$v201', '$v202fade'], both = (more, ids = films) => ids.map((id, i) => ({ ...video(0, i * 100), id, ...more }));
  const drawn = () => page.waitForFunction((n) => [...document.querySelectorAll('#msgs .film')].filter((f) => f.querySelector('canvas') || f.querySelector('.still')?.naturalWidth).length === n, 2, { timeout: 5000 }).then(() => true, () => false);
  await show(both());
  check((await drawn()) && painted(await seen()), 'also one that begins a moment later, or with black, shows a picture ' + (await seen()));
  await shot('12-video-late.png');
  // Kept, it is there the next time without the video being read.
  await page.waitForFunction((n) => performance.now() > n, (await page.evaluate(() => performance.now())) + 300);
  const jpegs = films.map((id) => stills.get(id)), sizes = () => page.locator('#msgs .film').evaluateAll((all) => all.map((f) => [f.offsetWidth, f.offsetHeight].join('×')).join());
  const [size, attachment] = [await sizes(), { name: 'VID.mp4', type: 'video/mp4', still: true, duration: 1000, w: 640, h: 360 }];
  check(jpegs.every((s) => s?.jpeg.readUInt16BE() === 0xffd8 && s.ms >= 1000 && s.ms < 2000), 'the app gets it as a JPEG, and how long the video is ' + JSON.stringify(jpegs.map((s) => [s?.jpeg.length, s?.ms])));
  wanted.length = 0;
  await show(both({ attachment }));
  const early2 = await sizes();
  check((await drawn()) && painted(await seen()) && wanted.every((id) => id.startsWith('still/')) && (await page.locator('.film .how').allInnerTexts()).join() === '0:01,0:01', 'once it is kept, it is there without the video being read ' + JSON.stringify([await seen(), wanted]));
  check(early2 === size && (await sizes()) === size, 'as large as before, also while it loads ' + [size, early2, await sizes()]);
  await page.evaluate(() => drawMessages());
  check((await sizes()) === size, 'and when the chat is drawn again');
  // One from before pictures were this large is too small to be sharp now: it is made once more.
  stills.set('$v211', { ms: 1000, jpeg: await smaller(page, jpegs[0].jpeg) });
  wanted.length = 0;
  await show({ ...video(211, 0), attachment });
  for (let i = 0; i < 100 && stills.get('$v211').jpeg.length < jpegs[0].jpeg.length; i++) await page.waitForTimeout(50);
  check(wanted.includes('$v211') && stills.get('$v211').jpeg.length === jpegs[0].jpeg.length && (await sizes()) === size.split(',')[0], 'a small one from before is read once more, in the same room ' + [await sizes(), wanted]);
  // The video can't be read for it, or no picture comes: then the small one stays.
  const small = ['$v212gone', '$v213cut'];
  for (const id of small) stills.set(id, { ms: 1000, jpeg: await smaller(page, jpegs[0].jpeg) });
  wanted.length = 0;
  await show(both({ attachment }, small));
  for (let i = 0; i < 100 && !small.every((id) => wanted.includes(id)); i++) await page.waitForTimeout(50);
  await page.evaluate(() => lastRead);
  await page.evaluate(() => drawMessages());
  const stays = await page.evaluate(() => [...document.querySelectorAll('#msgs .msg')].map((b) => [b.matches('.pictured'), !!b.querySelector('.still')?.naturalWidth, !!b.querySelector('.blank, .file')].join(' ')).join());
  check(small.every((id) => wanted.includes(id)) && stays === 'true true false,true true false' && (await sizes()) === size, 'if that fails, it stays as it was ' + [stays, await sizes(), wanted]);
  await page.locator('.enlarge').first().click({ timeout: 3000 }).catch(() => {});
  await page.waitForFunction(() => document.querySelector('.viewer .on .att'), null, { timeout: 5000 }).catch(() => {});
  const why = await page.evaluate(() => document.querySelector('.viewer[open] .on')?.innerText);
  check(why === 'This video can’t be played here. Save it to open it in another app.', 'and a click still opens it, and says why it doesn’t play: ' + why);
  await page.keyboard.press('Escape');
  await show(both({ attachment }));
  const large = () => page.evaluate(() => { const v = document.querySelector('.viewer .on video'); return [v.offsetWidth, v.offsetHeight].join('×'); });
  const before = await page.evaluate(() => { document.querySelector('.enlarge').click(); const v = document.querySelector('.viewer .on video'); return [v.readyState, v.poster.endsWith('still%2F%24v201')].join(); }), sizeAtOnce = await large();
  check((await plays()) && before === '0,true' && sizeAtOnce === (await large()) && sizeAtOnce === '1256×707', 'large its picture is there in the same moment, before the video is, and as large ' + [before, sizeAtOnce, await large()]);
  await page.keyboard.press('Escape');
  await show(both({ attachment }, ['$v204', '$v205fade']));
  await page.waitForFunction(() => document.querySelectorAll('#msgs .film canvas').length === 2);
  check(painted(await seen()) && (await sizes()) === size, 'one that got lost is read again');
  // WebKit doesn't always say that there is one.
  await page.evaluate(() => { const p = HTMLVideoElement.prototype; window.was = p.requestVideoFrameCallback; p.requestVideoFrameCallback = () => 0; });
  await show(video(206, 0));
  await page.waitForFunction(() => document.querySelector('.film canvas'));
  await page.evaluate(() => { HTMLVideoElement.prototype.requestVideoFrameCallback = window.was; });
  check(painted(await seen()), 'then the window looks for itself');
  // No picture comes at all: it is black like a screen that is off, and can be clicked.
  await show({ ...video(0, 0), id: '$v207cut' });
  await page.waitForFunction(() => document.querySelector('.film.blank .how'));
  check((await page.locator('.film').evaluate((f) => [getComputedStyle(f).backgroundColor, f.offsetWidth, f.offsetHeight].join(' '))) === 'rgb(0, 0, 0) 240 180' && (await page.locator('.film [data-kind=play]').isVisible()), 'a video without a picture still looks like a video');
  await shot('12-video-blank.png');
  await page.locator('.enlarge').click();
  check(await page.locator('.viewer .on video').isVisible(), 'and a click opens it');
  await page.keyboard.press('Escape');

  // An album that answers something: WhatsApp's bridge says that in a notice before it.
  await show(text('$t1', -90, 'How was the sea?', { from: 'me' }), { id: '$n1', from: 'Paula Weber', kind: 'notice', text: 'Sent an album with 2 images and 1 video:', reply_to: { id: '$t1', from: 'me', text: 'How was the sea?' }, ...at(0) }, photo(1, 0), photo(2, 1), video(3, 2));
  check((await chat()) === '$t1, 3 of 3' && (await page.locator('.album .quote').innerText()) === 'You: How was the sea?' && !(await page.locator('#msgs').innerText()).includes('Sent an album'), 'the bridge’s note before an album goes into it, with what it answers');
  await show([1, 2, 3].map((n) => photo(n, 0.4)).concat(text('$t9', 0.4, 'From Sunday')));
  await tiles.first().click();
  check((await page.locator('.viewer .on .words').innerText()) === 'From Sunday', 'large it says what was said about them');
  await shot('12-large-words.png');
  await page.keyboard.press('Escape');

  // Many: a chat full of pictures.
  await show(Array.from({ length: 80 }, (_, i) => photo(100 + i, i * 2)));
  const ms = await page.evaluate(() => { const t = performance.now(); drawMessages(); document.getElementById('msgs').offsetHeight; return performance.now() - t; });
  check((await chat()) === '4 of 80' && ms < 50, `80 pictures are drawn in ${Math.round(ms)} ms`);
  answers.delete(family.chat_id);
}
