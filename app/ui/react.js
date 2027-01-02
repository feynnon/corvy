// Reacting to a message with an emoji: the smiley beside it, the bar with six
// emojis and a plus, all emojis, and who reacted. It looks the same everywhere;
// what can be given follows the chat's network.
// A reaction is a message in your name: only you can give one, never an agent.
// Loaded after emoji.js, keys.js, places.js and reply.js, before app.js.
'use strict';

// The emojis each network's own app offers first, in its order; a network that
// isn't here has WhatsApp's. Everything else the bridge says for each chat:
// whether it takes reactions, how many from one person, and which. Sources:
// docs/research/2026-12-29-reactions.md
const OFTEN = {
  whatsapp: ['👍', '❤️', '😂', '😮', '😢', '🙏'],
  signal: ['❤️', '👍', '👎', '😂', '😮', '😢'],
};
const COLUMNS = 9;

// Emojis come with and without the sign that asks for the coloured version.
const plain = (emoji) => emoji.replace(/\ufe0f/g, '');
const alike = (a, b) => plain(a) === plain(b);

// What someone reacted with. It comes from other people's chats and can be any
// text: it stays short, on one line, and turns nothing around.
const glyph = (text) => {
  const all = [...text.replace(/[\p{Cc}\u200e\u200f\u2028-\u202e\u2066-\u2069]/gu, '')];
  return el('span', { class: 'glyph', text: all.slice(0, 24).join('') + (all.length > 24 ? '…' : '') || '?' });
};

// --- what a chat takes, and what a message has -----------------------------------

// Which reactions the open chat takes; nothing if it takes none, or if its
// network hasn't said.
const reactable = (m) => (m && quotable(m) && state.info?.reactions) || null;
const allowed = (emoji) => !state.info.reactions.only || state.info.reactions.only.some((o) => alike(o, emoji));
// Its own first ones; a list the chat has is in the network's order already.
function often() {
  const { network, reactions: { only } } = state.info;
  return OFTEN[network]?.filter(allowed) || only?.slice(0, 6) || OFTEN.whatsapp;
}

// The message as it is now: it may have been read again since it was drawn.
let byId = { by: new Map() };
function latest(m) {
  if (byId.of !== state.messages) byId = { of: state.messages, by: new Map(state.messages.map((x) => [x.id, x])) };
  return byId.by.get(m.id) || m;
}
const waiting = new Map(); // a message → its reactions once what was clicked has gone
const reactionsOf = (m) => waiting.get(m.id) || latest(m).reactions || [];
const given = (m) => reactionsOf(m).filter((r) => r.from === 'me').map((r) => r.emoji);

// --- giving one and taking it back -------------------------------------------------

// For VoiceOver: what a click did.
function announce(text) {
  announce.box ??= document.body.appendChild(el('div', { class: 'sr', role: 'status' }));
  announce.box.textContent = text;
}

// The same emoji again takes it back. One after the other, in the order of the
// clicks; the window shows each at once.
let lastGiven = Promise.resolve();
async function give(m, emoji) {
  const id = m.id, chatId = state.shown, one = state.info.reactions.each === 1;
  const on = !given(m).some((g) => alike(g, emoji));
  const rest = reactionsOf(m).filter((r) => r.from !== 'me' || !(one || alike(r.emoji, emoji)));
  const now = on ? [...rest, { emoji, from: 'me' }] : rest;
  waiting.set(id, now);
  state.fresh = false;
  trouble(chatId);
  draws(() => drawReactions(id));
  announce(on ? `You reacted with ${emoji}` : `${emoji} taken back`);
  const sent = lastGiven.then(() => invoke('react', { chatId, messageId: id, emoji, on }));
  lastGiven = sent.catch(() => {});
  let known = null;
  try { known = await sent; } catch (e) { if (here() === chatId) trouble(chatId, e); else notice(didNotGo('reaction-failed-in', chatId, e), true); }
  if (known && here() === chatId) latest(m).reactions = known;
  if (waiting.get(id) === now) waiting.delete(id); // else another click is on its way
  drawReactions(id);
}

// `id`: what to say about it in another chat. Not if it may have gone through all the same.
function didNotGo(id, chat, e) {
  const said = why(e, '');
  return words(['reaction-maybe-lost', 'reaction-may-stay'].includes(said.id) ? 'maybe-failed-in' : id, { chat: titleOf(chat), why: said });
}

