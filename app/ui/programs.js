// Which other programs on this Mac may send messages as you: the question below the list,
// their part in the settings, and what they have sent (crates/inbox/src/programs.rs).
// Loaded before settings.js, which shows the rows, and app.js, whose parts it uses.
'use strict';

const programs = (() => {
  // `list`: as the app knows them. `sent`: what they sent, null while nobody looks.
  // `chosen`: what was just clicked, until the app has it. `lines`: those that are drawn.
  const now = { list: [], sent: null, read: false, more: false, wrong: '', lines: null, chosen: new Map(), card: null, asked: 0, page: null };
  // Only what you meant counts (meant.js), in the settings on all of the page.
  const card = meant.cards('asks'), page = meant.place();

  const shown = () => now.list.map((p) => ({ ...p, ...now.chosen.get(p.key) }));

  async function load() {
    const mine = ++now.asked;
    const list = await invoke('programs').catch(() => null);
    if (!list || mine !== now.asked) return; // what was last known stays
    now.list = list;
    drawAnew();
  }
  // Nobody clicked: if that moves the rows of the settings, a click in this moment doesn't count.
  function drawAnew() {
    const before = standing();
    draw();
    const after = standing();
    if (before && [...after].some(([id, place]) => before.get(id) !== place)) page.moves();
  }
  // Where the rows of the settings stand on their page, however far that is scrolled.
  function standing() {
    if (!settingsPage.isOpen()) return null;
    const from = now.page.getBoundingClientRect().top - now.page.scrollTop;
    return new Map([...now.page.querySelectorAll('.srow')].map((r) => [r.dataset.id, Math.round(r.getBoundingClientRect().top - from)]));
  }
  document.addEventListener('click', (e) => { if (page.justMoved() && e.target.closest?.('.srow')) e.stopPropagation(); }, true);

  // At once in the picture; if it didn't work it is as before, and says so.
  async function answer(p, may, how, failed) {
    now.chosen.set(p.key, { may, until: null, at: Date.now() });
    draws(draw);
    let done;
    try { done = await how(); } catch (e) { notice(words(failed, { name: p.name, why: why(e, 'again') }), true); }
    now.chosen.delete(p.key);
    await load();
    if (done === false && now.list.some((other) => other.name === p.name && other.may === 'asks')) notice(words('asked-again', { name: p.name }));
  }
  const decide = (p, yes) => answer(p, yes ? 'yes' : 'no', () => invoke('decide', { key: p.key, yes }), 'answer-not-saved');
  const stop = (p) => answer(p, 'ended', () => invoke('stop_program', { key: p.key }), 'not-stopped');

  // --- the question -----------------------------------------------------------------

  let over;
  function drawQuestion() {
    const p = shown().find((p) => p.may === 'asks' && p.until > Date.now());
    clearTimeout(over);
    if (p) over = setTimeout(drawQuestion, p.until - Date.now() + 50);
    const key = p ? [p.key, p.name, p.instead].join() : null;
    if (key === now.card) return;
    now.card = key;
    const does = (text, yes) => el('button', { type: 'button', class: 'btn', onclick: (e) => { if (card.by(e)) decide(p, yes); } }, text);
    $('asks').replaceChildren(...(p ? [el('div', { class: 'told' }, el('b', { text: words('may-it', { name: p.name }) }),
      el('span', { text: words(p.instead ? 'may-write-instead' : 'may-write', { name: p.name }) }),
      el('div', {}, does('Allow', true), does('Don’t allow', false)))] : []));
    card.drawn();
  }

  // --- in the settings ----------------------------------------------------------------

  const ABOUT = {
    asks: 'program-asks', yes: 'program-yes', no: 'program-no', ended: 'program-ended',
  };
  // What a stopped one hadn't sent yet only you can send now (outbox.js). Most leave nothing.
  const leftBy = (p) => [...going.values()].flat().some((o) => o.asks && o.failed && o.by?.toLowerCase() === p.name.toLowerCase());
  const about = (p) => (p.may === 'ended' && leftBy(p) ? 'program-ended-left' : ABOUT[p.may]);

  // `row` and `button` as the settings make them.
  function rows(row, button) {
    const all = shown();
    if (!all.length) return [];
    const does = (text, run, more) => button(text, (e) => { if (page.by(e)) run(); }, more);
    const can = {
      asks: (p) => [does('Allow', () => decide(p, true)), does('Don’t allow', () => decide(p, false))],
      yes: (p) => [does('Stop', () => stop(p), { 'aria-label': `Stop ${p.name}` })],
      no: (p) => [does('Allow', () => decide(p, true))],
    };
    const looks = now.sent !== null;
    return [
      now.lines.get('fine', '', () => el('p', { class: 'fine', text: words('programs-may') })),
      ...all.map((p) => row(`program.${p.key}`, { title: p.name, about: words(about(p), { when: dayAndTime(p.at) }).text, controls: can[p.may] && { key: p.may, make: () => can[p.may](p) } })),
      row('sent-by-others', {
        title: 'What they sent', about: words('what-they-sent').text,
        bad: false, more: now.wrong, controls: { key: String(looks), make: () => button(looks ? 'Hide' : 'Show', look, { 'aria-expanded': String(looks) }) },
      }),
      ...(looks ? sentRows(button) : []),
    ];
  }

  // --- what they sent -----------------------------------------------------------------

  function look() {
    Object.assign(now, now.sent ? { sent: null, wrong: '' } : { sent: [] });
    settingsPage.draw();
    document.querySelector('[data-id="sent-by-others"] .btn')?.focus({ preventScroll: true });
    refresh();
  }

  // The newest anew, and what was there of the older ones stays; or, with `last`, what
  // comes after that one.
  let turn = 0;
  async function refresh(last) {
    if (!now.sent) return;
    const mine = turn;
    let got;
    try { got = await invoke('sent_by_others', { at: last?.at ?? null, id: last?.id ?? null }); } catch (e) { got = null; now.wrong = why(e).text; }
    if (!now.sent || mine !== turn) return;
    if (got) {
      const ids = new Set(got.list.map((one) => one.id)), end = got.list.at(-1);
      const rest = now.sent.filter((one) => !ids.has(one.id));
      const older = last ? [] : rest.filter((one) => got.more && end && one.at <= end.at);
      if (last || !older.length) now.more = got.more;
      now.wrong = '';
      now.sent = last ? [...rest, ...got.list] : [...got.list, ...older];
      now.read = true;
    }
    settingsPage.draw();
  }

  // None of what was there counts any more, nor an answer that is on its way.
  function anew() {
    if (!now.sent) return;
    turn++;
    Object.assign(now, { sent: [], more: false, read: false });
    settingsPage.draw();
    refresh();
  }

  const BECAME = {
    waits: () => ['On its way'],
    asks: () => ['Waits for you'],
    failed: (is) => [[is.unsure ? 'Maybe not sent' : 'Not sent', why(is.why, '').text].filter(Boolean).join(': '), true, is.why],
    gone: (is) => [is.unsure ? 'Taken back, may have arrived' : 'Taken back'],
  };
  function sentRow(one) {
    const [became, bad, title] = BECAME[one.is.state]?.(one.is) || [];
    const what = one.emoji ? `${one.on ? one.emoji : `Took ${one.emoji} back`}${one.text ? ` ${one.on ? 'to' : 'from'} “${one.text}”` : ''}` : one.text || (one.is.state === 'sent' ? 'Not here any more' : '');
    return el('button', { type: 'button', class: 'went', disabled: !one.chat, onclick: () => openChat(one.chat_id, one.message_id || undefined) },
      face('went ' + one.id, one.chat || '?', one.picture),
      el('div', { class: 'body' },
        el('div', {}, el('b', { text: one.chat || 'A chat that is gone' }), el('span', { class: 'by', text: `from ${one.by}` }), el('span', { class: 'time', text: when(one.at) })),
        el('div', {}, el('span', { class: 'text', text: what }), became && el('span', { class: bad ? 'became bad' : 'became', text: became, title }))));
  }
  function sentRows(button) {
    if (!now.sent.length) return now.read ? [now.lines.get('none', '', () => el('p', { class: 'fine', text: words('nothing-yet') }))] : [];
    const list = now.sent.map((one) => now.lines.get(one.id, JSON.stringify(one) + when(one.at), () => sentRow(one)));
    if (now.more) list.push(now.lines.get('more', now.sent.at(-1).id, () => el('div', { class: 'older' }, button('Older ones', (e) => { e.currentTarget.disabled = true; refresh(now.sent.at(-1)); }))));
    return list;
  }

  function draw() {
    drawQuestion();
    settingsPage.draw();
  }
  // The settings are, on this page.
  function opened(where) {
    Object.assign(now, { sent: null, more: false, wrong: '', read: false, lines: new Drawn(), page: where });
  }

  return { load, rows, any: () => now.list.length > 0, refresh: () => refresh(), anew, opened, drawAnew };
})();
