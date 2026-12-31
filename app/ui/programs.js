// Which other programs on this Mac may write in your name: the question below the list,
// their part in the settings, and what they have sent (crates/inbox/src/programs.rs).
// Loaded before settings.js, which shows the rows, and app.js, whose parts it uses.
'use strict';

const programs = (() => {
  // `list`: as the app knows them. `sent`: what they sent, null while nobody looks.
  // `chosen`: what was just clicked, until the app has it. `lines`: those that are drawn.
  const now = { list: [], sent: null, read: false, more: false, wrong: '', lines: null, chosen: new Map(), card: null, asked: 0, page: null };
  // What comes by itself, or is moved by something else, stands where something else to click
  // was a moment ago: what is clicked before you can have read it doesn't count, nor does
  // the second click of a double one if the first met something else. In the settings that
  // is so for all of the page.
  const READ = 700, NEVER = -READ;
  const moved = { card: NEVER, page: NEVER };
  const meant = (e, where) => first === e.currentTarget && performance.now() - moved[where] >= READ;
  // Of clicks right after each other: the button the first one met, or null. A click that only
  // brought the window to the front never gets here, so the one after it is the first.
  let first;
  addEventListener('blur', () => { first = undefined; });
  document.addEventListener('click', (e) => { if (e.detail < 2 || first === undefined) first = e.target.closest?.('button') ?? null; }, true);
  const placeOf = (x) => { const { left, top, width } = x.getBoundingClientRect(); return [left, top, width].map(Math.round).join(); };

  const shown = () => now.list.map((p) => ({ ...p, ...now.chosen.get(p.key) }));

  async function load() {
    const mine = ++now.asked;
    const list = await invoke('programs').catch(() => null);
    if (!list || mine !== now.asked) return; // what was last known stays
    now.list = list;
    const before = standing();
    draw();
    const after = standing();
    if (before && [...after].some(([id, place]) => before.get(id) !== place)) moved.page = performance.now();
  }
  // Where the rows of the settings stand on their page, however far that is scrolled.
  function standing() {
    if (!settingsPage.isOpen()) return null;
    const from = now.page.getBoundingClientRect().top - now.page.scrollTop;
    return new Map([...now.page.querySelectorAll('.srow')].map((r) => [r.dataset.id, Math.round(r.getBoundingClientRect().top - from)]));
  }
  function justMoved(e) {
    if (performance.now() - moved.page < READ && e.target.closest?.('.srow')) e.stopPropagation();
  }
  document.addEventListener('click', justMoved, true);

  // At once in the picture; if it didn't work it is as before, and says so.
  async function answer(p, may, how) {
    now.chosen.set(p.key, { may, until: null, at: Date.now() });
    draw();
    let done, why;
    try { done = await how(); } catch (e) { why = String(e); }
    now.chosen.delete(p.key);
    if (why) notice(`Nothing has changed for “${p.name}”: ${why}`, true);
    else if (!done) notice(`Nothing has changed: “${p.name}” has asked anew in the meantime.`);
    await load();
    return !why && done;
  }
  async function decide(p, yes) {
    if (!(await answer(p, yes ? 'yes' : 'no', () => invoke('decide', { key: p.key, yes })))) return;
    if (!settingsPage.isOpen()) notice(yes ? `“${p.name}” may write in your name now. You can stop it in the settings.` : `“${p.name}” may not write in your name. You can still allow it in the settings.`);
  }
  const stop = (p) => answer(p, 'ended', () => invoke('stop_program', { key: p.key }));

  // --- the question -----------------------------------------------------------------

  // Something above or below it has another size now.
  let place;
  function looksWhere() {
    const at = $('asks').firstChild && placeOf($('asks').firstChild);
    if (at !== place) moved.card = performance.now();
    place = at;
  }
  const sizes = new ResizeObserver(looksWhere);
  addEventListener('resize', looksWhere); // it may move and keep its size

  let over;
  function drawQuestion() {
    const p = shown().find((p) => p.may === 'asks' && p.until > Date.now());
    clearTimeout(over);
    if (p) over = setTimeout(drawQuestion, p.until - Date.now() + 50);
    const key = p ? [p.key, p.name, p.instead].join() : null;
    if (key === now.card) return;
    now.card = key;
    sizes.disconnect();
    if (!p) return $('asks').replaceChildren();
    const does = (text, yes) => el('button', { type: 'button', class: 'btn', onclick: (e) => { looksWhere(); if (meant(e, 'card')) decide(p, yes); } }, text);
    $('asks').replaceChildren(el('div', { class: 'told' }, el('b', { text: `“${p.name}” wants to write in your name` }),
      el('span', { text: 'It can then send in all your chats without asking you each time, mark them as read and change settings. Allow it only if you are setting it up right now.' + (p.instead ? ` The “${p.name}” that may write until now stops then.` : '') }),
      el('div', {}, does('Allow', true), does('Don’t allow', false))));
    moved.card = performance.now();
    place = placeOf($('asks').firstChild);
    for (const x of [$('chats'), ...$('asks').parentElement.children]) sizes.observe(x);
  }

  // --- in the settings ----------------------------------------------------------------

  const ABOUT = {
    asks: (p) => `Wants to write in your name. It asked ${dayAndTime(p.at)}.`,
    yes: (p) => `May write in your name, in all your chats, and change settings. You allowed it ${dayAndTime(p.at)}.`,
    no: (p) => `May not write in your name. You said no ${dayAndTime(p.at)}.`,
    ended: (p) => `Stopped ${dayAndTime(p.at)}. What still waited stays in its chat, for you to send or delete. To write again it has to ask anew.`,
  };

  // `row` and `button` as the settings make them.
  function rows(row, button) {
    const all = shown();
    if (!all.length) return [];
    const does = (text, run, more) => button(text, (e) => { if (meant(e, 'page')) run(); }, more);
    const can = {
      asks: (p) => [does('Allow', () => decide(p, true)), does('Don’t allow', () => decide(p, false))],
      yes: (p) => [does('Stop', () => stop(p), { 'aria-label': `Stop ${p.name}` })],
      no: (p) => [does('Allow', () => decide(p, true))],
    };
    const looks = now.sent !== null;
    return [
      ...all.map((p) => row(`program.${p.key}`, { title: p.name, about: ABOUT[p.may](p), controls: can[p.may] && { key: p.may, make: () => can[p.may](p) } })),
      row('sent-by-others', {
        title: 'What they sent', about: 'Everything that went out in your name from another program, and what became of it.',
        bad: false, more: now.wrong, controls: { key: String(looks), make: () => button(looks ? 'Hide' : 'Show', look, { 'aria-expanded': String(looks) }) },
      }),
      ...(looks ? sentRows(button) : []),
      now.lines.get('fine', '', () => el('p', { class: 'fine', text: 'Only you can change this, and only here: no command does it.' })),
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
  async function refresh(last) {
    if (!now.sent) return;
    let got;
    try { got = await invoke('sent_by_others', { at: last?.at ?? null, id: last?.id ?? null }); } catch (e) { got = null; now.wrong = String(e); }
    if (!now.sent) return;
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

  const BECAME = {
    waits: () => ['On its way'],
    asks: () => ['Waits for you'],
    failed: (is) => [`${is.unsure ? 'Maybe not sent' : 'Not sent'}: ${is.why}`, true],
    gone: (is) => [is.unsure ? 'Taken back, may have arrived' : 'Taken back'],
  };
  function sentRow(one) {
    const [became, bad] = BECAME[one.is.state]?.(one.is) || [];
    const what = one.emoji ? `${one.on ? one.emoji : `Took ${one.emoji} back`}${one.text ? ` ${one.on ? 'to' : 'from'} “${one.text}”` : ''}` : one.text || (one.is.state === 'sent' ? 'Not here any more' : '');
    return el('button', { type: 'button', class: 'went', disabled: !one.chat, onclick: () => openChat(one.chat_id, one.message_id || undefined) },
      face('went ' + one.id, one.chat || '?', one.picture),
      el('div', { class: 'body' },
        el('div', {}, el('b', { text: one.chat || 'A chat that is gone' }), el('span', { class: 'by', text: `from ${one.by}` }), el('span', { class: 'time', text: when(one.at) })),
        el('div', {}, el('span', { class: 'text', text: what }), became && el('span', { class: bad ? 'became bad' : 'became', text: became }))));
  }
  function sentRows(button) {
    if (!now.sent.length) return now.read ? [now.lines.get('none', '', () => el('p', { class: 'fine', text: 'Nothing yet.' }))] : [];
    const list = now.sent.map((one) => now.lines.get(one.id, JSON.stringify(one) + when(one.at), () => sentRow(one)));
    if (now.more) list.push(now.lines.get('more', now.sent.at(-1).id, () => el('div', { class: 'older' }, button('Older ones', (e) => { e.currentTarget.disabled = true; refresh(now.sent.at(-1)); }))));
    return list;
  }

  function draw() {
    drawQuestion();
    settingsPage.draw();
  }
  // The settings are, on this page.
  function opened(page) {
    Object.assign(now, { sent: null, more: false, wrong: '', read: false, lines: new Drawn(), page });
  }

  return { load, rows, refresh: () => refresh(), opened };
})();
