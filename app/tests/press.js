// What you do, you see in the next picture on the screen. This measures it, in the
// page itself: from a key to the first picture after it, and what that shows. Used
// by instant.mjs (the merge gate) and by the self-test of the built app (self_check
// in main.rs), so both mean the same. Why these limits: docs/research/2026-12-30-instant-send.md
window.pressing = (() => {
  'use strict';
  // A picture is drawn every 16.7 ms. A key comes somewhere between two of them,
  // and what it does has to be ready for the next: so it takes one at most, two if
  // the first is just missed.
  const FRAME = 1000 / 60;
  const LIMIT = 2 * FRAME; // half of the presses are faster than that
  const NOTICED = 100; // and nearly all than this: from there on people notice it
  const WHOLE = 'bubble, in sight, empty field, list';

  // From the key itself: what the window was busy with before it counts too.
  // `seen` says what the picture shows, the moment before it is drawn.
  // While the screen is locked macOS has no window drawn, on no display. Then this
  // goes as far as everything has its place, and that has to fit into one picture.
  const soon = (f) => { const c = new MessageChannel(); c.port1.onmessage = f; c.port2.postMessage(0); };
  const next = (event, seen) => new Promise((done) => {
    addEventListener(event, (e) => {
      const ms = () => performance.now() - e.timeStamp;
      if (document.hidden) soon(() => { const what = seen(); done({ seen: what, ms: ms() }); });
      else requestAnimationFrame(() => { const what = seen(); soon(() => done({ seen: what, ms: ms() })); });
    }, { capture: true, once: true });
  });
  // Timers of a window nobody sees go off once a second.
  const pause = (ms) => new Promise((r) => { const end = performance.now() + ms, look = () => (performance.now() < end ? soon(look) : r()); if (document.hidden) look(); else setTimeout(r, ms); });

  // All of a message can be read: nothing of it is see-through, and what the end of the
  // chat cuts off of it lies over the field, in the same place (glide.js). Of one higher
  // than the chat you see the end.
  const inSight = (bubble) => {
    const msgs = document.getElementById('msgs').getBoundingClientRect(), { top, bottom, left, height } = bubble.getBoundingClientRect();
    for (let e = bubble; e; e = e.parentElement) { const s = getComputedStyle(e); if (s.opacity !== '1' || s.visibility !== 'visible') return false; }
    if (top < msgs.top - 1 && height <= msgs.height) return false;
    if (bottom <= msgs.bottom + 1) return true;
    return bottom <= innerHeight && [...document.querySelectorAll('.lifted > *')].some((e) => {
      const r = e.getBoundingClientRect();
      return Math.abs(r.top - top) < 1 && Math.abs(r.bottom - bottom) < 1 && Math.abs(r.left - left) < 1 && bubble.textContent.startsWith(e.textContent) && getComputedStyle(e).opacity === '1';
    });
  };

  // After ↩ the message is the last in the chat and in sight, the field is empty,
  // and the chat shows it in the list, on top unless others are pinned there. A chat
  // you muted, snoozed or settled stays in its group, whatever you write: while that is
  // closed it has no row, before or after. One that settled by itself comes back.
  const flat = (t) => t.replace(/\s+/g, ' ');
  const shows = (chat, text) => {
    const its = () => document.querySelector(`#chats .row[data-id="${CSS.escape(chat)}"]`);
    const inList = !!its() || !!state.chats?.find((c) => c.chat_id === chat)?.settled_itself;
    return () => {
      const box = document.getElementById('reply'), last = [...document.querySelectorAll('#msgs .msg')].at(-1);
      const row = its(), first = document.querySelector('#chats .row:not([data-state=pinned])');
      return [last?.textContent.includes(text) && 'bubble', last && inSight(last) && 'in sight', !box.value && !box.disabled && 'empty field',
        (inList ? flat(row?.textContent || '').includes(flat(text)) && (row === first || row.dataset.state !== 'active') : !row) && 'list'].filter(Boolean).join(', ');
    };
  };

  const write = (text) => {
    const box = document.getElementById('reply');
    box.focus({ preventScroll: true });
    box.value = text;
    box.dispatchEvent(new Event('input', { bubbles: true }));
    return box;
  };

  const at = (all, part) => all.map((x) => x.ms).sort((a, b) => a - b)[Math.min(all.length - 1, Math.floor(all.length * part))];
  function judge(all, { whole = WHOLE, limit = LIMIT } = {}) {
    const first = all.filter((x) => x.seen === whole).length, half = at(all, 0.5), most = at(all, 0.9), other = all.find((x) => x.seen !== whole);
    return { ok: all.length > 0 && first === all.length && half <= limit && most <= Math.max(1.5 * limit, NOTICED), at_once: first === all.length, times: all.length, in_the_next_picture: first,
      half_within_ms: Math.round(half * 10) / 10, nine_in_ten_within_ms: Math.round(most * 10) / 10, ...(other ? { once_only: other.seen || 'nothing' } : {}) };
  }

  // In the built app: ↩ in the open chat, `times` times. In a self-test nothing of
  // it goes out (tested() in outbox.rs); afterwards it is gone from the window too.
  // Another thread's build may keep the Mac busy: too slow is only what is so twice.
  async function run(times = 16) {
    const chat = state.shown;
    if (!document.getElementById('reply') || document.getElementById('reply').disabled) return { ok: true, not_measured: 'nobody can write in this chat' };
    let says, hidden;
    for (let n = 0; n < 2 && !says?.ok; n++) {
      const all = pressing.so_far = [];
      hidden = document.hidden;
      for (let i = 0; i < times + 2; i++) {
        const text = `Test ${i} ${Math.random().toString(36).slice(2, 8)}`, box = write(text);
        await pause(20 + Math.random() * 60);
        const drawn = next('keydown', shows(chat, text));
        box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
        all.push(await drawn);
      }
      says = judge(all.slice(2), hidden ? { limit: FRAME } : {}); // WebKit compiles what runs often
      going.delete(chat);
      lastSent.delete(chat);
      redrawSent(chat);
      if (!says.at_once) break;
    }
    return { ...says, ...(hidden ? { not_drawn: 'the screen is locked' } : {}) };
  }
  return { LIMIT, NOTICED, next, inSight, shows, write, judge, run };
})();
