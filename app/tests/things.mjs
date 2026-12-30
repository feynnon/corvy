// The part of ui-smoke.mjs about files, contacts and what isn't on this Mac.
import { join } from 'node:path';

const FORWARDED = '↷ Forwarded message';

export async function things({ page, check, out, sent, answers, family, open }) {
  const start = Date.now() - 36e5;
  let n = 0;
  const m = (kind, more, from = 'Paula Weber') => ({ id: `$t${++n}`, from, at: new Date(start + n * 2000).toISOString(), ts: start + n * 2000, kind, ...more });
  const photo = (more) => m('image', { missing: { why: 'phone', size: 280901, w: 1200, h: 1600 }, ...more });
  const file = (name, type, size, more) => m('file', { attachment: { name, type, size }, ...more });
  const card = (name, more, words = 0, type = 'text/vcard') => m('file', { attachment: { name, type, size: 200, words }, ...more });
  let messages = [];
  answers.set(family.chat_id, () => ({ chat: { ...family, unread: 0, members: ['Paula Weber', 'Ben Weber'] }, messages, more_before: false }));
  const show = async (...all) => {
    messages = all.flat();
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
  };
  const said = async (i) => (await page.locator('#msgs .msg').nth(i).innerText()).replace(/^PW\n|\s*\d\d:\d\d( [AP]M)?$/g, '').trim(); // without the face and the time
  const count = () => page.locator('#msgs .msg').count();
  const phone = 'Not on this Mac, look in WhatsApp on your phone';

  // --- not on this Mac ---
  await show(photo(), photo(), m('video', { missing: { why: 'phone', duration: 85000 } }), photo());
  check((await count()) === 1 && (await said(0)) === `Paula Weber\n3 photos, 1 video\n${phone}`, 'photos and videos that never came take one line together');
  check((await page.evaluate((ids) => ids.every((id) => document.getElementById('m-' + id)), messages.map((x) => x.id))), 'and an answer to any of them finds it');
  await show(photo({ missing: { why: 'gone' } }), photo(), photo({ text: 'At the lake' }), photo({ missing: { why: 'gone' } }));
  check((await count()) === 3 && (await said(0)).endsWith('2 photos\nNot on this Mac, and 1 no longer on your phone') && (await said(1)) === `Photo\n${phone}\nAt the lake`, 'words stay with their photo, and what is gone for good says so');
  check((await said(2)) === 'Photo\nNot on this Mac, and no longer on your phone', 'also on its own');
  await show(photo(), { ...photo(), from: 'Ben Weber' }, { ...photo(), from: 'me' });
  check((await count()) === 3 && !(await page.locator('.msg.me').innerText()).includes('Paula'), 'each person’s stand on their own');
  await show(m('audio', { missing: { why: 'phone', duration: 85000 } }), m('file', { missing: { why: 'phone', name: 'Plan <b>.pdf' } }), m('sticker', { missing: { why: 'phone' } }), m('other', { text: 'View-once message', missing: { why: 'phone' } }), m('other', { text: 'Contact\nJo Winter', missing: { why: 'phone' } }), m('other', { text: 'Incoming video call' }));
  check((await said(0)).startsWith('Paula Weber\nVoice message, 1:25') && (await said(1)).startsWith('Plan <b>.pdf\n') && (await said(3)) === 'View-once message\nLook in WhatsApp on your phone', 'a voice message, a file and what can be seen once say what they are');
  check((await said(4)) === 'Contact\nLook in WhatsApp on your phone\nJo Winter' && (await said(5)) === 'Incoming video call', 'and so do a contact that didn’t come and a call');
  await page.screenshot({ path: join(out, 't1-missing.png') });

  // --- files and contacts ---
  await show(file('Offer 2026.pdf', 'application/pdf', 1240000), file('Budget.xlsx', 'application/x', 48200, { text: 'For Friday' }), file('README', 'application/octet-stream', 900),
    card('Jo Winter.vcf', { text: 'Jo Winter\n+1 202-555-0100\njo@example.org' }),
    card('two.vcf', { text: `${FORWARDED}\nMia Berg\n+1 202-555-0101\n\nBen <i>Weber</i>\n+1 202-555-0102\n\nand 70 more` }, 0, 'text/x-vcard'), card('odd.vcf', { text: '' }),
    card('Jo Winter.vcf', { text: `${FORWARDED}\nJo Winter\n+1 202-555-0100\n\nThe plumber\n\nfrom Friday on` }, 3), card('new.vcf', { text: 'The plumber' }, null));
  check((await said(0)) === 'Paula Weber\nOffer 2026.pdf\nPDF, 1.2 MB' && (await said(1)) === 'Budget.xlsx\nExcel, 48 KB\nFor Friday' && (await said(2)) === 'README\nFile, 1 KB', 'a file has its name, kind and size');
  check((await said(3)) === 'Jo Winter\n+1 202-555-0100\njo@example.org\nSave contact', 'a contact has a name and numbers');
  check((await said(4)) === 'Forwarded\nMia Berg\n+1 202-555-0101\nBen <i>Weber</i>\n+1 202-555-0102\nand 70 more\nSave contacts' && (await page.locator('.msg i').count()) === 0, 'several too, as text and nothing else');
  check((await said(5)) === 'odd.vcf\nVCF, 1 KB', 'a card nobody can read is a file');
  check((await said(6)) === 'Forwarded\nJo Winter\n+1 202-555-0100\nSave contact\nThe plumber\n\nfrom Friday on', 'what someone wrote with a contact stands below it');
  check((await said(7)) === 'new.vcf\nVCF, 1 KB\nThe plumber', 'and is no name while the card wasn’t read');
  await page.screenshot({ path: join(out, 't2-files.png') });
  const before = sent.length;
  await page.locator('.msg').nth(0).locator('.thing').click();
  await page.waitForFunction(() => !document.querySelector('.msg button.thing').disabled);
  check(sent.length === before, 'a click on a file saves it and sends nothing');

  // --- passed on ---
  await show(m(undefined, { text: `${FORWARDED}\nMeet at 6` }), m(undefined, { text: FORWARDED + 's are nice' }), photo({ text: FORWARDED }));
  check((await said(0)) === 'Paula Weber\nForwarded\nMeet at 6' && (await said(1)) === '↷ Forwarded messages are nice' && (await said(2)) === `Forwarded\nPhoto\n${phone}`, 'what was passed on says so in one small line');

  // --- stickers and GIFs ---
  const at = (id, x) => ({ ...x, id });
  const picture = (n, more) => at('$s' + n, m('image', { attachment: { name: `IMG_${n}.jpg`, type: 'image/jpeg', w: 1600, h: 1200 }, ...more }));
  const film = (n, more) => m('video', { attachment: { name: `VID_${n}.mp4`, type: 'video/mp4', w: 640, h: 360, ...more } });
  const stick = (id, type, more) => at(id, m('sticker', { attachment: { name: 'sticker.webp', type, w: 512, h: 512 }, ...more }));
  await show(stick('$s101', 'image/webp'), stick('$s102', 'image/webp', { text: undefined, reply_to: { id: '$t1', from: 'me', text: 'Coming?' } }), stick('$v103', 'video/webm'), stick('$s104gone', 'image/webp'),
    at('$v105', film(105, { gif: true })), at('$v106', film(106, {})), at('$v107', film(107, { gif: true })));
  await page.waitForFunction(() => [...document.querySelectorAll('.sticks')].every((e) => e.naturalWidth || e.videoWidth) && document.querySelectorAll('.sticks').length === 3 && document.querySelector('.msg .film canvas'));
  const sticks = await page.evaluate(() => [...document.querySelectorAll('.sticks')].map((e) => [e.offsetWidth <= 190 && e.offsetHeight <= 190 && e.offsetWidth > 60, getComputedStyle(e.closest('.msg')).backgroundColor, !!e.closest('button')].join()));
  check(sticks.every((x) => x === 'true,rgba(0, 0, 0, 0),false'), 'a sticker is small, has no bubble and is nothing to enlarge ' + sticks.join(' '));
  check((await said(1)).startsWith('You: Coming?') && (await said(3)) === 'sticker.webp\nWEBP', 'one can answer something, and one that is lost is a file');
  const goes = () => page.waitForFunction(() => { const all = [...document.querySelectorAll('.msg video')]; return all.length === 3 && all.every((v) => !v.paused && v.muted && v.loop && v.currentTime > 0); }, null, { timeout: 5000 }).then(() => true, () => false);
  check(await goes(), 'GIFs and stickers that move go on by themselves, without a sound');
  await page.evaluate(() => drawMessages());
  check(await goes(), 'also after the chat is drawn anew');
  const pointer = (id) => page.evaluate((id) => getComputedStyle(document.getElementById('m-' + id).querySelector('.enlarge')).cursor, id);
  check((await pointer('$v105')) === 'zoom-in' && (await pointer('$v106')) === 'default', 'a GIF is enlarged like a picture, a video isn’t');
  check((await count()) === 7 && (await page.locator('.album').count()) === 0, 'a GIF isn’t part of an album');
  await page.screenshot({ path: join(out, 't3-stickers.png') });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await show(at('$v108', film(108, { gif: true })), stick('$v109', 'video/webm'));
  await page.waitForFunction(() => document.querySelector('.msg .film canvas') && document.querySelector('.sticks').videoWidth);
  check(await page.evaluate(() => document.querySelectorAll('.msg video').length === 1 && document.querySelector('.sticks').paused), 'and where nothing is to move, it waits for a click');
  check((await pointer('$v108')) === 'default' && (await page.evaluate(() => contrast(document.querySelector('.msg .film canvas')))) > 16, 'a GIF then looks like a video, with its first picture');
  await page.locator('.msg .enlarge').click({ position: { x: 6, y: 6 } });
  check(await page.waitForFunction(() => { const v = document.querySelector('.viewer .on video'); return v && !v.paused && v.currentTime > 0; }, null, { timeout: 5000 }).then(() => true, () => false), 'and a click plays it');
  await page.keyboard.press('Escape');
  await page.emulateMedia({ reducedMotion: null });

  // --- albums, and the room a picture gets ---
  const soon = (all) => all.map((x, i) => ({ ...x, at: new Date(start + 9e5 + i * 1000).toISOString(), ts: start + 9e5 + i * 1000 }));
  await show(soon([picture(111), picture(112), photo(), picture(113), picture(114)]));
  check((await page.locator('.album').count()) === 2 && (await page.locator('.tile').count()) === 4 && (await count()) === 3, 'a photo that isn’t here is no empty tile');
  await show(soon([picture(121, { text: FORWARDED }), picture(122, { text: FORWARDED }), picture(123, { text: `${FORWARDED}\nThe lake` })]));
  check((await page.locator('.album').count()) === 1 && (await said(0)) === 'Paula Weber\nForwarded\nThe lake', 'photos that were passed on together are one album, which says so once');
  await page.screenshot({ path: join(out, 't4-album.png') });
  const room = await page.evaluate(() => {
    const what = el('img', { class: 'pic' }), open = el('button', { class: 'enlarge' }, what), b = el('div', { class: 'msg them' }, open);
    $('msgs').append(b);
    roomFor({ attachment: { w: 3000, h: 4000 } }, what);
    const size = [what.offsetWidth, what.offsetHeight].join();
    what.dispatchEvent(new Event('load'));
    const after = what.getAttribute('style');
    b.remove();
    return [size, after].join(' ');
  });
  check(room === '240,320 ', 'a picture has its size before it is there ' + room);
  const tall = await page.evaluate(() => ['image', 'video', 'gif', 'sticker'].map((kind) => {
    const name = { image: 'a.jpg', sticker: 'a.webp' }[kind] || 'a.mp4', type = { image: 'image/jpeg', sticker: 'image/webp' }[kind] || 'video/mp4';
    const b = el('div', { class: 'msg them' }, attachment({ id: '$tall' + kind, kind: kind === 'gif' ? 'video' : kind, attachment: { name, type, w: 1, h: 1e5, gif: kind === 'gif' } }));
    $('msgs').append(b);
    const height = b.offsetHeight;
    b.remove();
    return height;
  }));
  check(tall.every((h) => h > 100 && h < 360), 'nothing makes itself as high as it says it is ' + tall.join());

  // --- words ---
  await show(m('audio', { text: `${FORWARDED}\nSee you at six`, transcript: 'done', attachment: { name: 'Voice message.ogg', type: 'audio/ogg' } }), m('file', { missing: { why: 'phone', name: 'Plan.pdf' } }));
  check((await said(0)).startsWith('Paula Weber\nForwarded\n') && (await said(0)).includes('\nSee you at six') && !(await said(0)).includes('↷'), 'a voice message that was passed on has its words below');
  const quote = async (i) => { await page.evaluate((i) => { const b = document.querySelectorAll('#msgs .msg')[i]; answerTo(messages.get(b)); }, i); const t = await page.locator('#quoted .quote').innerText(); await page.evaluate(() => answerTo(null)); return t.replace(/\s+/g, ' '); };
  check((await quote(0)) === 'Paula Weber See you at six' && (await quote(1)) === 'Paula Weber Plan.pdf', 'in an answer stands what it is about');
  const sound = (name, more) => at('$voice', m('audio', { attachment: { name, type: 'audio/mpeg', ...more } }));
  await show(sound('Our song.mp3', { size: 4100000 }));
  check((await said(0)).startsWith('Paula Weber\nOur song.mp3\n') && (await page.locator('.sound').count()) === 1, 'a song has its name above it');
  await show(sound('IMG-WA0001.opus', { voice: true }));
  check(!(await said(0)).includes('WA0001'), 'someone’s voice hasn’t');
  await show(at('$lost', m('audio', { attachment: { name: 'Our song.mp3', type: 'audio/mpeg', size: 4100000 } })));
  await page.waitForFunction(() => document.querySelector('.msg .file'));
  check((await said(0)) === 'Paula Weber\nOur song.mp3\nMP3, 4.1 MB', 'one that can’t be played is a file, with its name once');
  answers.delete(family.chat_id);
}
