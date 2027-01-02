// What a group is about and who is in it, as WhatsApp and Signal show it under "Group info":
// its picture and name, what somebody wrote about it, then the people, you first, then
// whoever runs it, then the others by name.
// It opens at once with what the window knows. The people come a moment later, into room
// that is kept for them. Loaded after links.js and before app.js, whose functions it uses.
//
//   groupInfo.open(c, at)   the card for the chat `c`, where a menu would open
//   groupInfo.count(c)      "12 people"
//   groupInfo.fill(…)       a long list of people, a piece at a time
'use strict';

const groupInfo = (() => {
  const SOME = 60; // so many people at once; more come when you scroll
  const ROW = 40; // as high as one is (group.css)
  const count = (c) => `${c.member_count} people`;

  // What is too long is cut off until you ask for the rest.
  function described(topic) {
    const text = el('div', { class: 'words cut' }, links.into(topic));
    const more = el('button', { type: 'button', class: 'rest', text: 'Read more', onclick: () => { text.classList.remove('cut'); more.remove(); } });
    return [text, more];
  }
  // Some of them at once, more when you scroll `box`. `one`: makes a line of it.
  function fill(box, list, all, one) {
    const add = () => { const n = list.childElementCount; list.append(...all.slice(n, n + SOME).map((p, i) => one(p, n + i))); };
    box.addEventListener('scroll', () => { if (box.scrollTop + box.clientHeight > box.scrollHeight - 400) add(); }, { passive: true });
    add();
  }
  const person = (id, p, i) => el('div', { class: 'person', role: 'listitem' }, face(`in ${id} ${i}`, i ? p.name : 'You', p.picture),
    el('span', { class: 'name', text: i ? p.name : 'You' }), p.admin && el('span', { class: 'tag', text: 'Admin' }));

  function open(c, at) {
    const how = el('div', { class: 'how' }), about = el('div', { class: 'about' }), people = el('div', { class: 'people', role: 'list' });
    const box = el('div', { class: 'groupinfo', tabindex: '0' }, el('div', { class: 'top' }, face(`group ${c.chat_id}`, c.title, c.picture), el('div', { class: 'name', text: c.title }), how), about, people);
    let topic = '';
    const draw = (g) => {
      how.textContent = g.member_count > 1 ? `Group · ${count(g)}` : 'Group';
      people.style.minHeight = `${Math.min(g.member_count || 0, SOME) * ROW}px`;
      if ((g.topic || '').trim() === topic) return;
      topic = (g.topic || '').trim();
      about.replaceChildren(...(topic ? described(topic) : []));
    };
    // What needs its size: whether there is a rest to read, and whether it all fits below `at`.
    const fit = () => {
      const [text, more] = about.children, card = box.parentElement;
      if (more) more.hidden = text.scrollHeight <= text.clientHeight;
      card.style.top = `${Math.max(8, Math.min(card.offsetTop, innerHeight - card.offsetHeight - 8))}px`;
    };
    draw(c);
    menu(at, 'Group info', [box]);
    if (!box.isConnected) return; // it was open already
    box.parentElement.setAttribute('role', 'dialog');
    box.focus({ preventScroll: true });
    fit();
    invoke('group', { chatId: c.chat_id }).then((g) => {
      if (!box.isConnected) return;
      draw(g);
      fill(box, people, g.people, (p, i) => person(c.chat_id, p, i));
      fit();
    }, (e) => { people.textContent = why(e); });
  }

  return { open, count, fill };
})();
