// A map, drawn from the squares that crates/inbox/src/map.rs has on this Mac.
// They are vector tiles (https://github.com/mapbox/vector-tile-spec, laid out as
// OpenMapTiles does): numbers for lines and areas, and names. They come from
// others: only what is known here is read, all of it within limits, and names
// are only ever drawn as text.
// Loaded before app.js, whose el() and invoke() it uses.
//
//   map.make({ still, moved, gone })  a map; `still`: it can't be moved; `gone`
//                             is called when what is in the middle isn't on this Mac
//     .box                      the element
//     .pins(list)               [{ at: [lat, long], sign: element, label }]
//     .show(ats, zoom, left)    puts these places in the middle, not nearer than `zoom`; the
//                               first alone, if they are too far apart for one map.
//                               `left`: so much of it has something over it on that side
//     .load()                   has the map around the middle loaded; false: it couldn't be, or maps are off
//   map.forget()                nothing of it stays in the window
'use strict';

const map = (() => {
  const NEAR = 14, FAR = 6; // the squares there are
  const [CLOSEST, WIDEST] = [18, 6]; // how far one can go
  const SIDE = 512; // of a square, at its own zoom
  const EXTENT = 4096;

  // --- reading a square -------------------------------------------------------

  const ROADS = new Map(Object.entries({ motorway: 'main', trunk: 'main', primary: 'main', secondary: 'street', tertiary: 'street', minor: 'lane', service: 'yard', path: 'path', track: 'path', pier: 'path', rail: 'rail' }));
  // The fullest square of a large city has 800 kB, 10 000 shapes and 70 000
  // corners. One with much more than that isn't read: it would hold the window up.
  const [MOST, SHAPES, CORNERS] = [4 << 20, 40e3, 200e3];

  async function unpack(reply) {
    const bytes = new Uint8Array(await reply.arrayBuffer());
    if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) return bytes;
    const from = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')).getReader();
    const parts = [];
    for (let size = 0; ;) {
      const { done, value } = await from.read();
      if (done) break;
      parts.push(value);
      if ((size += value.length) > MOST) { from.cancel(); throw new Error('too large'); }
    }
    return new Uint8Array(await new Blob(parts).arrayBuffer());
  }

  // Protocol Buffers: calls `field(number, value or bytes)` for each.
  function number(b, at) {
    let n = 0, by = 1;
    for (let i = 0; i < 10; i++) {
      if (at.i >= at.end) throw new Error('cut off');
      const c = b[at.i++];
      n += (c & 127) * by;
      if (c < 128) return n;
      by *= 128;
    }
    throw new Error('no number');
  }
  function read(b, field) {
    const at = { i: 0, end: b.length };
    while (at.i < at.end) {
      const tag = number(b, at), type = tag % 8;
      if (type === 0) { field(Math.floor(tag / 8), number(b, at)); continue; }
      const size = type === 2 ? number(b, at) : type === 5 ? 4 : type === 1 ? 8 : -1;
      if (size < 0 || at.i + size > at.end) throw new Error('cut off');
      field(Math.floor(tag / 8), b.subarray(at.i, at.i += size));
    }
  }
  function numbers(b) {
    const out = [], at = { i: 0, end: b.length };
    while (at.i < at.end) out.push(number(b, at));
    return out;
  }
  const words = new TextDecoder();
  const value = (b) => { let v; read(b, (n, x) => { v = n === 1 ? words.decode(x) : typeof x === 'number' ? x : undefined; }); return v; };

  // The lines of one shape, in the square's own measure. What lies far outside
  // is brought near.
  function lines(b, scale) {
    const all = [], n = numbers(b), near = (v) => Math.min(Math.max(v * scale, -EXTENT), 2 * EXTENT);
    let x = 0, y = 0, now;
    const step = (v) => (v % 2 ? -(v + 1) / 2 : v / 2);
    for (let i = 0; i < n.length;) {
      const what = n[i] % 8, times = Math.floor(n[i++] / 8);
      if (what === 7) { if (now) now.closed = true; continue; }
      if (what !== 1 && what !== 2) throw new Error('no shape');
      for (let k = 0; k < times; k++) {
        if (i + 1 >= n.length) throw new Error('cut off');
        x += step(n[i++]);
        y += step(n[i++]);
        if (what === 1 || !now) all.push(now = []);
        now.push([near(x), near(y)]);
      }
    }
    return all;
  }

  // What a shape is drawn as; null for what this map doesn't have.
  function part(layer, about, z) {
    switch (layer) {
      case 'water': return 'water';
      case 'waterway': return 'river';
      case 'park': return z > 9 ? 'green' : null;
      case 'landcover': return ['grass', 'wood'].includes(about.class) ? 'green' : null;
      case 'landuse': return ['cemetery', 'pitch', 'stadium', 'zoo'].includes(about.class) ? 'green' : null;
      case 'building': return 'house';
      case 'boundary': return about.admin_level === 2 && !about.maritime ? 'border' : null;
      case 'transportation': return about.class === 'rail' && about.brunnel === 'tunnel' ? null : ROADS.get(about.class) || null;
      default: return null;
    }
  }
  // What has a name here: towns, waters, parks, stations, streets.
  function named(layer, about) {
    if (layer === 'poi' ? about.class !== 'railway' || about.subclass !== 'station' : layer === 'transportation_name' ? !ROADS.has(about.class) : !['place', 'water_name', 'park'].includes(layer)) return '';
    return String(about['name:latin'] || about.name || '').slice(0, 80);
  }

  function square(b, z) {
    const paths = {}, names = [];
    let many = 0, corners = 0;
    read(b, (n, layer) => {
      if (n !== 3) return;
      let called = '', extent = EXTENT;
      const [features, keys, values] = [[], [], []];
      read(layer, (n, x) => {
        if (n === 1) called = words.decode(x);
        else if (n === 2) features.push(x);
        else if (n === 3) keys.push(words.decode(x));
        else if (n === 4) values.push(value(x));
        else if (n === 5) extent = x;
      });
      if (!(extent >= 256 && extent <= 65536)) throw new Error('no square');
      for (const f of features) {
        let tags = [], type = 0, shape = null;
        read(f, (n, x) => { if (n === 2) tags = numbers(x); else if (n === 3) type = x; else if (n === 4) shape = x; });
        const about = {};
        for (let i = 0; i + 1 < tags.length; i += 2) about[keys[tags[i]]] = values[tags[i + 1]];
        const what = part(called, about, z), name = named(called, about);
        if (!shape || !(what || name)) continue;
        if ((many += 1) > SHAPES || (corners += shape.length / 2) > CORNERS) throw new Error('too full');
        const all = lines(shape, EXTENT / extent);
        if (name) names.push({ name, layer: called, class: about.class, rank: about.rank ?? 99, type, at: type === 1 ? all[0]?.[0] : null, lines: type === 2 ? all : null });
        if (!what || type === 1) continue;
        // A square to walk on is a path that is an area.
        const path = paths[type === 3 && what === 'path' ? 'plaza' : what] ??= new Path2D();
        for (const line of all) {
          line.forEach(([x, y], i) => (i ? path.lineTo(x, y) : path.moveTo(x, y)));
          if (type === 3) path.closePath();
        }
      }
    });
    return { paths, names };
  }

  const all = new Set(); // the maps that are in sight
  const kept = new Map(); // the last squares, read: "14/1/2" → a square, null while it comes or isn't there
  const lost = new Set(); // of these the ones that aren't there
  // `uses`: the squares the map that asks is made of.
  function fetched(z, x, y, uses) {
    const key = `${z}/${x}/${y}`;
    uses.add(key);
    if (kept.has(key)) {
      const s = kept.get(key);
      kept.delete(key);
      kept.set(key, s); // it was needed just now
      return s;
    }
    kept.set(key, null);
    fetch(`media://localhost/map%2F${encodeURIComponent(key)}`)
      .then(async (r) => (r.ok ? square(await unpack(r), z) : null))
      .then((s) => {
        if (!s) lost.add(key); else if (kept.has(key)) kept.set(key, s);
        for (const m of all) if (m.uses().has(key)) m.draw();
      }, () => { /* damaged: the coarser one shows there */ });
    return null;
  }
  // The rest goes, the longest unused first. Never one that a map in sight is
  // made of: it would be fetched again at once, for ever.
  function sweep() {
    if (kept.size <= 160) return;
    const used = new Set([...all].flatMap((m) => [...m.uses()]));
    for (const key of kept.keys()) {
      if (kept.size <= 160) return;
      if (!used.has(key)) kept.delete(key);
    }
  }
  // After more was loaded, what wasn't there is looked for again.
  function again() {
    lost.clear();
    for (const [key, s] of kept) if (!s) kept.delete(key);
    for (const m of all) m.draw();
  }

  // --- drawing ----------------------------------------------------------------

  // Its colours are in tokens.css, by day and by night.
  const COLOURS = ['land', 'green', 'plaza', 'water', 'house', 'edge', 'road', 'main', 'rail', 'border', 'ink', 'ink-green', 'ink-water'];
  let colours;
  function ink() {
    if (colours) return colours;
    const probe = el('i');
    document.body.append(probe);
    colours = Object.fromEntries(COLOURS.map((c) => { probe.style.color = `var(--map-${c})`; return [c, getComputedStyle(probe).color]; }));
    probe.remove();
    return colours;
  }

  // How wide a road is, by zoom.
  const WIDTHS = { main: [[6, 0.6], [10, 1.6], [13, 4], [15, 9], [18, 34]], street: [[10, 0.5], [13, 2.4], [15, 7], [18, 28]], lane: [[12.5, 0.5], [14, 2.4], [15, 5], [18, 22]], yard: [[14, 0.8], [15, 2], [18, 11]], path: [[14, 0.5], [15, 1], [18, 3]], river: [[9, 0.6], [14, 2], [18, 10]], rail: [[10, 0.6], [15, 1.5], [18, 3]] };
  function wide(what, z) {
    const all = WIDTHS[what];
    if (z < all[0][0]) return 0;
    const i = all.findIndex(([at]) => at > z);
    if (i < 0) return all.at(-1)[1];
    const [[a, from], [b, to]] = [all[i - 1], all[i]];
    return from * (to / from) ** ((z - a) / (b - a));
  }

  function shapes(c, paths, z, unit) {
    const i = ink();
    const fill = (what, colour) => { if (paths[what]) { c.fillStyle = colour; c.fill(paths[what]); } };
    const line = (what, colour, width) => { if (paths[what] && width > 0) { c.strokeStyle = colour; c.lineWidth = width * unit; c.stroke(paths[what]); } };
    return [
      () => { fill('green', i.green); fill('plaza', i.plaza); fill('water', i.water); line('river', i.water, wide('river', z)); if (z >= 14) fill('house', i.house); },
      () => { for (const r of ['lane', 'street', 'main']) line(r, i.edge, wide(r, z) && wide(r, z) + 2); line('path', i.edge, wide('path', z)); },
      () => {
        line('yard', i.road, wide('yard', z)); line('lane', i.road, wide('lane', z)); line('street', i.road, wide('street', z)); line('main', i.main, wide('main', z));
        line('rail', i.rail, wide('rail', z)); line('border', i.border, 1.2);
      },
    ];
  }

  const project = ([lat, long]) => [(long + 180) / 360, (1 - Math.asinh(Math.tan(Math.min(Math.max(lat, -85), 85) * Math.PI / 180)) / Math.PI) / 2];
  const short = (dx) => dx - Math.round(dx); // the shorter way round the world
  const back = ([x, y]) => [Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180 / Math.PI, (((x % 1) + 1) % 1) * 360 - 180];

  // The squares that show at `v` ({ x, y: the middle, 0 to 1; z }), and for those
  // that aren't there the next coarser ones.
  function seen(v, w, h, uses) {
    const z = Math.min(Math.max(Math.floor(v.z + 0.3), FAR), NEAR), n = 2 ** z, size = SIDE * 2 ** (v.z - z);
    const [left, top] = [v.x * n - w / 2 / size, v.y * n - h / 2 / size];
    const [found, coarse] = [[], new Map()];
    for (let x = Math.floor(left); x <= left + w / size; x++) {
      for (let y = Math.max(0, Math.floor(top)); y <= Math.min(n - 1, top + h / size); y++) {
        const own = (k) => ((x >> k) % (n >> k) + (n >> k)) % (n >> k); // round the world
        const s = fetched(z, own(0), y, uses);
        if (s) { found.push({ s, z, x, y }); continue; }
        for (let k = 1; z - k >= FAR; k++) {
          const c = fetched(z - k, own(k), y >> k, uses);
          if (c) { coarse.set(`${k}/${x >> k}/${y >> k}`, { s: c, z: z - k, x: x >> k, y: y >> k }); break; }
        }
      }
    }
    return { found, coarse: [...coarse.values()].sort((a, b) => a.z - b.z) };
  }

  const place = (t, v, w, h) => { const size = SIDE * 2 ** (v.z - t.z), n = 2 ** t.z; return { size, x: (t.x - v.x * n) * size + w / 2, y: (t.y - v.y * n) * size + h / 2 }; };

  function paint(c, v, w, h, uses) {
    const { found, coarse } = seen(v, w, h, uses), ratio = c.canvas.width / w;
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.fillStyle = ink().land;
    c.fillRect(0, 0, w, h);
    c.lineJoin = c.lineCap = 'round';
    const draw = (t, step) => {
      const p = place(t, v, w, h), k = p.size / EXTENT;
      c.setTransform(ratio * k, 0, 0, ratio * k, ratio * p.x, ratio * p.y);
      if (step < 0) { c.fillStyle = ink().land; c.fillRect(0, 0, EXTENT, EXTENT); } else shapes(c, t.s.paths, v.z, 1 / k)[step]();
    };
    for (const t of coarse) for (const step of [-1, 0, 1, 2]) draw(t, step);
    // Of all of them the grounds first, then all edges, then all roads: so a road
    // goes on from one square into the next.
    for (const step of [-1, 0, 1, 2]) for (const t of found) draw(t, step);
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    return [...found, ...coarse];
  }

  // --- names ------------------------------------------------------------------

  const TOWNS = { city: [5, 15, 600], town: [9, 14, 600], village: [11, 13, 600], suburb: [11.5, 13, 500], hamlet: [13, 12, 500], quarter: [13, 12, 500], neighbourhood: [14, 12, 500] };
  // From which zoom a name shows, how large and heavy, in which colour, and what goes first.
  function look(n, z) {
    if (n.layer === 'place') { const t = TOWNS[n.class]; return t && z >= t[0] && z < (n.class === 'city' ? 13 : 17) && { size: t[1], weight: t[2], ink: 'ink', first: Object.keys(TOWNS).indexOf(n.class) * 100 + n.rank }; }
    if (n.layer === 'water_name') return { size: 12, weight: 500, ink: 'ink-water', first: 750 };
    if (n.layer === 'park') return z >= 13 && { size: 11, weight: 500, ink: 'ink-green', first: 800 + n.rank };
    if (n.layer === 'poi') return z >= 13.5 && { size: 11, weight: 600, ink: 'ink', first: 700 };
    const from = { motorway: 11, trunk: 12, primary: 13, secondary: 14, tertiary: 14 }[n.class] ?? 15;
    return z >= from && { size: 11, weight: 500, ink: 'ink', first: 900 + from };
  }

  // The longest piece of a line that is as good as straight, and how it lies.
  function straight(line, enough) {
    let best = null;
    for (let i = 0; i + 1 < line.length; i++) {
      const [ax, ay] = line[i];
      let j = i + 1;
      const angle = Math.atan2(line[j][1] - ay, line[j][0] - ax);
      while (j + 1 < line.length && Math.abs(Math.sin(Math.atan2(line[j + 1][1] - line[j][1], line[j + 1][0] - line[j][0]) - angle)) < 0.12) j++;
      const [bx, by] = line[j], long = Math.hypot(bx - ax, by - ay);
      if (long >= enough && (!best || long > best.long)) best = { long, x: (ax + bx) / 2, y: (ay + by) / 2, turn: Math.atan2(by - ay, bx - ax) };
      i = j - 1;
    }
    if (best && Math.abs(best.turn) > Math.PI / 2) best.turn -= Math.sign(best.turn) * Math.PI; // not upside down
    return best;
  }

  // Which names stand where: the most important first, and none over another.
  // As places on the earth, so they stay where they are while the map is moved.
  function name(c, squares, v, w, h, whole) {
    const all = [], boxes = [[w - 270, h - 18, w, h]], out = [], n = 2 ** v.z * SIDE; // the lower right corner says whose map it is
    for (const t of squares) for (const one of t.s.names) { const how = look(one, v.z); if (how) all.push({ one, how, p: place(t, v, w, h) }); }
    all.sort((a, b) => a.how.first - b.how.first);
    for (const { one, how, p } of all) {
      if (out.length > 60) break;
      const font = `${how.weight} ${how.size}px -apple-system, BlinkMacSystemFont, system-ui, sans-serif`;
      c.font = font;
      const long = c.measureText(one.name).width, to = ([x, y]) => [p.x + x * p.size / EXTENT, p.y + y * p.size / EXTENT];
      let spot;
      if (one.at) { const [x, y] = to(one.at); spot = { x, y, turn: 0 }; } else for (const line of one.lines || []) spot ??= straight(line.map(to), long + 12);
      if (!spot || spot.x < 0 || spot.y < 0 || spot.x > w || spot.y > h) continue;
      const [dx, dy] = [Math.abs(Math.cos(spot.turn)) * long / 2 + how.size, Math.abs(Math.sin(spot.turn)) * long / 2 + how.size];
      const box = [spot.x - dx, spot.y - dy, spot.x + dx, spot.y + dy];
      if (whole && (box[0] < 0 || box[1] < 0 || box[2] > w || box[3] > h)) continue;
      if (boxes.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1])) continue;
      if (out.some((o) => o.name === one.name && Math.hypot(o.sx - spot.x, o.sy - spot.y) < 260)) continue;
      boxes.push(box);
      out.push({ name: one.name, font, ink: how.ink, turn: spot.turn, sx: spot.x, sy: spot.y, x: v.x + (spot.x - w / 2) / n, y: v.y + (spot.y - h / 2) / n });
    }
    return out;
  }

  function write(c, names, v, w, h) {
    const n = 2 ** v.z * SIDE, ratio = c.canvas.width / w;
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    c.lineWidth = 3;
    c.strokeStyle = ink().land;
    for (const o of names) {
      const [cos, sin] = [Math.cos(o.turn) * ratio, Math.sin(o.turn) * ratio];
      c.setTransform(cos, sin, -sin, cos, (short(o.x - v.x) * n + w / 2) * ratio, ((o.y - v.y) * n + h / 2) * ratio);
      c.font = o.font;
      c.fillStyle = ink()[o.ink];
      c.strokeText(o.name, 0, 0);
      c.fillText(o.name, 0, 0);
    }
  }

  // --- the map itself ----------------------------------------------------------

  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { colours = null; for (const m of all) m.draw(); });

  function make({ still, moved, gone } = {}) {
    const canvas = el('canvas', { 'aria-hidden': 'true' }), holder = el('div', { class: 'pins' }), trouble = el('div', { class: 'trouble', role: 'status' });
    // Where it can be clicked, whose map it is leads to its licence.
    const from = still ? 'OpenStreetMap' : el('button', { type: 'button', title: 'The licence of its data, in the browser', onclick: () => invoke('open_licence').catch((e) => notice(String(e), true)) }, 'OpenStreetMap');
    const box = el('div', { class: 'map' }, canvas, holder, el('div', { class: 'by' }, 'OpenFreeMap © OpenMapTiles Data from ', from), trouble);
    const c = canvas.getContext('2d');
    let v = { x: 0.5, y: 0.5, z: 3 }, want = null, pins = [], names = [], due = 0, naming = 0, w = 0, h = 0, uses = new Set(), loading = null, none = false, failed = false;

    function draw(fresh = true) {
      if (fresh && !naming) naming = setTimeout(() => { naming = 0; names = null; draw(false); }, names?.length ? 150 : 0);
      if (!due) due = requestAnimationFrame(now);
    }
    function now() {
      due = 0;
      if (!all.has(self) || !box.isConnected) return;
      uses = new Set();
      const squares = paint(c, v, w, h, uses);
      sweep();
      box.classList.toggle('there', squares.length > 0);
      none = lost.has(middle()) || (kept.get(middle()) ? false : none); // while it comes, as it was
      say();
      if (self.bare() && !loading) gone?.();
      names ??= name(c, squares, v, w, h, still);
      write(c, names, v, w, h);
      const n = 2 ** v.z * SIDE;
      for (const p of pins) p.box.style.transform = `translate(${short(p.x - v.x) * n + w / 2}px, ${(p.y - v.y) * n + h / 2}px)`;
    }
    function go(to) {
      v = { x: ((to.x % 1) + 1) % 1, y: Math.min(Math.max(to.y, 0), 1), z: Math.min(Math.max(to.z, WIDEST), CLOSEST) };
      draw();
    }
    // Nearer or farther, with one spot of it staying where it is.
    function zoom(by, x = w / 2, y = h / 2) {
      const z = Math.min(Math.max(v.z + by, WIDEST), CLOSEST), n = 2 ** v.z * SIDE, m = 2 ** z * SIDE;
      go({ x: v.x + (x - w / 2) * (1 / n - 1 / m), y: v.y + (y - h / 2) * (1 / n - 1 / m), z });
      moved?.();
    }
    // The square in the middle.
    function middle() { const z = Math.min(Math.max(Math.floor(v.z + 0.3), FAR), NEAR), n = 2 ** z; return `${z}/${Math.floor(v.x * n)}/${Math.floor(v.y * n)}`; }
    function say() {
      box.classList.toggle('bare', none);
      // Only shows where there is no map. One in a message may still wait for others.
      const text = failed && !loading ? 'The map could not be loaded.' : loading || still ? 'Loading the map…' : '';
      if (trouble.textContent !== text) trouble.textContent = text;
    }
    function measure() {
      if (box.clientWidth === w && box.clientHeight === h) return;
      [w, h] = [box.clientWidth, box.clientHeight];
      const ratio = devicePixelRatio || 1;
      [canvas.width, canvas.height] = [Math.round(w * ratio), Math.round(h * ratio)];
    }
    function show(ats, closest, left = 0) {
      want = [ats, closest, left];
      measure();
      if (!w || !ats.length) return;
      const at = ats.map(project), [xs, ys] = [at.map((p) => at[0][0] + short(p[0] - at[0][0])), at.map((p) => p[1])];
      const [l, r, t, b] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
      // Room around them, more above: that is where the faces stand.
      const fits = Math.log2(Math.min((Math.max(w - left, 240) - 120) / SIDE / Math.max(r - l, 1e-9), (h - 140) / SIDE / Math.max(b - t, 1e-9)));
      const z = Math.min(closest, fits);
      if (z < WIDEST && ats.length > 1) { show(ats.slice(0, 1), closest, left); return; }
      go({ x: (l + r) / 2 - left / 2 / SIDE / 2 ** z, y: (t + b) / 2 - 14 / SIDE / 2 ** z, z });
    }

    new ResizeObserver(() => { measure(); if (want && w) show(...want); else draw(); }).observe(box);
    new IntersectionObserver((seen) => { if (seen.at(-1).isIntersecting) { all.add(self); draw(); } else all.delete(self); }).observe(box);

    if (!still) {
      const spot = (e) => { const r = box.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
      const push = (dx, dy) => { const n = 2 ** v.z * SIDE; want = null; go({ x: v.x - dx / n, y: v.y - dy / n, z: v.z }); moved?.(); };
      let held = null, pinched = 0;
      box.addEventListener('pointerdown', (e) => { if (e.button || e.target.closest('button')) return; held = [e.clientX, e.clientY]; box.setPointerCapture(e.pointerId); });
      box.addEventListener('pointermove', (e) => { if (!held) return; push(e.clientX - held[0], e.clientY - held[1]); held = [e.clientX, e.clientY]; });
      for (const over of ['pointerup', 'pointercancel']) box.addEventListener(over, () => { held = null; });
      box.addEventListener('wheel', (e) => { e.preventDefault(); if (e.ctrlKey) zoom(-e.deltaY / 100, ...spot(e)); else push(-e.deltaX, -e.deltaY); }, { passive: false });
      box.addEventListener('gesturestart', (e) => { e.preventDefault(); pinched = v.z; });
      box.addEventListener('gesturechange', (e) => { e.preventDefault(); want = null; zoom(pinched + Math.log2(e.scale) - v.z, ...spot(e)); });
      box.addEventListener('dblclick', (e) => { if (!e.target.closest('button')) { want = null; zoom(1, ...spot(e)); } });
    }

    const self = {
      box, draw, show, uses: () => uses,
      zoom: (by) => { want = null; zoom(by); },
      push: (dx, dy) => { want = null; const n = 2 ** v.z * SIDE; go({ x: v.x - dx / n, y: v.y - dy / n, z: v.z }); moved?.(); },
      // Whether what is in the middle was looked for and isn't on this Mac.
      bare: () => lost.has(middle()),
      pins: (list) => {
        pins = list.map((p) => { const [x, y] = project(p.at); return { x, y, box: el('div', { class: 'pin' + (p.quiet ? ' was' : '') }, p.sign, p.label && el('span', { class: 'tagged', text: p.label })) }; });
        holder.replaceChildren(...pins.map((p) => p.box));
        draw();
      },
      load: () => {
        measure();
        if (!w) return Promise.resolve(false); // it has no middle yet
        const [lat, long] = back([v.x, v.y]);
        loading ??= invoke('load_map', { lat, long }).then(({ on }) => { failed = false; return on; }, () => { failed = true; return false; })
          .finally(() => { loading = null; say(); again(); }); // of one that failed something may have come too
        say();
        return loading;
      },
    };
    return self;
  }

  const forget = () => { kept.clear(); lost.clear(); for (const m of all) m.draw(); };

  return { make, forget };
})();
