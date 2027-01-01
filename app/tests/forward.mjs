// The part of ui-smoke.mjs about passing something on: out of a chat on WhatsApp into
// one on Signal and others. All made up; attach.rs has a stand-in in files.mjs.
import { join } from 'node:path';
import { keptIn } from './drafts.mjs';
import { askedFor, hold, passes } from './files.mjs';
import { forget, part, server, tell } from './outbox.mjs';

const FORWARDED = '↷ Forwarded message';

export async function forwarding({ page, check, out, sent, answers, chats, open }) {
  const family = chats[1], LEA = '!lea:x', JONAS = '!jonas:x', MIRA = '!mira:x', CLUB = '!club:x';
  const start = Date.now() - 36e5;
  let n = 0;
  const m = (id, more, from = 'Paula Weber') => ({ id, from, at: new Date(start + ++n * 60e3).toISOString(), ts: start + n * 60e3, ...more });
  const photo = (i, more) => m('$s' + i, { kind: 'image', attachment: { name: `IMG_${i}.jpg`, type: 'image/jpeg', size: 240_000, w: 1600, h: 1200 }, ...more });
const quiet = (chat_id, title, network, kind, ago, last_message) => ({ chat_id, title, network, workspace: 'private', kind, unread: 0, files: true, last_activity: new Date(start - ago).toISOString(), last_message });
  chats.push(quiet(CLUB, 'Book club', 'whatsapp', 'group', 8e8, { from: 'Tom Berger', text: 'Chapter 4' }), { ...quiet(MIRA, 'Mira Sömmer', 'signal', 'direct', 9e8, { from: 'me', text: 'Bye' }), state: 'settled', settled_itself: true });
  let messages = [], network = family.network;
  answers.set(family.chat_id, () => ({ chat: { ...family, network, unread: 0, members: ['Paula Weber', 'Ben Weber'] }, messages: [...messages, ...(server.there.get(family.chat_id) || [])], more_before: false }));
  const show = async (...all) => {
    messages = all.flat();
    for (const x of messages) if (x.attachment) passes.files.set(x.id, [x.attachment.name || 'Picture.jpg', x.attachment.size || 0, x.kind === 'video' ? 'video' : x.kind === 'audio' ? 'sound' : x.kind === 'file' ? 'file' : 'picture']);
    await open('Lea');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
  };
  const plain = (t) => t.replace(/\s+/g, ' ').trim();
  const comes = async (is) => { for (let i = 0; i < 300 && !(await is()); i++) await page.waitForTimeout(10); return !!(await is()); };
  const box = page.locator('dialog.forward');
  const names = () => box.locator('.goal .name').allInnerTexts().then((all) => all.map(plain).join());
  const on = () => box.locator('.goal.on .name').innerText().then(plain, () => '');
  const head = () => box.locator('.what').innerText().then(plain);
  const line = async (id, name) => { await page.locator(`#m-\\${id}`).click({ button: 'right' }); return page.getByRole('menuitem', { name }); };
  const files = () => page.evaluate(() => [...document.querySelectorAll('#files [data-id]')].map((e) => (e.title || e.dataset.hint).split('\n')[0]).join());
  const ready = () => page.waitForFunction(() => [...attached.values()].flat().every((f) => f.ready) && !coming.size);
  const shot = (name) => page.screenshot({ path: join(out, name) });
  const active = () => page.evaluate(() => document.activeElement.id || document.activeElement.localName);

  await forget(page);
  await page.evaluate(() => refresh());

  // --- with the button beside it ---
  await show(m('$w1', { text: 'Who has a boat?' }), photo(1, { text: 'The boat <b>at</b> the lake' }), m('$w1b', { text: 'Mine is free' }, 'me'));
  await page.waitForFunction(() => document.querySelector('#m-\\$s1 img')?.naturalWidth);
  // Which buttons are in sight beside a message under the pointer, from the left; whether nothing cuts them off.
  const beside = async (id) => {
    await page.locator(`#m-\\${id}`).hover();
    await page.waitForTimeout(150);
    return page.evaluate((id) => {
      const all = [...document.getElementById('m-' + id).closest('.msg').querySelectorAll('.react, .answer, .pass, .etc')].filter((b) => getComputedStyle(b).opacity === '1').map((b) => [b.className, b.firstChild.getBoundingClientRect()]).sort((a, b) => a[1].x - b[1].x);
      const pane = document.getElementById('msgs').getBoundingClientRect(), [first, last] = [all[0]?.[1], all.at(-1)?.[1]];
      const reached = all.every(([name, r]) => document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('.' + name));
      return [all.map(([name]) => name).join(), all.slice(1).every(([, r], i) => r.x - all[i][1].x === 32 && r.y === first.y), !!first && reached && first.left >= pane.left && last.right <= pane.right].join(' ');
    }, id);
  };
  check(await beside('$s1') === 'react,answer,pass,etc true true' && await beside('$w1b') === 'etc,pass,answer,react true true', 'beside a message there are a smiley, Reply, Forward and the rest, beside yours the other way round');
  await page.setViewportSize({ width: 760, height: 600 });
  const long = 'A long message that is as wide as it can be, so that there is as little room beside it as there ever is.';
  await show(m('$w1', { text: long }), photo(1, { text: 'The boat <b>at</b> the lake' }), m('$w1b', { text: long }, 'me'));
  const narrow = [await beside('$w1'), await beside('$s1'), await beside('$w1b')].join('|');
  check(narrow === 'react,answer,pass,etc true true|react,answer,pass,etc true true|etc,pass,answer,react true true', 'also in the smallest window: ' + narrow);
  await shot('p0-narrow.png');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('#m-\\$s1').hover();
  await page.locator('#m-\\$s1 .pass').hover();
  await page.waitForFunction(() => document.querySelector('#hint:popover-open'));
  check(plain(await page.locator('#hint').innerText()).replace(' ⌘L', '⌘L') === 'Forward this message⌘L', 'it says what it does, and its key: ' + plain(await page.locator('#hint').innerText()));
  await shot('p0-button.png');
  await page.locator('#m-\\$s1 .pass').click();
  check(await box.isVisible() && (await head()).startsWith('Photo 240 KB') && !(await page.locator('.quoted').count()), 'and asks where that picture is to go');
  await page.keyboard.press('Escape');
  check(await active() === 'reply', 'without it you go on writing where you were: ' + await active());
  await page.locator('#m-\\$w1b').hover();
  await page.locator('#m-\\$w1b .pass').click();
  check(await head() === long, 'words go from there, too');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$s1').hover();
  await page.locator('#m-\\$w1').hover();
  check((await page.locator('#msgs .pass').count()) === 1 && (await page.locator('#m-\\$w1 .pass').count()) === 1, 'there is only one such button, on the message under the pointer');
  await page.evaluate(() => { for (const b of document.querySelectorAll('#msgs .msg')) b.remove(); return refreshMessages(); });
  await page.waitForSelector('#m-\\$w1');
  await page.mouse.move(...await page.locator('#m-\\$w1').boundingBox().then((b) => [b.x + 21, b.y + 11]));
  check((await page.locator('#m-\\$w1 .pass').count()) === 1, 'also after the chat was drawn again under it');

  // --- the rest, without a right click ---
  const offers = async () => (await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts()).join();
  const etc = (id) => page.locator(`#m-\\${id} .etc`);
  await show(m('$w1', { text: 'Who has a boat?' }), photo(1, { text: 'The boat <b>at</b> the lake' }), m('$w1b', { text: 'I do.' }, 'me'));
  await page.waitForFunction(() => document.querySelector('#m-\\$s1 img')?.naturalWidth);
  for (const id of ['$w1', '$s1', '$w1b']) {
    await line(id, 'Reply');
    const right = await offers();
    await page.keyboard.press('Escape');
    await page.locator(`#m-\\${id}`).hover();
    await etc(id).click();
    const [b, box] = [await etc(id).locator('.act').boundingBox(), await page.locator('.menu').boundingBox()];
    const edge = id === '$w1b' ? b.x + b.width - box.x - box.width : b.x - box.x;
    check(right.startsWith('Reply,Forward…,Copy text') && await offers() === right && (Math.abs(edge) <= 1 || box.x + box.width === 1272) && box.y >= b.y + b.height, `“…” has the menu of a right click, below it: ${right}, ${edge}`);
    if (id === '$s1') await shot('p0-more.png');
    await page.getByRole('menuitem', { name: 'Copy text' }).hover();
    await page.locator('#m-\\$w1').evaluate((b) => b.dispatchEvent(new PointerEvent('pointermove', { bubbles: true }))); // on the way to the menu, over another message
    check((await etc(id).getAttribute('aria-expanded')) === 'true' && (await etc(id).evaluate((b) => getComputedStyle(b).opacity)) === '1', 'it stays as long as that is open');
    await page.locator(`#m-\\${id}`).hover({ position: { x: 4, y: 12 }, force: true });
    await etc(id).click();
    check(!(await page.locator('.menu').count()), 'and a second click closes it');
  }

  // --- from the menu ---
  await show(m('$w1', { text: 'Who has a boat?' }), photo(1, { text: 'The boat <b>at</b> the lake' }));
  await page.waitForFunction(() => document.querySelector('#m-\\$s1 img')?.naturalWidth);
  await (await line('$s1', 'Forward…')).waitFor();
  check(plain(await page.getByRole('menuitem', { name: 'Forward…' }).innerText()) === 'Forward… ⌘L', 'the menu of a message forwards it, and shows the key');
  await shot('p1-menu.png');
  await page.getByRole('menuitem', { name: 'Forward…' }).click();
  check(await box.isVisible() && (await active()) !== 'reply' && await names() === 'Jonas Weber,Lea Krause,Book club,Mira Sömmer,🏡 Family & friends' && await on() === 'Jonas Weber', 'every chat is there, the last ones first, the open one at the end: ' + await names());
  check(await head() === 'Photo 240 KB With its words: “The boat <b>at</b> the lake”' && !(await box.locator('input[type=checkbox]').isChecked()), 'it says what goes; what was written with it only if you want it to');
  check(!(await box.innerText()).includes('Paula'), 'and not who sent it');
  await shot('p2-chats.png');
  await page.keyboard.type('som');
  check(await names() === 'Mira Sömmer' && await on() === 'Mira Sömmer', 'typing searches, also without the dots');
  await box.locator('input[type=text]').fill('signal');
  check(await names() === 'Lea Krause,Mira Sömmer', 'the network’s name finds its chats');
  await box.locator('input[type=text]').fill('nobody');
  check((await box.locator('.empty').innerText()) === 'No chat has that name.', 'and if there is none, it says so');
  await page.keyboard.press('Enter');
  check(await box.isVisible(), 'then ↩ does nothing');
  await box.locator('input[type=text]').fill('');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  check(await on() === 'Lea Krause' && (await box.locator('input[type=text]').getAttribute('aria-activedescendant')) === 'goal-!lea:x', '↓ and ↑ go through them');

  // --- to one: from WhatsApp to Signal ---
  const before = sent.length;
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause' && document.querySelector('#files .tile'));
  await ready();
  check(await files() === 'IMG_1.jpg' && await active() === 'reply' && sent.length === before && JSON.stringify(askedFor('pass_on').at(-1)) === JSON.stringify({ cmd: 'pass_on', chatId: LEA, messageIds: ['$s1'] }), '↩ opens that chat with the picture in its field; nothing is sent');
  check((await page.inputValue('#reply')) === '' && await page.evaluate(() => document.querySelector('#files .tile img').naturalWidth > 0), 'without its words, and with the picture to see');
  await shot('p3-field.png');
  await page.keyboard.type('Look at this');
  await page.keyboard.press('Enter');
  check(await comes(() => sent.length === before + 1) && sent.at(-1).chatId === LEA && sent.at(-1).text === 'Look at this' && sent.at(-1).file.name === 'IMG_1.jpg', '↩ again sends it with what you wrote');
  check(!JSON.stringify(sent.at(-1)).match(/Paula|Family|orward|\$s1/), 'nothing says where it is from');

  // With its words, below what was written there already.
  await page.fill('#reply', 'From the weekend');
  await open('Family');
  await (await line('$s1', 'Forward…')).click();
  await box.locator('label').click();
  check(await box.locator('input[type=checkbox]').isChecked() && (await active()) !== 'reply' && await page.evaluate(() => document.activeElement.placeholder) === 'Forward to…', 'its words go along if you say so, and you go on searching');
  await page.keyboard.type('lea');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause' && document.querySelector('#files .tile'));
  check((await page.inputValue('#reply')) === 'From the weekend\nThe boat <b>at</b> the lake', 'they stand below what you had begun to write');
  await page.fill('#reply', '');
  await page.getByLabel('Remove IMG_1.jpg').click();
  check(await files() === '', 'and the picture can be taken out again');

  // ↩ twice, faster than Corvy: the second one is for the new chat or for nobody.
  await open('Family');
  await page.fill('#reply', 'Not for Lea');
  let come;
  const slow = new Promise((r) => { come = r; });
  answers.set(LEA, async () => { await slow; return undefined; });
  const posts = server.posts.length;
  await page.keyboard.press('Meta+l');
  await page.keyboard.type('lea');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(100);
  check(server.posts.length === posts && await page.evaluate(() => drafts.get('!fam:x')) === 'Not for Lea', '↩ pressed once too often doesn’t send what stands in the chat before');
  answers.delete(LEA);
  come();
  await open('Lea');
  await ready();
  await page.getByLabel('Remove IMG_1.jpg').click();
  await open('Family');
  await page.fill('#reply', '');

  // --- words, a file, a voice message, a contact, a place, a sticker ---
  const at = (kind, name, type, more) => ({ kind, attachment: { name, type, size: 48_000, ...more } });
  await show(m('$f1', at('file', 'Plan <1>.pdf', 'application/pdf')), m('$f2', { ...at('audio', 'Voice message.ogg', 'audio/ogg; codecs=opus', { voice: true, duration: 14_000 }), text: 'I’ll bring the cake', transcript: 'done' }),
    m('$f3', { ...at('file', 'Jo.vcf', 'text/vcard', { words: 1 }), text: 'Jo Winter\n+1 202-555-0100\nThe plumber' }), m('$f4', { text: `${FORWARDED}\nMeet at 6\nat the pier` }),
    m('$f5', { text: 'x', place: { at: [48.1, 11.5], name: 'Lake Café', address: '1 Shore Road' } }), m('$s6', { kind: 'sticker', attachment: { name: '', type: 'image/webp', size: 9000 } }));
  const says = async (id) => { await (await line(id, 'Forward…')).click(); const h = await head(); await page.keyboard.press('Escape'); return h; };
  check(await says('$f1') === 'Plan <1>.pdf 48 KB' && await says('$f2') === 'Voice message 0:14, 48 KB' && await says('$f3') === 'Jo Winter 48 KB With its words: “The plumber”' && await says('$f4') === 'Meet at 6 at the pier' && await says('$f5') === 'Lake Café 1 Shore Road https://maps.google.com/?q=48.1,11.5' && await says('$s6') === 'Sticker Arrives as a picture, 9 KB',
    'a file, a voice message, a contact, words, a place and a sticker say what they are; what was said isn’t a caption');
  await page.locator('#reply').focus();
  await page.keyboard.press('Meta+l');
  await page.keyboard.press('Escape');
  check(await active() === 'reply', 'esc leads back to where you were');
  await (await line('$f4', 'Forward…')).click();
  await box.locator('.goal', { hasText: 'Jonas' }).locator('.main').click();
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Jonas Weber' && document.getElementById('reply').value);
  check((await page.inputValue('#reply')) === 'Meet at 6\nat the pier', 'words go into the field, without the line “Forwarded”');
  await page.fill('#reply', '');
  await open('Family');
  await (await line('$f2', 'Forward…')).click();
  await box.locator('.goal', { hasText: 'Lea' }).locator('.main').click();
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause' && document.querySelector('#files .line'));
  await ready();
  const had = sent.length;
  await page.waitForTimeout(400); // so long ↩ is still about the choice
  await page.keyboard.press('Enter');
  check(await comes(() => sent.length === had + 1) && sent.at(-1).file.looks === 'sound' && sent.at(-1).text === '', 'a voice message goes without a word');

  // Two bridges write above it who it was from when it had been forwarded already.
  const named = async (where, ...all) => {
    network = where;
    await show(...all.map((text, i) => (text.photo === undefined ? m('$h' + i, { text }) : photo('h' + i, { text: text.photo, ts: start + ++n * 60e3 }))));
    const got = [];
    for (let i = 0; i < all.length; i++) got.push(await says(all[i].photo === undefined ? '$h' + i : '$sh' + i));
    return got.join('|');
  };
  const [telegram, linkedin, whatsapp] = [
    await named('telegram', 'Forwarded message from Nadia Vogt\n\n> Meet at 6\n> > at the pier', 'In reply to Nadia Vogt\n\nForwarded message from Omar Lindt\n\n> Meet at 7', 'In reply to a story by Nadia Vogt\n\nLovely', { photo: 'Forwarded message from Nadia Vogt\n\n> ' }, { photo: 'Forwarded message from Nadia Vogt\n\n> The pier' }),
    await named('linkedin', '\n>Nadia Vogt:\nMeet at 6\nat the pier\n', 'Have a look\n>Nadia Vogt:\nMeet at 7\nSent by Nadia', '> quoted\nby hand'),
    await named('whatsapp', 'In reply to your question\n\nYes', 'Forwarded message from the club:\n\n> Hi'),
  ];
  check(telegram === 'Meet at 6 > at the pier|Meet at 7|Lovely|Photo 240 KB|Photo 240 KB With its words: “The pier”' && linkedin === 'Meet at 6 at the pier|Have a look Meet at 7|> quoted by hand',
    'who it was from before that, as Telegram’s and LinkedIn’s bridges have it above the words, stays here: ' + telegram + ' / ' + linkedin);
  check(whatsapp === 'In reply to your question Yes|Forwarded message from the club: > Hi', 'where no bridge writes that, it is what someone wrote: ' + whatsapp);
  network = 'linkedin';
  await show(m('$h9', { text: '\n>Nadia Vogt:\n\n' }));
  const nothing = await line('$h9', 'Forward…');
  check(plain(await nothing.innerText()) === 'Forward… Nothing in it' && await nothing.getAttribute('aria-disabled') === 'true', 'and if nothing else is there, nothing goes');
  await page.keyboard.press('Escape');
  network = family.network;

  // --- what can't go ---
  await show(m('$n1', { kind: 'image', missing: { why: 'phone' } }), m('$n2', { kind: 'image', attachment: { name: 'x.jpg', type: 'image/jpeg', once: true } }), m('$n3', { kind: 'sticker', attachment: { name: 'x.was', type: 'application/was' } }), m('$n4', { text: 'x', place: { at: [48.1, 11.5], live: true } }));
  const no = [];
  for (const id of ['$n1', '$n2', '$n3', '$n4']) {
    const row = await line(id, 'Forward…');
    no.push(`${plain(await row.innerText())} ${await row.getAttribute('aria-disabled')}`);
    await page.keyboard.press('Meta+l');
    await page.keyboard.press('Escape');
  }
  check(no.join('|') === 'Forward… Not on this Mac true|Forward… Only to be seen once true|Forward… Only works in WhatsApp true|Forward… Can’t leave its chat true' && !(await box.isVisible()), 'what can’t go on says why, in the menu: ' + no.join('|'));
  const without = [];
  for (const id of ['$n1', '$n2', '$n3', '$n4']) { await page.locator(`#m-\\${id}`).hover(); without.push(await page.locator('#msgs .answer').count(), await page.locator('#msgs .pass').count(), await page.locator('#msgs .etc').count()); }
  check(without.join() === '4,0,1,4,0,1,4,0,1,4,0,1', 'and has no button beside it for that, only the one for the rest: ' + without);
  await page.locator('#m-\\$n2').hover();
  await page.keyboard.press('Meta+l');
  check(plain(await page.locator('#notice').innerText()) === 'That was meant to be seen once, so it can’t be forwarded.' && !(await box.isVisible()), 'and with the key');
  await page.locator('#notice .act').click();

  // --- a chat that doesn't take it ---
  await show(m('$f7', at('file', 'Film.zip', 'application/zip', { size: 150_000_000 })));
  passes.refuses = { [LEA]: 'Takes up to 100 MB', [JONAS]: 'Takes no files' };
  await page.keyboard.press('Meta+l');
  check(await comes(async () => (await box.locator('.goal', { hasText: 'Lea' }).locator('.how').innerText()) === 'Takes up to 100 MB') && await on() === 'Book club', 'a chat that doesn’t take it says so before you choose, and ↩ leaves it out');
  await shot('p4-refused.png');
  await box.locator('.goal', { hasText: 'Lea' }).locator('.main').click({ force: true });
  check(await box.isVisible() && !(await box.locator('.goal', { hasText: 'Lea' }).locator('.tick').count()), 'a click on it does nothing');
  await page.keyboard.press('Escape');
  // It says so only once you have found it: ↩ is not for another one then.
  let says_so;
  const refuses = passes.refuses;
  passes.refuses = new Promise((r) => { says_so = () => r(refuses); });
  await page.keyboard.press('Meta+l');
  await page.keyboard.type('signal');
  check(await on() === 'Lea Krause', 'the first one that is found is on');
  says_so();
  await comes(() => box.locator('.goal .main[aria-disabled]').count());
  await page.keyboard.press('Enter');
  check(await on() === 'Lea Krause' && await box.isVisible(), 'and stays on if it can’t have it after all: ↩ takes no other');
  const r = await box.locator('input[type=text]').boundingBox();
  await page.mouse.click(r.x - 8, r.y + r.height + 3);
  check(await box.isVisible(), 'a click just beside the search changes nothing');
  await page.mouse.click(8, 300);
  check(!(await box.isVisible()), 'one beside the window closes it');
  passes.refuses = {};
  await page.locator('#m-\\$f7').hover();
  passes.no = 'That message was deleted.';
  await page.keyboard.press('Meta+l');
  await page.keyboard.press('Enter');
  check(await comes(async () => (await page.locator('#unsent > div').allInnerTexts()).join() === 'That message was deleted.' && await files() === ''), 'if it can’t be fetched after all, the field says why');
  await page.locator('#unsent .act').click();
  passes.no = null;

  // --- to several ---
  await show(m('$w2', { text: 'Sunday at ours?' }), photo(2, { text: 'Look' }));
  await open('Lea');
  await page.fill('#reply', 'A draft');
  await open('Family');
  await page.fill('#reply', 'Half a thought');
  await page.locator('#m-\\$s2').hover();
  await page.keyboard.press('Meta+l');
  await page.keyboard.type('jonas');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('lea');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('mira');
  await page.keyboard.press('Enter');
  check((await box.locator('.goal .tick[aria-checked=true]').count()) === 1 && plain(await box.locator('.foot').innerText()) === 'Jonas Weber, Lea Krause, Mira Sömmer Send to 3 chats ⌘↩' && (await box.locator('.btn.fill').count()) === 1, '⇧↩ chooses several; then ↩ does too, and the button says how many get it');
  await box.locator('input[type=text]').fill('');
  await shot('p5-several.png');
  await box.locator('.goal', { hasText: 'Jonas' }).locator('.tick').click();
  check(plain(await box.locator('.foot').innerText()) === 'Lea Krause, Mira Sömmer Send to 2 chats ⌘↩', 'a click takes one out again');
  const [was, now] = [sent.length, server.posts.length];
  let let_go;
  passes.slow = new Promise((r) => { let_go = r; });
  const film = hold('IMG_2.jpg');
  await page.keyboard.press('Meta+Enter');
  await page.keyboard.press('Meta+Enter');
  const list = () => page.evaluate(() => [...document.querySelectorAll('#chats .row')].map((r) => `${r.dataset.id} ${r.querySelector('.prev').textContent}`).slice(0, 2).sort().join());
  check(!(await box.isVisible()) && await list() === '!lea:x You: Photo,!mira:x You: Photo' && sent.length === was && (await page.locator('.toast').innerText()) === 'On its way to 2 chats' && !(await page.locator('.toast button').count()), 'the button sends it: the list shows it at once, before Corvy has the file: ' + await list());
  await open('Lea');
  check((await page.inputValue('#reply')) === 'A draft' && await files() === '' && (await page.locator('.msg.me').last().locator('img').count()) === 1, 'it stands in that chat already, and the draft there stays');
  let_go();
  passes.slow = null;
  const filled = (since) => server.posts.slice(since).filter((p) => p.instead).length;
  check(await comes(() => filled(now) === 2) && server.posts.slice(now, now + 2).every((p) => p.parts.length === 1 && p.parts[0].waits), 'Corvy knows at once that something goes, and then gets a message for each');
  check(await comes(() => keptIn(LEA) === 'A draft' && keptIn(family.chat_id) === 'Half a thought') && server.posts.length === now + 4, '⌘↩ pressed once too often sends nothing else, and what you had begun to write is still written down');
  film();
  check(await comes(() => page.evaluate(() => [...going.values()].flat().every((o) => o.event_id || o.failed))) && sent.slice(was).map((s) => `${s.chatId} ${s.file.name} ${s.text}`).sort().join() === '!lea:x IMG_2.jpg ,!mira:x IMG_2.jpg ', 'the same for both, without its words');
  await page.fill('#reply', '');

  // Taken back: before Corvy has the file, and while it is made ready. It goes with its words.
  const toLea = async () => {
    await open('Family');
    await (await line('$s2', 'Forward…')).click();
    await box.locator('label').click();
    await box.locator('.goal', { hasText: 'Lea' }).locator('.tick').click();
    await page.keyboard.press('Meta+Enter');
    await open('Lea');
  };
  const taken = async () => { await page.locator('.unsent').getByRole('button', { name: 'Cancel' }).last().click(); return comes(async () => !(await page.locator('.unsent').count())); };
  const field = () => page.inputValue('#reply');
  // Those in that chat, on their way or there: here, and for the server.
  const pictures = async () => [...(server.outs.get(LEA) || []), ...(server.there.get(LEA) || [])].filter((o) => o.file || o.attachment).length + ' ' + await page.evaluate((chat) => seenIn(chat).filter((o) => o.file && !o.event_id).length, LEA);
  for (const early of [true, false]) {
    const [posts, went, asks, there] = [server.posts.length, sent.length, server.taken.length, await pictures()];
    const ready = hold('IMG_2.jpg');
    let come;
    if (early) passes.slow = new Promise((r) => { come = r; });
    await toLea();
    await page.fill('#reply', 'Mine');
    if (early) {
      // The words wait as a message of their own here, and stay if only the picture is taken back.
      check(await taken() && await field() === 'Mine' && !(await page.locator('#notice .bad').count()), 'what is forwarded can be taken back before Corvy has the file');
      passes.slow = null;
      come();
      check(await comes(() => sent.length === went + 1) && sent.at(-1).text === 'Look' && !sent.at(-1).file && filled(posts) === 1, 'then only its words go');
    } else {
      check(await comes(() => filled(posts) === 1), 'or while it is made ready');
      const { id, text } = server.posts.at(-1).parts[0];
      check(await taken() && await field() === 'Look\nMine' && server.taken.length === asks + 1 && server.taken.at(-1) === id && text === 'Look', 'its words are in the field then, above what you had begun to write');
    }
    ready();
    await page.waitForTimeout(50);
    check(await pictures() === there, 'and the picture doesn’t go');
    await page.fill('#reply', '');
  }

  // The menu was open already when Corvy got the file, or when it parted the words from it.
  for (const [how, which] of [['gets', 0], ['gets', 1], ['parts', 0]]) {
    const [posts, there] = [server.posts.length, await pictures()], ready = hold('IMG_2.jpg');
    let come;
    if (how === 'gets') passes.slow = new Promise((r) => { come = r; });
    await toLea();
    await page.fill('#reply', 'Mine');
    const mine = page.locator('.msg.me').filter({ has: page.locator('.meta') }), n = how === 'gets' ? 2 : 1;
    if (how === 'parts') await comes(() => filled(posts) === 1);
    await mine.nth((await mine.count()) - n + which).click({ button: 'right' });
    if (how === 'gets') { passes.slow = null; come(); await comes(() => filled(posts) === 1); } else await part(LEA, server.posts.at(-1).parts[0].id);
    await page.waitForTimeout(50);
    await page.getByRole('menuitem', { name: 'Don’t send' }).click();
    const back = await comes(async () => await field() === 'Look\nMine');
    ready();
    await page.waitForTimeout(50);
    check(back && !(server.outs.get(LEA) || []).some((o) => !o.event_id) && await pictures() === there && !(await page.locator('#notice .bad').count()), `“Don’t send” in a menu that was open before Corvy ${how === 'gets' ? `got the file, of the ${which ? 'picture' : 'words'}` : 'parted the words from it'}, takes it back: ` + await field());
    await page.fill('#reply', '');
    await forget(page);
  }
  // The words have gone already, in a menu that is still about them.
  {
    const ready = hold('IMG_2.jpg'), posts = server.posts.length;
    let come;
    passes.slow = new Promise((r) => { come = r; });
    await toLea();
    await page.locator('.msg.me').nth(-2).click({ button: 'right' });
    passes.slow = null;
    come();
    await comes(() => filled(posts) === 1);
    const { id } = server.posts.at(-1).parts[0];
    await part(LEA, id);
    server.outs.set(LEA, server.outs.get(LEA).filter((o) => o.id === id));
    await tell(LEA);
    await page.getByRole('menuitem', { name: 'Don’t send' }).click();
    check(await comes(async () => (await page.locator('#notice').innerText()).startsWith('It has been sent already.')) && await field() === '' && server.outs.get(LEA).length === 1, 'words that have gone by then can’t be taken back, and it says so');
    await page.locator('#notice .act').click();
    ready();
    await forget(page);
  }
  // Corvy ends, or its window is loaded anew, before it has the file: that is said, and nothing is sent.
  {
    const [went, posts] = [sent.length, server.posts.length];
    let come;
    passes.slow = new Promise((r) => { come = r; });
    await open('Family');
    await (await line('$s2', 'Forward…')).click();
    await box.locator('label').click();
    for (const name of ['Lea', 'Mira']) await box.locator('.goal', { hasText: name }).locator('.tick').click();
    await page.keyboard.press('Meta+Enter');
    check(await comes(() => server.posts.length === posts + 2) && [LEA, MIRA].every((c) => server.outs.get(c).map((o) => `${o.waits} ${o.text}`).join() === 'true Look'), 'Corvy writes down at once that something is to go');
    await page.reload();
    await page.waitForSelector('.row');
    check(await comes(async () => plain(await page.locator('#notice').innerText()).startsWith('Lea Krause, Mira Sömmer: Nothing was sent. The files weren’t here yet.')) && sent.length === went && ![LEA, MIRA].some((c) => server.outs.get(c).length), 'if its window is loaded anew before it has the file, it says that nothing was sent, and where');
    await open('Lea');
    check(await field() === 'Look', 'and the words are in the field');
    await page.fill('#reply', '');
    await page.evaluate((chat) => drafts.delete(chat), MIRA);
    await page.locator('#notice .act').click();
    passes.slow = null;
    come();
  }

  // One of them doesn't get it after all.
  await open('Family');
  passes.no = 'That isn’t on this Mac, so it can’t be forwarded.';
  await page.locator('#m-\\$s2').hover();
  await page.keyboard.press('Meta+l');
  await box.locator('.goal', { hasText: 'Mira' }).locator('.main').hover();
  await box.locator('.goal', { hasText: 'Mira' }).locator('.tick').click();
  check(plain(await box.locator('.foot').innerText()) === 'Mira Sömmer Send to this chat ⌘↩', 'one can be chosen that way too');
  const waiting = await page.evaluate(() => goingIn('!mira:x').length);
  await box.locator('.btn.fill').click();
  await page.waitForFunction(() => document.querySelector('#notice .bad'));
  check(!(await page.locator('.toast').count()), 'if it doesn’t go, nothing says that it is on its way');
  check(plain(await page.locator('#notice').innerText()) === 'Mira Sömmer: Nothing was sent. That isn’t on this Mac, so it can’t be forwarded.' && (await page.evaluate(() => goingIn('!mira:x').length)) === waiting && !(server.outs.get(MIRA) || []).some((o) => o.waits), 'what fails says where and why, and leaves nothing');
  await page.locator('#notice .act').click();
  await page.locator('#m-\\$s2').hover();
  await page.keyboard.press('Meta+l');
  for (const name of ['Mira', 'Book']) { await box.locator('.goal', { hasText: name }).hover(); await box.locator('.goal', { hasText: name }).locator('.tick').click(); }
  await page.keyboard.press('Meta+Enter');
  check(await comes(async () => plain((await page.locator('#notice').innerText())) === 'Mira Sömmer, Book club: Nothing was sent. That isn’t on this Mac, so it can’t be forwarded.'), 'each of several that don’t get it is named, in the order you chose them');
  await page.locator('#notice .act').click();
  passes.no = null;

  // Only words, also into the open chat.
  await page.fill('#reply', '');
  const wrote = sent.length;
  await page.locator('#m-\\$w2').hover();
  await page.keyboard.press('Meta+l');
  for (const name of ['Lea', 'Family']) { await box.locator('.goal', { hasText: name }).hover(); await box.locator('.goal', { hasText: name }).locator('.tick').click(); }
  await page.keyboard.press('Meta+Enter');
  check((await page.locator('.msg.me').last().innerText()).includes('Sunday at ours?') && await comes(() => sent.length === wrote + 2) && sent.slice(-2).every((s) => s.text === 'Sunday at ours?' && !s.file), 'words go to several as well');

  // --- an album, and one picture of it ---
  await forget(page);
  const album = [21, 22, 23].map((i, k) => photo(i, k ? {} : { text: 'Our trip' })).map((x, k) => ({ ...x, ts: start + 40 * 60e3 + k * 1000, at: new Date(start + 40 * 60e3 + k * 1000).toISOString() }));
  await show(m('$w3', { text: 'Here they are' }), album);
  await page.locator('#m-\\$s22').click({ button: 'right' });
  const both = (await page.getByRole('menuitem', { name: /^Forward/ }).allInnerTexts()).map(plain).join('|');
  check(both === 'Forward all 3… ⌘L|Forward this photo…', 'in an album: all of it, or the picture under the pointer: ' + both);
  await page.getByRole('menuitem', { name: 'Forward this photo…' }).click();
  check(await head() === 'Photo 240 KB' && (await box.locator('.some img').count()) === 1, 'one goes alone');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$s22').hover();
  await page.keyboard.press('Meta+l');
  check(await head() === '3 photos 720 KB With its words: “Our trip”' && (await box.locator('.some img').count()) === 3, 'the key takes all of them');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$s22').hover();
  await page.locator('#msgs .album .pass').click();
  check(await head() === '3 photos 720 KB With its words: “Our trip”', 'as does the button beside them');
  await shot('p6-album.png');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$s22').hover();
  await page.locator('#msgs .album .etc').click();
  const whole = (await page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts()).join();
  check(whole === 'Reply,Forward all 3…,Copy text,Save all 3', '“…” is about the whole album: ' + whole);
  await page.getByRole('menuitem', { name: 'Save all 3' }).click();
  check(await comes(() => askedFor('save_attachment').map((a) => a.messageId).slice(-3).join() === '$s21,$s22,$s23'), 'and saves all of it: ' + askedFor('save_attachment').map((a) => a.messageId));
  await page.locator('#m-\\$s22').hover();
  await page.locator('#msgs .album .pass').click();
  await page.keyboard.type('club');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Book club' && document.querySelectorAll('#files .tile').length === 3);
  await ready();
  check(await files() === 'IMG_21.jpg,IMG_22.jpg,IMG_23.jpg' && askedFor('pass_on').at(-1).messageIds.join() === '$s21,$s22,$s23', 'and they stand in the field in their order');
  for (const i of [21, 22, 23]) await page.getByLabel(`Remove IMG_${i}.jpg`).click();

  // --- from the picture as large as the window ---
  await open('Family');
  await page.locator('#m-\\$s22').click();
  await page.locator('.viewer .stage img').first().waitFor();
  await page.waitForFunction(() => document.querySelector('.viewer .about').innerText.includes('2 of 3'));
  check(plain(await page.locator('.viewer .tools').innerText()).includes('Reply ⌘R Forward ⌘L Save ⌘S'), 'the large picture has a button for it');
  await page.keyboard.press('Meta+l');
  check(await box.isVisible() && await head() === 'Photo 240 KB', 'it forwards the one you see');
  await shot('p7-large.png');
  await page.keyboard.press('Escape');
  check(!(await box.isVisible()) && await page.locator('.viewer').isVisible(), 'esc leads back to it');
  await page.keyboard.press('Meta+l');
  await page.keyboard.type('lea');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause' && document.querySelector('#files .tile'));
  check(!(await page.locator('.viewer').isVisible()) && await files() === 'IMG_22.jpg', 'and the chat stands there with it');
  await ready();
  await page.getByLabel('Remove IMG_22.jpg').click();

  // --- onto a chat in the list, and copied ---
  await open('Family');
  const drag = (payload) => page.evaluate((payload) => window.__heard.dragged({ payload }), payload);
  const spot = async (s) => { const r = await s.boundingBox(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; };
  const row = page.locator('#chats .row', { hasText: 'Lea Krause' });
  await page.evaluate(() => document.querySelector('#m-\\$s23 img').dispatchEvent(new DragEvent('dragstart', { bubbles: true })));
  await drag({ over: true, ...(await spot(row)) });
  check((await row.getAttribute('class')).includes('onto') && !(await page.locator('#drop').count()), 'a picture can be dragged onto a chat in the list');
  await shot('p8-drag.png');
  const forgot = askedFor('forget_drop').length;
  await drag({ dropped: true, ...(await spot(row)) });
  await page.waitForFunction(() => document.querySelector('#chat .title')?.textContent === 'Lea Krause' && document.querySelector('#files .tile'));
  check(await files() === 'IMG_23.jpg' && !(await page.locator('.row.onto').count()) && askedFor('forget_drop').length === forgot + 1, 'that opens with it in its field');
  await ready();
  await page.getByLabel('Remove IMG_23.jpg').click();
  // The page hears of the end first; whoever lets go beside the window has let go of it.
  await open('Family');
  const drags = (what) => page.evaluate((what) => document.querySelector('#m-\\$s23 img').dispatchEvent(new DragEvent(what, { bubbles: true })), what);
  await drags('dragstart');
  await drag({ over: true, ...(await spot(row)) });
  await drags('dragend');
  await page.waitForTimeout(700);
  await drag({ dropped: true, ...(await spot(row)) });
  check(await comes(async () => await files() === 'IMG_23.jpg'), 'also if macOS takes its time to say where it was let go');
  await ready();
  await page.getByLabel('Remove IMG_23.jpg').click();
  await open('Family');
  await drags('dragstart');
  await drag({ over: true, ...(await spot(row)) });
  await drag({ over: false });
  await drags('dragend');
  await page.waitForTimeout(700);
  await drag({ over: true, ...(await spot(row)) });
  check(!(await page.locator('.row.onto').count()), 'but not once it was let go outside the window');
  await drag({ over: false });
  // Called off with esc: the page hears that it ended while it is still over the window.
  await drags('dragstart');
  await drag({ over: true, ...(await spot(row)) });
  await drags('dragend');
  await drag({ over: false });
  await drag({ over: true, ...(await spot(row)) });
  check(!(await page.locator('.row.onto').count()), 'nor once it was called off: what comes next is a file from elsewhere');
  await drag({ over: false });
  await open('Lea');
  const asked = askedFor('attach').length;
  await drag({ dropped: true, ...(await spot(row)) });
  check(await files() === '' && askedFor('attach').length === asked, 'files from elsewhere still don’t go there');
  await open('Family');
  await page.locator('#m-\\$s22').click({ button: 'right' });
  check(plain(await page.getByRole('menuitem', { name: 'Copy picture' }).innerText()) === 'Copy picture ⇧⌘C', 'a picture can be copied');
  await page.keyboard.press('Shift+Meta+c');
  check(await comes(() => askedFor('copy_picture').at(-1)?.messageId === '$s22'), 'to be pasted anywhere');

  // Nothing is cut off in the smallest window.
  await page.setViewportSize({ width: 760, height: 480 });
  await page.keyboard.press('Meta+l');
  await page.keyboard.press('Shift+Enter');
  const fits = await page.evaluate(() => { const d = document.querySelector('dialog.forward').getBoundingClientRect(); return [d.top >= 40, d.bottom <= innerHeight - 8, document.querySelector('.forward .foot').scrollWidth <= document.querySelector('.forward .foot').clientWidth].join(); });
  check(fits === 'true,true,true', 'it fits into the smallest window ' + fits);
  await shot('p9-small.png');
  await page.keyboard.press('Escape');
  await page.locator('#m-\\$s22').click();
  await page.waitForFunction(() => document.querySelector('.viewer[open]'));
  const bar = await page.evaluate(() => { const b = document.querySelector('.viewer .bar'); return `${b.scrollWidth <= b.clientWidth} ${document.querySelector('.viewer .about').offsetWidth}`; });
  check(bar.startsWith('true') && Number(bar.split(' ')[1]) > 100, 'so do the buttons of the large picture ' + bar);
  await shot('p10-large-small.png');
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 1280, height: 800 });

  chats.splice(chats.findIndex((c) => c.chat_id === CLUB), 2);
  answers.delete(family.chat_id);
  await forget(page);
  await page.evaluate(() => refresh());
  await open('Lea');
}
