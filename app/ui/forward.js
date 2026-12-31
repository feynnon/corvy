// Passing something on: a picture, an album, a video, a file, a voice message or
// words go into another chat, whatever the network. You pick the chat, the last ones
// first; typing searches. For one chat it then lies in the field there, as if it had
// been attached: you see where it goes, can write something with it, and ↩ sends it.
// Several can be ticked, and they get it with one button.
// The window never has the file: it says whose message it is, and Rust gets it
// (attach.rs). Nothing goes along that says who sent it or where it was.
// Loaded after the files whose functions it uses, before app.js.
//
//   forward.open(all)     all: the message, or those of an album
//   forward.whole(m)      the album a message is in, or it alone
//   forward.rows(m)       its lines in the menu of a message
//   forward.dragged(at)   whether a picture from a chat is on the list (files.js)
'use strict';

const forward = (() => {
  const SOME = 40; // so many chats at once; more come when you scroll
  const TILES = 3;
  // Why something can't go: beside its line in the menu, and as a sentence.
  const NOT = {
    absent: ['Not on this Mac', 'That isn’t on this Mac, so it can’t be forwarded.'],
    once: ['Only to be seen once', 'That was meant to be seen once, so it can’t be forwarded.'],
    moves: ['Only works in WhatsApp', 'This sticker only works in WhatsApp, so it can’t be forwarded.'],
    live: ['Can’t leave its chat', 'A live location can’t be forwarded.'],
    empty: ['Nothing in it', 'There is nothing in that message that could be forwarded.'],
  };

  // --- what goes on ------------------------------------------------------------------

  const whole = (m) => {
    const all = inside(standsAt(m.id)?.closest('.msg'));
    return all.filter(shareable).length > 1 && all.some((x) => x.id === m.id) ? all : [m];
  };
  const why = (m) => (m.place?.live ? 'live' : absent(m) ? 'absent' : m.attachment?.once ? 'once' : typeOf(m) === 'application/was' ? 'moves' : null);
  // Two bridges write a name above what had been forwarded already: Telegram's does, also
  // above an answer to another chat, and quotes the rest; LinkedIn's does, and has a line of
  // the network below it. Nobody wrote any of that, and it stays here.
  const UNNAMED = {
    telegram(text) {
      const rest = text.replace(/^In reply to [^\n]+(\n\n|$)/, ''), header = /^Forwarded message from [^\n]*\n*/.exec(rest);
      return header ? rest.slice(header[0].length).replace(/^> ?/gm, '') : rest;
    },
    linkedin(text) {
      const [own, ...theirs] = text.split(/(?:^|\n)>[^\n]+:\n/);
      return [own, ...theirs.map((x) => x.replace(/\n[^\n]*$/, ''))].filter(Boolean).join('\n');
    },
  };
  const unnamed = (text) => (UNNAMED[state.info?.network]?.(text) ?? text).trim();
  // `files`: the messages whose files go. `text`: what goes without being asked for.
  // `words`: what was written with the files; that goes only if you want it to.
  function goods(all) {
    const files = all.filter((m) => m.attachment && !m.deleted), [m] = files.length ? files : all, not = all.length === 1 && why(m);
    if (not) return { not: NOT[not] };
    const said = all.map((x) => (x.transcript || (x.attachment && playable(x)) ? '' : unnamed(isContact(x) ? cardOf(x)[1] : wordsIn(x)))).filter(Boolean).join('\n');
    if (m.place) return { files: [], text: [m.place.name, m.place.address, m.place.at && `https://maps.google.com/?q=${m.place.at.join(',')}`].filter(Boolean).join('\n'), words: m.place.words || '' };
    if (files.length) return { files, text: '', words: said };
    return said ? { files, text: said, words: '' } : { not: NOT.empty };
  }

  const looksLike = (m) => (PICTURES.includes(typeOf(m)) ? 'picture' : isFilm(m) ? 'video' : playable(m) ? 'sound' : 'file');
  // A small picture of it, if there is one that can be there at once.
  function small(m) {
    const film = looksLike(m) === 'video', drawnOnce = film && looks.get(m.id)?.querySelector?.('canvas');
    if (drawnOnce) {
      const copy = el('canvas', { width: drawnOnce.width, height: drawnOnce.height });
      copy.getContext('2d').drawImage(drawnOnce, 0, 0);
      return copy;
    }
    if (film ? !m.attachment.still : looksLike(m) !== 'picture') return null;
    return el('img', { alt: '', draggable: 'false', src: film ? stillUrl(m) : mediaUrl(m) });
  }
  // Its card in the field, until Rust has said which number it has (files.js).
  function card(m) {
    const { name, size: bytes, w, h, duration } = m.attachment;
    return { id: `of ${m.id}`, of: m.id, name: name || KINDS[m.kind] || 'File', size: bytes || 0, looks: looksLike(m), w, h, duration, shows: small(m) };
  }

  // --- the chats -----------------------------------------------------------------------

  // All of them, also while the list shows only some.
  let everyone = null;
  const knows = (chats) => { everyone = chats; };
  const plainly = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const names = new WeakMap();
  const nameOf = (c) => names.get(c) ?? names.set(c, ` ${plainly(`${c.title} ${netName(c.network)}`).replace(/[^\p{L}\p{N}]+/gu, ' ')}`).get(c);
  // Each word that was typed begins a word of the name; else it is somewhere in it.
  function found(typed) {
    const words = plainly(typed).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
    if (!words.length) return chats;
    const first = chats.filter((c) => words.every((w) => nameOf(c).includes(' ' + w)));
    return [...first, ...chats.filter((c) => !first.includes(c) && words.every((w) => nameOf(c).includes(w)))];
  }
  // The open chat is the last: it has the thing already.
  function inTurnOf(all) {
    const now = listWithSent(all);
    return [...now.filter((c) => c.chat_id !== state.shown), ...now.filter((c) => c.chat_id === state.shown)];
  }

  // --- the window for it -----------------------------------------------------------------

  let box, head, field, list, foot;
  let now = null, chats = [], fits = [], shown = SOME, on = null, touched = false, asked = 0;
  let refused = {}; // chat → why it doesn't take this
  const picked = new Set();

  function make() {
    head = el('div', { class: 'what' });
    field = el('input', { type: 'text', role: 'combobox', placeholder: 'Forward to…', 'aria-label': 'Forward to', 'aria-expanded': 'true', 'aria-controls': 'goals', 'aria-autocomplete': 'list', autocomplete: 'off', spellcheck: 'false',
      oninput: () => { touched = true; shown = SOME; on = null; draw(); list.scrollTop = 0; } });
    list = el('div', { id: 'goals', role: 'listbox', 'aria-label': 'Chats', 'aria-multiselectable': 'true', onscroll: () => {
      if (shown < fits.length && list.scrollTop + list.clientHeight > list.scrollHeight - 400) { shown += SOME; draw(); }
    } });
    foot = el('div', { class: 'foot' });
    box = el('dialog', { class: 'forward', 'aria-label': 'Forward' }, head, el('div', { class: 'search' }, drawing('search'), field), list, foot);
    box.addEventListener('keydown', onkey);
    box.addEventListener('pointerdown', (e) => {
      const r = box.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) box.close();
    });
    // The keyboard stays where you type.
    list.addEventListener('mousedown', (e) => e.preventDefault());
    list.addEventListener('pointermove', (e) => { const id = e.target.closest('.goal')?.dataset.id; touched = true; if (id && id !== on) light(id); });
    box.addEventListener('close', () => { now = null; head.replaceChildren(); list.replaceChildren(); });
    document.body.append(box);
  }

  function open(all) {
    const what = goods(all);
    if (what.not) { notice(what.not[1]); return; }
    if (!box) make();
    closeMenu();
    textCard.close();
    now = { ...what, first: what.files[0] || all[0], withWords: false };
    Object.assign(field, { value: '' });
    [chats, shown, on, touched, refused] = [inTurnOf(everyone || state.chats || []), SOME, null, false, {}];
    picked.clear();
    drawHead();
    draw();
    box.showModal();
    field.getBoundingClientRect(); // over the large picture WebKit still thinks it is out of reach
    field.focus();
    list.scrollTop = 0;
    const mine = ++asked;
    const still = () => mine === asked && box.open;
    if (!everyone || filters().length) invoke('list_chats', { view: 'all', network: null, query: null, workspace: null }).then((all) => {
      everyone = all;
      if (!still()) return;
      // What you are about to choose stays where it is.
      const known = new Set(chats.map((c) => c.chat_id));
      chats = touched ? [...chats, ...all.filter((c) => !known.has(c.chat_id))] : inTurnOf(all);
      draw();
    }, (e) => { if (still() && !chats.length) list.replaceChildren(el('div', { class: 'error', text: String(e) })); });
    if (now.files.length) invoke('refusals', { messageIds: now.files.map((m) => m.id) }).then((said) => {
      if (!still()) return;
      refused = said || {};
      for (const id of picked) if (refused[id]) picked.delete(id);
      // The one you are about to take stays on, and says why it can't be: ↩ must not be for another.
      const meant = touched && on;
      draw();
      if (meant) light(meant);
    }, () => {}); // then the field says it
  }
  const close = () => { if (box?.open) box.close(); };

  // What it is, and what was written with it.
  function drawHead() {
    const { files, text, words, first: m } = now, many = files.length > 1;
    const name = many ? counted(files) : !files.length ? text.replace(/\s+/g, ' ') : isContact(m) ? cardOf(m)[0].split('\n')[0] || 'Contact' : isVoice(m) && playable(m) ? KINDS.audio : flat({ looks: looksLike(m) }) ? KINDS[m.kind] : m.attachment.name || 'File';
    const bytes = files.reduce((sum, x) => sum + (x.attachment.size || 0), 0), { duration } = m.attachment || {};
    const how = [m.kind === 'sticker' && 'arrives as a picture', !many && duration && clock(duration / 1000), bytes && size(bytes)].filter(Boolean).join(', ');
    const sign = (x) => small(x) || drawing(x.place ? 'location' : isContact(x) ? 'contact' : x.kind) || drawing('text');
    head.replaceChildren(
      el('div', { class: 'some', 'data-n': Math.min(files.length, TILES) }, (files.length ? files : [m]).slice(0, TILES).map((x) => el('span', {}, sign(x)))),
      el('div', { class: 'about' }, el('div', { class: 'name', text: name }), how && el('div', { class: 'how', text: upper(how) }),
        words && el('label', {}, el('input', { type: 'checkbox', onchange: (e) => { now.withWords = e.target.checked; field.focus(); } }), el('span', { text: `With its words: “${words.replace(/\s+/g, ' ')}”` }))));
  }

  function draw() {
    fits = found(field.value);
    const can = fits.filter((c) => !refused[c.chat_id]);
    if (!can.some((c) => c.chat_id === on)) on = can[0]?.chat_id ?? null;
    list.replaceChildren(...fits.slice(0, shown).map(goal), ...(fits.length ? [] : [el('div', { class: 'empty', text: chats.length ? 'No chat has that name.' : 'No chats yet.' })]));
    list.classList.toggle('several', !!picked.size);
    light(on);
    drawFoot();
  }
  function goal(c) {
    const id = c.chat_id, no = refused[id], isOn = picked.has(id);
    return el('div', { class: 'goal', 'data-id': id, role: 'presentation' },
      el('button', { type: 'button', class: 'main', role: 'option', id: 'goal-' + id, tabindex: '-1', 'aria-selected': String(isOn), 'aria-disabled': no && 'true', onclick: () => take(id) },
        el('span', { class: 'portrait' }, face('goal ' + id, c.title, c.picture), logo(c.network)), el('span', { class: 'name', text: c.title }), el('span', { class: 'how', text: no || netName(c.network) })),
      !no && el('button', { type: 'button', class: 'tick', role: 'checkbox', tabindex: '-1', 'aria-checked': String(isOn), 'aria-label': `Choose ${c.title} as well`, title: 'Choose several (⇧↩)', onclick: () => tick(id) }, drawing('copied')));
  }
  // The chat that ↩ takes: one for the pointer and the keyboard together.
  function light(id) {
    on = id;
    for (const g of list.children) g.classList.toggle('on', !!id && g.dataset.id === id);
    if (id) field.setAttribute('aria-activedescendant', 'goal-' + id); else field.removeAttribute('aria-activedescendant');
  }
  function drawFoot() {
    const n = picked.size, title = (id) => chats.find((c) => c.chat_id === id)?.title;
    foot.replaceChildren(...(n ? [
      el('span', { class: 'names', text: [...picked].map(title).join(', ') }),
      el('button', { type: 'button', class: 'btn fill', 'aria-keyshortcuts': spoken('⌘↩'), onclick: send }, el('span', { text: n > 1 ? `Send to ${n} chats` : 'Send to this chat' }), kbd('⌘↩', 'fill')),
    ] : [
      el('span', { class: 'does' }, kbd('↩'), 'Open the chat with it'), el('span', { class: 'does' }, kbd('⇧↩'), 'Choose several'),
    ]));
  }

  // --- choosing ---------------------------------------------------------------------------

  function tick(id) {
    if (!id || refused[id]) return;
    touched = true;
    if (!picked.delete(id)) picked.add(id);
    field.select(); // the next letter looks for another one
    on = id;
    draw();
  }
  function take(id) {
    if (!id || refused[id]) return;
    if (picked.size) tick(id); else into(id, now);
  }
  function onkey(e) {
    if (e.isComposing || !now) return;
    const pressed = chord(e), by = { '↓': 1, '↑': -1 }[pressed];
    if (pressed === '⌘↩') { e.preventDefault(); if (picked.size && !e.repeat) send(); return; }
    if (e.target !== field) return;
    if (pressed === '↩' || pressed === '⇧↩') { e.preventDefault(); if (!e.repeat) (pressed === '↩' ? take : tick)(on); return; }
    if (!by) return;
    e.preventDefault();
    touched = true;
    const can = fits.filter((c) => !refused[c.chat_id]), at = can.findIndex((c) => c.chat_id === on) + by;
    if (!can[at]) return;
    if (fits.indexOf(can[at]) >= shown) { shown += SOME; draw(); }
    light(can[at].chat_id);
    list.querySelector('.goal.on')?.scrollIntoView({ block: 'nearest' });
  }

  // --- and there it goes --------------------------------------------------------------------

  // Who presses ↩ once too often means the chooser, not the field that has the keyboard next.
  // Until you write something: then it is clear what ↩ is for.
  let over = 0;
  addEventListener('keydown', (e) => {
    if (e.key.length === 1) over = 0;
    if (e.key === 'Enter' && performance.now() < over && !document.querySelector('dialog[open]')) { e.preventDefault(); e.stopImmediatePropagation(); }
  }, true);

  const textOf = (what) => [what.text, (what.withWords && what.words) || ''].filter(Boolean).join('\n');

  // Into the field of one chat, below what is written there already.
  function into(chat, what) {
    const text = textOf(what), before = (drafts.get(chat) || '').trimEnd();
    over = performance.now() + 400;
    close();
    viewer.close();
    if (text) drafts.set(chat, before ? `${before}\n${text}` : text);
    if (what.files.length) attach(chat, 'message', what.files.map(card));
    if (here() === chat && state.chat === chat) {
      drawStarted(chat);
      $('reply').focus({ preventScroll: true });
      return;
    }
    // Until that chat is there, ↩ would still go to the one before.
    document.activeElement?.blur();
    openChat(chat);
  }

  function send() {
    const what = now, all = [...picked], n = all.length;
    over = performance.now() + 400;
    close();
    viewer.close();
    const says = toast(n > 1 ? `On its way to ${n} chats` : `On its way to ${titleOf(all[0])}`);
    sendPast(all, textOf(what), () => what.files.map(card), says);
  }

  // --- dragged onto a chat ---------------------------------------------------------------------

  // macOS drags a picture out of a chat by itself, also into another app. Let go over a
  // chat in the list, that one opens with it in its field. `carried`: whose picture it is.
  let carried = null, above = false, ended = false, forgets = null;
  addEventListener('dragstart', (e) => {
    const m = e.target.matches?.('#msgs img') && messages.get(e.target.closest('.tile[id], .msg'));
    clearTimeout(forgets);
    ended = false;
    carried = m && quotable(m) && !why(m) ? m : null;
  });
  // The page hears that it ended before Corvy says where: it is still over the window then,
  // and macOS may be writing the picture down first. If it then hears that nothing is over
  // the window any more, it was called off (esc): the next thing over it is something else.
  addEventListener('dragend', () => { ended = true; forgets = setTimeout(() => { carried = null; }, above ? 10_000 : 500); });
  // True if it is on the list, where files from elsewhere can't go.
  function dragged({ over, dropped, x, y }) {
    document.querySelector('#chats .row.onto')?.classList.remove('onto');
    const m = carried, row = m && (over || dropped) && document.elementFromPoint(x, y)?.closest('#chats .row[data-id]');
    above = !!over;
    if (dropped || (ended && !over)) carried = null;
    if (!row) return false;
    if (!dropped) { row.classList.add('onto'); return true; }
    into(row.dataset.id, goods([m]));
    return true;
  }

  // --- where it begins ------------------------------------------------------------------------

  // The message that is quoted, else the one under the pointer, else the last one from
  // someone else: as for a reaction.
  function target() {
    const may = (b) => b && quotable(messages.get(b));
    const under = [...document.querySelectorAll('#msgs :is(.msg, .tile[id]):hover')].at(-1);
    const theirs = [...document.querySelectorAll('#msgs .msg')].filter((b) => may(b) && messages.get(b).from !== 'me').at(-1);
    return messages.get([document.querySelector('#msgs .quoted'), under, theirs].find(may));
  }
  function rows(m) {
    const all = viewer.box?.open ? [m] : whole(m), { not } = goods(all), n = all.filter(shareable).length;
    const row = (text, which, key) => ({ text, key: not ? null : key, hint: not?.[0], off: !!not, sign: 'forward', run: () => open(which) });
    if (all.length === 1) return [row('Forward…', all, COMMANDS.forward.key)];
    return [row(`Forward all ${n}…`, all, COMMANDS.forward.key), row(`Forward this ${m.kind === 'video' ? 'video' : 'photo'}…`, [m])];
  }

  // The button beside a message. There is only one, and it goes to the message that has the
  // pointer: one on each of 3,000 made every ↩ in that chat a third slower.
  let beside = null;
  function goesTo(b) {
    if (beside?.parentNode === b) return;
    beside?.remove();
    beside = null;
    const m = messages.get(b);
    if (!m || !quotable(m) || goods([m]).not) return;
    beside = el('button', { type: 'button', class: 'pass', tabindex: '-1', 'aria-label': 'Forward this message', title: `Forward this message (${COMMANDS.forward.key})`, 'aria-haspopup': 'dialog', onclick: () => open(whole(m)) },
      el('span', { class: 'act' }, drawing('forward'), kbd(COMMANDS.forward.key, 'hold')));
    b.append(beside);
  }
  // Also `pointermove`: a chat that is drawn again may put another bubble below a pointer that rests.
  for (const what of ['pointerover', 'pointermove']) addEventListener(what, (e) => { const b = e.target.closest?.('#msgs .msg'); if (b) goesTo(b); }, { passive: true });

  return { open, whole, knows, target, rows, dragged, name: (chat) => everyone?.find((c) => c.chat_id === chat)?.title, get box() { return box; } };
})();
