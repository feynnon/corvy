// How far what you wrote got, beside its time and in the list, as in WhatsApp: one tick is
// sent, two are delivered, two in blue are read, a ring with "!" wasn't sent. In a group a
// number says how many have read it, and a click who. What nobody said isn't shown: then
// the index gives no `got` (marks.rs).
// In a chat that can say so there is room for it from the start, so nothing moves when it
// comes. It changes where it stands, like a reaction: neither the bubble nor the row is
// another one for it.
// Loaded after outbox.js and group.js, before app.js.
//
//   ticks.check(b, parts, count)  the sign in the bubble `b` of these messages; `count`: in a group
//   ticks.again(id)               a message got further
//   ticks.below(parts)           the line below it if the network refused it without a reason
//   ticks.goesIn(c)               whether one stands in the row of the chat `c`, in place of "You:"
//   ticks.inRow(row, c)           and that one
//   ticks.stillWaits(m, chat)     the index has it, and it had its clock already
'use strict';

const ticks = (() => {
  // From the least to the most. Of pictures shared together the one that got least far counts.
  const ORDER = ['failed', 'unsure', undefined, 'waiting', 'sent', 'delivered', 'read'];
  const NAMES = { failed: 'Not sent', unsure: 'Maybe not sent', waiting: 'On its way', sent: 'Sent', delivered: 'Delivered', read: 'Read' };
  const SIGNS = { failed: 'failed', unsure: 'failed', waiting: 'going', sent: 'sent', delivered: 'read', read: 'read' };
  const far = (m) => ORDER.indexOf(m.got) * 1e5 + (m.readers || 0);
  function least(parts) {
    const all = parts.filter((m) => !m.deleted);
    return all.some((m) => m.got) ? all.reduce((a, b) => (far(b) < far(a) ? b : a)) : null;
  }

  // It is on its way for a moment: no word about it. After that a clock (outbox.js).
  const clocked = new Set(); // messages, and chats for their rows
  const waited = (m) => (m.out ? since(m.out) : clocked.has(m.id) ? LONG : Date.now() - (m.ts ?? sentAt(m) + 999)); // `at` is cut to the second
  const isLate = (m) => m.got === 'waiting' && waited(m) >= LONG;
  const looking = new WeakSet();
  function lookSoon(b, m) {
    if (looking.has(b)) return;
    looking.add(b);
    setTimeout(() => { looking.delete(b); if (b.isConnected) check(b, ...shown.get(b).of); }, Math.min(LONG, LONG - waited(m)) + 1);
  }

  const shown = new WeakMap(); // a bubble or a row → what its sign is about, and how it looks
  function check(b, parts, count) {
    const m = least(parts), late = !!m && isLate(m), had = shown.get(b)?.looks || '';
    const looks = m ? [m.got, late, count && m.readers, count && digits()].join() : '';
    shown.set(b, { of: [parts, count], looks });
    if (m && m.got !== 'waiting') clocked.delete(m.id);
    if (m?.got === 'waiting' && !late) lookSoon(b, m);
    if (looks === had) return;
    const old = b.querySelector('.ticks'), now = m && draw(b, m, late, count), time = b.querySelector('.meta');
    if (old?.matches('button') && now?.matches('button')) { // its card may be open
      old.replaceChildren(...now.childNodes);
      old.ariaLabel = now.ariaLabel;
    } else if (old && now) old.replaceWith(now);
    else if (now) time.append(now); else old.remove();
    time?.classList.toggle('ticked', !!now);
  }
  // So many digits the number may have. Two at most: a hundred readers are rare.
  const digits = () => ((state.info?.member_count || 0) > 10 ? 2 : 1);
  function draw(b, m, late, count) {
    const sign = m.got === 'waiting' && !late ? null : drawing(SIGNS[m.got]), says = sign && NAMES[m.got];
    const n = count && el('span', { class: 'n', text: m.readers || '', style: { minWidth: `${digits()}ch` } });
    if (count && m.readers) return el('button', { type: 'button', class: 'ticks', 'data-got': m.got, 'aria-label': `Read by ${m.readers}`, ...opens((e) => readBy(least(shown.get(b).of[0]), e.currentTarget)) }, n, sign);
    return el('span', { class: 'ticks', 'data-got': m.got, role: says && 'img', 'aria-label': says }, n, sign);
  }
  // Some bridges keep to themselves that the network took no message. If one writes why, its
  // line in the chat is enough.
  function below(parts) {
    const no = parts.filter((m) => m.got === 'failed').map((m) => m.id);
    if (!no.length || state.messages.some((n) => n.kind === 'notice' && no.includes(n.reply_to?.id))) return null;
    return el('div', { class: 'unsent bad', text: words('not-sent', { why: '' }) });
  }
  function again(id) {
    const b = standsAt(id)?.closest('.msg');
    if (!b || !shown.has(b)) return;
    check(b, ...shown.get(b).of);
    stay();
  }

  // --- in the list -------------------------------------------------------------------------

  const goesIn = ({ unsent, last_message: last }) => !unsent && !!last?.got && last.got !== 'failed';
  function inRow(row, c) {
    if (goesIn(c) && row.querySelector('.ticks')) check(row, [{ ...c.last_message, out: c.last_message.out, id: c.chat_id, ts: c.ts }]);
    return row;
  }

  // --- who has read it ---------------------------------------------------------------------

  // The card is there at once, with room for as many as have read it; who it is comes a
  // moment later. It never covers the message.
  const ROW = 34;
  function readBy(m, button) {
    const people = el('div', { class: 'people', role: 'list', tabindex: '0', style: { height: `${m.readers * ROW}px` } });
    const at = button.getBoundingClientRect();
    menu(button, 'Read by', [el('div', { class: 'readby' }, el('div', { class: 'head' }, drawing('read'), 'Read by'), people)]);
    const card = people.closest('.menu');
    if (!card) return; // it was open already
    const place = () => { if (at.bottom + 12 + card.offsetHeight > innerHeight) card.style.top = `${Math.max(8, at.top - 4 - card.offsetHeight)}px`; };
    card.setAttribute('role', 'dialog');
    people.focus({ preventScroll: true });
    place();
    invoke('read_by', { chatId: state.shown, messageId: m.id }).then((all) => {
      if (!people.isConnected) return;
      people.style.height = `${all.length * ROW}px`;
      groupInfo.fill(people, people, all, (p, i) => el('div', { class: 'person', role: 'listitem' }, face(`read ${m.id} ${i}`, p.name, p.picture), el('span', { class: 'name', text: p.name })));
      place();
    }, (e) => { people.textContent = why(e); });
  }

  return { check, again, below, goesIn, inRow, stillWaits: (m, chat) => { clocked.add(m.id).add(chat); } };
})();
