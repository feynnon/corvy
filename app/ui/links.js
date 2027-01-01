// Links in what people wrote: web addresses open in the browser, e-mail addresses in the
// mail app. The text is a stranger's, so a link is always what stands there and nothing
// else: only http, https and e-mail, no name that could be taken for another one, and
// nothing is asked of the network before a click. What isn't certain stays text.
// The rules are Signal Desktop's (ts/types/LinkPreview.std.ts), the exceptions are said
// below: docs/research/2027-01-01-links.md
// Loaded after written.js and before app.js, whose functions it uses.
//
//   links.into(text, words)            the text as a list of text and links; `words` are marked in it
//   links.into(text, words, from, to)  only this part of it: a link that reaches beyond stays text
//   links.find(text)                   [{ from, to, opens }]
//   links.row(a)                       the line of a menu that copies the link `a`
'use strict';

const links = (() => {
  const LONGEST = 4096; // an address, as in Signal
  const MANY = 500; // in one message; the rest of them stays text

  // Without http:// an address is one only if its ending says so. The first are never words
  // or files by mistake ("gut.so", "plan.md", "Corvy.app"); `short` ones are if a path
  // follows (youtu.be/…), and with www. it may be any. A list of our own: with all 1,400
  // endings there are, every space that somebody forgot would make a link.
  const sure = new Set(('com net org info biz edu gov mil int eu asia mobi io ai co dev xyz tv gg fm ag me '
    + 'de at ch li lu nl fr uk ie dk se fi ee lv lt pl cz sk hu ro bg gr hr ba mt cy pt tr ru ua ge ca au nz jp cn kr hk tw sg th vn ae il sa za ng ke br ar mx cl uy ec '
    + 'online shop store site website blog news wiki cloud tech digital agency studio design academy immo gmbh versicherung health bank berlin hamburg koeln cologne bayern nrw ruhr saarland tirol wien swiss london paris nyc amsterdam '
    + 'рф укр бел 中国 中國 香港 台湾 台灣').split(' '));
  const short = new Set('al am app as be by cat cc click club do es events fun fyi gd gl gle group id im in is it la life link live ly media ms my no nu one page pe pro qa re si so space st team to today tools tt us vc video world ws zone'.split(' '));

  // Where one may begin. What stands before a name is looked at in `bare` and `mail`.
  const SIGN = /(?<![a-z\d=&%+/])https?:\/\/|(?<=[\p{L}\p{M}\p{N}])\.(?=[\p{L}\p{N}])|@/giu;
  const NAME = /[\p{L}\p{M}\p{N}_-]+(?:\.[\p{L}\p{M}\p{N}_-]+)*/uy, LONGEST_NAME = 253;
  const LETTER = /[\p{L}\p{M}\p{N}-]/u;
  // Up to a space, a quotation mark, an emoji, or a sign as Chinese and Japanese end a sentence with.
  // No further than an address may be long: a closing bracket may end it far before that.
  const PATH = /[^\s<>"`|„“”«»‹›…\p{Cc}\p{DI}\p{RI}\p{Emoji_Modifier}\p{Extended_Pictographic}\u2500-\u25ff\u2800\u3000-\u303f\uff00-\uff0f\uff1a-\uff20\uff3b-\uff40\uff5b-\uff65]{0,4097}/uy;
  const WORD = /\S*/y;
  // Right behind a name these say that it goes on, so that is not where the browser would go.
  // The last ones only look like a slash.
  const GOES_ON = /[\p{L}\p{M}\p{N}_@&=+$%^\\\u2044\u2215\u29f8\ufe68\uff0f-]/u;
  // And before one, that it is part of something else: a file, a name in a chat, another app's address.
  const BEFORE = /[\p{L}\p{M}\p{N}\p{DI}\u2800\\/:@=&%#$+._~\u2044\u2215\u29f8\ufe68\uff0f-]/u;
  // Signs nobody sees, or that look like a bar, and then it goes on: what follows would seem
  // to belong to it, or not to.
  const UNSEEN = /[\p{DI}\u2500-\u25ff\u2800]+[^\s\p{DI}\u2500-\u25ff\u2800]/uy;

  const take = (re, text, at) => { re.lastIndex = at; return re.exec(text)?.[0] || ''; };

  // Letters that could be taken for others make no link: a Cyrillic "а" in a Latin name, an
  // "í" for an "i". Signal allows a name only Latin letters or none at all; here also the
  // ones that are letters of their own in German and the Nordic languages. And none that
  // nobody sees, or that the browser would read as another one.
  const clear = (name) => !/\p{DI}/u.test(name) && name.normalize('NFKC') === name.normalize('NFC') && (/^[a-z\däöüßåæø._-]+$/i.test(name.normalize('NFC')) || !/[a-z]/i.test(name));
  // The address as the browser gets it, if that is what stands there.
  function opens(address, name) {
    if (address.length > LONGEST || !name.includes('.') || !clear(name)) return null;
    let url;
    try { url = new URL(address); } catch { return null; }
    const [goes, says] = [url.hostname, name.toLowerCase()].map((x) => x.split('.'));
    const same = goes.length === says.length && goes.every((part, i) => (/^[ -~]*$/.test(says[i]) ? part === says[i] : part.startsWith('xn--') && !says[i].includes('xn--')));
    return /^https?:$/.test(url.protocol) && !url.username && !url.password && same ? url.href : null;
  }

  // Where the address ends whose name ends at `at`, and whether it is a clear one.
  function end(text, at, before) {
    const from = at + take(/:\d+/y, text, at).length, next = text[from] || '', more = /[/?#]/.test(next);
    const over = more ? from + take(PATH, text, from).length : from, to = more ? trimmed(text, from, over, before) : from;
    const goesOn = !more && ((GOES_ON.test(next) && !(next === '_' && before === '_')) || /^:\S/.test(text.slice(from, from + 2)));
    return { to, over, ok: !goesOn && !take(UNSEEN, text, over) };
  }
  // What closes a bracket belongs to it only if it opens there too, and the signs at the
  // end of a sentence don't.
  const PAIRS = { ')': '(', ']': '[', '}': '{' };
  function trimmed(text, from, to, before) {
    const open = { '(': 0, '[': 0, '{': 0 };
    for (let i = from; i < to; i++) {
      const c = text[i];
      if (c in open) open[c]++;
      else if (c in PAIRS && --open[PAIRS[c]] < 0) to = i;
    }
    const signs = '.,;:!?\'’*~([{' + (before === '_' ? '_' : ''); // _so_ is how WhatsApp slants a text
    while (to > from && signs.includes(text[to - 1])) to--;
    return to;
  }

  // Each says where to go on from, and what it found. `part`: of something that is none, so
  // no name in the rest of it is one either.
  function full(text, from, scheme) {
    const at = from + scheme.length, before = text[from - 1] || '', all = take(NAME, text, at);
    const name = all.length > LONGEST_NAME ? '' : before === '_' ? all.replace(/_$/, '') : all;
    const { to, over, ok } = end(text, at + name.length, before), url = ok && opens(text.slice(from, to), name);
    return url ? { from, to, opens: url } : { to: Math.max(over, at + all.length), part: true };
  }
  function bare(text, last, dot) {
    let from = dot;
    while (from > last && dot - from < 64 && LETTER.test(text[from - 1])) from--;
    const name = take(NAME, text, from), at = from + name.length;
    if (text[at] === '@') return mail(text, last, at);
    if (BEFORE.test(text[from - 1] || '')) return { to: at, part: true };
    if (name.length > LONGEST_NAME) return { to: at };
    const parts = name.split('.'), ending = parts.at(-1), low = ending.toLowerCase();
    const www = parts.length > 2 && /^www$/i.test(parts[0]) && /^\p{L}{2,}$/u.test(ending);
    // "Danke.In der Stadt" is no address, "EXAMPLE.COM" is one.
    const known = !name.includes('_') && /\p{L}/u.test(parts.at(-2)) && (ending === low || name === name.toUpperCase());
    if (!www && !(known && (sure.has(low) || short.has(low)))) return { to: at };
    const { to, over, ok } = end(text, at), path = text[at] === '/' && to > at + 1;
    const url = ok && (www || sure.has(low) || path) && opens('https://' + text.slice(from, to), name);
    return url ? { from, to, opens: url } : { to: over };
  }
  // Only the address: what a mailto: could bring along (a subject, a text, files) is left out.
  function mail(text, last, sign) {
    let from = sign;
    while (from > last && sign - from < 64 && /[\w.+'-]/.test(text[from - 1])) from--;
    while (from < sign && /[.'+-]/.test(text[from])) from++;
    const all = take(NAME, text, sign + 1), name = all.length > LONGEST_NAME ? '' : all.replace(/[_-]+$/, ''), at = sign + 1 + name.length;
    const scheme = /(?<![\p{L}\p{N}])(?:(?:e-?)?mail|mailto):$/iu.exec(text.slice(Math.max(last, from - 9), from))?.[0] || '';
    const before = scheme ? '' : text[from - 1] || '';
    const isOne = from < sign && !BEFORE.test(before) && /^[\p{L}\p{N}].*\.(?:\p{L}{2,}|xn--[a-z\d-]+)$/iu.test(name) && !/^\d+x\./.test(name) // icon@2x.png
      && !/[@=&%$\\]/.test(text[at] || '') && !/^:\S/.test(text.slice(at, at + 2)) && !take(UNSEEN, text, at);
    const url = isOne && opens('https://' + name, name);
    if (!url) return { to: sign + 1 + all.length };
    return { from: /^mailto:$/i.test(scheme) ? from - scheme.length : from, to: at, opens: `mailto:${text.slice(from, sign)}@${new URL(url).hostname}` };
  }

  // One way through the text: each step goes on behind what the last one has looked at, so
  // it takes as long as the text is, whatever stands in it.
  function find(text) {
    const all = [];
    // `last` is where the last link ends, and up to `skip` nothing counts but http://
    let at = 0, last = 0, skip = 0;
    while (all.length < MANY) {
      SIGN.lastIndex = at;
      const hit = SIGN.exec(text);
      if (!hit) break;
      const [sign] = hit;
      if (sign.length === 1 && hit.index < skip) { at = hit.index + 1; continue; }
      const one = sign === '@' ? mail(text, last, hit.index) : sign === '.' ? bare(text, at, hit.index) : full(text, hit.index, sign);
      at = Math.max(one.to, hit.index + 1);
      if (one.opens) { all.push(one); last = at; }
      else if (one.part && at >= skip) skip = at + take(WORD, text, at).length;
    }
    return all;
  }

  function into(text, words, from = 0, to = text.length) {
    const out = [], say = (a, b) => (a >= b ? [] : words?.length ? lit(text.slice(a, b), words) : [text.slice(a, b)]);
    let at = from;
    for (const x of find(text)) {
      if (x.from < at || x.to > to) continue;
      // No `href`: nothing could look the name up, drag it away or take the window there.
      out.push(...say(at, x.from), el('a', { role: 'link', tabindex: '0', 'data-opens': x.opens }, say(x.from, x.to)));
      at = x.to;
    }
    return [...out, ...say(at, to)];
  }

  // --- what a click does ------------------------------------------------------------------

  const linkAt = (e) => e.target.closest?.('a[data-opens]');
  // The app looks at it again before it opens it (open_link in main.rs).
  const go = (a) => invoke('open_link', { address: a.dataset.opens }).catch((e) => notice(e, true));
  // Whoever selects text over a link, or a word in it with two clicks, doesn't want to go there.
  document.addEventListener('click', (e) => {
    const a = linkAt(e);
    if (!a || e.detail > 1 || e.ctrlKey || (e.detail && String(getSelection()))) return;
    if (e.detail) a.blur(); // as after a click on a word beside it
    go(a);
  });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.repeat || !linkAt(e)) return;
    e.preventDefault();
    go(linkAt(e));
  });
  // Where no message has a menu of its own: on a card, below a picture.
  document.addEventListener('contextmenu', (e) => {
    const a = linkAt(e);
    if (!a || e.defaultPrevented || (selected && onSelected(e))) return;
    e.preventDefault();
    getSelection().removeAllRanges();
    menu(spot(e), 'Link', [row(a)]);
  });
  function row(a) {
    const mails = a.dataset.opens.startsWith('mailto:'), text = mails ? a.textContent.replace(/^mailto:/i, '') : a.dataset.stands || a.textContent; // of a card (preview.js) not what it says
    return { text: mails ? 'Copy address' : 'Copy link', sign: 'link', run: () => navigator.clipboard.writeText(text).catch((x) => notice(x, true)) };
  }

  return { into, find, row };
})();
