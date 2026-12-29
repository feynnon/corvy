// Places in the chat and the map, for ui-smoke.mjs: a chat with made-up people
// in a made-up town (town.mjs), and the checks.
import { join } from 'node:path';
import { gunzipSync, gzipSync } from 'node:zlib';
import { at, layer, part, square } from './town.mjs';

const ago = (min) => new Date(Date.now() - min * 60e3).toISOString();
const place = (id, from, min, where, more = {}) => ({ id, from, at: ago(min), kind: 'location', text: 'Live location: 40.0, -30.0\nhttps://maps.google.com/?q=40.0,-30.0', place: { at: where, live: true }, ...more });
const TRIP = { chat_id: '!trip:x', title: 'Weekend by the sea', network: 'whatsapp', workspace: 'private', kind: 'group', unread: 0 };
const MESSAGES = [
  place('$old', 'Ben Weber', 60 * 30, at(-9, 8)),
  ...Array.from({ length: 14 }, (_, i) => ({ id: `$t${i}`, from: i % 3 ? 'Ben Weber' : 'Mia Sommer', at: ago(300 - i * 9), text: ['Who has the tickets?', 'I do.', 'Then see you at the station!'][i % 3] })),
  place('$cafe', 'Mia Sommer', 70, at(1.5, -2.5), { text: 'Location: Café Möwe\nAnkergasse 4\nhttps://example.org/moewe\nThe one with the blue door', place: { at: at(1.5, -2.5), name: 'Café Möwe', address: 'Ankergasse 4', words: 'The one with the blue door' } }),
  place('$ben', 'Ben Weber', 34, at(4.3, -5.8)),
  place('$mia', 'Mia Sommer', 31, at(-2.2, 1.7), { picture: 'mxc://x/2' }),
  place('$me', 'me', 12, at(0.5, 0.5), { text: 'Location: Brunnen', place: { at: at(0.5, 0.5), name: 'Brunnen' } }),
  { id: '$where', from: 'Mia Sommer', picture: 'mxc://x/2', at: ago(8), kind: 'location', text: 'Location: Somewhere by the pier', place: { name: 'Somewhere by the pier' } },
];

// What the app does for maps. `here`: whether the squares are on this Mac.
const it = { on: () => false, here: false, asked: [], squares: [], opened: [], serve: null, fails: false };
export const mapsAreOn = (on) => { it.on = on; };
export function locating(cmd, args) {
  if (cmd === 'open_place') { it.opened.push(args.messageId); return {}; }
  if (cmd !== 'load_map') return undefined;
  if (!it.on()) return { on: false };
  if (it.fails) throw 'the map service doesn’t answer';
  it.asked.push([args.lat, args.long]);
  it.here = true;
  return { on: true };
}
// media://localhost/map/14/1/2, or null: not there
export function mapSquare(path) {
  const [z, x, y] = path.slice('map/'.length).split('/').map(Number);
  it.squares.push(path);
  if (!it.on() || !it.here) return null;
  return it.serve ? it.serve(z, x, y) : square(z, x, y);
}

