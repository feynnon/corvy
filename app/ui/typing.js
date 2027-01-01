'use strict';
// Who is typing right now: below the name in the open chat, with three dots where the
// message will be, and in the list instead of the last message. Rust says it
// (src-tauri/src/typing.rs); it is kept nowhere. It changes nothing that stands there:
// the name stays in its place, a row its height, and the message comes where the dots were.
const typing = (() => {
  // The networks say it again every few seconds, but not always that it is over. The
  // bridges give up after 15 seconds.
  const FORGET = 18e3;
  // Mostly it is over because the message is there, which takes a moment longer.
  const LINGER = 500;
  const now = new Map(); // chat → { people, timer }
  // By name; empty if it is nobody.
  const inWords = (people, group) => {
    const n = people.length, [who, other] = people.map((p) => p.name && firstName(p.name));
    if (!n) return '';
    if (!group || (n === 1 && !who)) return words('typing').text;
    if (n === 1) return words('typing-one', { who }).text;
    return (n === 2 && who && other ? words('typing-two', { one: who, other }) : words('typing-more', { n })).text;
  };

  // Without those whose message is there by now. `lastOf`: what stands in `place` as the
  // last one from `p`. The chat and the list are drawn one after the other.
  const still = (chat, place, lastOf) => (now.get(chat)?.people || []).filter((p) => {
    const last = lastOf(p);
    if (!(place in p)) p[place] = last;
    return !last || p[place] === last;
  });
  const inChat = () => still(state.shown, 'chat', (p) => state.messages.findLast((m) => m.from === p.name)?.id);
  const inList = (c) => still(c.chat_id, 'list', (p) => (c.last_message?.from === p.name ? c.last_message.at + c.last_message.text : null));

  // For the row of a chat in the list.
  const line = (c) => inWords(inList(c), c.kind === 'group');

  // The dots, as the last thing in the chat, and with them the line below its name.
  function dots() {
    const people = inChat(), head = $('now'), text = inWords(people, state.isGroup);
    if (head && head.textContent !== text) head.textContent = text;
    const [p] = people;
    if (!p) return [];
    const last = withSent(state.messages).at(-1), goesOn = !!last && last.from === p.name && new Date(sentAt(last)).toDateString() === new Date().toDateString();
    return [bubbles.get('typing', [p.name, p.picture, goesOn, state.isGroup].join(), () => el('div', { class: 'typing' + (goesOn ? ' again' : ''), role: 'img', 'aria-label': text },
      state.isGroup && !goesOn ? face('typing', p.name || '', p.picture) : null, el('i'), el('i'), el('i')))];
  }

  async function draw(chat) {
    await calmly(async () => {});
    drawList();
    if (!$('msgs') || state.shown !== chat || state.chat !== chat) return;
    drawSent();
    stay();
  }

  function told({ chat_id: chat, people }) {
    const had = now.get(chat), over = !people.length;
    if (over && !had) return;
    clearTimeout(had?.timer);
    const names = (all) => all.map((p) => p.name).join('\n'), same = had && (over || names(had.people) === names(people));
    const timer = setTimeout(() => { now.delete(chat); draw(chat); }, over ? LINGER : FORGET);
    now.set(chat, { people: over ? had.people : people, timer });
    if (!same || !over) draw(chat);
  }

  // What nobody sees needn't be asked for.
  const seen = () => invoke('in_sight', { on: !document.hidden }).catch(() => {});
  document.addEventListener('visibilitychange', seen);
  return { line, dots, told, seen };
})();
