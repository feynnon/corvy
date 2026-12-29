// The part of ui-smoke.mjs about files, contacts and what isn't on this Mac.
import { join } from 'node:path';

const FORWARDED = '↷ Forwarded message';

export async function things({ page, check, out, sent, answers, family, open }) {
  const start = Date.now() - 36e5;
  let n = 0;
  const m = (kind, more, from = 'Paula Weber') => ({ id: `$t${++n}`, from, at: new Date(start + n * 2000).toISOString(), ts: start + n * 2000, kind, ...more });
  const photo = (more) => m('image', { missing: { why: 'phone', size: 280901, w: 1200, h: 1600 }, ...more });
  const file = (name, type, size, more) => m('file', { attachment: { name, type, size }, ...more });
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
    file('Jo Winter.vcf', 'text/vcard', 200, { text: 'Jo Winter\n+1 202-555-0100\njo@example.org' }),
    file('two.vcf', 'text/x-vcard', 400, { text: `${FORWARDED}\nMia Berg\n+1 202-555-0101\n\nBen <i>Weber</i>\n+1 202-555-0102\n\nand 70 more` }), file('odd.vcf', 'text/vcard', 100, { text: '' }));
  check((await said(0)) === 'Paula Weber\nOffer 2026.pdf\nPDF, 1.2 MB' && (await said(1)) === 'Budget.xlsx\nExcel, 48 KB\nFor Friday' && (await said(2)) === 'README\nFile, 1 KB', 'a file has its name, kind and size');
  check((await said(3)) === 'Jo Winter\n+1 202-555-0100\njo@example.org\nSave contact', 'a contact has a name and numbers');
  check((await said(4)) === 'Forwarded\nMia Berg\n+1 202-555-0101\nBen <i>Weber</i>\n+1 202-555-0102\nand 70 more\nSave contacts' && (await page.locator('.msg i').count()) === 0, 'several too, as text and nothing else');
  check((await said(5)) === 'odd.vcf\nVCF, 1 KB', 'a card nobody can read is a file');
  await page.screenshot({ path: join(out, 't2-files.png') });
  const before = sent.length;
  await page.locator('.msg').nth(0).locator('.thing').click();
  await page.waitForFunction(() => !document.querySelector('.msg button.thing').disabled);
  check(sent.length === before, 'a click on a file saves it and sends nothing');

  // --- passed on ---
  await show(m(undefined, { text: `${FORWARDED}\nMeet at 6` }), m(undefined, { text: FORWARDED + 's are nice' }), photo({ text: FORWARDED }));
  check((await said(0)) === 'Paula Weber\nForwarded\nMeet at 6' && (await said(1)) === '↷ Forwarded messages are nice' && (await said(2)) === `Forwarded\nPhoto\n${phone}`, 'what was passed on says so in one small line');
  answers.delete(family.chat_id);
}