// A chat that is scrolled up stays where it is. Its reactions and ticks still change, and
// one that didn't arrive says so here, because the bridge's message about it is
// further down.
const toldAbout = new Set();
const saidAbove = new Map(); // chat → what stands above the field for it
async function refreshReactions() {
  const chatId = state.shown, [first] = state.messages;
  if (!first) return;
  const ms = (m) => new Date(m.at).getTime();
  const now = await invoke('reactions', { chatId, after: ms(first), said: ms(state.messages.at(-1)) }).catch(() => null);
  if (!now || here() !== chatId) return;
  state.fresh = false;
  for (const m of state.messages) {
    if (now.polls?.[m.id]) { m.poll = now.polls[m.id]; polls.check(m); }
    const before = JSON.stringify(m.reactions || []);
    m.reactions = now.reactions[m.id];
    if (JSON.stringify(m.reactions || []) !== before) drawReactions(m.id);
    const { got, readers } = now.got?.[m.id] || {};
    if (m.from === 'me' && (m.got !== got || m.readers !== readers)) { Object.assign(m, { got, readers }); ticks.again(m.id); }
  }
  for (const f of now.failed) {
    if (!toldAbout.has(f.id) && !state.messages.some((m) => m.id === f.id)) {
      trouble(chatId, f.text);
      saidAbove.set(chatId, f.text);
    }
    toldAbout.add(f.id);
  }
  if (!now.failed.some((f) => f.text === saidAbove.get(chatId))) notAbove(chatId); // its message was deleted
}

// The end of the chat was read: there the line stands itself, or it is gone. What else
// stands above the field is about something else.
function notAbove(chat) {
  const text = saidAbove.has(chat) && why(saidAbove.get(chat)).text, now = troubles.get(chat);
  if (text && now?.some((t) => t.text === text)) trouble(chat, ...now.filter((t) => t.text !== text));
  saidAbove.delete(chat);
}

// --- below the message ----------------------------------------------------------------

// The different emojis, the most frequent first, and how many there are. Of an
// album, the ones on all its pictures together.
const reactionsIn = (ms) => ms.flatMap((m) => reactionsOf(m).map((r) => ({ ...r, m })));
function reacts(...ms) {
  const all = reactionsIn(ms), kinds = new Map();
  if (!all.length) return el('span', { class: 'reacted' });
  for (const r of all) {
    const kind = kinds.get(plain(r.emoji)) || { emoji: r.emoji, n: 0 };
    kinds.set(plain(r.emoji), { ...kind, n: kind.n + 1 });
  }
  const most = [...kinds.values()].sort((a, b) => b.n - a.n);
  const names = all.slice(0, 12).map((r) => `${r.from === 'me' ? 'You' : r.from} ${glyph(r.emoji).textContent}`);
  if (all.length > names.length) names.push(`and ${all.length - names.length} more`);
  return el('span', { class: 'reacted' }, el('button', { type: 'button', class: 'reacts' + (all.some((r) => r.from === 'me') ? ' mine' : ''),
    'aria-label': 'Reactions: ' + most.slice(0, 6).map((k) => (k.n > 1 ? `${k.n} times ` : '') + glyph(k.emoji).textContent).join(', '), title: names.join('\n'), ...opens((e) => reactedMenu(ms, edgeOf(e.currentTarget, ms[0]))) },
  most.slice(0, 5).map((k) => glyph(k.emoji)), all.length > 1 ? el('span', { class: 'n', text: all.length }) : null));
}

function drawReactions(id) {
  viewer.about(id);
  const b = standsAt(id)?.closest('.msg');
  if (b) checkReactions(b);
}

// They can change while the bubble stays: only then they are drawn anew.
const drawnReactions = new WeakMap(); // a bubble → its reactions, as text
const reactionsAt = (b) => JSON.stringify(inside(b).map(reactionsOf));
const drawnWith = (b) => { drawnReactions.set(b, reactionsAt(b)); return b; };
function checkReactions(b) {
  if (drawnReactions.get(b) === reactionsAt(b)) return;
  const old = b.querySelector('.reacted'), focused = old.contains(document.activeElement);
  const now = reacts(...inside(b));
  old.replaceWith(now);
  drawnWith(b);
  if (focused) (now.querySelector('button') || $('reply'))?.focus({ preventScroll: true });
  stay();
}

// Everyone's, yours first with the way to take it back. In an album also which
// picture it is on.
function reactedMenu(ms, at) {
  const all = reactionsIn(ms), mine = all.filter((r) => r.from === 'me');
  menu(at, 'Reactions', [
    ...mine.map((r, i) => {
      const can = reactable(r.m), on = whichOf(r.m, ms);
      return { text: on ? `You, ${on.toLowerCase()}` : 'You', sign: glyph(r.emoji), hint: can && 'Take back', go: true, key: can && !i ? '⌫' : null, off: !can, run: () => give(r.m, r.emoji) };
    }),
    ...all.filter((r) => r.from !== 'me').map((r) => {
      const on = whichOf(r.m, ms);
      return { text: r.from, sign: glyph(r.emoji), hint: on, off: !on, run: () => viewer.open(r.m.id, ms.filter(shareable)) };
    }),
  ]);
}

