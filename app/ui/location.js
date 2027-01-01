// Places in the chat: a card with a map in the message, and the map as large as
// the window. Where a place is comes from the index (crates/inbox/src/place.rs);
// map.js draws. Of a live location WhatsApp passes on only where it began, so
// nothing here says where someone is, only where they were.
// Loaded before app.js, whose parts it uses.
'use strict';

const locations = (() => {
  const LONGEST = 8 * 36e5; // that is how long WhatsApp lets someone share
  const on = () => !!state.status?.maps;
  const time = (m) => m.place.moved || m.at;
  const was = (m) => (m.from === 'me' ? 'You were' : `${firstName(m.from)} was`);
  // Who still shares can be followed on the phone.
  const follow = (m) => (m.from !== 'me' && Date.now() - new Date(m.at) < LONGEST ? words('follow', { net: netName(state.info?.network) }).text : '');
  const title = (m) => (m.place.live ? 'Live location' : m.place.name || 'Location');
  const line = (m) => (m.place.live ? words('place-was', { who: was(m), when: `at ${dated(new Date(time(m)), CLOCK)}`, follow: follow(m) }).text : m.place.address);

  const openInMaps = (m) => invoke('open_place', { messageId: m.id }).catch((e) => notice(e, true));

  // Someone's face where they were, a sign for a place and for yourself.
  const pin = (m, where, label) => ({ at: m.place.at, label, quiet: m.place.live,
    sign: m.place.live && m.from !== 'me' ? face(`pin ${where} ${m.id}`, m.from, m.picture || (state.isGroup ? null : state.info?.picture)) : el('div', { class: 'avatar sign' }, drawing('location')) });

  // --- in the message ---------------------------------------------------------

  // The same map again when the chat is drawn anew, so nothing flickers. Only
  // one that is in sight is loaded, one after the other: what was scrolled past
  // meanwhile isn't asked for. One that failed is tried again when it comes back
  // into sight, or by the large map after a click. So is one that was here and
  // is gone, because only so much of all maps is kept.
  const cards = new Map(), loads = new WeakMap(), waiting = new Set(), fresh = new WeakSet();
  const looking = new IntersectionObserver((all) => {
    for (const { target, isIntersecting } of all) if (isIntersecting) { fresh.add(target); waiting.add(target); } else waiting.delete(target);
    next();
  });
  let busy = false;
  async function next() {
    if (busy) return;
    busy = true;
    for (const box of waiting) { waiting.delete(box); if (box.isConnected) await loads.get(box)(); }
    busy = false;
  }
  function card(m) {
    const key = JSON.stringify([m.place, m.from, m.picture]), known = cards.get(m.id);
    if (known?.key === key) return known.box;
    let done = false;
    const small = map.make({ still: true, gone: () => { if (done && fresh.delete(box)) { done = false; waiting.add(box); next(); } } });
    const box = el('button', { type: 'button', class: 'ground', 'aria-label': `${title(m)}: show the map large`, title: 'Show the map large', onclick: () => large().open(m) }, small.box);
    small.pins([pin(m, 'card')]);
    small.show([m.place.at], 15);
    loads.set(box, async () => { if (!done) done = await small.load(); });
    looking.observe(box);
    if (cards.size > 60) for (const [id, old] of cards) if (!old.box.isConnected) cards.delete(id);
    cards.set(m.id, { key, box });
    return box;
  }

  const choices = (m, at) => menu(at, title(m), [
    { text: 'Open in Maps', sign: 'location', run: () => openInMaps(m) },
    { text: 'Show places on a map here', hint: 'Settings…', go: true, sign: 'settings', run: () => settingsPage.open('maps') },
  ], at);

  // What a message with a place has instead of its text. Without a map it looks
  // like a file or a contact (things.js).
  function parts(m) {
    const p = m.place, below = line(m), words = p.words && el('div', {}, links.into(p.words));
    if (!p.at || !on()) {
      const what = [drawing('location'), el('span', {}, el('span', { class: 'name', text: title(m) }), below && el('span', { class: 'how', text: below }))];
      return [p.at ? el('button', { type: 'button', class: 'thing', ...opens((e) => choices(m, e.currentTarget)) }, what) : el('div', { class: 'thing' }, what), words].filter(Boolean);
    }
    // In the line, so that the time stands beside the last of it.
    return [card(m), el('b', { class: 'called', text: title(m) }), below && el(words ? 'div' : 'span', { class: 'quiet', text: below }), words].filter(Boolean);
  }

  // --- as large as the window -----------------------------------------------------

  // With everyone else who began to share in this chat around that time, each
  // where they were last.
  function company(m) {
    if (!m.place.live) return [m];
    const last = new Map();
    for (const x of state.messages) if (x.place?.live && x.place.at && !x.deleted && Math.abs(new Date(x.at) - new Date(m.at)) < LONGEST) last.set(x.from, x);
    last.set(m.from, m);
    return [...last.values()];
  }

  let made;
  const large = () => (made ??= atlas());
  function atlas() {
    let m, now, late, busy = false, more = false;
    const about = el('div', { class: 'about' }), stage = el('div', { class: 'stage', tabindex: '-1', autofocus: true });
    // The key is the sign here: − and + say what they do.
    const step = (key, label, by) => el('button', { type: 'button', class: 'act', 'aria-label': label, title: label, 'aria-keyshortcuts': key, onclick: () => now.zoom(by) }, kbd(key));
    const box = el('dialog', { class: 'viewer atlas', 'aria-label': 'Map' },
      el('div', { class: 'bar' }, about, el('div', { class: 'tools' }, step('−', 'Farther away', -1), step('+', 'Nearer', 1),
        el('button', { type: 'button', class: 'btn', 'aria-keyshortcuts': 'Enter', onclick: () => openInMaps(m) }, 'Open in Maps', kbd('↩')),
        el('button', { type: 'button', class: 'act', 'aria-label': 'Close', 'aria-keyshortcuts': 'Escape', onclick: () => box.close() }, drawing('close'), kbd('esc')))), stage);
    document.body.append(box);

    // `m`: whose place this is about, and what Maps would show.
    function choose(x) {
      m = x;
      const said = m.place.live ? words('place-was', { who: m.from === 'me' ? 'were' : 'was', when: dayAndTime(time(m)), follow: follow(m) }).text : m.place.address || '';
      about.replaceChildren(el('b', { text: m.place.live ? (m.from === 'me' ? 'You' : m.from) : title(m) }), ` ${said}`);
      for (const b of stage.querySelectorAll('.folk button')) b.ariaCurrent = String(b.dataset.id === m.id);
    }
    // Around what is in the middle now. While one comes, the next waits: only
    // the last place that was gone to is loaded then.
    async function load() {
      more = true;
      if (busy) return;
      busy = true;
      while (more && box.open) { more = false; await now.load(); }
      busy = false;
    }
    function open(x) {
      const all = [x, ...company(x).filter((p) => p !== x)];
      // Moved to where there is no map yet: it is loaded once it stands still.
      now = map.make({ moved: () => { clearTimeout(late); late = setTimeout(() => { if (box.open && now.bare()) load(); }, 600); } });
      now.pins(all.map((p) => pin(p, 'large', all.length > 1 && (p.from === 'me' ? 'You' : firstName(p.from)))));
      stage.replaceChildren(now.box, ...(all.length > 1 ? [el('div', { class: 'folk' }, all.map((p) => el('button', { type: 'button', 'data-id': p.id, onclick: () => { choose(p); now.show([p.place.at], 16); load(); } },
        el('b', { text: p.from === 'me' ? 'You' : p.from }), el('span', { text: `Here ${dayAndTime(time(p))}` }))))] : []));
      choose(x);
      box.showModal();
      const names = stage.querySelector('.folk');
      now.show(all.map((p) => p.place.at), 16, names ? names.offsetLeft + names.offsetWidth : 0);
      load();
    }
    box.addEventListener('close', () => { clearTimeout(late); stage.replaceChildren(); about.replaceChildren(); });
    box.addEventListener('keydown', (e) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const by = { ArrowLeft: [90, 0], ArrowRight: [-90, 0], ArrowUp: [0, 90], ArrowDown: [0, -90] }[e.key];
      const nearer = { '+': 1, '=': 1, '-': -1, '−': -1 }[e.key];
      if (by) now.push(...by);
      else if (nearer) now.zoom(nearer);
      else if (e.key === 'Enter' && !e.target.closest('button')) openInMaps(m);
      else return;
      e.preventDefault();
    });
    return { open, close: () => box.close() };
  }

  // Maps were turned on or off, here or by a command: the chat is drawn anew.
  let drawn = false;
  function changed() {
    if (on() === drawn) return;
    drawn = on();
    if (!drawn) { map.forget(); made?.close(); }
    cards.clear();
    const box = $('msgs');
    if (!box || !state.messages?.some((m) => m.place)) return;
    const [top, end] = [box.scrollTop, state.stick];
    drawMessages();
    if (end) toEnd(box); else box.scrollTop = top;
  }

  return { parts, changed, open: (m) => large().open(m), close: () => made?.close() };
})();
