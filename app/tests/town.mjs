// A made-up town in the middle of the sea, as the squares a map service sends
// (vector tiles, laid out as OpenMapTiles does). So the map can be tried, and
// shown in pictures, without a real place and without asking anyone.
//
//   square(z, x, y)   one square, packed as it comes
//   at(east, south)   latitude and longitude, in blocks from the middle
//   node tests/town.mjs FOLDER   writes all squares around it, as map.rs keeps them
import { gzipSync } from 'node:zlib';
import { mkdirSync, writeFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const MIDDLE = [6826.45, 6146.4]; // of the town, in squares of zoom 14
const BLOCK = 0.075;
const N = 11; // blocks to each side
const LANES = ['Ankergasse', 'Fährstraße', 'Netzgasse', 'Möwenweg', 'Segelmachergasse', 'Dünenweg', 'Tauwerkstraße', 'Bojengasse', 'Kompassweg', 'Strandhaferweg', 'Heringsgasse', 'Laternenweg'];

// Nothing in an old town is quite straight.
const bent = (e, s) => [(e + 0.35 * Math.sin(s * 0.55)) * BLOCK, (s + 0.4 * Math.sin(e * 0.42 + 1)) * BLOCK];
const latLong = (x, y) => [Math.atan(Math.sinh(Math.PI * (1 - 2 * y / 16384))) * 180 / Math.PI, x / 16384 * 360 - 180];
export const at = (e, s) => { const [x, y] = bent(e, s); return latLong(MIDDLE[0] + x, MIDDLE[1] + y); };

const range = (from, to, by = 1) => Array.from({ length: Math.floor((to - from) / by) + 1 }, (_, i) => from + i * by);
const river = (e) => 4.4 + 0.9 * Math.sin(e * 0.35);
const inPark = (e, s) => Math.hypot(e + 4.2, s + 3.6) < 2.3;
const wet = (e, s) => Math.abs(s - river(e)) < 0.62;
const town = (e, s) => Math.hypot(e, s) < N;

// Every shape of the town: { layer, type (1 point, 2 line, 3 area), about, points }
const shapes = (() => {
  const out = [], add = (layer, type, about, points) => out.push({ layer, type, about, points: points.map(([e, s]) => bent(e, s)) });
  const across = range(-16, 16, 0.5);
  add('water', 3, { class: 'river' }, [...across.map((e) => [e, river(e) - 0.45]), ...across.toReversed().map((e) => [e, river(e) + 0.45])]);
  add('water_name', 1, { name: 'Silberbach', class: 'river' }, [[4.6, river(4.6)]]);
  add('landcover', 3, { class: 'grass' }, range(0, 40).map((i) => [-4.2 + 2.2 * Math.cos(i * Math.PI / 20), -3.6 + 2.2 * Math.sin(i * Math.PI / 20)]));
  add('park', 1, { name: 'Löwenpark', rank: 1 }, [[-4.2, -3.6]]);
  add('water', 3, { class: 'lake' }, range(0, 20).map((i) => [-4.9 + 0.7 * Math.cos(i * Math.PI / 10), -2.8 + 0.4 * Math.sin(i * Math.PI / 10)]));
  add('transportation', 3, { class: 'path' }, [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]);
  // The streets, with a gap where the park is.
  for (const upright of [true, false]) for (const i of range(-N, N)) {
    const main = i === 0, street = !main && i % 4 === 0;
    const name = main ? (upright ? 'Lindenallee' : 'Brückenstraße') : LANES[(i + 2 * N + (upright ? 0 : 6)) % LANES.length];
    const way = main ? 'primary' : street ? 'tertiary' : 'minor';
    let piece = [];
    const done = () => { if (piece.length > 2) { add('transportation', 2, { class: way }, piece); add('transportation_name', 2, { class: way, name }, piece); } piece = []; };
    for (const k of range(-N, N, 0.5)) {
      const [e, s] = upright ? [i, k] : [k, i];
      const dry = main || street ? true : !wet(e, s);
      if (town(e, s) && !inPark(e, s) && dry) piece.push([e, s]); else done();
    }
    done();
  }
  add('transportation', 2, { class: 'path' }, [[-6.4, -4.4], [-4.6, -3.7], [-2, -3.2]]);
  add('transportation', 2, { class: 'path' }, [[-4.4, -5.8], [-4, -3.6], [-3.6, -1.4]]);
  const rail = range(-22, 22, 0.5).map((e) => [e, -7.4 + e * 0.16]);
  add('transportation', 2, { class: 'rail' }, rail);
  add('poi', 1, { class: 'railway', subclass: 'station', name: 'Möwenstadt Bahnhof', rank: 1 }, [[2.4, -7]]);
  for (const [e, s] of range(-N, N - 1).flatMap((e) => range(-N, N - 1).map((s) => [e, s]))) {
    if (!town(e + 0.5, s + 0.5) || inPark(e + 0.5, s + 0.5) || Math.abs(s + 0.5 - river(e + 0.5)) < 1.05 || (e === 0 && s === 0)) continue;
    const parts = (e * 7 + s * 13 + 400) % 3 === 0 ? [[0.14, 0.14, 0.86, 0.42], [0.14, 0.56, 0.5, 0.86], [0.6, 0.56, 0.86, 0.86]] : [[0.14, 0.14, 0.44, 0.86], [0.56, 0.14, 0.86, 0.5], [0.56, 0.62, 0.86, 0.86]];
    for (const [l, t, r, b] of parts) add('building', 3, {}, [[e + l, s + t], [e + r, s + t], [e + r, s + b], [e + l, s + b]]);
  }
  add('place', 1, { class: 'town', name: 'Möwenstadt', rank: 1 }, [[0.5, 0.5]]);
  add('place', 1, { class: 'suburb', name: 'Fischerviertel', rank: 2 }, [[6, 7.4]]);
  return out;
})();

// --- packing ------------------------------------------------------------------

const number = (n) => { const out = []; while (n > 127) { out.push((n % 128) | 128); n = Math.floor(n / 128); } return [...out, n]; };
export const part = (field, what) => (typeof what === 'number' ? [...number(field * 8), ...number(what)] : [...number(field * 8 + 2), ...number(what.length), ...what]);
const text = (s) => [...new TextEncoder().encode(s)];
const step = (n) => (n < 0 ? -2 * n - 1 : 2 * n);
export function geometry(points, type) {
  const out = [];
  let [x, y] = [0, 0];
  points.forEach(([px, py], i) => {
    if (i === 0) out.push(...number(8 + 1)); else if (i === 1) out.push(...number((points.length - 1) * 8 + 2));
    out.push(...number(step(px - x)), ...number(step(py - y)));
    [x, y] = [px, py];
  });
  if (type === 3) out.push(...number(8 + 7));
  return out;
}
export function layer(name, features) {
  const keys = [], values = [];
  const known = (list, v) => { const i = list.indexOf(v); return i < 0 ? list.push(v) - 1 : i; };
  const packed = features.map(({ type, about, points }) => part(2, [
    ...part(2, Object.entries(about).flatMap(([k, v]) => [...number(known(keys, k)), ...number(known(values, v))])), ...part(3, type), ...part(4, geometry(points, type))]));
  return part(3, [...part(15, 2), ...part(1, text(name)), ...packed.flat(), ...keys.flatMap((k) => part(3, text(k))), ...values.flatMap((v) => part(4, typeof v === 'number' ? part(5, v) : part(1, text(v)))), ...part(5, 4096)]);
}

// What a square has of a shape: as the services do, only what is in it and a
// little around.
const EDGE = [-200, 4296];
function cut(points, type) {
  if (type === 1) return points.every((p) => p.every((n) => n >= 0 && n < 4096)) ? [points] : [];
  if (type === 3) {
    for (const axis of [0, 1]) for (const [edge, side] of [[EDGE[0], 1], [EDGE[1], -1]]) {
      const inside = (p) => (p[axis] - edge) * side >= 0;
      points = points.flatMap((p, i) => {
        const before = points.at(i - 1), k = (edge - before[axis]) / (p[axis] - before[axis]);
        const between = inside(p) !== inside(before) ? [[0, 1].map((a) => (a === axis ? edge : Math.round(before[a] + k * (p[a] - before[a]))))] : [];
        return inside(p) ? [...between, p] : between;
      });
    }
    return points.length > 2 ? [points] : [];
  }
  const near = (p) => p && p.every((n) => n > EDGE[0] && n < EDGE[1]), out = [];
  let piece = [];
  points.forEach((p, i) => { if ([i - 1, i, i + 1].some((k) => near(points[k]))) piece.push(p); else { out.push(piece); piece = []; } });
  return [...out, piece].filter((l) => l.length > 1);
}

const FAR = { building: 13, park: 11, poi: 12, landcover: 10, transportation_name: 12 };
export function square(z, x, y) {
  const by = 2 ** (z - 14), layers = new Map();
  for (const s of shapes) {
    if (z < (FAR[s.layer] || 0) || (z < 12 && s.about.class === 'minor')) continue;
    const points = s.points.map(([px, py]) => [((MIDDLE[0] + px) * by - x) * 4096, ((MIDDLE[1] + py) * by - y) * 4096].map(Math.round));
    layers.set(s.layer, [...(layers.get(s.layer) || []), ...cut(points, s.type).map((points) => ({ ...s, points }))]);
  }
  return gzipSync(Buffer.from([...layers].flatMap(([name, features]) => layer(name, features))));
}

if (process.argv[2] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  mkdirSync(process.argv[2], { recursive: true });
  for (let z = 14; z >= 6; z--) {
    const [x, y] = MIDDLE.map((n) => Math.floor(n * 2 ** (z - 14))), far = z === 14 ? 13 : z === 13 ? 7 : z === 12 ? 4 : 2;
    for (const [i, k] of range(-far, far).flatMap((i) => range(-far, far).map((k) => [i, k]))) writeFileSync(join(process.argv[2], `${z}-${x + i}-${y + k}.pbf`), square(z, x + i, y + k));
  }
}
