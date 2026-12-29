// Taking everything off this Mac again, from the menu bar. The one thing that
// can't be undone from inside the app, so it is the one that asks first.
// Loaded after app.js, whose parts it uses.
'use strict';

function askToUninstall() {
  const page = el('div', { class: 'page' });
  const box = el('dialog', { class: 'sure', 'aria-labelledby': 'sure-title', onclose: () => box.remove() }, page);
  const say = (title, text, ...buttons) => page.replaceChildren(el('h1', { id: 'sure-title', text: title }), el('p', { text }), el('div', { class: 'last' }, buttons));
  const button = (text, onclick, more = {}) => el('button', { type: 'button', class: 'btn', onclick, ...more }, text);

  async function remove() {
    say('Deleting…', 'Logging out and stopping what runs in the background.');
    box.oncancel = (e) => e.preventDefault();
    let stillIn;
    try { stillIn = await invoke('uninstall'); } catch (e) {
      box.oncancel = null;
      say('Not everything could be deleted', String(e), button('Close', () => box.close()), button('Try again', remove));
      return;
    }
    const names = new Intl.ListFormat('en', { type: 'conjunction' }).format(stillIn || []);
    say('Everything is in the Trash', (names ? `${names} could not be reached to log out. Take this Mac off the list of linked devices or logins there yourself. ` : '')
      + 'Nothing runs in the background any more. Move the app to the Trash as well, and nothing of it is left.', button('Show the app', () => invoke('show_app_and_quit'), { autofocus: true }));
  }

  say('Delete everything from this Mac?', 'Every account is logged out, and the whole history on this Mac goes to the Trash: chats, pictures, voice messages and your settings. The chats on your phone stay, but older messages may not come back here if you connect again.',
    el('button', { type: 'button', class: 'btn', autofocus: true, onclick: () => box.close() }, 'Cancel', kbd('esc')), button('Delete everything', remove, { class: 'btn alert' }));
  document.body.append(box);
  box.showModal();
}
