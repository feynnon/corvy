// The part of ui-smoke.mjs about links in what people wrote: what is one and what never is,
// and what a click, a key, a drag and a right click on one do. The cases are those of
// Signal Desktop, linkify-it and T3 Code with made-up addresses: docs/research/2027-01-01-links.md
import { join } from 'node:path';

// A text, and what of it is a link: as it stands there, or [as it stands there, where it goes].
const ARE = [
  ['https://example.org', ['https://example.org', 'https://example.org/']],
  ['See http://example.org:8080/a?b=c&d=e#f there', 'http://example.org:8080/a?b=c&d=e#f'],
  ['HTTPS://EXAMPLE.ORG/A', ['HTTPS://EXAMPLE.ORG/A', 'https://example.org/A']],
  ['https://example.org/a and https://example.com/b\nhttps://example.net', 'https://example.org/a', 'https://example.com/b', 'https://example.net'],
  // What ends a sentence, closes a bracket or quotes it isn't part of it; brackets of its own are.
  ['Look at https://example.org/a.', 'https://example.org/a'],
  ['https://example.org/a, https://example.org/b; https://example.org/c!', 'https://example.org/a', 'https://example.org/b', 'https://example.org/c'],
  ['https://example.org/a?!...', 'https://example.org/a'],
  ['(https://example.org/a)', 'https://example.org/a'],
  ['(see https://example.org/a_(b))', 'https://example.org/a_(b)'],
  ['https://example.org/a_(b)_(c).', 'https://example.org/a_(b)_(c)'],
  ['[https://example.org/a[1]]', 'https://example.org/a[1]'],
  ['[the plan](https://example.org/plan)', 'https://example.org/plan'],
  ['"https://example.org/a" <https://example.org/b> „https://example.org/c“', 'https://example.org/a', 'https://example.org/b', 'https://example.org/c'],
  ['*https://example.org/a* _https://example.org/b_ ~https://example.org/c~', 'https://example.org/a', 'https://example.org/b', 'https://example.org/c'],
  ['https://example.org/a_', 'https://example.org/a_'],
  ['https://example.org/a🎉', 'https://example.org/a'],
  ['https://example.org/地図。あ', ['https://example.org/地図', 'https://example.org/%E5%9C%B0%E5%9B%B3']],
  ['https://example.org/a|b', 'https://example.org/a'],
  ['https://example.org/@paula/1', 'https://example.org/@paula/1'],
  ['https://example.org/?to=paula@example.org', 'https://example.org/?to=paula@example.org'],
  ['https://example.org/go?to=https://example.com/a', 'https://example.org/go?to=https://example.com/a'],
  // Letters of a language are fine, if they are no others that look the same.
  ['https://müller.example/Straße', ['https://müller.example/Straße', 'https://xn--mller-kva.example/Stra%C3%9Fe']],
  ['https://пример.рф', ['https://пример.рф', 'https://xn--e1afmkfd.xn--p1ai/']],
  // Without http:// only where it is certain.
  ['example.com, www.example.museum and example.org/a.', ['example.com', 'https://example.com/'], ['www.example.museum', 'https://www.example.museum/'], ['example.org/a', 'https://example.org/a']],
  ['EXAMPLE.COM', ['EXAMPLE.COM', 'https://example.com/']],
  ['youtu.be/a1B2', ['youtu.be/a1B2', 'https://youtu.be/a1B2']],
  ['shop.example.de:8443/a', 'shop.example.de:8443/a'],
  // E-mail.
  ['paula@example.org', ['paula@example.org', 'mailto:paula@example.org']],
  ['Write to paula.weber+boat@mail.example.org.', ['paula.weber+boat@mail.example.org', 'mailto:paula.weber+boat@mail.example.org']],
  ['<paula@example.org>, (ben@example.org)', 'paula@example.org', 'ben@example.org'],
  ['mailto:paula@example.org', ['mailto:paula@example.org', 'mailto:paula@example.org']],
  ['Mail:paula@example.org', 'paula@example.org'],
  // Nothing but the address goes along, and what follows isn't hidden.
  ['mailto:paula@example.org?subject=Hi&attach=/etc/passwd', ['mailto:paula@example.org', 'mailto:paula@example.org']],
];
// Texts without a link.
const ARE_NOT = [
  // Words, files, numbers.
  'z.B. heute, d.h. um 15.30 Uhr', 'datei.md', 'plan.md, main.rs, notes.txt, run.sh, Corvy.app', 'Danke.In der Stadt', 'gut.so', 'Ja.Es geht', 'v1.2.3', '1.000.000', '3.50', '192.168.1.1', 'a.b', 'e.g.this', '...com', '.com', 'com.', 'example..com',
  'youtu.be', 'foo@bar', '@paula', '@paula.weber', 'paula@', '@example.org', 'icon@2x.png', 'paula@-.example', 'http://', 'https://', 'http:// example', 'https://.', 'https://?', 'https://#', 'https://(', 'https://-',
  // What isn't the web.
  'file:///etc/passwd', 'file://example.org/a', 'javascript:alert(1)', 'javascript://example.org/%0Aalert(1)', 'data:text/html,<b>x</b>', 'vbscript:x', 'ftp://example.org/a', 'smb://example.org/a', 'ssh://example.org', 'maps://?q=example.org', 'x-apple.systempreferences:com.apple.preference', 'tauri://example.org', 'view-source:https:example.org', '/opt/example.org/a', 'C:\\example.com', '\\\\example.com\\a',
  // A name to log in with looks like the server; one without a dot is in your own network.
  'https://example.org@example.com', 'https://example.org:pw@example.com/a', 'https://example.org%2F@example.com', 'https://example.org\\@example.com', 'http://localhost', 'http://localhost:8080/a', 'https://router/a', 'https://[::1]/', 'http://2130706433', 'http://0x7f.1',
  // Letters that look like others.
  'https://ex\u0430mple.org', 'https://examp\u04CFe.org', 'https://ex\u00EDt.example.org', 'https://\u0435xample.com/a', 'paul\u0430@example.org', 'paula@ex\u0430mple.org', 'ex\u0430mple.com', 'https://example\uFF0Ecom/', 'https://example.org\u2215a.example.com', 'https://example.org\u2044a.example.com',
  // Signs nobody sees, those that turn the writing round, and lines that look like a bar.
  'https://exam\u200Bple.org', 'https://example.org\u202E/gpj.a', 'https://example.org/\u202Egpj.a', 'https://example.org\u200D.example.com', 'https://\u202Eexample.org', 'https://example.org/a\u2800\u2800b', 'https://example.org/a\u2500b', 'exam\u00ADple.com', 'http://\u0430.\u115F\u0431', 'http://\u0430\u034F.\u0440\u0444', 'https://\u00E4xn--mller-kva.example', 'https://\u0430.\u017F\u043E', 'paula@example.org\u200B.example.com',
];
// What takes longest in a text of 64,000 characters, the most a message can have.
const LONG = ['a', 'a.', '.', '@', 'a@', 'a@a.', 'http://', 'https://a.b', 'http://a.b/(', 'https://example.org/)', 'https://example.org/a,', 'www.', 'a-', '(', 'https://example.org ', 'paula@example.org ', 'example.com ', '_https://a.de_', '\u200B', 'a\u200B.', ':1', 'mailto:', 'a.com:'];

