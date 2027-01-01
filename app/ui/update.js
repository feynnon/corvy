// New versions: looks once a day, unless that is turned off in the settings,
// and when asked to. Without a key for updates (src/updates.rs) it does nothing.
// The same bar says if no messages arrive because something in the background doesn't
// start. Loaded after app.js, whose parts it uses.
'use strict';

const DAY = 24 * 60 * 60e3;
const updateAt = $('toast').parentElement.appendChild(el('div', { id: 'update', role: 'status' }));

// `text`: of words.js, or what failed. Nothing if nobody has to know.
function updateBar(text, buttons = [], seconds = 0) {
  clearTimeout(updateBar.timer);
  const says = why(text);
  updateAt.replaceChildren(...(says.text ? [el('div', { class: 'toast' }, el('span', { text: says, title: says.title }), el('span', { class: 'two' }, buttons.map(([name, run]) => el('button', { type: 'button', onclick: run }, el('span', { text: name })))))] : []));
  if (seconds) updateBar.timer = setTimeout(() => updateAt.replaceChildren(), seconds * 1000);
}

const closeBar = ['Close', () => updateAt.replaceChildren()];

// `asked`: from the menu, so there is always an answer.
async function lookForUpdate(asked) {
  remember('looked', String(Date.now()));
  if (asked) updateBar(words('looking'));
  try {
    const found = await invoke('newest_version');
    if (found.version) updateBar(words('version-out', { version: found.version }), [['Later', () => updateAt.replaceChildren()], ['Update', updateNow]]);
    else if (asked) updateBar(words('version-newest'), [], 5);
  } catch (e) {
    if (asked) updateBar(why(e, 'look-failed'), [closeBar]);
  }
}

async function updateNow() {
  const say = (percent) => updateBar(words('updating', { percent }));
  say(0);
  const unlisten = await listen('update-progress', (e) => say(e.payload));
  // Afterwards the new version opens, so an answer means it didn't work.
  try { await invoke('update'); } catch (e) { updateBar(why(e, 'update-failed'), [closeBar, ['Try again', updateNow]]); }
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
  const again = async () => {
    updateBar(words('trying-again'));
    const r = await invoke('set_up').catch((e) => ({ ok: false, message: String(e) }));
    if (r.ok) updateAt.replaceChildren(); else say(r.message);
  };
  const say = (message) => {
    const text = why(message, 'maybe-down');
    const first = text.id === 'not-allowed' ? ['Open System Settings', () => invoke('open_login_items')] : closeBar;
    updateBar(text, text.id === 'incomplete' ? [closeBar] : [first, ['Try again', again]]); // that one helps nothing until it is installed again
  };
  say(said);
}
listen('services-trouble', servicesTrouble);
servicesTrouble();
