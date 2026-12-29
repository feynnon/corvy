// Made-up people and chats for pictures of the app. Nobody here is real.
const person = (ground, skin, shirt, hair) => `<rect width="40" height="40" fill="${ground}"/><circle cx="20" cy="42" r="14" fill="${shirt}"/><circle cx="20" cy="17" r="7.5" fill="${skin}"/><path d="M12 16c0-6 3.500-9 8-9s8 3 8 9c-2-3-4-4.500-8-4.500S14 13 12 16z" fill="${hair}"/>`;
const svg = (box, inside) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="400" height="${400 * box.split(' ')[3] / box.split(' ')[2]}">${inside}</svg>`;
export const PICTURES = {
  house: svg('0 0 40 40', '<rect width="40" height="40" fill="#bcd7e6"/><rect y="26" width="40" height="14" fill="#6f9a63"/><path d="M9 20 20 11l11 9v12H9z" fill="#f3ead9"/><path d="M7 21 20 10l13 11" fill="none" stroke="#a5492f" stroke-width="3"/><rect x="17" y="23" width="6" height="9" fill="#a5492f"/>'),
  hills: svg('0 0 40 40', '<rect width="40" height="40" fill="#a9c6d6"/><circle cx="28" cy="12" r="4" fill="#fff3c9"/><path d="M0 34 13 15l9 12 5-7 13 16v4H0z" fill="#4c6157"/><path d="M13 15l4 5.500-4-1-3.500 1z" fill="#fff"/>'),
  lea: svg('0 0 40 40', person('#d9c3e6', '#e8b896', '#6b4fa0', '#4a2f22')),
  paula: svg('0 0 40 40', person('#cfe3d2', '#f0c8a4', '#2f6f4f', '#b8863b')),
  ben: svg('0 0 40 40', person('#f0d9b8', '#c98f68', '#8a5a1c', '#241c18')),
  mara: svg('0 0 40 40', person('#e6cfc3', '#8d5a3c', '#a5492f', '#1c1512')),
  // A photo of a note on a door.
  note: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 520 300" width="1040" height="600"><rect width="520" height="300" fill="#5d7f78"/><path d="M0 0h130v300H0zM390 0h130v300H390z" fill="#547670"/><g transform="rotate(-2 260 150)"><rect x="96" y="44" width="330" height="214" fill="#fdfcf6"/><rect x="226" y="30" width="70" height="26" fill="#e7d9a8" opacity=".85"/><g font-family="Bradley Hand, Noteworthy, cursive" fill="#23315c" text-anchor="middle"><text x="261" y="106" font-size="34">Paket ist im Laden!</text><text x="261" y="156" font-size="25">Abholen bis Samstag 18 Uhr</text><text x="261" y="212" font-size="25">Gruß, Kiosk am Park</text></g></g></svg>`,
};

