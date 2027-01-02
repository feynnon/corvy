// How the end of a chat makes room for what comes. Everything has its place already when
// this starts: the message is there, the chat is scrolled to it, and nothing waits. Only
// the last way is soft: each row sets out from where you saw it a moment ago. What you sent
// sets out from the field you wrote it in and is there as a whole from the first picture on;
// what others write comes from below it, so it never covers what you are writing.
// It moves as T3 Code does it: docs/research/2027-01-01-send-motion.md
//
// Only `transform` changes, so nothing is laid out again on the way, and nearly always it is
// the one of `.rows`: that is a layer of its own all the time, so to move it nothing has to
// be painted. `.cut` clips it, else the chat would count as longer as long as it is below
// its place.
// Loaded before app.js.
'use strict';

const glide = (() => {
  const LINE = 48; // the way a message of one line goes, in --glide
  const FEW = 3, JUST_NOW = 30e3; // more at once, or older ones, are history or what a Mac slept through
  const MANY = 1000; // rows: with more, WebKit takes so long to start it that you would wait for it
  const SEAM = 16; // the room below the last message (.rows)
  // by: how far below its place everything set out; own: a row that sets out from elsewhere → how
  // much further; on: what moves → its animation; over: see `lift`; shown: what is in there.
  // While the chat is drawn anew nothing moves: then `left` is what was left of the way, and
  // `at` when it began.
  let now = null;
  const became = new Map(); // a row → the one that took its place

  // A row drawn anew is another element with the same id. There is one with dots at most (typing.js).
  const dots = (row) => row.matches('.typing'), key = (row) => row.id || (dots(row) ? 'typing' : row);
  const stands = (k) => became.get(k) || k;
  const first = () => now.on.values().next().value;
  const shift = () => $('rows').getBoundingClientRect().top - $('rows').parentNode.getBoundingClientRect().top;
  // What moves as a layer is at every moment somewhere else, also while you ask where. So
  // it stands still to find out the places, and nobody sees that.
  function halt() {
    if (!now?.on.size) return;
    Object.assign(now, { left: now.by ? shift() / now.by : 1 - (first().effect.getComputedTiming().progress ?? 1), at: first().startTime });
    for (const a of now.on.values()) a.cancel();
    now.on.clear();
  }

  // Before the chat is drawn anew: where you see its rows now, also in the middle of a glide.
  function from() {
    const all = $('rows')?.children, tops = new Map();
    became.clear();
    if (!all?.length) return null;
    const { top, height } = $('msgs').getBoundingClientRect(), end = $('chat').getBoundingClientRect().bottom, far = now ? height : 0, by = now ? shift() : 0;
    const own = new Map(now ? [...now.on.keys()].filter((row) => now.own.has(key(row))).map((row) => [row, row.getBoundingClientRect().top]) : []);
    halt();
    // The last one that can be in sight, without asking thousands. By their places: what
    // is on its way may be below one that comes after it.
    let low = 0, high = all.length - 1;
    while (low < high) { const i = (low + high + 1) >> 1; if (all[i].getBoundingClientRect().top < end + far) low = i; else high = i - 1; }
    for (let i = low; i >= 0; i--) {
      const r = all[i].getBoundingClientRect(), seen = own.get(all[i]) ?? r.top + by;
      if (r.bottom < top - far) break;
      if (seen + r.height >= top && seen < end) tops.set(key(all[i]), seen);
    }
    return { tops, last: key(dots(all[all.length - 1]) && all[all.length - 2] || all[all.length - 1]) };
  }

  // Afterwards, in the same moment. `mine`: what is new at the end is what you sent.
  function to(was, mine) {
    halt();
    const msgs = $('msgs'), style = getComputedStyle(document.documentElement), time = (name) => parseFloat(style.getPropertyValue(name));
    // Without motion, unseen, or with a card that hangs on a message: then nothing glides.
    if (!was || !time('--glide') || document.hidden || $('rows').childElementCount > MANY || document.querySelector('.written.over') || fromEnd(msgs) > 1) return land();
    const view = msgs.getBoundingClientRect(), tops = new Map([...was.tops].map(([k, top]) => [stands(k), top])), last = stands(was.last);
    const rows = [], fresh = [], tail = [];
    for (let row = $('rows').lastElementChild, known = false; row; row = row.previousElementSibling) {
      const r = row.getBoundingClientRect(), k = key(row), { top, bottom } = r;
      if (bottom < view.top - view.height) break; // nothing sets out from further away
      const x = { row, k, top, bottom, r, by: tops.has(k) ? tops.get(k) - top : null };
      if (dots(row)) { tail.push(x); continue; }
      known ||= k === last || tops.has(k);
      (known ? rows : fresh).push(x);
    }
    if (!rows.length) return land();
    const news = fresh.filter((x) => x.row.matches('.msg'));
    if (!mine && (news.length > FEW || news.some((x) => Date.now() - sentAt(inside(x.row)[0]) > JUST_NOW))) return land();
    // You were further up: then it is the last piece of the way down, as high as the chat.
    const most = (by) => Math.max(-view.height, Math.min(by, view.height));
    let by = most(rows.find((x) => x.by !== null)?.by ?? view.height);
    const floor = $('chat').getBoundingClientRect().bottom, room = mine && fresh.length ? floor - SEAM - fresh[0].bottom : Infinity;
    // What you sent goes along with the rest, unless it would start out of sight: a large picture,
    // or from further up. Then the rest passes below it.
    for (const x of fresh) x.by = by > room ? Math.min(LINE, room) : by;
    // The dots of who is typing stay below what you send. Else they go along.
    for (const x of tail) x.by = mine && x.by !== null ? most(x.by) : by;
    for (const x of rows) by = x.by = x.by === null ? by : most(x.by);

    const all = [...tail, ...fresh, ...rows];
    const own = new Map([...(now?.own || [])].map(([k, far]) => [stands(k), far])), shown = new Set([...(now?.shown || [])].map(stands));
    const above = () => { for (const { row, k } of all) row.classList.toggle('above', shown.has(k)); };
    // Nothing moved but what is on its way: then that goes on, and what was drawn anew goes along.
    if (now && all.every((x) => (rows.includes(x) && !tops.has(x.k) && !own.has(x.k)) || Math.abs(x.by - (now.by + (own.get(x.k) || 0)) * now.left) < 1)) {
      Object.assign(now, { own, shown });
      start(all);
      return above();
    }
    land();
    // As most of it does, everything does; only what sets out from elsewhere moves by itself.
    const often = new Map();
    for (const x of all) { const by = Math.round(x.by); often.set(by, [...(often.get(by) || []), x.by]); }
    const [main] = [...often.values()].reduce((a, b) => (b.length > a.length ? b : a)), far = Math.max(...all.map((x) => Math.abs(x.by)));
    if (far < 1) return;
    now = { at: document.timeline.currentTime, by: main, own: new Map(), on: new Map(), shown: new Set(), timing: { duration: Math.min(time('--glide-most'), time('--glide') * Math.sqrt(far / LINE)), easing: style.getPropertyValue('--glide-ease').trim() } };
    const lifted = all.filter((x) => x.bottom + x.by > view.bottom && ((mine && news.includes(x)) || shown.has(x.k)));
    if (lifted.length) lift(lifted, view, floor);
    for (const { k, by } of all) if (Math.abs(by - main) >= 1) now.own.set(k, by - main);
    start(all);
    shown.clear();
    for (const k of now.shown) shown.add(k);
    above();
  }
  function start(all) {
    // WebKit holds what you see in its place when something above it gets taller (scroll
    // anchoring). It takes this for that, and would scroll away from the end.
    $('msgs').style.overflowAnchor = 'none';
    if (now.by) now.on.set($('rows'), move($('rows'), now.by));
    for (const { row, k } of all) if (now.own.has(k)) now.on.set(row, move(row, now.own.get(k)));
    if (!now.on.size) return land(); // what moved by itself is gone meanwhile, and the rest stands
    first().onfinish = land;
  }
  // All by one clock, also what joins later.
  const move = (e, by) => Object.assign(e.animate([{ transform: `translateY(${by}px)` }, { transform: 'translateY(0)' }], now.timing), { startTime: now.at });

  // The chat ends at the field. So that you see what you sent as a whole from the start, a
  // copy of it lies over the field, in the same place: the part the chat cuts off. It hangs
  // on the end of the chat, so it stays there if the field grows meanwhile.
  function lift(rows, view, floor) {
    const below = floor - view.bottom;
    now.over = el('div', { class: 'lifted', inert: true, 'aria-hidden': 'true', style: { clipPath: `inset(${-SEAM}px 0 ${-below}px)` } });
    for (const { row, k, top, r, by } of rows) {
      const copy = row.cloneNode(true);
      for (const e of [copy, ...copy.querySelectorAll('[id]')]) e.removeAttribute('id');
      for (const e of copy.querySelectorAll('audio')) e.remove();
      copy.classList.add('above');
      Object.assign(copy.style, { left: r.left - view.left + 'px', top: top - view.bottom + 'px', width: r.width + 'px' });
      now.over.append(copy);
      now.shown.add(k);
      move(copy, by);
    }
    $('msgs').after(now.over);
  }

  // Everything is in its place.
  function land() {
    if (!now) return;
    const { on, over, shown } = now;
    now = null;
    for (const a of on.values()) a.cancel();
    $('msgs')?.style.removeProperty('overflow-anchor');
    for (const k of shown) (typeof k === 'string' ? $(k) : k)?.classList.remove('above');
    over?.remove();
    polls.drawn(); // another answer may stand below the pointer only now
  }
  // Whoever scrolls meanwhile has the chat in hand at once.
  addEventListener('wheel', (e) => { if (now && e.target.closest?.('.chat')) land(); }, { capture: true, passive: true });
  // And what opens beside a message finds it in its place.
  addEventListener('click', land, true);
  addEventListener('keydown', (e) => { if (e.metaKey && e.key !== 'Enter') land(); }, true);
  addEventListener('scroll', (e) => { if (now && e.target === $('msgs') && fromEnd(e.target) > 1) land(); }, true);

  return { from, to, land, became: (was, is) => became.set('m-' + was, 'm-' + is), isOn: () => !!now };
})();
const fromEnd = (msgs) => msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight;
