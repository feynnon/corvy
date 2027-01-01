// What someone sent that is no photo, video or sound: a sticker, a file, a
// contact, and what isn't on this Mac at all. The index says which it is
// (crates/inbox/src/bridged.rs), here it gets its place in the chat. All of it
// is text from others: it is shown as text, and nothing opens by itself.
// Loaded before app.js, whose functions it uses.
'use strict';

const MANY = { image: 'photos', video: 'videos', audio: 'voice messages', sticker: 'stickers', file: 'files' }; // one: KINDS
const absent = (m) => !!m.missing && !m.deleted;

// "↷ Forwarded message" is the bridges' first line of what was passed on, or
// "from" and an address nobody knows: whether it stands there, and the rest.
function passedOn(text = '') {
  const header = /^↷ Forwarded (message|from [^\n]*)(\n|$)/.exec(text)?.[0];
  return [!!header, text.slice(header?.length || 0)];
}

// Whether it was passed on, and the words that stand below the thing itself: a
// contact and a thing that is only named have theirs in it already.
function saidOf(m) {
  const [on, text] = passedOn(m.text);
  if (isContact(m)) return [on, cardOf(m)[1]];
  return [on, absent(m) && m.kind === 'other' ? text.split('\n').slice(1).join('\n') : text];
}

const wordsIn = (m) => passedOn(m?.text)[1];
const passedOnLine = () => el('div', { class: 'on' }, drawing('reply'), 'Forwarded'); // the arrow of an answer, turned round

// --- what isn't here -----------------------------------------------------------------

// Photos nobody wrote anything about, one after the other: they take one line
// together. Forty of them came as forty when a phone was linked.
const bare = (m) => absent(m) && m.kind in MANY && !m.text && !m.missing.name && !m.reply_to && !m.reactions?.length;
function gatheredAbsent(groups) {
  const out = [];
  for (const parts of groups) {
    const last = out.at(-1), m = parts[0], first = last?.[0];
    const goOn = first && parts.length === 1 && last.every(bare) && bare(m) && writer(m) === writer(first)
      && m.id !== state.newFrom && new Date(m.at).toDateString() === new Date(first.at).toDateString();
    if (goOn) last.push(m); else out.push([...parts]);
  }
  return out;
}

// "Voice message, 1:25", "12 photos, 2 videos"
function whatIsAbsent(all) {
  const [m] = all;
  if (all.length === 1) {
    const s = Math.round((m.missing.duration || 0) / 1000);
    const name = m.kind === 'other' ? passedOn(m.text)[1].split('\n')[0] : m.missing.name || KINDS[m.kind] || 'Message';
    return s ? `${name}, ${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` : name;
  }
  return counted(all);
}
const counted = (all) => Object.keys(MANY).map((k) => [all.filter((x) => x.kind === k).length, k])
  .filter(([n]) => n).map(([n, k]) => (n === 1 ? `1 ${KINDS[k].toLowerCase()}` : `${n} ${MANY[k]}`)).join(', ');

function whyAbsent(all) {
  const app = state.info?.network ? `in ${netName(state.info.network)} on your phone` : 'on your phone';
  const gone = all.filter((m) => m.missing.why === 'gone').length;
  if (all[0].kind === 'other') return gone ? 'Can’t be opened any more' : `Look ${app}`;
  if (gone === all.length) return 'Not on this Mac, and no longer on your phone';
  if (gone) return `Not on this Mac, and ${gone} no longer on your phone`;
  return `Not on this Mac, look ${app}`;
}

// The others' ids stand in it: an answer to one of them leads here.
const absentLine = (all) => el('div', { class: 'thing' }, drawing(all[0].kind) || drawing('phone'),
  el('div', {}, el('div', { class: 'name', text: whatIsAbsent(all) }), el('div', { class: 'how', text: whyAbsent(all) }), all.slice(1).map((m) => el('span', { id: 'm-' + m.id }))));

// --- pictures ------------------------------------------------------------------------------

