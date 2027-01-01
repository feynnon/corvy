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
    draw();
    let done, why;
    try { done = await how(); } catch (e) { why = String(e); }
    now.chosen.delete(p.key);
    if (why) notice(`${failed} ${why}`, true);
    await load();
    if (!why && !done && now.list.some((other) => other.name === p.name && other.may === 'asks')) notice(`Your answer came too late. “${p.name}” has asked again.`);
  }
  const decide = (p, yes) => answer(p, yes ? 'yes' : 'no', () => invoke('decide', { key: p.key, yes }), 'Your answer wasn’t saved, so this program still can’t send anything.');
  const stop = (p) => answer(p, 'ended', () => invoke('stop_program', { key: p.key }), `“${p.name}” wasn’t stopped and can still send messages as you.`);

  // --- the question -----------------------------------------------------------------

  // All that one who is allowed can do (crates/inbox/src/door): nothing may be missing here.
  const MAY = 'mark chats as read, mute them or take them off your list, open pictures and files, and change settings';

  let over;
  function drawQuestion() {
    const p = shown().find((p) => p.may === 'asks' && p.until > Date.now());
    clearTimeout(over);
    if (p) over = setTimeout(drawQuestion, p.until - Date.now() + 50);
    const key = p ? [p.key, p.name, p.instead].join() : null;
    if (key === now.card) return;
    now.card = key;
    const does = (text, yes) => el('button', { type: 'button', class: 'btn', onclick: (e) => { if (card.by(e)) decide(p, yes); } }, text);
    $('asks').replaceChildren(...(p ? [el('div', { class: 'told' }, el('b', { text: `Let “${p.name}” send messages as you?` }),
      el('span', { text: `${p.instead ? `You already allowed a “${p.name}”. This one would replace it. ` : ''}Without asking again, it could send in every chat, ${MAY}. Only allow it if you just set it up yourself.` }),
      el('div', {}, does('Allow', true), does('Don’t allow', false)))] : []));
    card.drawn();
  }

  // --- in the settings ----------------------------------------------------------------

  const ABOUT = {
    asks: (p) => `Wants to be allowed. Asked ${dayAndTime(p.at)}.`,
    yes: (p) => `Allowed ${dayAndTime(p.at)}.`,
    no: (p) => `You said no ${dayAndTime(p.at)}.`,
    ended: (p) => `Stopped ${dayAndTime(p.at)}. What it hadn’t sent yet waits in the chats for you.`,
  };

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
      now.lines.get('fine', '', () => el('p', { class: 'fine', text: `A program you allow can send in every chat as you, ${MAY}. Only you decide this: your agents can’t.` })),
      ...all.map((p) => row(`program.${p.key}`, { title: p.name, about: ABOUT[p.may](p), controls: can[p.may] && { key: p.may, make: () => can[p.may](p) } })),
      row('sent-by-others', {
        title: 'What they sent', about: 'Every message that another program sent as you.',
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
  function opened(where) {
    Object.assign(now, { sent: null, more: false, wrong: '', read: false, lines: new Drawn(), page: where });
  }

  return { load, rows, any: () => now.list.length > 0, refresh: () => refresh(), opened };
})();