// --- the bar --------------------------------------------------------------------------

// A menu below something of a message: at the message's own edge.
function edgeOf(thing, m) {
  const r = thing.getBoundingClientRect();
  return m.from === 'me' ? { right: r.right, top: r.bottom + 4 } : { left: r.left, top: r.bottom + 4 };
}

let called = null; // emoji → its name
function nameOf(emoji) {
  called ??= new Map(EMOJI.flatMap(([, lines]) => lines.trim().split('\n').map((l) => l.split('\t')).map(([sign, name]) => [plain(sign), name])));
  return called.get(plain(emoji)) || emoji;
}

function emojiBar(m, at) {
  const mine = given(m), six = often();
  const shown = [...six, ...mine.filter((g) => !six.some((s) => alike(s, g))).slice(0, 2)];
  const cell = (props, sign, key) => el('button', { type: 'button', 'data-key': key, 'aria-keyshortcuts': key === '+' ? 'plus' : key, ...props }, sign, kbd(key));
  const all = [
    ...shown.map((emoji, i) => cell({ role: 'menuitemcheckbox', 'aria-checked': String(mine.some((g) => alike(g, emoji))), 'aria-label': nameOf(emoji), title: nameOf(emoji), onclick: () => { closeMenu(); give(m, emoji); } }, glyph(emoji), String(i + 1))),
    cell({ role: 'menuitem', 'aria-label': 'All emojis', title: 'All emojis', onclick: () => allEmojis(m, at) }, drawing('more'), '+'),
  ];
  // ← and → go along the bar; for ↑, ↓ and ⇥ it is one thing.
  const stand = (b) => all.forEach((x) => x.setAttribute('tabindex', x === b ? '0' : '-1'));
  stand(all[0]);
  return el('div', { class: 'emojis', role: 'group', 'aria-label': 'React', onkeydown: (e) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!by) return;
    e.preventDefault();
    const next = all[(all.indexOf(document.activeElement) + by + all.length) % all.length];
    stand(next);
    next.focus();
  } }, all);
}

// The bar of a message in the window. `framed`: opened with the keyboard, so the
// message it is about has a frame.
function reactTo(b, thing, framed) {
  // The one being answered may be a picture behind the one that has the frame.
  const m = framed && b.matches('.quoted') ? latest(quoted.get(state.shown)) : messages.get(b);
  if (framed) b.scrollIntoView({ block: 'nearest' });
  const at = edgeOf(thing || b.querySelector('.reacts') || b, m);
  menu(at, 'React', [emojiBar(m, at)]);
  about(b, framed);
}

// The smiley stays, and the frame, as long as the menu is open, also when the
// chat is drawn again meanwhile.
let menuAbout = null;
function about(b, framed) {
  const it = menuAbout = { id: b.id, look: framed ? ['reacting', 'framed'] : ['reacting'] };
  b.classList.add(...it.look);
  const close = closeMenu;
  closeMenu = () => {
    close();
    menuAbout = null;
    $(it.id)?.classList.remove(...it.look);
  };
}
const reactButton = (b, m) => el('button', { type: 'button', class: 'react', tabindex: '-1', 'aria-label': 'React to this message', title: `React to this message (${COMMANDS.react.key})`, ...opens((e) => reactTo(b, e.currentTarget.firstChild)) },
  el('span', { class: 'act' }, drawing('react'), kbd(COMMANDS.react.key, 'hold')));

// ⇧⌘E: the message being answered, else the one under the pointer, else the
// last one from someone else.
function reactTarget() {
  const all = [...document.querySelectorAll('#msgs .msg')];
  const them = all.filter((b) => messages.get(b).from !== 'me' && quotable(messages.get(b)));
  const under = [...document.querySelectorAll('#msgs :is(.msg, .tile[id]):hover')].at(-1);
  return [document.querySelector('#msgs .quoted'), under, them.at(-1)].find((b) => b && reactable(messages.get(b)));
}

// --- all emojis ------------------------------------------------------------------------

const recentEmojis = () => (remembered('emojis') || '').split(' ').filter(Boolean);
const isEmoji = (s) => /\p{Extended_Pictographic}|\p{Regional_Indicator}|\u20e3/u.test(s);

