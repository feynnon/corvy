// What comes by itself, or is moved by something else, stands where something else to click
// was a moment ago. Where it matters a click counts only if you meant this button: not
// before you can have read what stands there, and not the second one of a double click that
// began on something else.
'use strict';

const meant = (() => {
  const READ = 700;
  // Of clicks right after each other: the button the first one met, or null. A click that only
  // brought the window to the front never gets here, so the one after it is the first.
  let first;
  addEventListener('blur', () => { first = undefined; });
  document.addEventListener('click', (e) => { if (e.detail < 2 || first === undefined) first = e.target.closest?.('button') ?? null; }, true);

  // A card that was answered is gone, and a chat may stand in its place: the second click of a
  // double one would open it, and whoever wrote there would see that you have read it.
  let answered = null, stray = false;
  addEventListener('pointerdown', (e) => {
    stray = !!answered && !answered.button.isConnected && performance.now() - answered.at < READ && Math.hypot(e.clientX - answered.x, e.clientY - answered.y) < 6;
    if (stray) e.stopImmediatePropagation();
  }, true);
  for (const type of ['mousedown', 'click']) addEventListener(type, (e) => {
    if (!stray || (type === 'click' && !e.detail)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);

  // Something that moves as a whole, and says so itself.
  function place() {
    let at = -READ;
    const moves = () => { at = performance.now(); }, justMoved = () => performance.now() - at < READ;
    return { moves, justMoved, by: (e) => first === e.currentTarget && !justMoved() };
  }

  // The cards in the box `id` below the list. What stands above or below them moves them as
  // well when it gets another size, and so does the window, while they keep theirs.
  function cards(id) {
    const all = place();
    let stood = '';
    // However far you scrolled in it: that you did yourself.
    const stand = () => [...$(id).children].map((x) => { const { left, top, width } = x.getBoundingClientRect(); return [left, top + $(id).scrollTop, width].map(Math.round).join(); }).join(' ');
    function looks() {
      const now = stand();
      if (now !== stood) all.moves();
      stood = now;
    }
    const sizes = new ResizeObserver(looks);
    addEventListener('resize', looks);
    // There are others now.
    function drawn() {
      sizes.disconnect();
      all.moves();
      stood = stand();
      if (stood) for (const x of [$('chats'), ...$(id).parentElement.children]) sizes.observe(x);
    }
    function by(e) {
      looks();
      if (!all.by(e)) return false;
      answered = { button: e.currentTarget, at: performance.now(), x: e.clientX, y: e.clientY };
      return true;
    }
    return { drawn, by };
  }

  // Buttons in something that moves by itself, as the answers of a poll do with each message
  // that comes. One counts if it was below the pointer before that, too: else the click was
  // for something that isn't there any more, and nobody can say for which. So it does nothing.
  // Who has moved the pointer since has aimed anew, and what you scroll or close with a key
  // moves nothing by surprise.
  // `what`: the buttons, as a selector; `nameOf`: what one is called, also when it is drawn anew.
  const SEEN = 300, RESTS = 6; // as in the list, see `aimed`
  function among(what, nameOf) {
    let x = -1, y = -1, under = null; // where the pointer is, and on which of them
    let moved = [], mine = -SEEN, other = false; // what has come there by itself
    const named = (e) => { const b = e?.closest?.(what); return b ? nameOf(b) : null; };
    function looks() {
      const now = named(document.elementFromPoint(x, y)), at = performance.now();
      moved = moved.filter((m) => at - m.at < SEEN);
      if (now !== under) moved.push({ at, x, y, was: under });
      if (at - mine < SEEN) moved = [];
      under = now;
    }
    function is(e) {
      looks();
      [x, y, under] = [e.clientX, e.clientY, named(e.target)];
    }
    addEventListener('pointermove', is, { capture: true, passive: true });
    addEventListener('pointerdown', (e) => {
      is(e);
      // Whoever presses somewhere else has left the other places, and comes back to what stands
      // there by then: two quick clicks on two answers both count.
      moved = moved.filter((m) => Math.hypot(x - m.x, y - m.y) < RESTS);
      other = moved.some((m) => m.was !== under);
    }, true);
    // What can move them. Nothing says so when a click or a key closes what lay above them, or
    // when something above them is drawn anew and the chat is too short to scroll (`drawn`).
    // It looks once for all of that, when it stands where it will be seen.
    let soon = false;
    const drawn = () => { if (!soon) requestAnimationFrame(() => { soon = false; looks(); }); soon = true; };
    for (const type of ['scroll', 'load', 'resize']) addEventListener(type, looks, { capture: true, passive: true });
    for (const type of ['click', 'keyup']) addEventListener(type, drawn, true);
    for (const type of ['wheel', 'keydown']) addEventListener(type, () => { mine = performance.now(); }, { capture: true, passive: true });
    return { drawn, by: (e) => !e.detail || !other };
  }

  return { place, cards, among };
})();
