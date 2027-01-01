// The settings: one page in the place of the open chat, and below the list
// what a command changed that lets others see more. What can be set, its words
// and how it is now come from the app (crates/inbox/src/settings.rs), and the
// command line has the same list; so a new one shows here by itself.
// Loaded before app.js, whose parts it uses.
'use strict';

const settingsPage = (() => {
  // `back`: the chat that was open. `rows` stay the same elements while the page
  // is open, so a switch moves and the keyboard stays where it is.
  // `asked`: how often the list was asked for. `saving`: switches on their way.
  const now = { open: false, asked: 0, saving: 0, back: null, list: [], command: null, rows: new Map(), wrong: new Map(), connecting: new Set() };
  const button = (text, onclick, more = {}) => el('button', { type: 'button', class: 'btn', onclick, ...more }, text);
  const link = (text, onclick) => el('button', { type: 'button', class: 'link', onclick, text });

  // Puts new things into a box only if they are others than before, and says so.
  function fill(box, key, make) {
    if (box.dataset.key === key) return false;
    box.dataset.key = key;
    box.replaceChildren(...[make()].flat(2).filter(Boolean));
    return true;
  }

  // Moving an element would take the keyboard from it, so only when it must be.
  function arrange(box, kids) {
    for (const gone of [...box.children].filter((k) => !kids.includes(k))) gone.remove();
    kids.forEach((k, i) => { if (box.children[i] !== k) box.insertBefore(k, box.children[i] || null); });
  }

  // --- a row ----------------------------------------------------------------

  let saved = Promise.resolve();
  const toggle = (name, id) => el('button', { type: 'button', class: 'switch', role: 'switch', 'aria-label': name, onclick: async (e) => {
    const b = e.currentTarget, on = b.ariaChecked !== 'true';
    const put = (on) => { const s = now.list.find((s) => s.name === id); if (s) s.on = on; };
    b.ariaChecked = String(on);
    put(on); // it is drawn anew meanwhile, and stays where it was put
    now.wrong.delete(id);
    // One after the other: the last click is what counts in the end.
    now.saving++;
    await (saved = saved.then(() => invoke('set_setting', { name: id, on })).then(() => now.wrong.delete(id), (err) => {
      put(!on);
      now.wrong.set(id, { on, err });
    }));
    now.saving--;
    await Promise.all([load(), refreshStatus()]);
  } }, el('i'));

  // `sign`: before the words. `controls`: { key, make }, at the right. `on`: a
  // switch there, null for none. `changed`: when a command did it, or the program
  // `by`; `note`: the app's word for that change, which goes back with the answer.
  function row(id, { sign, title, tag, about, bad, more, controls, on = null, off, changed, by, note }) {
    let r = now.rows.get(id);
    if (!r) {
      const [head, text, extra, right] = [el('div', { class: 'title' }), el('p'), el('div', { class: 'extra' }), el('div', { class: 'controls' })];
      r = { box: el('div', { class: 'srow', 'data-id': id }, sign, el('div', { class: 'words' }, head, text, extra), right), head, text, extra, right };
      now.rows.set(id, r);
    }
    fill(r.head, title + (tag || ''), () => [el('span', { text: title }), tag && el('span', { class: 'tag', text: tag })]);
    if (r.text.textContent !== about) r.text.textContent = about;
    r.text.classList.toggle('bad', !!bad);
    // Turned off, but its maps couldn't be deleted: then it is saved all the same.
    const failed = now.wrong.get(id), wrong = failed && (failed.on === on ? `It is ${on ? 'on' : 'off'}, but: ${failed.err}` : `Not saved, so it is still ${on ? 'on' : 'off'}: ${failed.err}`);
    fill(r.extra, [more || '', wrong, note].join('|'), () => [
      more && el('p', { text: more }),
      wrong && el('p', { class: 'bad', role: 'alert', text: wrong }),
      changed && el('div', { class: 'changed' }, el('span', { text: `Changed ${dayAndTime(changed)} ${by ? `by “${by}”` : 'on the command line'}` }), link('Undo', () => answer(id, note, true))),
    ]);
    fill(r.right, `${controls ? controls.key : ''}|${on !== null}`, () => [controls && controls.make(), on !== null && toggle(title, id)]);
    const s = r.right.querySelector('.switch');
    if (s) { s.ariaChecked = String(on); s.disabled = !!off; }
    r.box.classList.toggle('off', !!off);
    return r.box;
  }

  const showSokki = (text, page) => button(text, () => invoke('show_sokki', { page }).catch((e) => notice(String(e), true)));
  function settingRow(s) {
    // Something that is on but can't happen has what helps in place of its
    // switch. What protects the user can always be turned off. If Sokki isn't
    // here, it only says so: the last section has the button, once for all.
    const helps = !s.protects_you && s.on && s.helps, without = helps === 'get-sokki';
    return row(s.name, {
      title: s.title, tag: s.protects_you ? 'Leaves this Mac' : without && 'With Sokki', changed: s.changed, by: s.by, note: s.note,
      about: s.waits && !s.protects_you && !without ? s.waits : s.about,
      more: s.protects_you && s.waits,
      controls: helps && !without && { key: helps, make: () => showSokki('Open Sokki', false) },
      on: helps ? null : s.on, off: s.protects_you && !s.on && !!s.waits,
    });
  }

  // The one place that offers Sokki, and only to those who don't have it. `model`:
  // this Mac can also have its language model.
  function sokki({ model }) {
    const line = (sign, text) => el('li', {}, drawing(sign), el('span', { text }));
    return el('div', { class: 'srow sokki', 'data-id': 'sokki' }, el('img', { src: 'sokki.svg', alt: '' }),
      el('div', { class: 'words' }, el('div', { class: 'title' }, el('span', { text: 'Sokki' })),
        el('p', { text: 'Writes down what is said, on this Mac. Free, open source and from the makers of this app. You don’t need it. It adds:' }),
        el('ul', {},
          model && line('move', 'New chats sorted into Work and Private.'),
          model && line('text', 'The text of long voice messages without the ums, in paragraphs.'),
          line('dictate', 'Dictating in every other app, too.')),
        el('p', { text: 'Opens sokki.org. Sokki loads about 1\u00a0GB for speech.' + (model ? ' The first two also need its language model: 5\u00a0GB more, in Sokki under Models.' : '') })),
      el('div', { class: 'controls' }, showSokki('Get Sokki', true)));
  }

  // --- accounts, and whether agents may read them -----------------------------

  async function logIn(n) {
    now.connecting.add(n);
    draw();
    await connect(n);
    now.connecting.delete(n);
    load();
  }

  function accountRows() {
    const may = new Map(now.list.filter((s) => s.network).map((s) => [s.network, s]));
    const all = [...new Set([...may.keys(), ...Object.keys(state.accounts)])].sort((a, b) => may.has(b) - may.has(a) || netName(a).localeCompare(netName(b)));
    const known = Object.keys(state.accounts).length;
    return all.map((n) => {
      const s = may.get(n), a = state.accounts[n];
      const about = now.connecting.has(n) ? 'Log in in the window that just opened.'
        : !a ? (known ? 'Not connected any more. Its chats stay.' : '')
        : a.connected === null ? 'Not answering yet. It starts again by itself.'
        : a.connected ? (s && !s.on ? 'Connected. Agents see nothing of it.' : 'Connected')
        : a.login_ended ? 'Logged out. New messages don’t arrive.' : 'Not connected';
      const out = a?.connected === false;
      return row(`agents.${n}`, {
        sign: logo(n, true), title: netName(n), about, bad: out && a.login_ended && !now.connecting.has(n), changed: s?.changed, by: s?.by, note: s?.note,
        controls: out && { key: 'connect ' + now.connecting.has(n), make: () => button('Connect', () => logIn(n), { 'aria-label': `Connect ${netName(n)}`, disabled: now.connecting.has(n) }) },
        on: s ? s.on : null,
      });
    });
  }

  function keptChats() {
    const n = (state.status?.agent_access?.chats || []).length;
    return n && `${n === 1 ? 'One chat is' : `${n} chats are`} kept from agents one by one. ${n === 1 ? 'It stays' : 'They stay'} hidden, whatever is switched here.`;
  }

  // --- the command line ------------------------------------------------------------

  const COMMAND = 'corvy settings';
  let copied;
  function copyCommand(e) {
    const b = e.currentTarget, show = (sign, text) => { b.firstChild.replaceWith(drawing(sign)); b.ariaLabel = b.title = text; };
    navigator.clipboard.writeText(COMMAND).then(() => {
      show('copied', 'Copied');
      clearTimeout(copied);
      copied = setTimeout(show, 1500, 'copy', 'Copy the command');
    }, (x) => notice(String(x), true));
  }
  const code = () => el('code', { class: 'cmd' }, el('span', { text: COMMAND }), el('button', { type: 'button', class: 'act', 'aria-label': 'Copy the command', title: 'Copy the command', onclick: copyCommand }, drawing('copy')));

  async function askTerminal(setUp) {
    try { now.command = await invoke('terminal_command', { setUp }); } catch (e) { now.command = { is: setUp ? 'failed' : 'unknown', why: String(e) }; }
    draw();
  }

  function commandLine() {
    if (!now.open) return;
    const c = now.command || { is: 'asking' };
    const all = `Your agents can change ${programs.any() ? 'almost ' : ''}all of this too`;
    const does = (text) => button(text, (e) => { e.currentTarget.disabled = true; askTerminal(true); });
    const [text, make] = {
      ready: [`${all}. Ask them, or type it yourself.`, code],
      missing: [`${all}, with the command corvy. It isn’t set up on this Mac yet.`, () => does('Set up')],
      unfound: c.can_add ? ['The command corvy is set up, but new Terminal windows don’t find it yet.', () => does('Add it to the PATH')]
        : ['The command corvy is set up, but new Terminal windows don’t find it yet. Add ~/.local/bin to your PATH.'],
      taken: [`Another program called corvy comes first in Terminal: ${c.by}. Remove it to use this one.`],
      failed: [`The command corvy could not be set up: ${c.why}`, () => does('Try again')],
    }[c.is] || [`${all}, with the command corvy.`];
    fill(now.say, c.is + text, () => [drawing('agents'), el('span', { text }), make?.()]);
  }

  // --- the page ------------------------------------------------------------------

  // The headings come from the list, in its order; accounts have their own.
  function draw() {
    commandLine();
    if (!now.open || !now.loaded) return;
    const others = programs.rows(row, button);
    const parts = new Map([['Accounts', accountRows()], ...(others.length ? [['Other programs', others]] : [])]);
    for (const s of now.list) if (!s.network) parts.set(s.part, [...(parts.get(s.part) || []), settingRow(s)]);
    const accounts = parts.get('Accounts');
    if (accounts.length) {
      const kept = keptChats();
      accounts.unshift(now.head);
      if (kept) { now.kept.textContent = kept; accounts.push(now.kept); }
    } else parts.delete('Accounts');
    if (now.offer) parts.set('More with Sokki', [now.sokki ||= sokki(now.offer)]);
    for (const [title, rows] of parts) {
      let card = now.cards.get(title);
      if (!card) {
        card = el('div', { class: 'card' });
        now.cards.set(title, card);
        el('section', { 'aria-label': title }, el('h2', { text: title }), card);
      }
      arrange(card, rows);
    }
    arrange(now.column, [now.say, now.trouble, ...[...parts.keys()].map((title) => now.cards.get(title).parentElement)]);
    // Opened for one of them: it is in the middle, with the keyboard on its switch.
    const wanted = now.rows.get(now.at);
    if (!wanted) return;
    now.at = null;
    wanted.box.scrollIntoView({ block: 'center' });
    wanted.right.querySelector('.switch')?.focus({ preventScroll: true });
  }

  async function load() {
    const mine = ++now.asked;
    const got = await invoke('settings').catch((e) => ({ list: now.list, trouble: [String(e)], offer: now.offer }));
    // Only the newest answer counts, and none from before a switch was moved:
    // it would jump back. When it is saved, the list is asked for again.
    if (!now.open || mine !== now.asked || now.saving) return;
    now.list = got.list;
    now.offer = got.offer;
    now.loaded = true;
    programs.refresh();
    now.trouble.replaceChildren(...got.trouble.map((text) => el('p', { text })));
    draw();
    // What it waits for may be on its way (the speech model): the page counts along.
    clearTimeout(now.soon);
    if (now.list.some((s) => s.on && s.waits && !s.helps)) now.soon = setTimeout(() => now.open && load(), 2000);
  }

  // `at`: the setting it is about.
  function open(at) {
    closeMenu();
    stopRecording();
    hush();
    // Without an open chat its keys do nothing, and nothing counts as read.
    Object.assign(now, { open: true, at, loaded: false, back: state.chat, list: [], offer: null, sokki: null, rows: new Map(), cards: new Map(), wrong: new Map() });
    state.chat = state.info = null;
    now.say = el('div', { class: 'say' });
    now.trouble = el('div', { class: 'error', role: 'alert' });
    now.head = el('div', { class: 'thead', 'aria-hidden': 'true', text: 'Agents may read' });
    now.kept = el('p', { class: 'fine' });
    now.column = el('div', { class: 'col' }, now.say, now.trouble);
    const page = el('div', { class: 'page', tabindex: '-1', role: 'region', 'aria-label': 'Settings' }, now.column);
    $('chat').replaceChildren(
      el('header', { 'data-tauri-drag-region': 'deep' }, el('div', { class: 'crumb' }, el('span', { class: 'title', text: 'Settings' })),
        el('div', { class: 'acts' }, el('button', { type: 'button', class: 'act', 'aria-label': 'Close the settings', title: 'Close the settings (esc)', 'aria-keyshortcuts': 'Escape', onclick: () => close() }, drawing('close'), kbd('esc')))),
      page);
    for (const r of document.querySelectorAll('.row')) r.setAttribute('aria-current', 'false');
    mark();
    menuFor(null);
    page.focus({ preventScroll: true });
    programs.opened(page);
    commandLine();
    load();
    refreshAccounts().then(draw);
    askTerminal(false);
  }

  // `chat`: the one that is opened instead; else back to the one before.
  function close(chat) {
    if (!now.open) return;
    now.open = false;
    mark();
    // What a command changed was seen here.
    const notes = now.list.map((s) => s.note).filter(Boolean);
    if (notes.length) invoke('settings_seen', { notes }).catch(() => {});
    if (chat) return;
    if (now.back) openChat(now.back);
    else $('chat').replaceChildren(grip(), el('div', { class: 'empty', text: 'Pick a chat.' }));
  }

  // Back from somewhere else, maybe with Sokki.
  addEventListener('focus', () => now.open && load());

  const mark = () => $('settings').setAttribute('aria-current', String(now.open));

  // --- what a command or another program let others see, or deleted ----------------------------------------

  async function answer(key, note, undo) {
    try { await invoke('answer_change', { key, note, undo }); } catch (e) { notice(String(e), true); }
    await refreshStatus(); // first: the page says how many chats are kept
    if (now.open) await load();
    refreshHead();
  }

  // Below the list until the user has answered, also after a restart. If one goes, another may
  // stand in its place.
  const notices = meant.cards('told');
  function drawNotices(all) {
    const does = (text, n, undo) => button(text, (e) => { if (notices.by(e)) answer(n.key, n.note, undo); });
    const by = (n) => (n.by ? `by “${n.by}”.` : 'on the command line, by an agent or by you.');
    const anew = fill($('told'), JSON.stringify(all), () => all.map((n) => el('div', { class: 'told' }, el('b', { text: n.title }),
      el('span', { text: [n.means, n.until ? `From ${clock(n.at)} to ${clock(n.until)}. Changed ${by(n)}` : `Changed ${dayAndTime(n.at)} ${by(n)}`].filter(Boolean).join(' ') }),
      el('div', {}, ...(n.until ? [does('OK', n, false)] : [does('Undo', n, true), does(n.key.startsWith('space:') ? 'OK' : 'Keep it', n, false)])))));
    if (anew) notices.drawn();
  }
  const clock = (iso) => (new Date(iso).toDateString() === new Date().toDateString() ? '' : dated(new Date(iso), { day: 'numeric', month: 'long' }) + ', ') + dated(new Date(iso), CLOCK);

  return { open, close, draw, drawNotices, refresh: () => now.open && load(), isOpen: () => now.open, toggle: () => (now.open ? close() : open()) };
})();
