// What the window says: every sentence of it stands in app/ui/words.js, with when it shows
// and what one can do then, and is short. Fails if a new one stands anywhere else, if one
// has grown, or if a word Rust gives has no sentence. Needs no browser:
//   node app/tests/words.mjs
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const LONGEST = 90, LONGEST_QUESTION = 270;
const repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const read = (file) => readFileSync(join(repo, file), 'utf8');
const all = (folder, ending) => readdirSync(join(repo, folder), { recursive: true }).filter((f) => f.endsWith(ending)).map((f) => join(folder, f)).sort();

let wrong = 0;
function check(what, found) {
  console.log(`${found.length ? 'WRONG' : 'ok'} ${what}`);
  for (const f of found) console.log(`    ${f}`);
  wrong += found.length;
}

// Every string in a file of JavaScript with its line; what is put into a template is {}.
// Comments and regular expressions aren't any.
function literals(src) {
  const out = [], templates = [];
  let i = 0, line = 1, before = '';
  const next = () => { if (src[i] === '\n') line++; return src[i++]; };
  const escaped = () => { const c = next(); return c === 'n' ? '\n' : c; };
  function template(t) { // up to its end, or to what is put in
    for (;;) {
      const c = next();
      if (c === undefined || c === '`') { out.push(t); before = '`'; return; }
      if (c === '\\') t.text += escaped();
      else if (c === '$' && src[i] === '{') { i++; t.text += '{}'; t.depth = 0; templates.push(t); before = '{'; return; } else t.text += c;
    }
  }
  while (i < src.length) {
    const c = src[i], two = src.slice(i, i + 2), inside = templates.at(-1);
    if (/\s/.test(c)) next();
    else if (two === '//') while (i < src.length && src[i] !== '\n') i++;
    else if (two === '/*') { while (src.slice(i, i + 2) !== '*/') next(); i += 2; } else if (c === '/' && !/[\w)\]}'"`]/.test(before)) {
      let set = false;
      for (i++; src[i] !== '/' || set; i++) {
        if (src[i] === '\\') i++;
        else if (src[i] === '[') set = true;
        else if (src[i] === ']') set = false;
      }
      i++;
      before = ')';
    } else if (c === "'" || c === '"') {
      const t = { line, text: '', at: i++ };
      while (src[i] !== c) t.text += src[i] === '\\' ? (i++, escaped()) : next();
      i++;
      out.push(t);
      before = c;
    } else if (c === '`') {
      i++;
      template({ line, text: '', at: i - 1 });
    } else {
      if (inside && c === '{') inside.depth++;
      if (inside && c === '}' && !inside.depth--) { i++; templates.pop(); template(inside); continue; }
      before = /\w/.test(c) ? (/\b(return|typeof|of|in|case)$/.test(src.slice(Math.max(0, i - 8), i + 1)) ? '(' : 'a') : c;
      i++;
    }
  }
  return out;
}
// Something one reads as a sentence, not as the name of a button.
const isSentence = (text) => /[a-z]{2,}\S* \S/i.test(text) && (/[a-zäöü’”\d)}][.?!]$/i.test(text.trim()) || /[a-z’”)}][.?!] [A-Z“]/.test(text));
// The strings of a file of Rust, without its tests.
const rust = (file) => read(file).split(/^#\[cfg\(test\)\]\s*\n(?:#\[.*\n)*(?:pub )?mod \w+ \{/m)[0];
const strings = (src) => [...src.replace(/^\s*\/\/.*$/gm, '').matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1].replace(/\\\n\s*/g, '').replace(/\\(.)/g, '$1'));

const table = vm.runInNewContext(`${read('app/ui/words.js')}\n({ WORDS, QUESTIONS, SAID_ELSEWHERE, why, words, fromBridge })`, { invoke: async () => {} });
const { WORDS, QUESTIONS, SAID_ELSEWHERE } = table;
const every = { ...WORDS, ...QUESTIONS };
const holes = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]);
const without = (text) => text.replace(/\{\w+\}/g, '');

// --- the table ---
check('each says when it shows, what one can do then, and the sentence', Object.entries(every)
  .filter(([, row]) => row.length !== 3 || !row.every((t) => typeof t === 'string' && t.trim())).map(([id]) => id));
check(`none is longer than ${LONGEST} characters, a question ${LONGEST_QUESTION}`, [[WORDS, LONGEST], [QUESTIONS, LONGEST_QUESTION]]
  .flatMap(([rows, most]) => Object.entries(rows).filter(([, [,, text]]) => without(text).length > most).map(([id, [,, text]]) => `${id}: ${without(text).length}: ${text}`)));
