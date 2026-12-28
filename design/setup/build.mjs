// Draws the first screen in four versions, three moments each, with the app's
// own colours and parts: setup.html (self-contained), setup-day.webp and
// setup-night.webp. C is what app/ui/setup.js does.
//
//   node design/setup/build.mjs
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { join, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url)), app = join(here, '..', '..', 'app');
const { webkit } = createRequire(join(app, 'package.json'))('playwright-core');

const NETS = { whatsapp: 'WhatsApp', signal: 'Signal', slack: 'Slack', facebook: 'Messenger', instagram: 'Instagram' };
const ids = Object.keys(NETS);
let css = '';
for (const f of ['tokens.css', 'style.css', 'setup.css']) css += await readFile(join(app, 'ui', f), 'utf8');
for (const n of ids) css = css.replace(`url(networks/${n}.svg)`, `url(data:image/svg+xml;base64,${(await readFile(join(app, 'ui/networks', n + '.svg'))).toString('base64')})`);
// On the page there are many of them: a class instead of the id.
css = css.replaceAll('#start[open]', '.start').replaceAll('#start', '.start');

const kbd = '<kbd class="fill" aria-hidden="true">↩</kbd>';
const blue = (t) => `<button class="btn fill">${t}${kbd}</button>`;
const btn = (t) => `<button class="btn">${t}</button>`;
const logo = (n) => `<span class="network" data-network="${n}"></span>`;
const tick = '<svg viewBox="0 0 16 16" class="kind"><path d="M3.2 8.6l3 3 6.6-7"/></svg>';
const done = `<span class="done">${tick}Connected</span>`;
const bar = (v) => `<progress max="5" value="${v}"></progress>`;
const hint = (n) => (['whatsapp', 'signal'].includes(n) ? 'Scan a code with your phone' : 'Log in with your account');
const PHONE = 'A window opens with a code. On your phone: WhatsApp → Settings → Linked devices → Link a device.';
const INTRO = 'Connect an app. Its chats are copied here and kept up to date in the background, also while this window is closed. They stay on this Mac.';
const RISK = '<p class="fine">Most networks don’t allow apps like this one and may restrict an account that uses one.</p>';
const row = (n, right, text = hint(n), more = '') => `<li>${logo(n)}<div class="what"><div class="name">${NETS[n]}</div><div class="hint">${text}</div>${more}</div>${right}</li>`;
const list = (first) => `<ul class="networks">${first}${ids.slice(1).map((n) => row(n, btn('Connect'))).join('')}</ul>`;
const page = (title, text, rest, cls = '') => `<div class="start ${cls}"><div class="page"><h1>${title}</h1><p>${text}</p>${rest}</div></div>`;

// A made-up code: it leads nowhere.
let seed = 7;
const dots = Array.from({ length: 25 * 25 }, (_, i) => {
  const x = i % 25, y = (i / 25) | 0;
  const eye = [[0, 0], [18, 0], [0, 18]].map(([a, b]) => [x - a, y - b]).find(([a, b]) => a >= -1 && a <= 7 && b >= -1 && b <= 7);
  seed = (seed * 1103515245 + 12345) % 2147483648;
  const on = eye ? (Math.max(Math.abs(eye[0] - 3), Math.abs(eye[1] - 3)) === 3 || Math.max(Math.abs(eye[0] - 3), Math.abs(eye[1] - 3)) < 2) : seed % 100 < 48;
  return on ? `M${x} ${y}h1v1h-1z` : '';
}).join('');
const code = `<svg class="code" viewBox="-2 -2 29 29"><path fill="#fff" d="M-2-2h29v29h-29z"/><path d="${dots}"/></svg>`;

const side = (first) => `<nav class="side"><div class="label" style="padding-top:8px">Networks</div>${ids.map((n, i) => `<button><span class="what" style="display:flex;gap:8px;align-items:center">${logo(n)}${NETS[n]}</span><span class="count">${i ? 'connect' : first}</span></button>`).join('')}</nav>`;
const inWindow = (first, right) => `<div class="app" style="height:100%">${side(first)}<div class="col">No chats yet.</div><div class="right">${right}</div></div>`;
const two = (now, right) => `<div class="start two"><div class="left"><h1>Your chats, on this Mac</h1><p>Copied here, kept up to date, sent nowhere.</p><ul class="networks">${ids.map((n, i) => `<li class="${i ? '' : 'on'}">${logo(n)}<div class="what"><div class="name">${NETS[n]}</div></div>${i ? '' : now}</li>`).join('')}</ul></div><div class="right">${right}</div></div>`;

