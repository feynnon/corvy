// New versions: looks once a day, unless that is turned off in the settings,
// and when asked to. Without a key for updates (src/updates.rs) it does nothing.
// The same bar says whether the app could take over the services that ran on
// this Mac before it. Loaded after app.js, whose parts it uses.
'use strict';

const DAY = 24 * 60 * 60e3;
const updateAt = $('toast').parentElement.appendChild(el('div', { id: 'update', role: 'status' }));

function updateBar(text, buttons = [], seconds = 0) {
  clearTimeout(updateBar.timer);
  updateAt.replaceChildren(el('div', { class: 'toast' }, el('span', { text }), el('span', { class: 'two' }, buttons.map(([name, run]) => el('button', { type: 'button', onclick: run }, el('span', { text: name }))))));
  if (seconds) updateBar.timer = setTimeout(() => updateAt.replaceChildren(), seconds * 1000);
}

// `asked`: from the menu, so there is always an answer.
async function lookForUpdate(asked) {
  remember('looked', String(Date.now()));
  if (asked) updateBar('Looking for a new version…');
  try {
    const found = await invoke('newest_version');
    if (found.version) updateBar(`Version ${found.version} is out.`, [['Later', () => updateAt.replaceChildren()], ['Update', updateNow]]);
    else if (asked) updateBar(`${found.this} is the newest version.`, [], 5);
  } catch (e) {
    if (asked) updateBar(String(e), [['Close', () => updateAt.replaceChildren()]]);
  }
}

async function updateNow() {
  const say = (percent) => updateBar(`Loading the new version… ${percent} %`);
  say(0);
  const unlisten = await listen('update-progress', (e) => say(e.payload));
  // Afterwards the new version opens, so an answer means it didn't work.
  try { await invoke('update'); } catch (e) { updateBar(String(e), [['Close', () => updateAt.replaceChildren()], ['Try again', updateNow]]); }
  unlisten();
}

async function lookDaily() {
  const how = await invoke('updates').catch(() => null);
  if (how?.can && how.automatic && Date.now() - Number(remembered('looked') || 0) > DAY) lookForUpdate(false);
}
setInterval(lookDaily, 60 * 60e3);
lookDaily();

async function servicesTrouble() {
  const said = await invoke('services_trouble').catch(() => null);
  if (!said) return;
  const close = ['Close', () => updateAt.replaceChildren()];
  const again = async () => {
    updateBar('Trying again. That can take a few minutes…');
    const r = await invoke('set_up').catch((e) => ({ ok: false, message: String(e) }));
    if (r.ok) { updateBar('Done. Everything runs from the app now.', [], 5); setTimeout(copyFromBefore, 6000); }
    else updateBar(r.message, [close, ['Try again', again]]);
  };
  updateBar(said, [close, ['Try again', again]]);
}
listen('services-trouble', servicesTrouble);
servicesTrouble();

// It takes minutes, and whoever quits then should know that it does no harm.
const MOVING = 'Corvy is changing how it runs in the background. That takes a few minutes. If you quit, it goes on the next time you open Corvy.';
async function servicesMoving() {
  if (await invoke('services_moving').catch(() => false)) updateBar(MOVING);
}
listen('services-moving', servicesMoving);
servicesMoving();

// After the app has taken over, once: there is a copy of the chats on this Mac
// that nobody would look for, and when it goes.
async function copyFromBefore() {
  const copy = await invoke('copy_from_before').catch(() => null);
  if (!copy || remembered('copy') === String(copy.until) || updateAt.firstChild) return;
  const day = new Date(copy.until).toLocaleDateString([], { day: 'numeric', month: 'long' });
  updateBar(`The app has taken over. A copy of your chats from before stays until ${day}.`, [
    ['Show', () => invoke('show_copy')],
    ['Close', () => { remember('copy', String(copy.until)); updateAt.replaceChildren(); }],
  ]);
}
listen('services-ready', () => {
  if (updateAt.textContent === MOVING) updateAt.replaceChildren();
  copyFromBefore();
});
copyFromBefore();
