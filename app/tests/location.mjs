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

// Too far apart for one map, and on both sides of where the day changes.
const FAR = [place('$west', 'Mia Sommer', 40, [12, -44]), place('$east', 'Ben Weber', 35, [12, 47])];
const DATELINE = [place('$left', 'Mia Sommer', 40, [-24, 179.99]), place('$right', 'Ben Weber', 35, [-24, -179.99])];
// One in the lower left corner, where the names stand.
const CORNERS = [place('$low', 'Mia Sommer', 40, at(-6, 4)), place('$high', 'Ben Weber', 35, at(9, -5)), place('$between', 'Lea Krause', 33, at(-5.5, 2.5))];
// More areas in one chat than the window keeps squares of.
const TOUR = Array.from({ length: 40 }, (_, i) => place(`$stop${i}`, 'Mia Sommer', 60 * 24 * 3 - i, [30 - i * 1.3, -50 + i * 1.7]));

// What the app does for maps. `here`: around which places there is one on this
// Mac, as many squares of it as the app loads.
const it = { on: () => false, here: [], asked: [], squares: [], had: new Set(), opened: [], licences: 0, serve: null, everywhere: false, lost: false, fails: false, takes: 0 };
const spot = ([lat, long]) => [(long + 180) / 360 * 16384, (1 - Math.asinh(Math.tan(lat * Math.PI / 180)) / Math.PI) / 2 * 16384];
const isHere = (z, ...at) => it.everywhere || it.here.some((p) => spot(p).every((n, i) => { const by = 2 ** (14 - z), d = Math.abs(Math.floor(n / by) - at[i]); return Math.min(d, 2 ** z - d) <= (z > 11 ? 5 / by : 1); }));
export const mapsAreOn = (on) => { it.on = on; };
export function locating(cmd, args) {
  if (cmd === 'open_place') { it.opened.push(args.messageId); return {}; }
  if (cmd === 'open_licence') { it.licences++; return {}; }
  if (cmd !== 'load_map') return undefined;
  if (!it.on()) return { on: false };
  if (it.fails) throw 'the map service doesn’t answer';
  it.asked.push([args.lat, args.long]);
  const done = () => { it.here.push([args.lat, args.long]); return { on: true }; };
  return it.takes ? new Promise((r) => setTimeout(() => r(done()), it.takes)) : done();
}
// media://localhost/map/14/1/2, or null: not there
export function mapSquare(path) {
  const [z, x, y] = path.slice('map/'.length).split('/').map(Number);
  it.squares.push(path);
  if (!it.on() || it.lost || !isHere(z, x, y)) return null;
  it.had.add(path);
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

  const made = [];
  function add(id, title, messages) {
    const chat = { ...TRIP, chat_id: id, title, last_activity: messages.at(-1).at, last_message: { from: 'Mia Sommer', kind: 'location', text: messages.at(-1).text.split('\n')[0].replace('Location: ', '') } };
    chats.push(chat);
    made.push(chat);
    slowly.set(id, () => ({ chat: { ...chat, members: ['Mia Sommer', 'Ben Weber'] }, messages, more_before: false }));
  }
  add(TRIP.chat_id, TRIP.title, MESSAGES);
  const by = (a, b) => a.every((n, i) => Math.abs(n - b[i]) < 0.002);
  // From the start, without having set anything.
  it.here = [at(0, 0)];
  await page.evaluate(() => refresh());
  await open('Weekend');
  await page.waitForFunction(() => document.querySelector('.map.there'));
  check(it.on() && it.asked.length > 0, 'a place is on a map without turning anything on');

  // Off.
  await switchMaps(false);
  await page.evaluate(() => refreshStatus());
  await page.waitForFunction(() => !document.querySelector('.map'));
  await page.evaluate(() => map.forget());
  Object.assign(it, { here: [], asked: [], squares: [], had: new Set() });
  await open('Weekend');
  await settled();
  check((await page.locator('.map').count()) === 0 && it.squares.length === 0 && it.asked.length === 0, 'without maps nobody is asked for one, and none is drawn');
  const said = (await card('$mia').innerText()).replace(/\s+/g, ' ');
  check(said.includes('Live location') && /Mia was here at \d.*\. Follow it in WhatsApp on your phone\./.test(said) && !/40\.\d|google|https/.test(said), 'a live location says who was where it begins and when, without numbers and links: ' + said);
  check(!(await card('$old').innerText()).includes('Follow it'), 'one that is long over can’t be followed any more');
  const cafe = (await card('$cafe').innerText()).replace(/\s+/g, ' ');
  check(['Café Möwe', 'Ankergasse 4', 'The one with the blue door'].every((w) => cafe.includes(w)) && !cafe.includes('https'), 'a place has its name, its address and what was written with it');
  check((await card('$where').locator('button.thing').count()) === 0 && (await card('$where').innerText()).includes('Somewhere by the pier'), 'a place without coordinates is only a name');
  await page.screenshot({ path: join(out, '9-places-off.png') });
  await card('$cafe').locator('button.thing').click();
  check((await page.locator('.menu [role=menuitem]').allInnerTexts()).map((t) => t.split('\n')[0]).join() === 'Open in Maps,Show places on a map here', 'a click offers the Maps app and the setting');
  await page.getByRole('menuitem', { name: 'Open in Maps' }).click();
  await card('$cafe').locator('button.thing').click();
  await page.getByRole('menuitem', { name: /Show places/ }).click();
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Show places on a map');
  const about = await page.locator('.srow[data-id=maps]').innerText();
  check(it.opened.join() === '$cafe' && about.includes('Leaves this Mac') && about.includes('OpenFreeMap') && about.includes('near which large city'), 'the settings open at the switch, which says who learns what');

  // On.
  await page.keyboard.press('Space');
  await page.waitForFunction(() => state.status.maps === true);
  check(it.asked.length === 0, 'turning it on loads nothing yet');
  await open('Weekend');
  await ground('$me').waitFor();
  await page.waitForFunction(() => document.querySelectorAll('.map.there').length >= 2);
  await settled();
  const old = () => it.asked.some((a) => a.every((n, i) => Math.abs(n - MESSAGES[0].place.at[i]) < 0.002));
  check(MESSAGES.filter((m) => m.place?.live !== undefined || m.place?.at).every((m) => it.asked.every((a) => Math.hypot(a[0] - m.place.at[0], a[1] - m.place.at[1]) < 0.1)), 'and it is asked for where the places are');
  check(!old() && it.asked.length < 5, `only what is looked at is loaded (${it.asked.length} of 5)`);
  const canvas = ground('$mia').locator('canvas');
  check((await has(canvas, 'house')) > 0.05 && (await has(canvas, 'road')) > 0.05, 'the card has a map with houses and streets');
  const pinned = await ground('$mia').evaluate((g) => { const m = g.getBoundingClientRect(), p = g.querySelector('.pin').getBoundingClientRect(); return [p.x - m.x, p.y - m.y, m.width, m.height].map(Math.round); });
  check(Math.abs(pinned[0] - 182) < 3 && pinned[1] > 94 && pinned[1] < 120 && pinned[2] === 364 && pinned[3] === 188, 'the pin is in the middle of it ' + pinned);
  check((await ground('$mia').innerText()).includes('OpenFreeMap © OpenMapTiles Data from OpenStreetMap'), 'whose map it is stands on it');
  await page.screenshot({ path: join(out, '9-places.png') });
  const [again, had] = [it.squares.length, new Set(it.had)];
  check(await page.evaluate(() => { const c = document.querySelector('[id="m-$mia"] canvas'); drawMessages(); return document.querySelector('[id="m-$mia"] canvas') === c && c.isConnected; }), 'drawing the chat anew keeps the map');
  await settled();
  check(it.squares.slice(again).every((s) => !had.has(s)), 'and reads nothing twice');
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await page.waitForFunction(() => document.querySelector('[id="m-$old"] .map.there'));
  check(old(), 'an older one is loaded once it is scrolled to');

  // Scrolled past again and again while the service takes its time.
  await switchMaps(false);
  await page.evaluate(() => refreshStatus());
  it.here = [];
  it.takes = 1500;
  await switchMaps(true);
  const calls = it.asked.length;
  await page.evaluate(async () => {
    await refreshStatus();
    const [box, frame] = [$('msgs'), () => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 40)))];
    // Not the old one first: that would be asked for, and rightly.
    for (let i = 0; i < 12; i++) { box.scrollTop = i % 2 ? 0 : 1e6; await frame(); }
    box.scrollTop = 1e6;
  });
  await settled();
  check(it.asked.length === calls + 1, `while one is on its way nothing else is asked for (${it.asked.length - calls})`);
  check((await ground('$mia').locator('.trouble').innerText()) === 'Loading the map…', 'and the card says so');
  await page.screenshot({ path: join(out, '9-places-loading.png') });
  it.takes = 200;
  it.asked.length = calls;
  await page.waitForFunction(() => [...document.querySelectorAll('.map')].filter((m) => m.matches('.there:not(.bare)')).length >= 2);
  await page.waitForTimeout(900);
  check(it.asked.length > calls && !it.asked.slice(calls).some((a) => by(a, MESSAGES[0].place.at)), 'then only what is in sight, not what was scrolled past');
  it.takes = 0;

  // Large, with the others. Nothing is here yet: it is asked for where they are.
  it.here = [];
  await page.evaluate(() => map.forget());
  const middle = [0, 1].map((i) => (at(4.3, -5.8)[i] + at(-2.2, 1.7)[i]) / 2);
  const cards = it.asked.length;
  await ground('$mia').click();
  await page.waitForFunction(() => document.querySelector('.atlas .map.there'));
  // Those in the messages behind it are gone too, and come again. Its own middle
  // is a little to the left of them: that is where the names stand.
  const others = it.asked.slice(cards).filter((a) => Math.abs(a[0] - middle[0]) > 0.002 || Math.abs(a[1] - middle[1]) > 0.01);
  check(it.asked.length - cards === others.length + 1 && others.every((a) => MESSAGES.some((m) => m.place?.at && by(a, m.place.at))), 'opened large, the map around them is loaded, not another one ' + others);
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
  await page.waitForTimeout(700); // nothing moves any more
  it.here = [];
  await page.evaluate(() => map.forget());
  await atlas.locator('.folk button', { hasText: 'Ben' }).click();
  await settled();
  check((await atlas.locator('.about').innerText()).startsWith('Ben Weber was here'), 'a click on a name goes there');
  check(by(it.asked.at(-1), at(4.3, -5.8)) && (await has(atlas.locator('canvas'), 'road')) > 0.05, 'and has the map there loaded');
  await atlas.getByRole('button', { name: 'OpenStreetMap' }).click();
  await page.waitForTimeout(100);
  check(it.licences === 1, 'whose map it is leads to its licence');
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
  it.here = [];
  await page.evaluate(() => map.forget());
  await page.keyboard.press('ArrowRight');
  await page.waitForTimeout(300);
  check(it.asked.length === before, 'where it isn’t, it waits until the map stands still');
  await page.waitForFunction(() => document.querySelector('.atlas .map.there'));
  check(it.asked.length === before + 1, 'and then has it loaded once');
  await page.keyboard.press('Escape');
  check(!(await atlas.isVisible()) && (await page.locator('.atlas .map').count()) === 0, 'esc closes it');

  // Far apart, and across the line where the day changes.
  add('!far:x', 'Greetings from afar', FAR);
  add('!line:x', 'South Sea', DATELINE);
  add('!wide:x', 'All over town', CORNERS);
  add('!tour:x', 'Round the world', TOUR);
  await page.evaluate(() => refresh());
  const shown = () => atlas.evaluate((d) => { const m = d.querySelector('.map').getBoundingClientRect(); return [...d.querySelectorAll('.pin')].filter((p) => { const r = p.getBoundingClientRect(); return r.x > m.x && r.x < m.right && r.y > m.y && r.y < m.bottom; }).map((p) => p.querySelector('.tagged').innerText).sort().join(); });
  await open('Greetings');
  await ground('$west').click();
  await settled();
  const first = await shown();
  await atlas.locator('.folk button', { hasText: 'Ben' }).click();
  await settled();
  check(first === 'Mia' && (await shown()) === 'Ben' && by(it.asked.at(-1), [12, 47]), 'too far apart for one map, it shows the one that was clicked, and the others by name');
  await page.keyboard.press('Escape');
  await open('South Sea');
  await ground('$left').click();
  await settled();
  check((await shown()) === 'Ben,Mia', 'two on both sides of the date line are beside each other ' + (await shown()));
  await page.keyboard.press('Escape');
  await open('All over town');
  for (const [width, height] of [[1280, 800], [760, 480]]) {
    await page.setViewportSize({ width, height });
    await ground('$low').click();
    await settled();
    const under = await atlas.evaluate((d) => { const m = d.querySelector('.map').getBoundingClientRect(), f = d.querySelector('.folk').getBoundingClientRect(); return [...d.querySelectorAll('.pin')].filter((p) => { const r = p.querySelector('.avatar').getBoundingClientRect(); return (r.x < f.right && r.bottom > f.y) || r.x < m.x || r.y < m.y || r.right > m.right || r.bottom > m.bottom; }).map((p) => p.innerText); });
    check((await atlas.locator('.pin').count()) === 3 && !under.length, `nobody is under the names or outside, ${width} wide ${under}`);
    await page.keyboard.press('Escape');
  }
  await page.setViewportSize({ width: 1280, height: 800 });

  // Many areas in one chat: only what is in sight is drawn, and it comes to rest.
  await open('Round the world');
  await page.evaluate(async () => { for (let y = $('msgs').scrollHeight; y > 0; y -= 300) { $('msgs').scrollTop = y; await new Promise((r) => setTimeout(r, 30)); } });
  await page.waitForTimeout(1200);
  const quiet = it.squares.length;
  await page.waitForTimeout(1200);
  check(it.squares.length === quiet && quiet < 6000, `with ${TOUR.length} areas in a chat it comes to rest (${quiet} squares, then ${it.squares.length - quiet})`);
  // One map that needs more squares than the window keeps otherwise.
  await open('South Sea');
  it.everywhere = true;
  await page.setViewportSize({ width: 6800, height: 4200 });
  const start = it.squares.length;
  await ground('$left').click();
  await page.mouse.move(3000, 2000);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, 225);
  await page.keyboard.up('Control');
  // At rest is when nothing was asked for in 800 ms. A busy Mac takes longer to get there.
  const resting = async () => { const had = it.squares.length; await page.waitForTimeout(800); return it.squares.length === had; };
  let rests = false;
  for (const until = Date.now() + 20000; !rests && Date.now() < until;) rests = await resting();
  const times = it.squares.length - start, many = new Set(it.squares.slice(start)).size;
  check(rests && many > 170 && times < 2 * many, `one with more than 160 squares comes to rest too (${many}, asked for ${times} times)`);
  await page.keyboard.press('Escape');
  it.everywhere = false;
  await page.setViewportSize({ width: 1280, height: 800 });
  await open('Weekend');
  await settled();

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
  const overfull = gzipSync(Buffer.from(layer('transportation', [{ type: 2, about: { class: 'motorway' }, points: zigzag(150e3) }])));
  const crowd = gzipSync(Buffer.from(layer('building', Array.from({ length: 41e3 }, (_, i) => ({ type: 3, about: {}, points: [[i % 4000, 9], [i % 4000 + 5, 9], [i % 4000, 40]] })))));
  const tooMany = gzipSync(Buffer.from(part(3, [...part(1, [...Buffer.from('building')]), ...Array.from({ length: 200e3 }, () => part(2, [])).flat(), ...part(5, 4096)])));
  const bomb = gzipSync(Buffer.alloc(60 << 20));
  const endless = gzipSync(Buffer.from(layer('water', [{ type: 3, about: {}, points: [[0, 0], [2 ** 31, 2 ** 31], [-(2 ** 31), 5]] }])));
  const names = gzipSync(Buffer.from(layer('place', [{ type: 1, about: { class: '__proto__', name: '<img src=x onerror=alert(1)>' }, points: [[2000, 2000]] }, { type: 1, about: { class: 'town', name: '<b>bold</b>', rank: 1 }, points: [[2000, 2500]] }])));
  const errors = [], drawn = {};
  const slowest = async (what, serve) => {
    it.serve = serve;
    await page.evaluate(() => map.forget());
    await ground('$mia').click();
    await page.waitForTimeout(900);
    drawn[what] = await atlas.locator('.map.there').count();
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
  for (const [what, serve] of Object.entries({ usual: null, damaged: bent, full: () => full, overfull: () => overfull, crowd: () => crowd, 'too many': () => tooMany, bomb: () => bomb, endless: () => endless, names: () => names, nonsense: () => Buffer.from('<html>') })) took[what] = await slowest(what, serve);
  check(!errors.length && Object.values(took).every((ms) => ms < 1000), 'no square holds the window up, whatever is in it ' + JSON.stringify(took));
  check(['overfull', 'crowd', 'bomb', 'nonsense'].every((w) => !drawn[w]) && ['usual', 'full', 'endless', 'names'].every((w) => drawn[w]), 'one with far too much in it is left out ' + JSON.stringify(drawn));
  check((await page.locator('img[src=x]').count()) === 0, 'and a name on the map is only drawn');
  it.serve = null;

  // Nobody answers.
  it.here = [];
  it.fails = true;
  await page.evaluate(() => map.forget());
  await ground('$mia').click();
  await atlas.getByText('The map could not be loaded.').waitFor();
  check((await atlas.locator('.pin').count()) === 2, 'without a connection it says so, and the names stay');
  await page.keyboard.press('Escape');
  // The cards too, and they try again once they come back into sight.
  await switchMaps(false);
  await page.evaluate(() => refreshStatus());
  await switchMaps(true);
  await page.evaluate(() => refreshStatus());
  await ground('$mia').getByText('The map could not be loaded.').waitFor();
  it.fails = false;
  const tried = it.asked.length;
  await settled();
  check(it.asked.length === tried, 'a card says so too, and doesn’t ask on and on');
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await settled();
  await page.evaluate(() => { $('msgs').scrollTop = 1e6; });
  await ground('$mia').locator('.map.there:not(.bare)').waitFor();
  check(!(await ground('$mia').locator('.trouble').isVisible()), 'when it comes back into sight it is tried again');

  // Only so much is kept: another map took the room of this one meanwhile.
  await page.evaluate(() => { $('msgs').scrollTop = 0; });
  await settled();
  it.here = [];
  const kept = it.asked.length;
  await page.evaluate(() => { map.forget(); $('msgs').scrollTop = 1e6; });
  await page.waitForTimeout(1200);
  check(it.asked.slice(kept).some((a) => by(a, at(-2.2, 1.7))) && (await ground('$mia').locator('.map.there:not(.bare)').count()) === 1, `one that is gone from this Mac is loaded again (${it.asked.length - kept})`);
  // And if it doesn't stay, that is not tried on and on.
  it.lost = true;
  await page.evaluate(() => { map.forget(); });
  await page.waitForTimeout(600);
  const rest = it.asked.length;
  await page.waitForTimeout(1200);
  check(it.asked.length === rest, 'and one that doesn’t stay is not asked for on and on');
  it.lost = false;

  // Off again, also by a command: the maps go.
  it.here = [at(0, 0)];
  await page.evaluate(() => map.forget());
  await page.waitForFunction(() => document.querySelector('.map.there'));
  await ground('$mia').click();
  await switchMaps(false);
  await page.evaluate(() => refreshStatus());
  await page.waitForFunction(() => !document.querySelector('.map'));
  // What was asked for before that may still be on its way.
  for (let i = 0; i < 20 && !(await resting()); i++);
  const asked = it.squares.length + it.asked.length;
  await settled();
  check(!(await atlas.isVisible()) && (await card('$mia').locator('button.thing').count()) === 1 && it.squares.length + it.asked.length === asked, 'turned off, all maps are gone and nobody is asked');
  // On again: what the window had read is gone too.
  it.here = [];
  it.fails = true;
  await switchMaps(true);
  await page.evaluate(() => refreshStatus());
  await ground('$mia').waitFor();
  await settled();
  check((await page.locator('.map').count()) > 0 && (await page.locator('.map.there').count()) === 0, 'nothing of the old maps stayed in the window');
  it.fails = false;
  for (const chat of made) { chats.splice(chats.indexOf(chat), 1); slowly.delete(chat.chat_id); }
  await page.evaluate(() => refresh());
}