export async function linked({ page, check, out, calls, latest, answers, family, open }) {
  const start = new Date(Date.now() - 36e5).setMilliseconds(0);
  const say = (id, s, text, more) => ({ id, from: 'Paula Weber', text, at: new Date(start + s * 1000).toISOString(), ts: start + s * 1000, ...more });
  const shown = (id) => page.locator(`[id="m-${id}"]`), link = (id, n = 0) => shown(id).locator('a').nth(n);
  let messages = [];
  answers.set(family.chat_id, () => ({ chat: { ...family, unread: 0, members: ['Paula Weber'] }, messages, more_before: false }));
  const show = async (...all) => {
    messages = all.flat();
    await open('Jonas');
    await open('Family');
    await page.waitForFunction((id) => !!document.getElementById('m-' + id), messages.at(-1).id);
  };
  const opened = () => calls.filter((c) => c === 'open_link').length;
  const waits = async (n) => { for (let i = 0; i < 100 && opened() < n; i++) await page.waitForTimeout(20); return opened() === n; };
  const abroad = [], here = page.url(), went = [];
  const asks = (r) => { if (!r.url().startsWith(here) && !/^(data|blob):/.test(r.url())) abroad.push(r.url()); }, goes = (f) => went.push(f.url());
  page.on('request', asks);
  page.on('framenavigated', goes);

  // --- what is one
  const found = await page.evaluate((all) => all.map((t) => links.find(t).map((x) => [t.slice(x.from, x.to), x.opens])), ARE.map(([t]) => t));
  const other = ARE.filter(([, ...want], i) => found[i].length !== want.length || want.some((w, n) => (Array.isArray(w) ? w.join() !== found[i][n].join() : w !== found[i][n][0])));
  check(!other.length, `${ARE.length} texts have the links they should have` + other.map(([t]) => `\n     ${t} → ${JSON.stringify(found[ARE.findIndex(([x]) => x === t)])}`).join(''));
  const none = await page.evaluate((all) => all.filter((t) => links.find(t).length), ARE_NOT);
  check(!none.length, `${ARE_NOT.length} have none: words, files, other apps, names that look like others` + none.map((t) => '\n     ' + JSON.stringify(t)).join(''));
  const kept = await page.evaluate((all) => all.every((t) => { const p = document.createElement('p'); p.append(...links.into(t)); return p.textContent === t && [...p.querySelectorAll('*')].every((e) => e.matches('a[role=link][tabindex="0"][data-opens]') && !e.hasAttribute('href')); }), [...ARE.map(([t]) => t), ...ARE_NOT]);
  check(kept, 'and every sign of them is shown, in text and links only; none has an address the window itself could go to');
  const slow = await page.evaluate((all) => all.map((part) => {
    const text = part.repeat(Math.ceil(64000 / part.length)), times = [0, 1, 2].map(() => { const t = performance.now(); links.into(text); return performance.now() - t; });
    return [part, Math.round(Math.min(...times))];
  }), LONG);
  const worst = slow.sort((a, b) => b[1] - a[1])[0];
  check(worst[1] < 250, `a text made to take long doesn’t: ${worst[1]} ms for 64,000 characters of ${JSON.stringify(worst[0])}`);
  const many = await page.evaluate(() => {
    const texts = Array.from({ length: 3000 }, (_, i) => (i % 10 ? `We went on, number ${i}. See you at 15.30, z.B. at the café?` : `It is here: https://example.org/plan/${i}?a=b, and paula@example.org knows more.`));
    return Math.round(Math.min(...[0, 1, 2].map(() => { const t = performance.now(); texts.forEach((x) => links.into(x)); return performance.now() - t; })));
  });
  check(many < 150, `3,000 messages take ${many} ms`);

  // --- in the chat
  const long = 'https://example.org/' + 'a-very-long-way-to-the-plan-'.repeat(12) + 'end', solid = 'https://example.org/' + 'a1B2'.repeat(80);
  await show(
    say('$l1', 1, 'Here is the plan: https://example.org/plan/summer?day=5, and the boat is on example.com. Questions go to paula@example.org'),
    say('$l2', 2, long), say('$l3', 3, solid), say('$l4', 4, 'Thanks! I put it on https://example.org/list', { from: 'me' }),
    say('$l5', 5, `Turned \u202Eround https://example.org/a then`), say('$l6', 6, '<a href="https://example.org">b</a> and <img src=https://example.org/c.png>'));
  check((await shown('$l1').locator('a').allInnerTexts()).join() === 'https://example.org/plan/summer?day=5,example.com,paula@example.org', 'a message has its links');
  check(!(await page.locator('#msgs a[href], #msgs img[src*="example.org"]').count()) && (await shown('$l6').innerText()).includes('<a href="https://example.org">b</a>'), 'a text that looks like a page is still only text');
  const sizes = await page.evaluate((ids) => ids.map((id) => {
    const b = document.getElementById('m-' + id), size = () => { const r = b.getBoundingClientRect(); return [r.width, r.height].map(Math.round).join('×'); };
    const box = b.getBoundingClientRect(), fits = [...b.querySelectorAll('a')].every((a) => [...a.getClientRects()].every((l) => l.left >= box.left + 8 && l.right <= box.right - 8));
    const was = size(), all = [...b.querySelectorAll('a')].map((a) => { const t = document.createTextNode(a.textContent); a.replaceWith(t); return [a, t]; }), plain = size();
    all.forEach(([a, t]) => t.replaceWith(a));
    return [was === plain && fits, was, plain].join(' ');
  }), ['$l1', '$l2', '$l3', '$l4']);
  check(sizes.every((s) => s.startsWith('true')), 'a long one wraps, and a link makes no bubble wider or higher: ' + sizes);
  const order = await link('$l5').evaluate((a) => { const t = a.firstChild, x = (i) => { const r = document.createRange(); r.setStart(t, i); r.setEnd(t, i + 1); return r.getBoundingClientRect().left; }; return [x(0), x(8), x(19)].every((v, i, all) => !i || v > all[i - 1]); });
  check(order, 'where the writing is turned round, an address is still shown the right way');
  await page.mouse.move(5, 5);
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await page.screenshot({ path: join(out, 'l1-links.png') });

  // --- a click, a key, a drag
  let n = opened();
  const reply = page.locator('#reply');
  await reply.focus();
  await link('$l1').click({ position: { x: 20, y: 8 } });
  check((await waits(++n)) && latest.open_link.address === 'https://example.org/plan/summer?day=5', 'a click hands the address to the app: ' + latest.open_link.address);
  await link('$l1', 1).click();
  check((await waits(++n)) && latest.open_link.address === 'https://example.com/', 'one without http:// goes to https');
  await link('$l1', 2).click();
  check((await waits(++n)) && latest.open_link.address === 'mailto:paula@example.org', 'an e-mail address to the mail app');
  check(await page.evaluate(() => !document.activeElement.closest('a')), 'and the keyboard doesn’t stay on a link that was clicked');
  await link('$l1').focus();
  await page.keyboard.press('Enter');
  check((await waits(++n)) && latest.open_link.address.endsWith('day=5'), 'the keyboard gets to it, and ↩ opens it');
  await page.keyboard.press('Tab');
  check(await link('$l1', 1).evaluate((a) => a === document.activeElement), '⇥ goes to the next');
  await page.screenshot({ path: join(out, 'l2-keyboard.png') });
  const box = await link('$l4').boundingBox(), y = box.y + box.height / 2;
  const drag = async (from, to) => { await page.mouse.move(from, y); await page.mouse.down(); await page.mouse.move((from + to) / 2, y, { steps: 4 }); await page.mouse.move(to, y, { steps: 4 }); await page.mouse.up(); await page.waitForTimeout(60); return page.evaluate(() => String(getSelection())); };
  const inside = await drag(box.x + 20, box.x + box.width - 20), across = await drag(box.x - 40, box.x + box.width / 2);
  check('https://example.org/list'.includes(inside) && inside.length > 6 && across.includes('it on https://') && opened() === n, `text is selected in a link and across its edge, and that opens nothing: “${inside}”, “${across}”`);
  await page.evaluate(() => getSelection().removeAllRanges());

  // --- a right click
  await page.evaluate(() => { window.copied = []; Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { window.copied.push(t); } } }); });
  const lines = () => page.locator('.menu [role=menuitem] > span:not(.hint)').allInnerTexts(), copied = () => page.evaluate(() => window.copied.at(-1));
  const copy = async (a, name) => { await a.click({ button: 'right', position: { x: 12, y: 8 } }); const all = (await lines()).join(); await page.getByRole('menuitem', { name }).click(); return `${all}: ${await copied()}`; };
  await link('$l1').click({ button: 'right', position: { x: 12, y: 8 } });
  await page.screenshot({ path: join(out, 'l3-menu.png') });
  await page.keyboard.press('Escape');
  const one = await copy(link('$l1'), 'Copy link'), mail = await copy(link('$l1', 2), 'Copy address'), own = await copy(link('$l4'), 'Copy link');
  check(/Reply,.*Copy link,Copy text.*: https:\/\/example.org\/plan\/summer\?day=5$/.test(one), 'a right click on one copies it, in the menu of the message: ' + one);
  check(/Copy address,Copy text.*: paula@example.org$/.test(mail) && own.endsWith(': https://example.org/list'), 'the same for an e-mail address, and in your own messages');
  await shown('$l1').click({ button: 'right', position: { x: 30, y: 12 } });
  check(!(await lines()).some((l) => /link|address/i.test(l)) && opened() === n, 'beside a link there is no such line');
  await page.keyboard.press('Escape');

  // --- where else there is text
  const photo = (id, s, more) => say(id, s, undefined, { kind: 'image', attachment: { name: 'IMG.jpg', type: 'image/jpeg', w: 400, h: 300 }, ...more });
  const heard = 'I put it on example.org/list, ask Paula about the boat. It is https://example.com/boat';
  await show(photo('$lp', 1, { text: 'From https://example.org/shop', picture_text: 'Your parcel\nhttps://example.org/parcel/4711 or help@example.org' }),
    say('$lv', 2, heard, { kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg; codecs=opus' }, transcript: 'done', tidied: true, fixes: [{ heard: 'boot', meant: 'boat', searched: false, state: 'done' }] }));
  check((await shown('$lp').locator('a').allInnerTexts()).join() === 'https://example.org/shop' && (await shown('$lv').locator('a').allInnerTexts()).join() === 'example.org/list' && (await shown('$lv').locator('mark').count()) === 2, 'words below a picture and what was said have links; an address with a word in it that was put right stays text');
  await shown('$lp').locator('.textsign').click();
  const card = page.locator('.written.over'), onCard = card.locator('.read a');
  await onCard.first().waitFor();
  await onCard.first().click({ position: { x: 12, y: 8 } });
  check((await waits(++n)) && latest.open_link.address === 'https://example.org/parcel/4711' && (await onCard.count()) === 2 && (await card.count()) === 1, 'so has the card with what is written in a picture, and it stays when one is clicked');
  const there = await copy(onCard.nth(1), 'Copy address');
  check(there === 'Copy address: help@example.org', 'a right click copies it there too: ' + there);
  await page.screenshot({ path: join(out, 'l4-card.png') });
  await page.keyboard.press('Escape');
  await show(photo('$note', 1, { text: 'The whole list: https://example.org/shop/list' }));
  await page.waitForFunction(() => document.querySelector('[id="m-$note"] .pic')?.naturalWidth);
  check((await link('$note').innerText()) === 'https://example.org/shop/list', 'a picture that is there has links in its words');
  await shown('$note').locator('.pic').click();
  const large = page.locator('dialog .words a');
  await large.click({ position: { x: 12, y: 8 } });
  check((await waits(++n)) && latest.open_link.address === 'https://example.org/shop/list' && (await large.isVisible()), 'below the large picture it opens as well, and the picture stays');
  const below = await copy(large, 'Copy link');
  check(/Copy link,Copy text.*: https:\/\/example.org\/shop\/list$/.test(below) && (await large.isVisible()), 'and a right click copies it: ' + below);
  await page.screenshot({ path: join(out, 'l6-large.png') });
  await page.keyboard.press('Escape');
  const lit = await page.evaluate(() => { const p = document.createElement('p'); p.append(...links.into('the parcel is on https://example.org/parcel/4711', ['parcel'])); return p.innerHTML.replace(/ (role|tabindex|data-opens)="[^"]*"/g, '') + ' ' + p.querySelector('a').dataset.opens; });
  check((lit.match(/<mark[^>]*>parcel<\/mark>/g) || []).length === 2 && /<a>https:\/\/example\.org\/<mark/.test(lit) && lit.endsWith(' https://example.org/parcel/4711'), 'what the search found is marked in a link as well: ' + lit);

  // --- what came along with one: the card above the text
  const at = 'https://example.org/boats/blue', blue = { at, title: 'Blue rowing boat, 4 seats', about: 'Used for two summers on the lake, with new oars and a cover. To be picked up in the harbour.', picture: true };
  await show(say('$s1', 1, `This one? ${at}`, { link: { ...blue, w: 1200, h: 630 } }), say('$s2', 2, at, { from: 'me', link: { ...blue, w: 300, h: 300 } }),
    say('$pv3', 3, 'example.com/list', { link: { at: 'example.com/list', title: 'The list' } }), say('$s4gone', 4, at, { link: { ...blue, w: 1200, h: 630 } }),
    say('$pv5', 5, 'It is on https://example.com/a', { link: { at: 'https://example.org/b', title: 'Your bank' } }), say('$pv6', 6, 'https://ex\u0430mple.org/a', { link: { at: 'https://ex\u0430mple.org/a', title: 'Your bank' } }),
    say('$pv7', 7, 'See https://www.example.org/a', { link: { at: 'https://www.example.org/a', title: '<img src=x onerror=alert(1)>', about: 'mybank.example '.repeat(20) } }),
    say('$pv8', 8, 'https://mybank.example.log-in-to-your-account-with-your-password.and-read.example.com/a', { link: { at: 'https://mybank.example.log-in-to-your-account-with-your-password.and-read.example.com/a', title: 'Your bank' } }),
    say('$s9', 9, `https://${'w'.repeat(60)}.example.com/a`, { link: { at: `https://${'w'.repeat(60)}.example.com/a`, title: 'The widest', about: 'Beside a picture', picture: true, w: 300, h: 300 } }));
  const over = (id) => shown(id).locator('.preview'), sizeOf = (e) => e.evaluate((x) => { const r = x.getBoundingClientRect(); return [r.width, r.height].map(Math.round).join('×'); });
  await page.waitForFunction(() => document.querySelector('[id="m-$s1"] .view')?.naturalWidth && document.querySelector('[id="m-$s2"] .view')?.naturalWidth && !document.querySelector('[id="m-$s4gone"] .view'));
  check((await over('$s1').innerText()).replace(/\s*\n\s*/g, '|') === `${blue.title}|${blue.about}|example.org` && (await shown('$s1').locator('a').last().innerText()) === at, 'a link shows what came with it above the text: title, a few words, its server');
  check((await sizeOf(over('$s1').locator('.view'))) === '352×184' && /^84×(8[4-9]|9\d)$/.test(await sizeOf(over('$s2').locator('.view'))), `a wide picture goes across the card, any other is a square beside the words: ${await sizeOf(over('$s1').locator('.view'))}, ${await sizeOf(over('$s2').locator('.view'))}`);
  check((await over('$pv3').innerText()).includes('example.com') && !(await over('$s4gone').locator('img').count()) && (await over('$s4gone').innerText()).includes(blue.title), 'without a picture, or if it doesn’t come, the words are enough');
  check(!(await over('$pv5').count()) && !(await over('$pv6').count()), 'there is none for an address that isn’t in the text, or is no link there');
  check((await over('$pv7').locator('img').count()) === 0 && (await over('$pv7').locator('.title').innerText()) === '<img src=x onerror=alert(1)>' && (await over('$pv7').locator('.server').innerText()) === 'example.org', 'a title is only ever text, and the server is the one the link goes to');
  const ends = await page.evaluate(() => ['$pv8', '$s9'].map((id) => { const e = document.querySelector(`[id="m-${id}"] .server`), t = e.firstChild, box = e.getBoundingClientRect(), r = t.getBoundingClientRect(); return [t.textContent.startsWith('…') && t.textContent.endsWith('.example.com'), Math.abs(r.right - box.right) < 1, r.left < box.left].join(); }).join(' '));
  check(ends === 'true,true,false true,true,true', 'of a long server the end is seen, which says whose it is: ' + ends);
  const tooHigh = await over('$pv7').locator('.about').evaluate((e) => e.clientHeight);
  check(tooHigh === 32, 'two lines of what it says about the page, no more: ' + tooHigh);
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await page.mouse.move(5, 5);
  await page.screenshot({ path: join(out, 'l7-card.png') });
  await shown('$s9').evaluate((e) => e.scrollIntoView());
  await page.screenshot({ path: join(out, 'l8-long.png') });
  await over('$s1').click();
  check((await waits(++n)) && latest.open_link.address === at, 'a click on the card opens the link');
  await over('$pv3').focus();
  await page.keyboard.press('Enter');
  check((await waits(++n)) && latest.open_link.address === 'https://example.com/list', '↩ does too');
  const ofCard = await copy(over('$s2'), 'Copy link');
  check(ofCard.endsWith(': ' + at) && /Reply,/.test(ofCard), 'a right click copies the address, not the title: ' + ofCard);
  const went2 = await over('$s1').evaluate((e) => [getComputedStyle(e).textDecorationLine, e.closest('.msg').offsetWidth].join());
  check(went2 === 'none,360', 'a bubble with a card is as wide as in WhatsApp, whatever its text: ' + went2);

  // --- if it can't be opened
  await page.evaluate(() => { const { core } = window.__TAURI__, was = core.invoke; core.invoke = (cmd, args) => (cmd === 'open_link' ? Promise.reject('link-not-opened') : was(cmd, args)); window.noMore = () => { core.invoke = was; }; });
  await link('$pv5').click({ position: { x: 12, y: 8 } });
  check(await page.getByText('Your Mac couldn’t open the link. Right-click it in the message to copy it.').first().waitFor().then(() => true, () => false), 'if a link can’t be opened, it says so');
  await page.screenshot({ path: join(out, 'l5-trouble.png') });
  await page.evaluate(() => noMore());
  page.off('request', asks);
  page.off('framenavigated', goes);
  check(!abroad.length && !went.length && page.url() === here, 'nothing of all that asked the network for anything, and the window is where it was' + abroad + went);
  answers.delete(family.chat_id);
}