const at = (text) => new Date(text).toISOString();
export const NOW = '2026-12-28T16:42:00';
const chat = (id, title, network, when, last, more = {}) => ({
  chat_id: id, title, network, kind: 'direct', workspace: 'private', unread: 0, state: 'active', last_activity: at(when), picture: PICTURES[id] ? id : undefined, reactions: { each: 1, only: null }, ...more,
  last_message: { from: title, ...last },
});
export const CHATS = [
  chat('house', 'Familie & Freunde', 'whatsapp', '2026-12-28T16:39', { from: 'Paula Weber', kind: 'image', text: 'Photo' }, { kind: 'group', state: 'pinned', unread: 2 }),
  chat('jonas', 'Jonas Weber', 'whatsapp', '2026-12-28T15:20', { text: 'Passt, ich schicke eine Einladung für Donnerstag' }, { workspace: 'work' }),
  chat('lea', 'Lea Krause', 'signal', '2026-12-28T14:02', { from: 'me', text: 'Bis gleich am Bahnhof' }),
  chat('ben', 'Ben Weber', 'whatsapp', '2026-12-28T13:47', { kind: 'audio', text: 'Ich bringe den Kuchen mit, holst du die Getränke?' }, { unread: 1 }),
  chat('hills', 'Kletterrunde', 'signal', '2026-12-28T12:10', { from: 'Tobi Lang', text: 'wer ist am Donnerstag dabei?' }, { kind: 'group', workspace: 'climbing' }),
  chat('team', 'Produktteam', 'slack', '2026-12-28T10:05', { from: 'Mara Lindt', text: 'die Agenda für Montag steht' }, { kind: 'group', workspace: 'work' }),
  chat('mara', 'Mara Lindt', 'whatsapp', '2026-12-27T18:12', { text: 'Danke fürs Vorstellen!' }, { state: 'snoozed', snoozed_until: at('2026-12-29T09:00') }),
  chat('neigh', 'Nachbarn', 'whatsapp', '2026-12-28T11:31', { from: 'Sam Ritter', kind: 'location', text: 'Location' }, { kind: 'group', state: 'muted', unread: 4 }),
  chat('som', 'Praxis Dr. Sommer', 'whatsapp', '2026-12-26T11:31', { text: 'Ihr Termin ist bestätigt.' }, { state: 'settled' }),
  chat('nadia', 'Nadia Vogt', 'signal', '2026-12-24T09:00', { text: 'Frohe Weihnachten!' }, { state: 'settled' }),
];
const FAMILY = [
  { from: 'Paula Weber', picture: 'paula', at: at('2026-12-28T16:19'), text: 'Wer kommt am Sonntag?' },
  { from: 'Paula Weber', picture: 'paula', at: at('2026-12-28T16:20'), text: '13 Uhr bei uns' },
  { from: 'Ben Weber', picture: 'ben', at: at('2026-12-28T16:29'), kind: 'audio', attachment: { name: 'Voice message.ogg', type: 'audio/ogg' }, transcript: 'done', tidied: true, text: 'Wir sind dabei. Ich bringe den Apfelkuchen mit, holt jemand Getränke?', fixes: [{ heard: 'Ampelkuchen', meant: 'Apfelkuchen', searched: false, state: 'done' }] },
  { from: 'me', at: at('2026-12-28T16:34'), text: 'Ich! Und einen Salat mache ich auch.', reactions: [{ emoji: '👍', from: 'Paula Weber' }] },
  { from: 'Paula Weber', picture: 'paula', at: at('2026-12-28T16:39'), kind: 'image', attachment: { name: 'zettel.png', type: 'image/png' }, picture_text: 'Paket ist im Laden! Abholen bis Samstag 18 Uhr. Gruß, Kiosk am Park' },
].map((m, i) => ({ id: '$' + i, ...m }));
const LEA = [
  { from: 'Lea Krause', picture: 'lea', at: at('2026-12-28T13:40'), text: 'Mein Zug kommt um halb drei an' },
  { from: 'Lea Krause', picture: 'lea', at: at('2026-12-28T13:41'), text: 'Holst du mich ab? Ich habe den großen Rucksack dabei.' },
  { from: 'me', at: at('2026-12-28T13:52'), text: 'Klar, ich warte vorne am Ausgang.' },
  { from: 'Lea Krause', picture: 'lea', at: at('2026-12-28T13:58'), text: 'Danke! Dann gehen wir gleich essen, ich habe seit heute früh nichts gehabt.' },
  { from: 'me', at: at('2026-12-28T14:02'), text: 'Bis gleich am Bahnhof' },
].map((m, i) => ({ id: '$l' + i, ...m }));
export const MESSAGES = { house: FAMILY, lea: LEA, jonas: [{ id: '$j', from: 'Jonas Weber', at: at('2026-12-28T15:20'), text: 'Passt, ich schicke eine Einladung für Donnerstag' }] };
export const MEMBERS = { house: ['Paula Weber', 'Ben Weber', 'Lea Krause', 'Mara Lindt'] };