const PICK = 'C', MOMENTS = ['Beim ersten Öffnen', 'Nach dem Klick', 'Angemeldet'];
const VERSIONS = [
  ['C', 'Alles auf einer Seite', 'Ein Klick auf Connect richtet den Mac ein und öffnet gleich die Anmeldung. Kein eigener Einrichtungsschritt, alle Netze und ihr Stand auf einen Blick. So ist es gebaut.', MOMENTS, [
    page('Your chats, on this Mac', INTRO, list(row('whatsapp', blue('Connect'))) + RISK),
    page('Your chats, on this Mac', INTRO, list(row('whatsapp', '', 'Starting the store for your chats…', bar(2))) + RISK),
    page('Your chats, on this Mac', INTRO, list(row('whatsapp', done, 'Its chats are being copied.')) + `<div class="last"><span class="hint">The first chats arrive within minutes.</span>${blue('Show my chats')}</div>` + RISK),
  ]],
  ['A', 'Schritt für Schritt', 'Eine Sache je Seite: erst einrichten, dann anmelden. Am ruhigsten, aber zwei Klicks mehr, und das erste Warten kommt, bevor man etwas davon hat.', ['Beim ersten Öffnen', 'Nach dem Klick', 'Danach'], [
    page('Your chats, on this Mac', 'Messages from WhatsApp, Signal and other apps are copied here and kept up to date in the background. They stay on this Mac.', `<div class="mid">${blue('Set up this Mac')}</div>`, 'one'),
    page('Setting up this Mac', 'Starting the store for your chats…', bar(2), 'one'),
    page('Connect WhatsApp', 'On your phone: WhatsApp → Settings → Linked devices → Link a device. Then scan the code.', `<div class="mid">${btn('Another app')}${blue('Show the code')}</div>${RISK}`, 'one'),
  ]],
  ['B', 'Im normalen Fenster', 'Kein eigener Bildschirm: Das Fenster ist leer, die Netze stehen links, rechts steht, was zu tun ist. Man lernt sofort, wo alles ist, sieht aber zuerst viel Leeres.', MOMENTS, [
    inWindow('connect', `<h1>No chats yet</h1><p>${INTRO}</p>${blue('Connect WhatsApp')}`),
    inWindow('…', `<h1>Getting this Mac ready</h1><p>Starting the store for your chats…</p>${bar(2)}`),
    inWindow('0', '<h1>WhatsApp is connected</h1><p>The first chats arrive within minutes. Connect the next app on the left.</p>'),
  ]],
  ['D', 'Zwei Spalten, Code im Fenster', 'Links die Netze, rechts der Code und wo man ihn scannt: kein zweites Fenster. Am schönsten für WhatsApp und Signal; Slack, Messenger und Instagram brauchen trotzdem ihr Anmeldefenster, und die Anmeldung müsste umgebaut werden.', MOMENTS, [
    two('', `<h1>WhatsApp</h1><p>${hint('whatsapp')}.</p>${blue('Connect')}${RISK}`),
    two('', `${code}<p>On your phone: WhatsApp → Settings → Linked devices → Link a device.</p>`),
    two(done, `<h1>WhatsApp is connected</h1><p>The first chats arrive within minutes.</p>${blue('Show my chats')}`),
  ]],
];

