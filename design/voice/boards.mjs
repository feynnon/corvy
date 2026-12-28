// Four ways to record a voice message and to dictate, each in five states, as
// one page. A is what the app does; its parts come from the app's own styles.
//
//   node design/voice/boards.mjs OUT.html      # and OUT-day.webp, OUT-night.webp (needs cwebp)
import { readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { join, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'app');
const read = (f) => readFileSync(join(app, 'ui', f), 'utf8');
const out = process.argv[2];

const paths = Object.fromEntries([...read('app.js').matchAll(/^ {2}(\w+): '(M[^']+)'/gm)].map((m) => [m[1], m[2]]));
const sign = (k) => `<svg class="kind" data-kind="${k}" viewBox="0 0 16 16" aria-hidden="true"><path d="${paths[k]}"/></svg>`;
const kbd = (k, c = '') => (k ? `<kbd class="${c}">${k}</kbd>` : '');
const tool = (k, word, key) => `<button type="button" class="tool" aria-label="${word}">${sign(k)}<span class="word">${word}</span>${kbd(key)}</button>`;
const bare = (k, word, key) => `<button type="button" class="tool" aria-label="${word}">${sign(k)}${kbd(key)}</button>`;
const named = (word, key) => `<button type="button" class="tool named">${word}${kbd(key)}</button>`;
const send = (word = 'Send') => `<button type="submit">${word}${kbd('↩', 'fill')}</button>`;
const bars = (n, from = 0) => Array.from({ length: n }, (_, i) => { const t = i + from, h = 2 + 19 * Math.abs(Math.sin(t * 0.9) * 0.6 + Math.sin(t * 0.23) * 0.4) ** 1.2; return `M${i * 4 + 2} ${(12 - h / 2).toFixed(1)}v${h.toFixed(1)}`; }).join('');
const levels = (n = 60) => `<svg class="levels" viewBox="0 0 ${n * 4} 24" preserveAspectRatio="xMaxYMid slice"><path d="${bars(n, 9)}"/></svg>`;
const player = `<div class="sound"><button type="button" class="play" aria-label="Play">${sign('play')}</button><span class="wave"><svg viewBox="0 0 176 24" preserveAspectRatio="none"><path d="${bars(44)}"/></svg></span><span class="time">0:14</span></div>`;
const on = (word = 'Recording') => `<span class="on">${word}</span><span class="time">0:07</span>`;
const strip = (...x) => `<div class="strip">${x.join('')}</div>`;
const how = (text, bad, ...x) => `<div class="how${bad ? ' failed' : ''}"><span>${text}</span>${x.join('')}</div>`;
const text = (t, soft) => `<div class="words${soft ? ' soft' : ''}">${t}</div>`;
const row = (...x) => `<div class="row2"><div id="place"></div>${x.join('')}</div>`;
const card = (take, words, buttons, cls = '') => `<form class="compose ${cls}">${take ? `<div id="take">${take}</div>` : ''}${words}${buttons}</form>`;
const withText = '<label class="with"><input type="checkbox" checked> With text</label>';

const SAID = 'I’ll be there at eight and bring the drinks. Could you take care of the keys?';
const EMPTY = text('Reply on Signal', true);
const MEETING = 'Sokki is in a meeting and can’t write anything down until it is over.';
const NOT_ALLOWED = 'Corvy may not use the microphone. Allow it in System Settings, then record again.';
const two = tool('audio', 'Voice', '⌘D') + tool('dictate', 'Dictate', '⇧⌘D');

const STATES = ['Ruhe', 'Aufnahme', 'Fertig, mit Text', 'Text geht gerade nicht', 'Mikrofon nicht erlaubt'];
const VERSIONS = [
  { letter: 'A', name: 'Zwei Knöpfe im Feld', pick: true,
    about: 'Sprachnachricht und Diktieren haben je einen Knopf und eine Taste. Die Aufnahme liegt über dem Text, beides gehört sichtbar zusammen.',
    states: [
      card('', EMPTY, row(two, send())),
      card(strip(on(), levels(), named('Discard', 'esc'), named('Stop', '⌘D')), text('What you say will be here as text', true), row(send())),
      card(strip(player, withText, bare('close', 'Discard', 'esc')), text(SAID), row(send())),
      card(strip(player, withText, bare('close', 'Discard', 'esc')) + how(MEETING, true, named('Try again')), text('Write its text yourself, or send it without', true), row(send())),
      card(how(NOT_ALLOWED, true, named('Open System Settings'), bare('close', 'Dismiss', 'esc')), EMPTY, row(two, send())),
    ] },
  { letter: 'B', name: 'Ein Mikrofon, danach wählen',
    about: 'Nur ein Knopf. Nach dem Sprechen wählst du: Stimme und Text, nur Stimme oder nur Text. Diktieren braucht damit einen Schritt mehr.',
    states: [
      card('', EMPTY, row(tool('audio', 'Speak', '⌘D'), send())),
      card(strip(on(), levels(), named('Discard', 'esc'), named('Stop', '⌘D')), '', '', 'only'),
      card(strip(player, bare('close', 'Discard', 'esc')), text(SAID), `<div class="row2"><div class="seg"><button aria-pressed="true">Voice and text</button><button aria-pressed="false">Voice</button><button aria-pressed="false">Text</button></div><div id="place"></div>${send()}</div>`),
      card(strip(player, bare('close', 'Discard', 'esc')) + how(MEETING, true, named('Try again')), '', `<div class="row2"><div class="seg"><button aria-pressed="false" class="off">Voice and text</button><button aria-pressed="true">Voice</button><button aria-pressed="false" class="off">Text</button></div><div id="place"></div>${send()}</div>`),
      card(how(NOT_ALLOWED, true, named('Open System Settings'), bare('close', 'Dismiss', 'esc')), EMPTY, row(tool('audio', 'Speak', '⌘D'), send())),
    ] },
  { letter: 'C', name: 'Kapsel über dem Feld',
    about: 'Wie das Diktat in T3 Code: Die Aufnahme schwebt als Kapsel über dem Feld, das Feld bleibt, wie es ist. Sie verdeckt dafür die letzte Nachricht.',
    states: [
      card('', EMPTY, row(two, send())),
      `<div class="pill">${on()}${levels(26)}${bare('close', 'Discard', 'esc')}${bare('settle', 'Stop', '⌘D')}</div>` + card('', EMPTY, row(send())),
      `<div class="pill">${player}${withText}${bare('close', 'Discard', 'esc')}</div>` + card('', text(SAID), row(send())),
      `<div class="pill">${player}${withText}${bare('close', 'Discard', 'esc')}</div><div class="pill said">${how('No text: Sokki is in a meeting.', true, named('Try again'))}</div>` + card('', EMPTY, row(send())),
      `<div class="pill said">${how('Corvy may not use the microphone.', true, named('Open System Settings'), bare('close', 'Dismiss', 'esc'))}</div>` + card('', EMPTY, row(two, send())),
    ] },
  { letter: 'D', name: 'Wie im Messenger',
    about: 'Solange das Feld leer ist, steht statt Send das Mikrofon. Die fertige Nachricht erscheint so, wie sie ankommt. Der Text darin ist schwerer zu ändern.',
    states: [
      card('', '', `<div class="row2">${tool('dictate', 'Dictate', '⇧⌘D')}<div class="line">${text('Reply on Signal', true)}</div><button type="submit" class="mic" aria-label="Record">${sign('audio')}${kbd('⌘D', 'fill')}</button></div>`, 'flat'),
      card('', '', `<div class="row2">${named('Discard', 'esc')}<div class="line" id="take">${strip(on(), levels(40))}</div>${send()}</div>`, 'flat'),
      `<div class="msg me">${player}${SAID}</div>` + card('', '', `<div class="row2">${named('Discard', 'esc')}${named('Edit text')}<div id="place"></div>${withText}${send()}</div>`, 'flat'),
      `<div class="msg me">${player}</div>` + card('', '', `<div class="row2">${named('Discard', 'esc')}<div class="line" id="take">${how('No text: Sokki is in a meeting.', true, named('Try again'))}</div>${send()}</div>`, 'flat'),
      card('', '', `<div class="row2"><div class="line" id="take">${how('Corvy may not use the microphone.', true, named('Open System Settings'))}</div><button type="submit" class="mic" aria-label="Record">${sign('audio')}${kbd('⌘D', 'fill')}</button></div>`, 'flat'),
    ] },
];

const page = `<!doctype html>
<html lang="de"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Corvy: Sprachnachrichten und Diktieren, vier Fassungen</title>
<style>${read('tokens.css')}
${read('style.css').replace(/^.*networks\/.*$/gm, '')}
html, body { height: auto; overflow: auto; }
body { display: block; margin: 0; padding: 32px 24px 40px; background: var(--side); color: var(--text); font: 13px/1.4 var(--font); }
main { max-width: 1240px; margin: 0 auto; }
h1 { margin: 0 0 6px; font-size: 24px; line-height: 32px; }
main > p { max-width: 80ch; margin: 0 0 24px; color: var(--soft); font-size: 15px; line-height: 22px; }
.boards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 540px), 1fr)); gap: 20px; }
.board { padding: 20px; border: 1px solid var(--line); border-radius: 16px; background: var(--pane); }
.board.pick { outline: 2px solid var(--accent); }
.board h2 { display: flex; align-items: center; gap: 10px; margin: 0 0 4px; font-size: 17px; line-height: 24px; }
.board h2 span { padding: 0 10px; border-radius: 99px; background: var(--me); color: var(--me-text); font-size: 12px; line-height: 22px; }
.board > p { min-height: 60px; margin: 0 0 8px; color: var(--soft); line-height: 20px; }
.board h3 { margin: 16px 0 6px; font-size: 12px; line-height: 16px; color: var(--muted); font-weight: 600; }
.board form.compose { width: 100%; margin: 0; }
.words { padding: 0 8px; margin-bottom: 10px; line-height: 20px; } .words.soft { color: var(--muted); }
.compose.only { padding: 10px 8px; } .compose.only #take:not(:empty) { margin: 0; }
.compose .off { opacity: .4; }
.compose .seg button { flex: none; white-space: nowrap; }
.pill { display: flex; align-items: center; gap: 4px; width: fit-content; max-width: 100%; margin: 0 auto 8px; padding: 5px 8px; border: 1px solid var(--line); border-radius: 99px; background: var(--bubble); box-shadow: 0 6px 20px -6px rgb(0 0 0 / .3); }
.pill .on, #take .on { display: flex; align-items: center; gap: 8px; margin-left: 8px; font-weight: 600; } .pill .on::before { content: ''; width: 9px; height: 9px; border-radius: 50%; background: var(--alert); }
.pill > .time { min-width: 32px; margin: 0 4px; color: var(--soft); font-variant-numeric: tabular-nums; }
.pill .levels { width: 104px; height: 24px; margin-right: 6px; fill: none; stroke: var(--soft); stroke-width: 2; stroke-linecap: round; }
.pill .sound { margin: 0; border: 0; background: none; padding: 0 6px 0 0; } .pill .sound .play { border-radius: 50%; }
.pill .tool, .compose .tool { all: unset; box-sizing: border-box; flex-shrink: 0; display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 5px 0 6px; border-radius: 8px; color: var(--soft); font-size: 12px; white-space: nowrap; } .tool .kind { width: 16px; height: 16px; } .tool.named { padding: 0 8px; font-weight: 600; } .tool.named:has(kbd) { padding-right: 5px; }
.pill .with { display: flex; align-items: center; gap: 6px; margin: 0 6px; color: var(--soft); font-size: 12px; white-space: nowrap; } .with input { margin: 0; accent-color: var(--me); }
.pill.said { border-radius: 12px; } .pill .how { display: flex; align-items: center; gap: 8px; font-size: 12px; } .pill .how::before { content: ''; align-self: stretch; width: 2px; margin: 4px 0; background: var(--alert); }
.compose.flat { padding: 7px; } .flat .line { flex: 1; min-width: 0; } .flat .words { margin: 0; } .flat #take:not(:empty) { margin: 0; } .flat #take .strip { min-height: 30px; }
.compose .mic { padding: 0 6px 0 10px; } .mic .kind { width: 16px; height: 16px; }
.board .msg.me { margin: 0 0 8px auto; max-width: 340px; }
</style></head><body><main>
<h1>Sprachnachrichten und Diktieren: vier Fassungen</h1>
<p>Jede Fassung zeigt dieselben fünf Zustände. In allen geht der Text von selbst mit und lässt sich für eine Nachricht abschalten. A ist schon eingebaut; sag einfach „B“, „C“ oder „D“, wenn dir etwas anderes besser gefällt.</p>
<div class="boards">${VERSIONS.map((v) => `<section class="board${v.pick ? ' pick' : ''}"><h2>${v.letter} · ${v.name}${v.pick ? '<span>Empfehlung</span>' : ''}</h2><p>${v.about}</p>${v.states.map((s, i) => `<h3>${STATES[i]}</h3>${s}`).join('')}</section>`).join('')}</div>
</main></body></html>
`;
writeFileSync(out, page);

const { webkit } = createRequire(join(app, 'package.json'))('playwright-core');
const browser = await webkit.launch();
for (const [name, colorScheme] of [['day', 'light'], ['night', 'dark']]) {
  const p = await browser.newPage({ viewport: { width: 1288, height: 900 }, deviceScaleFactor: 2, colorScheme });
  await p.goto(pathToFileURL(out).href);
  const png = out.replace(/\.html$/, `-${name}.png`);
  await p.screenshot({ path: png, fullPage: true });
  execFileSync('cwebp', ['-quiet', '-q', '82', png, '-o', png.replace(/png$/, 'webp')]);
}
await browser.close();
