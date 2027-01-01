// The part of ui-smoke.mjs about the pointer: whatever can be clicked has the hand and
// shows that it is meant when the pointer is over it. It looks at every view the other
// tests take a picture of, so a new button is looked at as soon as it is on one.

// What has a pointer of its own. A picture is made larger, and only the triangle on a
// video looks like a button; beside a picture a click closes it, but nothing says so.
const OWN = [
  ['.enlarge:has(.film), .tile:has(.film)', 'default'],
  ['.enlarge, .album .tile, .look, .room img', 'zoom-in'],
  ['.room.near img', 'zoom-out'],
  ['.room, dialog', 'auto'],
];

/** Before the page is loaded: it remembers what listens for a click. */
export const remember = () => {
  const add = EventTarget.prototype.addEventListener;
  window.listens = new WeakSet();
  EventTarget.prototype.addEventListener = function (type, ...rest) {
    if (type === 'click' && this instanceof Element) window.listens.add(this);
    return add.call(this, type, ...rest);
  };
};

function look([own, known]) {
  // The rules for what is under the pointer, for `data-under` instead: nothing has to be
  // moved over anything, and no menu closes for it.
  if (!document.getElementById('under')) {
    const rules = [...document.styleSheets].flatMap((s) => [...s.cssRules]).filter((r) => r.selectorText?.includes(':hover')).map((r) => r.cssText.replaceAll(':hover', '[data-under]'));
    document.head.append(Object.assign(document.createElement('style'), { id: 'under', textContent: `${rules.join('\n')}\n[data-under], [data-under] * { transition: none !important; }` }));
  }
  const CLICKS = 'button, a[href], a[role=link], summary, select, input:is([type=range], [type=checkbox], [type=radio], [type=button], [type=submit]), [role=button], [role=menuitem], [role=switch], [role=tab], mark[tabindex]';
  const name = (e) => `${e.localName}${/^[a-z-]+$/i.test(e.id) ? '#' + e.id : ''}${[...e.classList].map((c) => '.' + c).join('')}`;
  const looks = (e) => ['', '::after'].map((part) => { const s = getComputedStyle(e, part); return [s.content, s.backgroundColor, s.color, s.opacity, s.textDecorationLine, s.borderColor, s.boxShadow, s.filter, s.stroke].join(); }).join();
  const wrong = [], kinds = [], dull = [];
  for (const e of document.querySelectorAll('*')) {
    if (!(e.matches(CLICKS) || listens.has(e)) || !e.checkVisibility({ visibilityProperty: true }) || e.closest('[inert]')) continue;
    const off = e.disabled || e.ariaDisabled === 'true';
    const wants = off ? 'default' : own.find(([which]) => e.matches(which))?.[1] || 'pointer', has = getComputedStyle(e).cursor;
    const kind = `${name(e.parentElement).split('.', 2).join('.')} > ${name(e)}`;
    if (has !== wants && !(off && has === 'auto')) wrong.push(`${kind}: ${has} instead of ${wants}`);
    if (known.includes(kind) || kinds.includes(kind)) continue;
    // What is chosen or open looks like that already.
    if (off || wants !== 'pointer' || e.matches('[aria-pressed=true], [aria-expanded=true], [aria-current=true], [aria-checked=true]')) continue;
    // What is under the pointer already is looked at in another view, and so is a menu the keyboard is in.
    if (e.matches(':hover, .menu :focus, .menu[data-keys] *')) continue;
    kinds.push(kind);
    // A slider lies over what it moves, a map's ground over the map.
    const near = [e, e.parentElement, ...(e.matches('input') ? e.parentElement : e).querySelectorAll('*')], over = [];
    for (let up = e; up; up = up.parentElement) over.push(up);
    const before = near.map(looks);
    over.forEach((x) => x.setAttribute('data-under', ''));
    if (near.map(looks).every((x, i) => x === before[i])) dull.push(kind);
    over.forEach((x) => x.removeAttribute('data-under'));
  }
  return { wrong, kinds, dull };
}

/** Looks at the page before each picture of it. What it found: `found()`. */
export function pointing(page) {
  const wrong = new Set(), kinds = new Set(), dull = new Set(), shoot = page.screenshot.bind(page);
  page.screenshot = async (...how) => {
    const now = await page.evaluate(look, [OWN, [...kinds]]);
    now.wrong.forEach((x) => wrong.add(x));
    now.kinds.forEach((x) => kinds.add(x));
    now.dull.forEach((x) => dull.add(x));
    return shoot(...how);
  };
  return () => ({ wrong: [...wrong], kinds: [...kinds], dull: [...dull] });
}
