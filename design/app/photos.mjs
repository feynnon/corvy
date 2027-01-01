// A made-up chat full of pictures, for shoot.mjs: WITH=photos OPEN=lake. Nobody here is real,
// and the pictures are drawn by the functions below, in the sizes photos have.
import { MEMBERS, MESSAGES, CHATS } from './people.mjs';

// The same numbers every time, so a picture is the same in every shot.
const dice = (seed) => () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
const svg = (w, h, inside) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${inside}</svg>`;
const sky = (id, ...stops) => `<linearGradient id="${id}" x2="0" y2="1">${stops.map(([at, c]) => `<stop offset="${at}" stop-color="${c}"/>`).join('')}</linearGradient>`;
// What makes it look taken, not drawn: soft grain, and darker towards the corners.
const taken = (w, h, more = 0.16, dark = 0.3) => `<filter id="grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".7" numOctaves="2" seed="4"/><feColorMatrix values="0 0 0 0 .5  0 0 0 0 .5  0 0 0 0 .5  .5 .5 0 0 -.38"/></filter><rect width="${w}" height="${h}" filter="url(#grain)" opacity="${more}"/><radialGradient id="corners" cx=".5" cy=".45" r=".8"><stop offset=".55" stop-opacity="0"/><stop offset="1" stop-opacity="${dark}"/></radialGradient><rect width="${w}" height="${h}" fill="url(#corners)"/>`;

// A line of hills from the left to the right, `rough` by so much.
function ridge(w, y, rough, seed, parts = 48) {
  const r = dice(seed), p = [r() * 6, r() * 6, r() * 6];
  let d = `M-5 ${y}`;
  for (let i = 0; i <= parts; i++) {
    const t = i / parts;
    const up = Math.sin(t * 5 + p[0]) * 0.55 + Math.sin(t * 11 + p[1]) * 0.28 + Math.sin(t * 23 + p[2]) * 0.14 + (r() - 0.5) * 0.16;
    d += `L${(t * (w + 10) - 5).toFixed(0)} ${(y - up * rough).toFixed(0)}`;
  }
  return d;
}
const hill = (w, to, y, rough, seed, fill, more = '') => `<path d="${ridge(w, y, rough, seed)}V${to}H-5z" fill="${fill}" ${more}/>`;
function firs(w, y, size, seed, fill, n) {
  const r = dice(seed);
  let d = '';
  for (let i = 0; i < n; i++) {
    const x = r() * w, s = size * (0.55 + r() * 0.75), b = y + r() * size * 0.25;
    d += `M${x.toFixed(0)} ${(b - s).toFixed(0)}l${(s * 0.1).toFixed(0)} ${(s * 0.34).toFixed(0)}h-${(s * 0.05).toFixed(0)}l${(s * 0.11).toFixed(0)} ${(s * 0.3).toFixed(0)}h-${(s * 0.05).toFixed(0)}l${(s * 0.12).toFixed(0)} ${(s * 0.4).toFixed(0)}h-${(s * 0.46).toFixed(0)}l${(s * 0.12).toFixed(0)} -${(s * 0.4).toFixed(0)}h-${(s * 0.05).toFixed(0)}l${(s * 0.11).toFixed(0)} -${(s * 0.3).toFixed(0)}h-${(s * 0.05).toFixed(0)}z`;
  }
  return `<path d="${d}" fill="${fill}"/>`;
}

// Far hills behind a lake that mirrors them.
function lake(w, h, { top, low, water, hills, sun, at = 0.5, seed = 7, trees, more = '' }) {
  const y = h * at, land = hills.map((c, i) => hill(w, y + 2, y - h * (0.17 - i * 0.055), h * (0.1 - i * 0.022), seed + i * 13, c)).join('') + (trees ? firs(w, y, h * 0.11, seed + 5, trees, 70) + `<rect y="${y - 4}" width="${w}" height="8" fill="${trees}"/>` : '');
  const glow = sun ? `<radialGradient id="sun"><stop stop-color="${sun[2]}" stop-opacity=".95"/><stop offset=".14" stop-color="${sun[2]}" stop-opacity=".7"/><stop offset="1" stop-color="${sun[2]}" stop-opacity="0"/></radialGradient><circle cx="${w * sun[0]}" cy="${h * sun[1]}" r="${h * 0.34}" fill="url(#sun)"/>` : '';
  const above = `<rect width="${w}" height="${y + 1}" fill="url(#sky)"/>${glow}${land}`;
  return svg(w, h, `<defs>${sky('sky', [0, top], [1, low])}${sky('water', [0, water[0]], [1, water[1]])}<clipPath id="up"><rect width="${w}" height="${y}"/></clipPath><filter id="waves" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".004 .09" numOctaves="2" seed="${seed}"/><feDisplacementMap in="SourceGraphic" scale="${h * 0.03}" xChannelSelector="R" yChannelSelector="G"/><feGaussianBlur stdDeviation="2 5"/></filter><g id="above" clip-path="url(#up)">${above}</g></defs><use href="#above"/><g transform="translate(${-0.05 * w} ${-0.1 * y}) scale(1.1)" filter="url(#waves)"><g transform="translate(0 ${2 * y}) scale(1 -1)"><use href="#above"/></g><rect y="${y}" width="${w}" height="${h - y}" fill="url(#water)" opacity=".62"/></g><rect y="${y - 2}" width="${w}" height="5" fill="#fff" opacity=".22"/>${more}${taken(w, h)}`);
}
// A jetty that leads out onto it.
function jetty(w, h, at) {
  const y = h * at, [l, r, tl, tr] = [w * 0.16, w * 0.9, w * 0.47, w * 0.55], n = 26;
  let boards = '';
  for (let i = 0; i < n; i++) {
    const a = (i / n) ** 2.1, b = ((i + 1) / n) ** 2.1, x = (t, from, to) => to + (from - to) * t, at2 = (t) => y + (h - y) * t;
    boards += `<path d="M${x(a, l, tl)} ${at2(a)}H${x(a, r, tr)}L${x(b, r, tr)} ${at2(b) - (b - a) * 90}H${x(b, l, tl)}z" fill="${i % 3 ? (i % 2 ? '#8a7462' : '#7c6858') : '#95806d'}"/>`;
  }
  return `<path d="M${tl} ${y}H${tr}L${r} ${h}H${l}z" fill="#3a2f2b"/>${boards}<path d="M${tl - 6} ${y}v-34h9v34zM${tr} ${y}v-34h9v34zM${w * 0.3} ${h * 0.86}v-230h34v230zM${w * 0.79} ${h * 0.86}v-230h34v230z" fill="#4a3c35"/>`;
}
function mountains(w, h, { top, low, far, near, snow, seed = 3, meadow = '#5f7a4b', sun }) {
  const peaks = [0, 1, 2].map((i) => { const y = h * (0.5 + i * 0.1), d = ridge(w, y, h * (0.26 - i * 0.06), seed + i * 31, 64); return `<path d="${d}V${h}H-5z" fill="${[far, near, meadow][i]}"/>${snow && i < 2 ? `<path d="${d}V${h}H-5z" fill="url(#snow${i})"/>` : ''}`; });
  return svg(w, h, `<defs>${sky('sky', [0, top], [0.7, low])}<linearGradient id="snow0" gradientUnits="userSpaceOnUse" y1="${h * 0.2}" y2="${h * 0.56}"><stop stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><linearGradient id="snow1" gradientUnits="userSpaceOnUse" y1="${h * 0.38}" y2="${h * 0.6}"><stop stop-color="#fff" stop-opacity=".9"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><filter id="rock" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".011 .009" numOctaves="5" seed="${seed}"/><feColorMatrix values="0 0 0 0 .08  0 0 0 0 .1  0 0 0 0 .16  1.6 0 0 0 -.62"/></filter><clipPath id="land"><path d="${ridge(w, h * 0.5, h * 0.26, seed, 64)}V${h}H-5z"/></clipPath>${sky('meadow', [0, meadow], [1, '#2e4128'])}</defs><rect width="${w}" height="${h}" fill="url(#sky)"/>${sun ? `<circle cx="${w * sun[0]}" cy="${h * sun[1]}" r="${h * 0.05}" fill="#fff" opacity=".9"/><circle cx="${w * sun[0]}" cy="${h * sun[1]}" r="${h * 0.16}" fill="#fff" opacity=".18"/>` : ''}${peaks[0]}${peaks[1]}<g clip-path="url(#land)"><rect width="${w}" height="${h}" filter="url(#rock)" opacity=".8"/></g>${hill(w, h, h * 0.79, h * 0.05, seed + 9, 'url(#meadow)')}${firs(w, h * 0.83, h * 0.13, seed + 2, '#1e3226', 46)}${hill(w, h, h * 0.93, h * 0.04, seed + 4, '#35502f')}${taken(w, h)}`);
}
function rockets(w, h) {
  const r = dice(11);
  const burst = (x, y, size, c) => Array.from({ length: 46 }, (_, i) => { const a = i / 46 * 6.283, l = size * (0.72 + r() * 0.4); return `<path d="M${x + Math.cos(a) * l * 0.28} ${y + Math.sin(a) * l * 0.28}Q${x + Math.cos(a) * l * 0.8} ${y + Math.sin(a) * l * 0.7} ${x + Math.cos(a) * l} ${y + Math.sin(a) * l + size * 0.16}" stroke="${c}" stroke-width="${2 + r() * 3}" opacity="${0.45 + r() * 0.5}"/><circle cx="${x + Math.cos(a) * l}" cy="${y + Math.sin(a) * l + size * 0.16}" r="${3 + r() * 4}" fill="#fff" opacity=".85"/>`; }).join('');
  const all = `<g fill="none" stroke-linecap="round">${burst(w * 0.34, h * 0.27, h * 0.24, '#ffcf7a')}${burst(w * 0.66, h * 0.2, h * 0.17, '#ff8fa3')}${burst(w * 0.79, h * 0.38, h * 0.12, '#9fd0ff')}</g>`;
  return svg(w, h, `<defs>${sky('sky', [0, '#070a1c'], [0.7, '#22264a'], [1, '#4a3a55'])}<filter id="soft"><feGaussianBlur stdDeviation="26"/></filter></defs><rect width="${w}" height="${h}" fill="url(#sky)"/><g filter="url(#soft)" opacity=".8">${all}</g>${all}${hill(w, h, h * 0.66, h * 0.05, 21, '#10121f')}${Array.from({ length: 60 }, () => `<rect x="${r() * w}" y="${h * (0.66 + r() * 0.05)}" width="7" height="6" fill="#ffd98a" opacity="${0.4 + r() * 0.6}"/>`).join('')}<rect y="${h * 0.72}" width="${w}" height="${h * 0.28}" fill="#0c0e1b"/><g opacity=".34" transform="translate(0 ${h * 1.16}) scale(1 -.6)" filter="url(#soft)">${all}</g>${taken(w, h, 0.22)}`);
}
function forest(w, h) {
  const r = dice(5), trunk = (x, wide, c) => `<path d="M${x} 0l${wide * 0.12} ${h}h${wide}l-${wide * 0.1} -${h}z" fill="${c}"/>`;
  const row = (n, wide, c) => Array.from({ length: n }, () => trunk(r() * w, wide * (0.7 + r() * 0.6), c)).join('');
  return svg(w, h, `<defs>${sky('sky', [0, '#cfd9de'], [1, '#f4f1ea'])}${sky('ground', [0, '#e6e7e8'], [1, '#fbfbfa'])}<filter id="far"><feGaussianBlur stdDeviation="7"/></filter></defs><rect width="${w}" height="${h}" fill="url(#sky)"/><g filter="url(#far)">${row(26, 26, '#aab6ba')}${row(14, 44, '#85938f')}</g><path d="M0 ${h * 0.66}Q${w * 0.5} ${h * 0.6} ${w} ${h * 0.67}V${h}H0z" fill="url(#ground)"/>${row(7, 84, '#4f4740')}<path d="M${w * 0.47} ${h * 0.635}Q${w * 0.64} ${h * 0.76} ${w * 0.1} ${h}H${w * 0.92}Q${w * 0.78} ${h * 0.76} ${w * 0.53} ${h * 0.635}z" fill="#cfd2d6"/>${taken(w, h)}`);
}
// On white: where the time on a picture is hardest to read.
const cup = (w, h) => svg(w, h, `<defs><radialGradient id="wall" cx=".4" cy=".3" r="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#eeefF1"/></radialGradient>${sky('tea', [0, '#9a5a2b'], [1, '#6b3515'])}<filter id="soft"><feGaussianBlur stdDeviation="28"/></filter></defs><rect width="${w}" height="${h}" fill="url(#wall)"/><ellipse cx="${w * 0.55}" cy="${h * 0.79}" rx="${w * 0.34}" ry="${h * 0.05}" fill="#000" opacity=".2" filter="url(#soft)"/><ellipse cx="${w * 0.48}" cy="${h * 0.76}" rx="${w * 0.33}" ry="${h * 0.06}" fill="#f6f6f7" stroke="#d9dade" stroke-width="5"/><path d="M${w * 0.69} ${h * 0.44}c${w * 0.2} 0 ${w * 0.2} ${h * 0.22} -${w * 0.03} ${h * 0.21}" fill="none" stroke="#e3e5e9" stroke-width="34"/><path d="M${w * 0.24} ${h * 0.38}c0 ${h * 0.24} ${w * 0.06} ${h * 0.37} ${w * 0.24} ${h * 0.37}s${w * 0.24} -${h * 0.13} ${w * 0.24} -${h * 0.37}z" fill="#3f5f8a"/><path d="M${w * 0.24} ${h * 0.38}c0 ${h * 0.24} ${w * 0.06} ${h * 0.37} ${w * 0.15} ${h * 0.365}c-${w * 0.06} -${h * 0.1} -${w * 0.07} -${h * 0.25} -${w * 0.06} -${h * 0.365}z" fill="#fff" opacity=".18"/><ellipse cx="${w * 0.48}" cy="${h * 0.38}" rx="${w * 0.24}" ry="${h * 0.055}" fill="#35507a"/><ellipse cx="${w * 0.48}" cy="${h * 0.386}" rx="${w * 0.215}" ry="${h * 0.044}" fill="url(#tea)"/>${taken(w, h, 0.05, 0.05)}`);
function table(w, h) {
  const r = dice(17), plate = (x, y, s, food) => `<circle cx="${x + 18}" cy="${y + 26}" r="${s}" fill="#000" opacity=".28" filter="url(#soft)"/><circle cx="${x}" cy="${y}" r="${s}" fill="#f1efe9"/><circle cx="${x}" cy="${y}" r="${s * 0.74}" fill="#e4e1d8"/>${food}`;
  const loaf = (x, y, s) => `<ellipse cx="${x}" cy="${y}" rx="${s}" ry="${s * 0.56}" fill="#a8672f" transform="rotate(-18 ${x} ${y})"/><ellipse cx="${x}" cy="${y - 8}" rx="${s * 0.9}" ry="${s * 0.45}" fill="#c98a48" transform="rotate(-18 ${x} ${y})"/>${[-0.5, -0.1, 0.3].map((k) => `<path d="M${x + k * s} ${y - s * 0.34 - k * 30}l${s * 0.2} ${s * 0.56}" stroke="#f0d2a0" stroke-width="16" stroke-linecap="round"/>`).join('')}`;
  return svg(w, h, `<defs>${sky('wood', [0, '#6d4a31'], [1, '#4a2f1f'])}<filter id="soft"><feGaussianBlur stdDeviation="18"/></filter></defs><rect width="${w}" height="${h}" fill="url(#wood)"/>${Array.from({ length: 9 }, (_, i) => `<path d="M0 ${h * i / 8 + r() * 30}H${w}" stroke="#341f13" stroke-width="5" opacity=".6"/>`).join('')}${plate(w * 0.5, h * 0.44, w * 0.33, loaf(w * 0.5, h * 0.44, w * 0.25))}${plate(w * 0.17, h * 0.8, w * 0.2, Array.from({ length: 16 }, () => `<circle cx="${w * (0.17 + (r() - 0.5) * 0.2)}" cy="${h * 0.8 + (r() - 0.5) * w * 0.2}" r="${w * 0.02}" fill="#8f2339"/>`).join(''))}${plate(w * 0.84, h * 0.82, w * 0.21, `<circle cx="${w * 0.84}" cy="${h * 0.82}" r="${w * 0.14}" fill="#d9a53b"/><circle cx="${w * 0.82}" cy="${h * 0.81}" r="${w * 0.1}" fill="#eac25d"/>`)}${plate(w * 0.86, h * 0.13, w * 0.15, `<circle cx="${w * 0.86}" cy="${h * 0.13}" r="${w * 0.105}" fill="#54301b"/>`)}${taken(w, h)}`);
}
const words = (w, h, lines, { ground = '#fff', ink = '#1b1d28', size = 34, x = 40, y = 70, gap = 1.5 } = {}) => svg(w, h, `<rect width="${w}" height="${h}" fill="${ground}"/><g font-family="-apple-system, Helvetica, sans-serif" fill="${ink}">${lines.map(([t, bold, c], i) => `<text x="${x}" y="${y + i * size * gap}" font-size="${size}" font-weight="${bold ? 600 : 400}" ${c ? `fill="${c}"` : ''}>${t}</text>`).join('')}</g>`);
const list = ['Packliste', '', 'Stirnlampe', 'Thermoskanne', 'Karte 1:25 000', 'Steigeisen', 'Erste Hilfe', 'Brot, Käse, Äpfel', 'Schokolade', 'Ersatzhandschuhe', 'Sonnencreme', 'Kocher und Gas', 'Topf, zwei Tassen', 'Hüttenschlafsack', 'Ladekabel', 'Bargeld für die Hütte', 'Skat'];

const PHOTOS = {
  jetty: [1600, 2000, lake(1600, 2000, { top: '#8fa9c4', low: '#f5d9bd', water: ['#dcc0ab', '#4f6a84'], hills: ['#a9b2c6', '#8193ab', '#5d738c'], sun: [0.62, 0.36, '#fff1d6'], at: 0.46, seed: 9, trees: '#3d5266', more: jetty(1600, 2000, 0.5) })],
  peaks: [2400, 1600, mountains(2400, 1600, { top: '#5d8fc4', low: '#dbe8f2', far: '#7f8ea8', near: '#55657d', snow: true, seed: 12, sun: [0.8, 0.17] })],
  view: [4000, 900, lake(4000, 900, { top: '#3b4a7c', low: '#f3a56f', water: ['#d9825c', '#2b2f52'], hills: ['#8d6a86', '#5c4a70', '#33304f'], sun: [0.7, 0.5, '#ffe2a8'], at: 0.66, seed: 4 })],
  table: [1500, 2000, table(1500, 2000)],
  ticket: [600, 300, words(600, 300, [['Hinfahrt', 1], ['Sa. 2. Januar, 8:42'], ['Gleis 4, Wagen 12'], ['Ankunft 11:07', 0, '#3b6b75']], { ground: '#f4f6fb', size: 38, y: 84 })],
  list: [1179, 2556, words(1179, 2556, list.map((t, i) => [t, !i]), { size: 66, x: 90, y: 260, gap: 1.95 })],
  rockets: [1920, 1080, rockets(1920, 1080)],
  forest: [1080, 1920, forest(1080, 1920)],
  cup: [1600, 1200, cup(1600, 1200)],
  dusk: [1600, 1200, lake(1600, 1200, { top: '#2f2f5c', low: '#e88f74', water: ['#b96c66', '#1f2240'], hills: ['#7d5876', '#473c60'], sun: [0.3, 0.44, '#ffd9a0'], seed: 23, trees: '#1b1c33' })],
  noon: [1200, 1600, mountains(1200, 1600, { top: '#3f78b5', low: '#cfe2ee', far: '#8494ab', near: '#5a6a80', snow: true, seed: 41, meadow: '#7a9a55' })],
  green: [1600, 1200, lake(1600, 1200, { top: '#a9cbe0', low: '#eef3ea', water: ['#8fb3a6', '#2c5a55'], hills: ['#8fb09f', '#5d8a74', '#3c6b57'], seed: 31, trees: '#23463a' })],
};

const at = (day, time) => new Date(`2026-12-${day}T${time}:00`).toISOString();
const from = (who) => (who === 'me' ? { from: 'me' } : { from: { paula: 'Paula Weber', ben: 'Ben Weber', lea: 'Lea Krause' }[who], picture: who });
let n = 0;
const ids = new Map(); // a message → what its picture shows
function photo(who, when, what, more = {}) {
  const id = `$p${n++}`, [w, h] = PHOTOS[what], video = more.duration;
  ids.set(id, what);
  const { duration, ...rest } = more;
  return { id, ...from(who), ...when, kind: video ? 'video' : 'image', attachment: { name: `IMG_${n}.${video ? 'mp4' : 'jpg'}`, type: video ? 'video/mp4' : 'image/jpeg', w, h, size: 2_400_000, ...(video ? { duration, still: true } : {}) }, ...rest };
}
const words2 = (who, when, text, more = {}) => ({ id: `$p${n++}`, ...from(who), ...when, text, ...more });
const T = (time, day = 28) => ({ at: at(day, time) });
// As they come in one message: the same time to the millisecond.
const together = (who, time, all, text) => { const when = { at: at(28, time), ts: new Date(at(28, time)).getTime() + 321 }; return [...all.map((w) => photo(who, when, ...[w].flat())), ...(text ? [words2(who, when, text)] : [])]; };

const steg = photo('paula', T('08:14'), 'jetty', { text: 'Heute früh auf dem Steg. So still war es hier schon lange nicht mehr 😌' });
export const LAKE = [
  steg,
  words2('paula', T('09:02'), 'Wir frühstücken um zehn, kommt einfach dazu'),
  photo('ben', T('09:20'), 'peaks', { reactions: [{ emoji: '😍', from: 'me' }, { emoji: '❤️', from: 'Lea Krause' }] }),
  photo('me', T('09:31'), 'cup', { text: 'Bin gleich da' }),
  photo('me', T('09:33'), 'view', { reactions: [{ emoji: '🔥', from: 'Paula Weber' }] }),
  photo('ben', T('10:05'), 'table', { reply_to: { id: '$x', from: 'Paula Weber', text: 'Wir frühstücken um zehn, kommt einfach dazu' }, text: 'Das Brot ist noch warm! Wir fangen schon mal an, sonst bleibt für die anderen nichts übrig. Lea bringt den Käse mit, und wer mag, kann danach mit auf die Runde um den See, zwei Stunden etwa.' }),
  photo('lea', T('10:12'), 'ticket', { picture_text: 'Hinfahrt\nSa. 2. Januar, 8:42\nGleis 4, Wagen 12\nAnkunft 11:07' }),
  photo('lea', T('10:13'), 'ticket', { picture_text: 'Hinfahrt\nSa. 2. Januar, 8:42\nGleis 4, Wagen 12\nAnkunft 11:07', text: 'Diesen Zug nehme ich' }),
  photo('lea', T('10:20'), 'list', { picture_text: list.filter(Boolean).join('\n') }),
  photo('me', T('11:02'), 'cup'),
  photo('me', T('11:40'), 'rockets', { duration: 21000 }),
  photo('paula', T('12:10'), 'forest', { duration: 74000, text: 'Der Weg ist frei' }),
  ...together('ben', '13:05', ['noon', 'table']),
  ...together('me', '13:20', ['jetty', 'dusk', 'cup']),
  ...together('paula', '14:30', ['peaks', 'green', 'dusk', 'jetty', 'noon', 'cup'], 'Die schönsten von gestern'),
  { id: '$gone', ...from('ben'), ...T('15:01'), kind: 'image', missing: { why: 'phone' } },
  words2('me', T('15:10'), 'Schön wars!'),
];
CHATS.unshift({ chat_id: 'lake', title: 'Neujahr am See', network: 'whatsapp', kind: 'group', workspace: 'private', unread: 0, state: 'pinned', last_activity: at(28, '15:10'), picture: 'hills', reactions: { each: 1, only: null }, files: true, last_message: { from: 'me', text: 'Schön wars!' } });
MESSAGES.lake = LAKE;
MEMBERS.lake = ['Paula Weber', 'Ben Weber', 'Lea Krause'];
export const drawn = (id) => PHOTOS[ids.get(id.replace('still/', ''))]?.[2];
