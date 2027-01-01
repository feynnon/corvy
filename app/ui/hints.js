// What a button does and its key, after the pointer or the keyboard has rested on it.
// Times, place and shape are T3 Code's (github.com/pingdotgg/t3code, MIT).
// In the code a hint is a `title`: "Attach files (⌘O)", and more on the next lines. The
// system would show that itself, late, in its own look and never for the keyboard, so
// this takes it away as soon as it is needed. A button that is only a sign needs none:
// its `aria-label` says what it does.
// Loaded after keys.js, whose kbd() it uses.
'use strict';

const hints = (() => {
  const REST = 600; // so long it rests first
  const NEXT = 400; // so soon after another hint it shows at once
  const GAP = 4, EDGE = 8;
  // A key in brackets: "(⌘O)", "(esc)".
  const KEY = /\(([⌃⌥⇧⌘]*(?:[A-Z0-9,+−-]|esc|[↩⇥⌫←→↑↓]))\)/;
  const SIGN = 'button[aria-label]:is(:has(> .kind), :has(> .act > .kind)):not(.enlarge, .tile, .look, [role^=menuitem])';
  let box = null, on = null, timer = 0, gone = -Infinity, typed = false;

  const wanted = (e) => e?.closest?.(`[title], [data-hint], ${SIGN}`) || null;
  function take(e) {
    const text = e.getAttribute('title');
    if (!text) return;
    e.removeAttribute('title');
    e.dataset.hint = text;
    // A screen reader heard the title too.
    const name = e.ariaLabel || e.textContent.trim();
    if (!name) e.ariaLabel = text; else if (name !== text) e.setAttribute('aria-description', text.replace(KEY, '').trim());
  }

  const isCut = (e) => [e, ...e.querySelectorAll('*')].some((x) => x.scrollWidth > x.clientWidth && getComputedStyle(x).textOverflow === 'ellipsis');
  // Never what stands there already: neither its own words, unless they are cut off, nor
  // the key that is on the button.
  function says(e) {
    const [first, ...more] = (e.dataset.hint || e.ariaLabel || '').split('\n');
    const lines = e.innerText.split('\n')[0].trim() === first.trim() && !isCut(e) ? more : [first, ...more];
    const keys = [...e.querySelectorAll('kbd')].filter((k) => k.checkVisibility()).map((k) => k.textContent);
    return lines.join('\n').split(KEY).map((part, i) => (i % 2 === 0 ? part : keys.includes(part) ? '' : kbd(part))).filter(Boolean);
  }

  function show(e) {
    const menu = document.querySelector('.menu');
    if (e !== on || !e.isConnected || e.ariaExpanded === 'true' || (menu && !menu.contains(e))) return;
    const what = says(e);
    if (!what.length) return;
    box ??= document.body.appendChild(el('div', { id: 'hint', role: 'tooltip', popover: 'manual' }));
    box.replaceChildren(...what);
    box.showPopover(); // over everything, also a picture as large as the window
    place(e);
  }
  // Above it, where neither the pointer nor what comes next in a list is; beside the list and a menu.
  function place(e) {
    const r = e.getBoundingClientRect(), aside = e.closest('#chats .row, .menu')?.getBoundingClientRect(), w = box.offsetWidth, h = box.offsetHeight;
    const within = (x, most) => Math.max(EDGE, Math.min(x, most - EDGE));
    let left = r.left + (r.width - w) / 2, top = r.top - GAP - h;
    if (aside) [left, top] = [aside.right + GAP + w <= innerWidth - EDGE ? aside.right + GAP : aside.left - GAP - w, r.top + (r.height - h) / 2];
    else if (top < EDGE) top = r.bottom + GAP;
    box.style.left = within(left, innerWidth - w) + 'px';
    box.style.top = within(top, innerHeight - h) + 'px';
  }
  function hide() {
    clearTimeout(timer);
    if (!box?.matches(':popover-open')) return;
    box.hidePopover();
    gone = performance.now();
  }

  // Its words may change while the pointer is on it: the system must not show the new ones.
  const watch = new MutationObserver(() => { if (on?.hasAttribute('title')) take(on); });
  function rest(e) {
    if (e === on) return;
    hide();
    watch.disconnect();
    on = e;
    if (!e) return;
    take(e);
    watch.observe(e, { attributeFilter: ['title'] });
    timer = setTimeout(show, performance.now() - gone < NEXT ? 0 : REST, e);
  }

  addEventListener('pointerover', (e) => rest(wanted(e.target)), true);
  document.documentElement.addEventListener('pointerleave', () => rest(null));
  // With the keyboard: what ⇥ or an arrow went to, not what the window put it on.
  addEventListener('focusin', (e) => { if (typed) rest(wanted(e.target)); }, true);
  addEventListener('keydown', (e) => { typed = e.key === 'Tab' || e.key.startsWith('Arrow'); hide(); }, true);
  addEventListener('pointerdown', () => { typed = false; }, true);
  // Whoever acts knows what it does; it comes back when the pointer does.
  for (const e of ['pointerdown', 'wheel', 'blur', 'scroll']) addEventListener(e, hide, { capture: true, passive: true });

  return {
    hide,
    of: (e) => (wanted(e) === e ? e.title || e.dataset.hint || e.ariaLabel : ''),
    // Says it at once, for a second: "Copied".
    say(e, text) {
      rest(e);
      e.dataset.hint = text;
      show(e);
      clearTimeout(timer);
      timer = setTimeout(hide, 1000);
    },
  };
})();
