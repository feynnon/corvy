// A poll in the chat, as WhatsApp and Signal show one: the question, a line for each answer with
// a bar and how many chose it, and below "View votes", which says who chose what. A click on an
// answer votes, another one takes it back. A vote is a message in your name: only you can give
// one, never an agent.
// Loaded after react.js and meant.js and before app.js, whose functions it uses.
//
//   polls.parts(m)    what stands in the bubble of a message with a poll, its time among it
//   polls.check(m)    draws what has changed since; the lines themselves stay where they are
'use strict';

const polls = (() => {
  const going = new Map(); // a poll → { want, ts }: what you chose, until the index has it
  const aimed = meant.among('.poll .choice', (b) => `${b.closest('.msg')?.id} ${b.dataset.answer}`); // a message that comes moves them
  const isYou = (v) => v.from === 'me';
  const chosen = (p) => p.answers.filter((a) => a.by.some(isYou)).map((a) => a.id);
  const votes = (n) => `${n} ${n === 1 ? 'vote' : 'votes'}`;

  // How it stands, with what you chose a moment ago.
  function now(m) {
    const p = latest(m).poll || m.poll, it = going.get(m.id);
    if (!it) return p;
    const answers = p.answers.map((a) => {
      const by = a.by.filter((v) => !isYou(v));
      if (it.want.includes(a.id)) by.push({ from: 'me', ts: it.ts });
      return { ...a, by, votes: by.length };
    });
    return { ...p, answers, voters: p.voters - (chosen(p).length > 0) + (it.want.length > 0) };
  }

  // --- voting ------------------------------------------------------------------------------

  // The window shows each click at once. One vote goes after the other, and of several clicks
  // while one is on its way only the last counts: a vote says all that you choose.
  async function vote(m, id) {
    const p = now(m), was = chosen(p), chat = state.shown;
    const want = was.includes(id) ? was.filter((x) => x !== id) : p.most === 1 ? [id] : [...was, id];
    if (want.length > p.most) return;
    const on = going.get(m.id);
    going.set(m.id, { want, ts: Date.now() });
    trouble(chat);
    draws(() => check(m));
    announce(want.includes(id) ? 'Voted' : 'Vote taken back');
    if (on) return; // the one on its way takes it along
    try {
      for (let sent; sent !== going.get(m.id).want;) {
        sent = going.get(m.id).want;
        const known = await invoke('vote', { chatId: chat, messageId: m.id, answers: sent });
        if (known) latest(m).poll = m.poll = known;
      }
    } catch (e) {
      if (here() === chat) trouble(chat, e); else notice(didNotGo('vote-failed-in', chat, e), true);
    }
    going.delete(m.id);
    check(m);
  }

  // --- in the bubble -----------------------------------------------------------------------

  const drawn = new WeakMap(); // a poll's element → what it shows
  function parts(m) {
    const p = m.poll;
    const box = el('div', { class: 'poll', role: 'group', 'aria-label': p.question },
      el('div', { class: 'question', text: p.question }), el('div', { class: 'how' }), p.votes_missing && el('div', { class: 'how', text: words('votes-missing') }),
      p.answers.map((a) => el('button', { type: 'button', class: 'choice', 'data-answer': a.id, onclick: (e) => { if (e.detail) e.currentTarget.blur(); if (may(m) && aimed.by(e)) vote(m, a.id); } },
        el('span', { class: 'tick' }, drawing('copied')), el('span', { class: 'option', text: a.text }), el('span', { class: 'who3' }), el('span', { class: 'count' }), el('span', { class: 'share' }, el('span')))));
    const all = el('button', { type: 'button', class: 'votes', text: 'View votes', ...opens((e) => list(m, edgeOf(e.currentTarget, m))) });
    fill(m, box, all);
    return [box, timeOf(m), all];
  }
  // So small there is room for one letter.
  function small(box) {
    const s = box.querySelector('span');
    if (s) s.textContent = [...s.textContent].slice(0, 1).join('');
    return box;
  }
  const may = (m) => !!state.info?.votes && quotable(m) && !now(m).ended;

  // `b`: its bubble, if that isn't in the chat yet.
  function check(m, b = standsAt(m.id)) {
    const box = b?.querySelector('.poll');
    if (box) fill(m, box, b.querySelector('.votes'));
  }
  function fill(m, box, all) {
    const p = now(m), can = may(m), sign = JSON.stringify([p, can]);
    if (drawn.get(box) === sign) return;
    drawn.set(box, sign);
    box.classList.toggle('open', can);
    // Only if it is another: a line that is written anew has no height for a moment, in which a
    // chat at its end would move by as much.
    const how = box.querySelector('.how'), says = p.ended ? 'Final results' : p.most === 1 ? 'Select one' : 'Select one or more';
    if (how.textContent !== says) how.textContent = says;
    for (const [i, line] of [...box.querySelectorAll('.choice')].entries()) {
      const a = p.answers[i], mine = a.by.some(isYou);
      line.ariaPressed = String(mine);
      line.ariaLabel = `${a.text}, ${votes(a.votes)}`;
      line.setAttribute('aria-disabled', String(!can));
      line.querySelector('.count').textContent = a.votes || '';
      line.querySelector('.share > span').style.width = `${p.voters ? Math.min(100, (100 * a.votes) / p.voters) : 0}%`;
      line.querySelector('.who3').replaceChildren(...a.by.filter((v) => !isYou(v)).map((v, i) => [v, i]).slice(-3).map(([v, i]) => small(face(`vote ${m.id} ${a.id} ${i} ${v.from}`, v.from, v.picture))));
    }
    all.textContent = p.voters ? 'View votes' : 'No votes';
    all.disabled = !p.voters;
    all.hidden = !p.voters && !!p.votes_missing; // there were some, for all anybody knows here
  }

  // The day alone would read like an answer: "Saturday, Paula Weber, Fri".
  function votedAt(ts) {
    if (!canBe(ts)) return '';
    const day = when(new Date(ts).toISOString()), clock = dated(new Date(ts), CLOCK);
    return day === clock ? day : `${day}, ${clock}`;
  }

  // --- who chose what ------------------------------------------------------------------------

  function list(m, at) {
    const p = now(m);
    const box = el('div', { class: 'voters', tabindex: '0' }, el('div', { class: 'question', text: p.question }), p.answers.map((a) => [
      el('div', { class: 'choice' }, el('span', { class: 'option', text: a.text }), el('span', { class: 'count', text: votes(a.votes) })),
      ...[...a.by].reverse().map((v, i) => el('div', { class: 'voter' }, isYou(v) ? el('span', { class: 'tick' }, drawing('copied')) : face(`voter ${m.id} ${a.id} ${i} ${v.from}`, v.from, v.picture),
        el('span', { class: 'name', text: isYou(v) ? 'You' : v.from }), el('span', { class: 'hint', text: votedAt(v.ts) }))),
    ]).flat());
    menu(at, 'Votes', [box]);
    box.parentElement.setAttribute('role', 'dialog');
    box.focus({ preventScroll: true });
  }

  // The chat was drawn. Without a poll there is nothing to look at.
  const look = () => { if (state.messages?.some((m) => m.poll)) aimed.drawn(); };

  return { parts, check, drawn: look };
})();