const html = `<!doctype html>
<html lang="de"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Corvy: erster Bildschirm, vier Fassungen</title>
<style>${css}
/* the page around them */
html, body { height: auto; }
body { padding: 32px; background: var(--side); }
main { max-width: 1400px; margin: 0 auto; }
main > header { display: flex; justify-content: space-between; align-items: start; gap: 24px; max-width: none; }
main h1.top { margin: 0 0 4px; font-size: 22px; } .lead { margin: 0; color: var(--soft); max-width: 72ch; }
section { margin-top: 40px; } section h2 { margin: 0; font-size: 17px; display: flex; gap: 8px; align-items: center; }
section > p { margin: 4px 0 16px; color: var(--soft); max-width: 90ch; }
.pick { padding: 0 8px; border-radius: var(--r-tag); background: var(--me); color: var(--me-text); font-size: 12px; line-height: 20px; }
.boards { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 16px; }
figure { margin: 0; container-type: inline-size; } figcaption { margin-top: 8px; color: var(--muted); font-size: 12px; }
.win { position: relative; width: 100%; aspect-ratio: 760 / 560; border: 1px solid var(--line); border-radius: 10px; overflow: hidden; background: var(--pane); }
.win > .in { width: 760px; height: 560px; transform-origin: 0 0; transform: scale(calc(100cqw / 760px)); }
.win button { pointer-events: none; }
/* what only the versions need */
.start { height: 100%; padding-top: 40px; overflow: hidden; }
.one { padding-top: 176px; } .one .page { max-width: 400px; text-align: center; } .one .mid { display: flex; justify-content: center; gap: 8px; } .one .fine { margin-top: 24px; }
.win h1 { font-size: var(--size-title); font-weight: 600; margin: 0 0 8px; } .win p { color: var(--soft); margin: 0 0 16px; }
.win .side { width: 200px; } .col { width: 200px; padding: 24px 16px; border-right: 1px solid var(--line); background: var(--bg); color: var(--muted); }
.app > .right { flex: 1; padding: 176px 40px 0; background: var(--pane); }
.app .btn.fill { border-color: transparent; background: var(--me); color: var(--me-text); font-size: 12px; height: 28px; padding: 0 8px 0 12px; }
.app progress { display: block; appearance: none; width: 100%; height: 4px; border-radius: 2px; overflow: hidden; background: var(--chip); }
progress::-webkit-progress-bar { background: var(--chip); } progress::-webkit-progress-value { background: var(--accent); }
.two.start { grid-template-columns: 300px 1fr; justify-items: stretch; padding: 0; }
.two .left { height: 100%; padding: 40px 24px; background: var(--side); border-right: 1px solid var(--line); }
.two .networks { border: 0; background: none; padding: 0; } .two .networks li { min-height: 40px; border-radius: var(--r); } .two .networks li.on { background: var(--active); }
.two .right { padding: 160px 64px 0; } .two .fine { margin-top: 24px !important; } .code { display: block; width: 216px; border-radius: var(--r); margin: -88px 0 16px; }
</style></head><body><main>
<header><div><h1 class="top">Erster Bildschirm: vier Fassungen</h1><p class="lead">Was jemand sieht, der die App zum ersten Mal öffnet. Farben, Schrift und Teile sind die der App; der Code ist erfunden.</p></div><button class="btn" id="mode">Tag / Nacht</button></header>
${VERSIONS.map(([id, name, why, moments, boards]) => `<section id="${id}"><h2>${id} · ${name}${id === PICK ? '<span class="pick">Empfehlung</span>' : ''}</h2><p>${why}</p><div class="boards">${boards.map((b, i) => `<figure><div class="win"><div class="in">${b}</div></div><figcaption>${moments[i]}</figcaption></figure>`).join('')}</div></section>`).join('\n')}
</main><script>document.getElementById('mode').onclick = () => { const r = document.documentElement; const dark = r.style.colorScheme ? r.style.colorScheme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches; r.style.colorScheme = dark ? 'light' : 'dark'; };</script></body></html>
`;
await writeFile(join(here, 'setup.html'), html);

const browser = await webkit.launch();
for (const [scheme, name] of [['light', 'day'], ['dark', 'night']]) {
  const p = await browser.newPage({ viewport: { width: 1464, height: 900 }, colorScheme: scheme, deviceScaleFactor: 1.5 });
  await p.setContent(html);
  const png = join(tmpdir(), `setup-${name}.png`);
  await p.screenshot({ path: png, fullPage: true });
  execFileSync('cwebp', ['-quiet', '-q', '88', png, '-o', join(here, `setup-${name}.webp`)]);
}
await browser.close();