export async function locations({ page, check, out, chats, slowly, switchMaps, open }) {
  const card = (id) => page.locator(`[id="m-${id}"]`), ground = (id) => card(id).locator('.ground');
  const atlas = page.locator('dialog.atlas');
  const settled = () => page.waitForTimeout(350);
  // How much of a map has a colour of tokens.css, in the scheme of this run.
  const has = (canvas, colour) => canvas.evaluate((c, colour) => {
    const probe = document.body.appendChild(document.createElement('i'));
    probe.style.color = `var(--map-${colour})`;
    const [r, g, b] = getComputedStyle(probe).color.match(/\d+/g).map(Number);
    probe.remove();
    const { data } = c.getContext('2d').getImageData(0, 0, c.width, c.height);
    let n = 0;
    for (let i = 0; i < data.length; i += 4) if (Math.abs(data[i] - r) + Math.abs(data[i + 1] - g) + Math.abs(data[i + 2] - b) < 9) n++;
    return n / (c.width * c.height);
  }, colour);

  const chat = { ...TRIP, last_activity: ago(8), last_message: { from: 'Mia Sommer', kind: 'location', text: 'Somewhere by the pier' } };
  chats.push(chat);
  slowly.set(TRIP.chat_id, () => ({ chat: { ...chat, members: ['Mia Sommer', 'Ben Weber'] }, messages: MESSAGES, more_before: false }));
  await page.evaluate(() => refresh());
  await open('Weekend');
  await settled();

  // Off, as it is from the start.
  check((await page.locator('.map').count()) === 0 && it.squares.length === 0 && it.asked.length === 0, 'without maps nobody is asked for one, and none is drawn');
  const said = (await card('$mia').innerText()).replace(/\s+/g, ' ');
  check(said.includes('Live location') && /Mia was here at \d.*\. Follow it in WhatsApp on your phone\./.test(said) && !/40\.|google|https/.test(said), 'a live location says who was where it begins and when, without numbers and links: ' + said);
  check(!(await card('$old').innerText()).includes('Follow it'), 'one that is long over can’t be followed any more');
  const cafe = (await card('$cafe').innerText()).replace(/\s+/g, ' ');
  check(['Café Möwe', 'Ankergasse 4', 'The one with the blue door'].every((w) => cafe.includes(w)) && !cafe.includes('https'), 'a place has its name, its address and what was written with it');
  check((await card('$where').locator('button.file').count()) === 0 && (await card('$where').innerText()).includes('Somewhere by the pier'), 'a place without coordinates is only a name');
  await page.screenshot({ path: join(out, '9-places-off.png') });
  await card('$cafe').locator('.file').click();
  check((await page.locator('.menu [role=menuitem]').allInnerTexts()).map((t) => t.split('\n')[0]).join() === 'Open in Maps,Show places on a map here', 'a click offers the Maps app and the setting');
  await page.getByRole('menuitem', { name: 'Open in Maps' }).click();
  await card('$cafe').locator('.file').click();
  await page.getByRole('menuitem', { name: /Show places/ }).click();
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Show places on a map');
  const about = await page.locator('.srow[data-id=maps]').innerText();
  check(it.opened.join() === '$cafe' && about.includes('Leaves this Mac') && about.includes('OpenFreeMap'), 'the settings open at the switch, which says who learns what');

  // On.
  await page.keyboard.press('Space');
  await page.waitForFunction(() => state.status.maps === true);
  check(it.asked.length === 0, 'turning it on loads nothing yet');
  await open('Weekend');
  await ground('$me').waitFor();
  await page.waitForFunction(() => document.querySelectorAll('.map.there').length >= 2);
  await settled();
  const old = () => it.asked.some((a) => a.every((n, i) => Math.abs(n - MESSAGES[0].place.at[i]) < 0.002));
  check(!old() && it.asked.length < 5, `only what is looked at is loaded (${it.asked.length} of 5)`);
  const canvas = ground('$mia').locator('canvas');
  check((await has(canvas, 'house')) > 0.05 && (await has(canvas, 'road')) > 0.05, 'the card has a map with houses and streets');
  const pinned = await ground('$mia').evaluate((g) => { const m = g.getBoundingClientRect(), p = g.querySelector('.pin').getBoundingClientRect(); return [p.x - m.x, p.y - m.y, m.width, m.height].map(Math.round); });
  check(Math.abs(pinned[0] - 182) < 3 && pinned[1] > 94 && pinned[1] < 120 && pinned[2] === 364 && pinned[3] === 188, 'the pin is in the middle of it ' + pinned);
  check((await ground('$mia').innerText()).includes('OpenFreeMap © OpenMapTiles Data from OpenStreetMap'), 'whose map it is stands on it');
  await page.screenshot({ path: join(out, '9-places.png') });
  const again = it.squares.length;
  check(await page.evaluate(() => { const c = document.querySelector('[id="m-$mia"] canvas'); drawMessages(); return document.querySelector('[id="m-$mia"] canvas') === c && c.isConnected; }), 'drawing the chat anew keeps the map');
  await settled();
  check(it.squares.length === again, 'and reads nothing twice');
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await page.waitForFunction(() => document.querySelector('[id="m-$old"] .map.there'));
  check(old(), 'an older one is loaded once it is scrolled to');

  // Large, with the others.
  await page.evaluate(() => { $('msgs').scrollTop = 1e6; });
  await ground('$mia').click();
  await atlas.waitFor();
  await page.waitForFunction(() => document.querySelector('.atlas .map.there'));
  await settled();
  check((await atlas.locator('.tagged').allInnerTexts()).sort().join() === 'Ben,Mia' && (await atlas.locator('.folk button').count()) === 2, 'large it has everyone who began to share around that time, not who did the day before');
  const inside = await atlas.evaluate((d) => { const m = d.querySelector('.map').getBoundingClientRect(), f = d.querySelector('.folk').getBoundingClientRect(); return [...d.querySelectorAll('.pin')].every((p) => { const r = p.getBoundingClientRect(); return r.x > m.x + 20 && r.x < m.right - 20 && r.y > m.y + 40 && r.y < m.bottom - 10 && !(r.x < f.right && r.y > f.y); }); });
  check(inside, 'and all of them are in sight');
  check((await atlas.locator('.about').innerText()).startsWith('Mia Sommer was here'), 'at the top it says whose place it is');
  await page.screenshot({ path: join(out, '9-places-large.png') });
  const apart = () => atlas.evaluate((d) => { const [a, b] = [...d.querySelectorAll('.pin')].map((p) => p.getBoundingClientRect()); return Math.hypot(a.x - b.x, a.y - b.y); });
  const near = await apart();
  await page.keyboard.press('+');
  await settled();
  const nearer = await apart();
  await page.keyboard.press('-');
  await settled();
  check(Math.abs(nearer / near - 2) < 0.05 && Math.abs((await apart()) / near - 1) < 0.05, 'plus and minus go nearer and farther');
  await atlas.locator('.folk button', { hasText: 'Ben' }).click();
  await settled();
  check((await atlas.locator('.about').innerText()).startsWith('Ben Weber was here'), 'a click on a name goes there');
  await atlas.locator('.stage').focus();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(100);
  check(it.opened.at(-1) === '$ben', '↩ opens that place in the Maps app');
  // Moved to where nothing was loaded yet.
  const before = it.asked.length;
  const box = await atlas.locator('.map').boundingBox();
  await page.mouse.move(box.x + 900, box.y + 300);
  await page.mouse.down();
  await page.mouse.move(box.x + 400, box.y + 320, { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(900);
  check(it.asked.length === before, 'where the map is there already, moving it asks for nothing');
  it.here = false;
  await page.evaluate(() => map.forget());
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(300);
  check(it.asked.length === before, 'where it isn’t, it waits until the map stands still');
  await page.waitForFunction(() => document.querySelector('.atlas .map.there'));
  check(it.asked.length === before + 1, 'and then has it loaded once');
  await page.keyboard.press('Escape');
  check(!(await atlas.isVisible()) && (await page.locator('.atlas .map').count()) === 0, 'esc closes it');

  // Squares that are damaged, or made to do harm: the window goes on.
  let seed = 7;
  const random = (n) => { seed = (seed * 48271) % 2147483647; return seed % n; };
  const bent = (z, x, y) => {
    const b = Buffer.from(square(z, x, y));
    // Some broken as they come, most inside, where the packing no longer notices.
    if (!random(4)) { for (let i = 0; i < 5; i++) b[random(b.length)] = random(256); return random(2) ? b : b.subarray(0, random(b.length)); }
    const raw = gunzipSync(b);
    for (let i = 0; i < 40; i++) raw[random(raw.length)] = random(256);
    return gzipSync(raw);
  };
  const zigzag = (n) => Array.from({ length: n }, (_, i) => [i % 2 ? 4000 : 90, (i * 37) % 4096]);
  const full = gzipSync(Buffer.from(layer('transportation', [{ type: 2, about: { class: 'motorway' }, points: zigzag(60e3) }])));
  const tooMany = gzipSync(Buffer.from(part(3, [...part(1, [...Buffer.from('building')]), ...Array.from({ length: 200e3 }, () => part(2, [])).flat(), ...part(5, 4096)])));
  const bomb = gzipSync(Buffer.alloc(60 << 20));
  const endless = gzipSync(Buffer.from(layer('water', [{ type: 3, about: {}, points: [[0, 0], [2 ** 31, 2 ** 31], [-(2 ** 31), 5]] }])));
  const names = gzipSync(Buffer.from(layer('place', [{ type: 1, about: { class: '__proto__', name: '<img src=x onerror=alert(1)>' }, points: [[2000, 2000]] }, { type: 1, about: { class: 'town', name: '<b>bold</b>', rank: 1 }, points: [[2000, 2500]] }])));
  const errors = [];
  const slowest = async (serve) => {
    it.serve = serve;
    await page.evaluate(() => map.forget());
    await ground('$mia').click();
    await page.waitForTimeout(900);
    const worst = await page.evaluate(async () => {
      let worst = 0;
      for (let i = 0; i < 12; i++) {
        const t = performance.now();
        document.querySelector('.atlas').dispatchEvent(new KeyboardEvent('keydown', { key: ['ArrowLeft', '+', 'ArrowUp', '-'][i % 4], bubbles: true }));
        await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
        document.querySelector('.atlas canvas').getContext('2d').getImageData(0, 0, 1, 1); // drawn for good
        worst = Math.max(worst, performance.now() - t);
      }
      return Math.round(worst);
    }).catch((e) => { errors.push(e); return Infinity; });
    await page.keyboard.press('Escape');
    return worst;
  };
  const took = {};
  for (const [what, serve] of Object.entries({ usual: null, damaged: bent, full: () => full, 'too many': () => tooMany, bomb: () => bomb, endless: () => endless, names: () => names, nonsense: () => Buffer.from('<html>') })) took[what] = await slowest(serve);
  check(!errors.length && Object.values(took).every((ms) => ms < 1000), 'no square holds the window up, whatever is in it ' + JSON.stringify(took));
  check((await page.locator('img[src=x]').count()) === 0, 'and a name on the map is only drawn');
  it.serve = null;

  // Nobody answers.
  it.here = false;
  it.fails = true;
  await page.evaluate(() => map.forget());
  await ground('$mia').click();
  await atlas.getByText('The map could not be loaded.').waitFor();
  check((await atlas.locator('.pin').count()) === 2, 'without a connection it says so, and the names stay');
  it.fails = false;
  await page.keyboard.press('Escape');

  // Off again, also by a command: the maps go.
  await ground('$mia').click();
  await switchMaps(false);
  await page.evaluate(() => refreshStatus());
  await page.waitForFunction(() => !document.querySelector('.map'));
  const asked = it.squares.length + it.asked.length;
  await settled();
  check(!(await atlas.isVisible()) && (await card('$mia').locator('.file').count()) === 1 && it.squares.length + it.asked.length === asked, 'turned off, all maps are gone and nobody is asked');
  chats.splice(chats.indexOf(chat), 1);
  slowly.delete(TRIP.chat_id);
  await page.evaluate(() => refresh());
}