const INSIDE = /!|\b(please|sorry|oops|unfortunately|success\w*|bridges?|matrix|servers?|index\w*|sync\w*|services?|sandbox|launchd|daemon|database|token|cache\w*|error)\b/i;
check('none has a word from the inside of Corvy, begs or cheers', Object.entries(every).filter(([, [,, text]]) => INSIDE.test(text)).map(([id, [,, text]]) => `${id}: ${INSIDE.exec(text)[0]}: ${text}`));
const same = Object.entries(every).filter(([id, [,, text]]) => Object.entries(every).some(([other, [,, its]]) => other < id && its === text));
check('none is there twice', same.map(([id, [,, text]]) => `${id}: ${text}`));

// --- the window ---
const ui = all('app/ui', '.js').filter((f) => !/\/(words|emoji)\.js$/.test(f)).map((file) => ({ file, src: read(file), strings: literals(read(file)) }));
check('the window has no sentence outside of words.js', ui.flatMap(({ file, strings }) => strings.filter((s) => isSentence(s.text)).map((s) => `${file}:${s.line} ${s.text}`)));
const html = read('app/ui/index.html').replace(/<!--[^]*?-->|<(script|style)[^]*?<\/\1>/g, '');
const shown = [...html.matchAll(/>([^<>]+)<|(?:title|placeholder|aria-label)="([^"]*)"/g)].map((m) => (m[1] ?? m[2]).trim());
check('nor has index.html', shown.filter((t) => isSentence(t) && !Object.values(WORDS).some(([,, text]) => text === t)));
// What shows by itself: what stands there must come out of the table, also if it is no sentence.
const line = (src, at) => src.slice(0, at).split('\n').length;
check('notice(), toast(), trouble() and updateBar() get no text that isn’t in the table', ui.flatMap(({ file, src }) =>
  [...src.matchAll(/(?<![\w.]|function )(notice|toast|updateBar|trouble|alert|confirm)\((?:[^'"`(){}]*,)?\s*['"`][^'"`]* [^'"`]*['"`]/g)].map((m) => `${file}:${line(src, m.index)} ${m[0]}`)));

// The first argument of words(), the second of why(): names out of the table.
function argument(src, from, which) {
  let depth = 0, n = 0, start = from;
  for (let i = from; i < src.length; i++) {
    if (/['"`]/.test(src[i])) { const q = src[i]; for (i++; src[i] !== q; i++) if (src[i] === '\\') i++; continue; }
    if (/[([{]/.test(src[i])) depth++;
    else if ((src[i] === ',' && !depth) || (/[)\]}]/.test(src[i]) && !depth--)) {
      if (n++ === which) return src.slice(start, i);
      if (src[i] !== ',') return '';
      start = i + 1;
    }
  }
  return '';
}
const given = (src, name, which) => [...src.matchAll(new RegExp(`(?<![\\w.]|function )${name}\\(`, 'g'))]
  .map((m) => ({ at: m.index, arg: argument(src, m.index + m[0].length, which) }))
  .flatMap(({ at, arg }) => literals(arg.replace(/[\w.[\]'()]+ === '[^']*'/g, '')).map((t) => ({ at, id: t.text })));
const asked = ui.flatMap(({ file, src }) => [...given(src, 'words', 0), ...given(src, 'why', 1)].map((u) => ({ ...u, where: `${file}:${line(src, u.at)}` })));
const exists = (id) => id === '' || (id.includes('{}') ? Object.keys(every).some((e) => new RegExp(`^${id.replaceAll('{}', '.+')}$`).test(e)) : Object.hasOwn(every, id));
check('each name the window uses is in the table', asked.filter((u) => !exists(u.id)).map((u) => `${u.where} ${u.id}`));

// A `words` or `why` of a function's own is another one: the call would fail where nobody sees it.
// How far that reaches: to the end of the block, or of the one line after =>.
function reaches(src, from, line) {
  let depth = 0, i = from;
  for (; i < src.length; i++) {
    if (/[([{]/.test(src[i])) depth++;
    else if (/[)\]}]/.test(src[i]) ? !depth-- : line && !depth && src[i] === ';') break;
  }
  return i;
}
const hidden = (src, name) => [
  ...[...src.matchAll(new RegExp(`(?<![\\w.])${name}\\s*=(?![=>])|(?:const|let)\\s*\\{[^{}]*\\b${name}\\b[^{}:]*\\}\\s*=`, 'g'))].map((m) => [m.index, m.index + m[0].length]),
  ...[...src.matchAll(new RegExp(`(?<!\\b(?:if|for|while|switch)\\s*)\\(([^()]*(?<![\\w.])${name}\\b(?!:)[^()]*)\\)\\s*(?:\\{|=>\\s*\\{?)|(?<![\\w.])${name}\\s*=>\\s*\\{?`, 'g'))].map((m) => [m.index, m.index + m[0].length, !m[0].endsWith('{')]),
].filter(([, from, one]) => new RegExp(`(?<![\\w.])${name}\\(`).test(src.slice(from, reaches(src, from, one)))).map(([at]) => at);
check('where the window asks the table, nothing else has the name of words() or why()', ui.flatMap(({ file, src }) =>
  ['words', 'why'].flatMap((name) => hidden(src, name).map((at) => `${file}:${line(src, at)} ${name}`))));

// --- Rust ---
const sources = [...all('app/src-tauri/src', '.rs'), ...all('crates/inbox/src', '.rs')].map((file) => ({ file, strings: strings(rust(file)), src: rust(file) }));
const ours = sources.filter(({ file, src }) => file.startsWith('app/') ? /inbox::says|"starting"/.test(src) : /\bsays::|NoDictation/.test(src));
const gives = ours.flatMap(({ file, src }) => [...src.matchAll(/(?<![\w.]|fn )(?:no|because)\(\s*"([\w-]+)"|"trouble": "([\w-]+)"|\bErr\("([\w-]+)"\.into|\.context\("([a-z]+-[\w-]+)"\)/g)].map((m) => ({ file, id: m.slice(1).find(Boolean) })));
check('each word Rust gives has a sentence', gives.filter((g) => !Object.hasOwn(WORDS, g.id)).map((g) => `${g.file} ${g.id}`));
// What only the window calls gives words. What others say too is known (SAID_ELSEWHERE).
const patterns = Object.keys(SAID_ELSEWHERE);
const pieces = (text) => text.split(/\{[^}]*\}|(?<=[.:;]) |[.:]$/).map((p) => p.trim()).filter((p) => /\w{3}/.test(p) && p.length > 7);
const known = new Set(patterns.flatMap(pieces));
const LEFT = {
  'Corvy made a mistake.': 'nobody can do anything about it, so the window says that it didn’t work',
  'What you dictate isn’t sent.': 'the window never asks for that',
  'A test hears only a sound file.': 'only in a test',
  'Pasting files needs macOS.': 'there is no window elsewhere', 'Picking files needs macOS.': 'the same', 'Copying pictures needs macOS.': 'the same',
  'macOS didn’t take the picture.': 'the window says that it didn’t work',
};
check('Rust says nothing to the window alone in a sentence', sources.filter((s) => s.file.startsWith('app/')).flatMap(({ file, strings }) =>
  strings.filter((t) => isSentence(t) && /^[A-Z“]/.test(t) && !LEFT[t] && !pieces(t).every((p) => known.has(p))).map((t) => `${file} ${t}`)));
const rusts = sources.map((s) => s.src.replace(/\\\n\s*/g, '')).join('\n').replaceAll("'", '’');
// Some are put together there, out of two parts.
const isThere = (piece) => {
  const all = piece.replaceAll("'", '’').replace(/^”|:$/g, '').trim().split(' ');
  return all.some((_, n) => [all.slice(0, n), all.slice(n)].every((part) => rusts.includes(part.join(' '))));
};
check('each sentence the table knows from Rust is still said there', patterns.flatMap((p) => pieces(p).filter((piece) => !isThere(piece)).map((piece) => `${piece}  (${p})`)));
check('and has one of the window’s', Object.entries(SAID_ELSEWHERE).filter(([, id]) => typeof id === 'string' && !exists(id)).map(([p, id]) => `${id}: ${p}`));

// Whether a message the network refused may go again: the window and the index have to agree.
const listOf = (src) => strings(src.split(/\bNEVER_WENT\b[^=\n]*= /)[1]?.split(/\];?\n/)[0] || '').join('\n');
check('the window and the index have the same list of what surely never went', listOf(rust('crates/inbox/src/marks.rs')).length > 99 && listOf(rust('crates/inbox/src/marks.rs')) === listOf(read('app/ui/words.js').replaceAll("'", '"')) ? [] : ['NEVER_WENT in words.js and in marks.rs']);

// --- both ---
const named = new Set([...ui.flatMap((u) => u.strings.map((s) => s.text)), ...sources.flatMap((s) => s.strings), ...Object.values(SAID_ELSEWHERE), ...literals(read('app/ui/words.js').split('\nconst SAID_ELSEWHERE')[1]).map((s) => s.text)]);
// Some are put together in the window: did-${what}.
const parts = [...named].filter((n) => /^[a-z-]{3,}\{\}$/.test(n)).map((n) => n.slice(0, -2));
check('none is left over', Object.keys(every).filter((id) => !named.has(id) && !parts.some((p) => id.startsWith(p))));

// What stands elsewhere because it must: macOS asks with it, or the command line has it too.
const settings = rust('crates/inbox/src/settings.rs');
const abouts = [...settings.matchAll(/about: "([^"]+)",\s*field[^\n]*\n\s*(?:\w+: [^\n]*\n\s*)*?guard: (None|Some)/g)].map((m) => [m[1], m[2] === 'None' ? 150 : 310]);
const says = strings(settings.split('\nfn waits(')[1]?.split('\n}\n')[0] || '').filter((t) => / /.test(t)).map((t) => [t, 150]);
const plist = [...read('app/src-tauri/Info.plist').matchAll(/UsageDescription<\/key>\s*<string>([^<]+)/g)].map((m) => [m[1], 110]);
const login = [...read('tools/login-window/main.swift').matchAll(/(?:labelWithString: |stringValue = )"([^"]+)"/g)].map((m) => [m[1], LONGEST]);
check('the settings, what macOS asks and the window to log in are short as well', [['settings', abouts], ['what a setting waits for', says], ['Info.plist', plist], ['login window', login]]
  .flatMap(([of, texts]) => texts.length ? texts.filter(([t, most]) => without(t).length > most).map(([t]) => `${of}: ${t.length}: ${t}`) : [`${of}: nothing found`]));

// --- what the window makes of something that failed ---
const said = (e, or) => table.why(e, or).toString();
const expected = [
  [said('whatever: 404'), 'That didn’t work. Try again.'],
  [table.why('whatever: 404').title, 'whatever: 404'],
  [said('{"no":"too-many-files","most":30}'), 'Only 30 files go at once. The rest was left out.'],
  [said('{"no":"picture-not-loaded","because":"No space left on device (os error 28)"}'), 'Your disk is full. Make some room, then try again.'],
  [said('The recording can’t be read: No space left on device.'), 'Your disk is full. Make some room, then try again.'],
  [said('“a.txt” is empty.'), '“a.txt” is empty.'],
  [said('WhatsApp isn’t running right now. Try again in a moment.'), 'WhatsApp isn’t connected right now. Try again in a moment.'],
  [said('The app could not take over what runs on this Mac: Signal stopped. Everything goes on as before.', 'services-down'), ''],
  [said('Signal did not start after Corvy was updated. Nothing is lost, but nothing new arrives there. A newer version may put that right.'), 'No new messages are arriving from Signal. Try again, or restart your Mac.'],
  [said('Signal did not start. Nothing is lost, and a newer version of Corvy may put it right. A copy of everything from before is in /x/data.before', 'maybe-down'), 'No new messages are arriving from Signal. Try again, or restart your Mac.'],
  [said('the disk is nearly full (900 MB are free, it takes 1024). Nothing is lost. Make room, then open Corvy again. A copy of everything from before is in /x/data.before', 'maybe-down'), 'Your disk is nearly full. Corvy needs 1024 MB of free space.'],
  [said('/x/a.plist can\'t be written', 'maybe-down'), 'New messages may not be arriving. Try again, or restart your Mac.'],
  [said('the store for your chats and Signal did not start after Corvy was updated. Nothing new arrives. A newer version may put that right.'), 'No new messages are arriving. Try again, or restart your Mac.'],
  [said('⚠️ Your message was not bridged: the file is too large'), '⚠️ Your message wasn’t sent. The file is too large for this chat.'],
  [said('⚠️ Your message was not bridged: this Slack channel is archived'), '⚠️ Your message wasn’t sent. You can’t write in this chat.'],
  [said('⚠️ Your message was not bridged: log in to Facebook again to send media'), '⚠️ Your message wasn’t sent. You were logged out.'],
  [said('⚠️ Your message was not bridged: not connected to WhatsApp'), '⚠️ Your message wasn’t sent. There was no connection.'],
  [said('⚠️ Your message was not bridged: unexpected response status 429'), '⚠️ Your message may not have been sent. Look on your phone.'],
  [said('⚠️ Your message was not bridged: unexpected error from Slack'), '⚠️ Your message may not have been sent. Look on your phone.'],
  [said('⚠️ Your message may not have been bridged: took too long'), '⚠️ Your message may not have been sent. Look on your phone.'],
  [said('⚠️ Your vote didn’t arrive: timed out'), 'Your vote wasn’t sent.'],
  [table.fromBridge('Hello'), null],
];
check('what failed is said in the window’s words, and the reason is in the hint', expected.filter(([is, was]) => is !== was).map(([is, was]) => `${is} instead of ${was}`));

process.exit(wrong ? 1 : 0);
