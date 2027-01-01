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

  return { place, cards };
})();
