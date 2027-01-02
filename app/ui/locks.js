// The locked chats, as in WhatsApp: one line at the top of the list, and behind it a list
// of their own, once Touch ID or the Mac's password has said yes (locked.rs). Nothing else
// shows them or counts them. Leaving the list locks it again, and so do a window that is
// closed and a screen that is locked; then nothing of it stays in the window.
// Loaded before app.js, whose helpers these functions use.
'use strict';

const locks = (() => {
  const isOpen = () => state.view === 'locked';
  const there = () => state.status?.locked || { chats: 0, unread: 0 };
  let asks = false, others = null; // the list as it was before
  let moving = 0; // chats that go in or out: what the app has counted is older than that
  const waits = []; // what goes on once the drafts of locked chats are here

  async function open() {
    if (asks) return; // the question is there already
    asks = true;
    let yes = false;
    try { yes = await invoke('open_locked'); } catch (e) { notice(e, true); }
    asks = false;
    if (!yes || isOpen()) return;
    begun();
    clearSearch();
    others = state.view === 'all' && !filters().length ? state.chats : null;
    setFilter({ space: null, network: null, view: 'locked' });
  }

  // What was begun in locked chats, and what is on its way there, comes only now.
  async function begun() {
    const there = await readDrafts(true);
    readOutbox();
    if (there) waits.splice(0).forEach((go) => go());
  }
  // Resolves when the draft of this chat is here: of a locked one only with the folder.
  async function opened(chatId) {
    while ((await invoke('chat', { chatId }).catch(() => null))?.shut) await new Promise((go) => waits.push(go));
  }

  // For something else, `next`: what was shown here goes first, in the same picture.
  function left(next) {
    state.view = 'all';
    invoke('close_locked').catch(() => {});
    closeMenu();
    textCard.close();
    viewer.close();
    locations.close();
    forward.close();
    hints.hide();
    clearSearch();
    const mine = state.chats?.map((c) => c.chat_id) || [];
    settingsPage.forget(mine);
    typing.forget(mine);
    programs.anew();
    if (state.info?.locked || mine.includes(state.shown)) closeChat();
    else if (mine.includes(state.chat)) state.chat = state.shown; // one that is on its way isn't shown any more
    const back = next.view === 'all' && !next.space && !next.network;
    [state.chats, others] = [back ? others : null, null];
    if (state.chats) drawList(); else chatRows.put($('chats'), []);
  }
  function clearSearch() {
    clearTimeout(timer);
    $('q').value = state.query = '';
  }

  // What stands above the chats: the way in, or the way back.
  function top() {
    if (isOpen()) return [chatRows.get('locked', 'open', () => el('button', { type: 'button', class: 'bar folder', 'aria-keyshortcuts': 'Escape', onclick: showAll }, drawing('previous'), el('span', { text: 'Locked chats' }), kbd('esc')))];
    const { chats, unread } = there();
    if (!chats || state.query || filters().length) return [];
    return [chatRows.get('locked', `shut ${unread}`, () => el('button', { type: 'button', class: 'bar folder', onclick: open }, drawing('lock'), el('span', { text: 'Locked chats' }),
      unread ? el('span', { class: 'fresh' }, el('span', { class: 'eye' }), `${unread} new`) : null))];
  }

  // What the app has counted comes after the list when Corvy starts. Whether the line above
  // the chats is another one then.
  function counted(status) {
    const was = there();
    if (moving) status.locked = was;
    const now = status.locked || was;
    if (now.chats < was.chats) begun(); // one was taken out on the phone: that is no longer held back
    return now.chats !== was.chats || now.unread !== was.unread;
  }

  // Into the folder, or out of it. The row goes at once; what the app says about it comes later.
  async function put(c, on) {
    const id = c.chat_id;
    if (on) { forward.forget(id); settingsPage.forget([id]); typing.forget([id]); }
    const done = invoke('lock_chat', { chatId: id, on }).then((did) => { if (!did) throw null; });
    moving++;
    done.catch(() => {}).then(() => moving--); // heard below
    const counts = (by) => { if (state.status?.locked) state.status.locked = { chats: there().chats + by, unread: there().unread + by * (standing(c) === 'muted' ? 0 : c.unread || 0) }; };
    counts(on ? 1 : -1);
    if (on && state.chat === id) closeChat();
    await leave([id]);
    state.chats = state.chats?.filter((x) => x.chat_id !== id);
    if (state.review.delete(id) && state.view === 'review') renderReview();
    drawList();
    try {
      await done;
      toast(words(on ? 'did-lock' : 'did-unlock'), () => invoke('lock_chat', { chatId: id, on: !on }));
    } catch (e) { if (e) notice(e, true); }
    await refresh();
    refreshHead();
  }

  // After everything else that esc can mean: a menu, a picture, what is being answered.
  addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.defaultPrevented || !isOpen() || document.querySelector('.menu, dialog[open]') || (e.target.matches?.('input, textarea') && e.target.value)) return;
    e.preventDefault();
    showAll();
  });

  // Whether a chat is one of them, for what is said about it somewhere else.
  const has = (id) => (isOpen() && !!state.chats?.some((c) => c.chat_id === id)) || (state.shown === id && !!state.info?.locked);

  return { isOpen, has, left, top, put, counted, opened, shut: () => { if (isOpen()) showAll(); }, any: () => !!there().chats };
})();
