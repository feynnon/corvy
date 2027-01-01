// How the end of a chat makes room for what comes. Everything has its place already when
// this starts: the message is there, the chat is scrolled to it, and nothing waits. Only
// the last way is soft: each row sets out from where you saw it a moment ago. What you sent
// sets out from the field you wrote it in and is there as a whole from the first picture on;
// what others write comes from below it, so it never covers what you are writing.
// It moves as T3 Code does it: docs/research/2027-01-01-send-motion.md
//
// Only `transform` changes, so nothing is laid out again on the way. `.rows` clips it, else
// the chat would count as longer as long as something in it is below its place.
// Loaded before app.js.
'use strict';

const glide = (() => {
  const LINE = 48; // the way a message of one line goes, in --glide
  const FEW = 3, JUST_NOW = 30e3; // more at once, or older ones, are history or what a Mac slept through
  const MANY = 1000; // rows: with more, WebKit takes so long to start it that you would wait for it
  const SEAM = 16; // the room below the last message (.rows)
  let now = null; // on: row → its animation; by: row → how far below its place it set out; over: see `lift`; shown: what is in there
  const became = new Map(); // a row → the one that took its place

  // A row drawn anew is another element with the same id.
  const key = (row) => row.id || row;
  const stands = (k) => became.get(k) || k;
  const way = () => 1 - (now?.on.values().next().value.effect.getComputedTiming().progress ?? 1); // what is left of it
  const off = (row) => (now?.on.has(row) ? now.by.get(key(row)) * way() : 0);

  // Before the chat is drawn anew: where you see its rows now, also in the middle of a glide.
  function from() {
    const all = $('rows')?.children, tops = new Map();
    became.clear();
    if (!all?.length) return null;
    const { top, height } = $('msgs').getBoundingClientRect(), end = $('chat').getBoundingClientRect().bottom, far = now ? height : 0;
    // The last one that can be in sight, without asking thousands. By their places: what
    // is on its way may be below one that comes after it.
    let low = 0, high = all.length - 1;
    while (low < high) { const i = (low + high + 1) >> 1; if (all[i].getBoundingClientRect().top - off(all[i]) < end + far) low = i; else high = i - 1; }
    for (let i = low; i >= 0; i--) {
      const r = all[i].getBoundingClientRect();
      if (r.bottom - off(all[i]) < top - far) break;
      if (r.bottom >= top && r.top < end) tops.set(key(all[i]), r.top);
    }
    return { tops, last: key(all[all.length - 1]) };
  }

  // Afterwards, in the same moment. `mine`: what is new at the end is what you sent.
  function to(was, mine) {
    const msgs = $('msgs'), style = getComputedStyle(document.documentElement), time = (name) => parseFloat(style.getPropertyValue(name));
    // Without motion, unseen, or with a card that hangs on a message: then nothing glides.
    if (!was || !time('--glide') || document.hidden || $('rows').childElementCount > MANY || document.querySelector('.written.over') || fromEnd(msgs) > 1) return land();
    const view = msgs.getBoundingClientRect(), tops = new Map([...was.tops].map(([k, top]) => [stands(k), top])), last = stands(was.last);
    const rows = [], fresh = [];
    for (let row = $('rows').lastElementChild, known = false; row; row = row.previousElementSibling) {
      const r = row.getBoundingClientRect(), k = key(row), top = r.top - off(row), bottom = top + r.height;
      if (bottom < view.top - view.height) break; // nothing sets out from further away
      known ||= k === last || tops.has(k);
      (known ? rows : fresh).push({ row, k, top, bottom, r, by: tops.has(k) ? tops.get(k) - top : null });
    }
    if (!rows.length) return land();
    const news = fresh.filter((x) => x.row.matches('.msg'));
    if (!mine && (news.length > FEW || news.some((x) => Date.now() - sentAt(inside(x.row)[0]) > JUST_NOW))) return land();
    // You were further up: then it is the last piece of the way down, as high as the chat.
    const most = (by) => Math.max(-view.height, Math.min(by, view.height));
    let by = most(rows.find((x) => x.by !== null)?.by ?? view.height);
    const room = mine && fresh.length ? $('chat').getBoundingClientRect().bottom - SEAM - fresh[0].bottom : Infinity;
    // What you sent goes along with the rest, unless it would start out of sight: a large picture,
    // or from further up. Then the rest passes below it.
    for (const x of fresh) x.by = by > room ? Math.min(LINE, room) : by;
    for (const x of rows) by = x.by = x.by === null ? by : most(x.by);

    const all = [...fresh, ...rows], left = way();
    const began = new Map([...(now?.by || [])].map(([k, far]) => [stands(k), far])), shown = new Set([...(now?.shown || [])].map(stands));
    // Nothing moved but what is on its way: then that goes on, and what was drawn anew goes along.
    if (now && all.every((x) => (rows.includes(x) && !tops.has(x.k) && !began.has(x.k)) || Math.abs(x.by - (began.get(x.k) || 0) * left) < 1)) {
      const at = now.on.values().next().value.startTime;
      Object.assign(now, { by: began, shown });
      for (const { row, k } of all) if (began.has(k) && !now.on.has(row)) { const a = move(row, began.get(k)); if (at !== null) a.startTime = at; now.on.set(row, a); row.classList.toggle('above', shown.has(k)); }
      return;
    }
    land();
    const moves = all.filter((x) => Math.abs(x.by) >= 1 && x.bottom > view.top - Math.max(0, x.by));
    if (!moves.length) return;
    const far = Math.max(...moves.map((x) => Math.abs(x.by)));
    now = { on: new Map(), by: new Map(), shown: new Set(), timing: { duration: Math.min(time('--glide-most'), time('--glide') * Math.sqrt(far / LINE)), easing: style.getPropertyValue('--glide-ease').trim() } };
    const lifted = moves.filter((x) => x.bottom + x.by > view.bottom && ((mine && news.includes(x)) || shown.has(x.k)));
    if (lifted.length) lift(lifted, view);
    for (const x of moves) { now.by.set(x.k, x.by); now.on.set(x.row, move(x.row, x.by)); x.row.classList.toggle('above', now.shown.has(x.k)); }
    now.on.values().next().value.onfinish = land;
  }
  const move = (e, by) => e.animate([{ transform: `translateY(${by}px)` }, { transform: 'translateY(0)' }], now.timing);

  // The chat ends at the field. So that you see what you sent as a whole from the start, a
  // copy of it lies over the field, in the same place: the part the chat cuts off. It hangs
  // on the end of the chat, so it stays there if the field grows meanwhile.
  function lift(rows, view) {
    const below = $('chat').getBoundingClientRect().bottom - view.bottom;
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
    const { on, over } = now;
    now = null;
    for (const [row, a] of on) { a.cancel(); row.classList.remove('above'); }
    over?.remove();
  }
  // Whoever scrolls meanwhile has the chat in hand at once.
  addEventListener('wheel', (e) => { if (now && e.target.closest?.('.chat')) land(); }, { capture: true, passive: true });
  addEventListener('scroll', (e) => { if (now && e.target === $('msgs') && fromEnd(e.target) > 1) land(); }, true);

  return { from, to, land, became: (was, is) => became.set('m-' + was, 'm-' + is), isOn: () => !!now };
})();
const fromEnd = (msgs) => msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight;
