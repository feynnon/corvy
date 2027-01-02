'use strict';
// Whether the person in the open WhatsApp chat is online, or when they last were: below the
// name, where it also says that they are typing (typing.js). Rust says it, as long as that
// chat is in front of you (src-tauri/src/person.rs). What isn't known isn't shown: most
// people hide it from some, and WhatsApp tells it only to who is online too.
const online = (() => {
  let now = null; // { chat_id, online, last_seen }

  function day(then) {
    const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(then).setHours(0, 0, 0, 0)) / 864e5);
    if (days < 1) return 'today';
    if (days < 2) return 'yesterday';
    return dated(then, days < 7 ? { weekday: 'long' } : { day: 'numeric', month: 'short' });
  }

  function line(chat) {
    if (!now || now.chat_id !== chat) return '';
    if (now.online) return words('online').text;
    return now.last_seen ? words('last-seen', { day: day(now.last_seen), clock: dated(now.last_seen, CLOCK) }).text : '';
  }

  function told(said) {
    now = said;
    typing.head();
  }
  // These chats are locked from now on, or their folder was shut.
  const forget = (chats) => { if (chats.includes(now?.chat_id)) now = null; };
  return { line, told, forget };
})();
