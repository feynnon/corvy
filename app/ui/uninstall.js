// Taking everything off this Mac again, from the menu bar. The one thing that
// can't be undone from inside the app, so it is the one that asks first.
// Loaded after app.js, whose parts it uses.
'use strict';

function askToUninstall() {
  const page = el('div', { class: 'page' });
  const box = el('dialog', { class: 'sure', 'aria-labelledby': 'sure-title', onclose: () => box.remove() }, page);
  const say = (title, text, ...buttons) => page.replaceChildren(...[el('h1', { id: 'sure-title', text: title }), text && el('p', { text, title: text.title }), el('div', { class: 'last' }, buttons)].filter(Boolean));
  const button = (text, onclick, more = {}) => el('button', { type: 'button', class: 'btn', onclick, ...more }, text);

  async function remove() {
    say(words('deleting'));
    box.oncancel = (e) => e.preventDefault();
    let stillIn;
    try { stillIn = await invoke('uninstall'); } catch (e) {
      box.oncancel = null;
      say('Deleting didn’t work', why(e, 'delete-failed'), button('Close', () => box.close()), button('Try again', remove));
      return;
    }
    const names = new Intl.ListFormat('en', { type: 'conjunction' }).format(stillIn || []);
    say('Everything is in the Trash', [names && words('still-listed', { names }), words('deleted')].filter(Boolean).join(' '), button('Show the app', () => invoke('show_app_and_quit'), { autofocus: true }));
  }

  say(words('delete-this'), words('delete-all'),
    el('button', { type: 'button', class: 'btn', autofocus: true, onclick: () => box.close() }, 'Cancel', kbd('esc')), button('Delete everything', remove, { class: 'btn alert' }));
  document.body.append(box);
  box.showModal();
}