// It has its size before it is there, so nothing jumps; then it has its own.
function roomFor(m, what) {
  const { w, h } = m.attachment;
  if (!w || !h || what.videoWidth || (what.naturalWidth && !what.dataset.small) || what.querySelector('canvas') || what.querySelector('.still')?.naturalWidth) return what;
  const part = Math.min(1, 420 / w, 320 / h); // as in style.css
  Object.assign(what.style, { width: Math.max(1, Math.round(w * part)) + 'px', height: 'auto', aspectRatio: `${w} / ${h}` });
  for (const e of ['load', 'loadedmetadata']) what.addEventListener(e, () => inPlace(what, () => what.removeAttribute('style')), { once: true });
  return what;
}

// A sticker is no photo: smaller, without a bubble around it, and there is
// nothing to enlarge.
function sticker(m, file) {
  const what = roomFor(m, isFilm(m) ? moving(m) : el('img', { src: mediaUrl(m), alt: KINDS.sticker }));
  what.classList.add('sticks');
  what.addEventListener('error', () => { if (what.isConnected) inPlace(what, () => what.replaceWith(file())); });
  return what;
}

// --- files and contacts ----------------------------------------------------------------

const ENDINGS = { doc: 'Word', docx: 'Word', xls: 'Excel', xlsx: 'Excel', ppt: 'PowerPoint', pptx: 'PowerPoint', txt: 'Text', md: 'Text' };
// "PDF, 1.2 MB": by the end of its name, which is what decides how it opens.
function aboutFile({ name, size: bytes }) {
  const end = /\.([a-z0-9]{1,5})$/i.exec(name || '')?.[1].toLowerCase();
  return [end ? ENDINGS[end] || end.toUpperCase() : 'File', bytes && size(bytes)].filter(Boolean).join(', ');
}
function fileRow(m) {
  const what = [drawing(m.kind) || drawing('file'), el('span', {}, el('span', { class: 'name', text: m.attachment.name || 'File' }), el('span', { class: 'how', text: aboutFile(m.attachment) }))];
  return m.out ? el('div', { class: 'thing file' }, what) : saveButton(m, 'thing file', what);
}
// What you sent before all its files were here (outbox.js).
// Those of messages have their names already, the others only once they are here.
function filesComing({ cards = [], late = [] }) {
  const named = [...cards, ...late.flatMap((one) => one.soon || [])], more = !late.length || late.some((one) => !one.soon);
  return el('div', { class: 'thing' }, drawing('attach'),
    el('span', {}, named.map((f) => el('span', { class: 'name', text: f.name })), more && el('span', { class: named.length ? 'how' : 'name', text: named.length ? 'and more to come' : 'Files' })));
}

// Someone's voice; a song or a recording from elsewhere has its name above it.
const isVoice = (m) => m.attachment.voice || !m.attachment.name || /^voice message/i.test(m.attachment.name);

const isContact = (m) => m.kind === 'file' && /^text\/(x-)?(vcard|vcf|directory)\b/.test(m.attachment?.type || '');
// The index has a name, then numbers and addresses, each in its line; an empty
// line before the next person. The last ones, as many as `words` says, are what
// someone wrote with it, and so are all as long as nobody has read the card.
function cardOf(m) {
  const lines = passedOn(m.text)[1].split('\n'), at = Math.max(0, lines.length - (m.attachment.words ?? lines.length));
  return [lines.slice(0, at).join('\n'), lines.slice(at).join('\n')];
}
function contact(m) {
  const people = cardOf(m)[0].split('\n\n').map((p) => p.split('\n').filter(Boolean)).filter((p) => p.length);
  if (!people.length) return [fileRow(m)];
  const more = people.length > 1 && /^and \d+ more$/.test(people.at(-1)[0]) && people.pop()[0]; // of a whole address book
  return [
    ...people.map(([name, ...ways]) => el('div', { class: 'thing' }, drawing('contact'),
      el('div', {}, el('div', { class: 'name', text: name }), ways.map((w) => el('div', { class: 'way' }, links.into(w)))))),
    more && el('div', { class: 'on', text: more }),
    el('div', { class: 'under' }, saveButton(m, 'small', people.length > 1 ? 'Save contacts' : 'Save contact')),
  ].filter(Boolean);
}