// What was typed, in English or German: whole words come first, then words that
// begin like it, then words that have it inside. An emoji that was typed or pasted is itself found,
// with any skin tone: ⌃⌘Space opens the system's own picker.
function findEmojis(typed) {
  const own = [...new Intl.Segmenter().segment(typed)].map((s) => s.segment).filter(isEmoji);
  const words = own.length ? [] : typed.toLowerCase().match(/[\p{L}\p{N}]+/gu) || [];
  const every = EMOJI.flatMap(([, lines]) => lines.trim().split('\n'));
  const best = words.length ? every.map((l) => {
    const [sign, name, more] = l.toLowerCase().split('\t');
    const [first, rest] = [` ${name} `, ` ${more} `];
    const rank = (w) => [name === w, first.includes(` ${w} `), first.includes(` ${w}`), rest.includes(` ${w} `), rest.includes(` ${w}`), w.length > 2 && (first + rest).includes(w)].findIndex(Boolean);
    const ranks = words.map(rank);
    return { sign, rank: ranks.includes(-1) ? -1 : Math.max(...ranks) };
  }).filter((f) => f.rank >= 0).sort((a, b) => a.rank - b.rank).map((f) => f.sign) : [];
  return [...own, ...best].filter(allowed);
}

function allEmojis(m, at) {
  const b = standsAt(m.id), framed = b?.classList.contains('framed');
  const field = el('input', { type: 'search', placeholder: 'Search emojis', 'aria-label': 'Search emojis', autocomplete: 'off' });
  const list = el('div', { class: 'every' });
  const name = el('span'), foot = el('div', { class: 'about', 'aria-hidden': 'true' }, name, kbd('↩'));
  const say = (emoji) => {
    foot.toggleAttribute('data-emoji', !!emoji);
    name.textContent = emoji ? nameOf(emoji) : 'Another skin tone: type or paste it above';
  };
  const choose = (emoji) => {
    remember('emojis', [emoji, ...recentEmojis().filter((r) => !alike(r, emoji))].slice(0, COLUMNS * 2).join(' '));
    closeMenu();
    if (!given(m).some((g) => alike(g, emoji))) give(m, emoji);
  };
  const part = (title, emojis) => (emojis.length ? [el('div', { class: 'part', text: title }), el('div', { class: 'grid', role: 'group', 'aria-label': title, style: { containIntrinsicHeight: Math.ceil(emojis.length / COLUMNS) * 34 + 'px' } },
    emojis.map((emoji) => el('button', { type: 'button', tabindex: '-1', 'aria-label': nameOf(emoji), text: emoji, onclick: () => choose(emoji), onfocus: () => say(emoji), onpointerenter: () => say(emoji) })))] : []);
  function draw() {
    const typed = field.value.trim(), found = typed ? findEmojis(typed).slice(0, 180) : [];
    list.replaceChildren(...(typed ? (found.length ? part('Found', found) : [el('div', { class: 'part', text: 'Nothing found' })])
      : [...part('Recent', recentEmojis().filter(allowed)), ...EMOJI.flatMap(([title, lines]) => part(title, lines.trim().split('\n').map((l) => l.split('\t')[0]).filter(allowed)))]));
    list.scrollTop = 0;
    say(found[0]);
  }
  field.addEventListener('input', draw);
  const box = el('div', { class: 'picker', onkeydown: (e) => {
    const cells = [...list.querySelectorAll('button')], i = cells.indexOf(document.activeElement);
    if (e.key === 'Enter' && i < 0) { e.preventDefault(); if (field.value.trim()) cells[0]?.click(); return; }
    if (i < 0) { if (e.key === 'ArrowDown') { e.preventDefault(); cells[0]?.focus(); } return; }
    if (e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey) { field.focus(); return; } // typing goes on in the search
    const go = { ArrowLeft: () => cells[i - 1], ArrowRight: () => cells[i + 1], ArrowUp: () => row(-1), ArrowDown: () => row(1) }[e.key];
    if (!go) return;
    e.preventDefault();
    // The nearest one in the row above or below; rows can be of any length.
    function row(by) {
      const place = (c) => c?.getBoundingClientRect(), from = place(cells[i]);
      let j = i;
      while (cells[j] && place(cells[j]).top === from.top) j += by;
      const top = place(cells[j])?.top;
      let best = cells[j];
      for (; cells[j] && place(cells[j]).top === top; j += by) if (Math.abs(place(cells[j]).left - from.left) < Math.abs(place(best).left - from.left)) best = cells[j];
      return best;
    }
    const next = go();
    if (next) { next.focus(); next.scrollIntoView({ block: 'nearest' }); } else if (e.key === 'ArrowUp') field.focus();
  } }, field, list, foot);
  draw();
  menu(at, 'All emojis', [box]);
  box.parentElement.setAttribute('role', 'dialog');
  if (b) about(b, framed);
}
