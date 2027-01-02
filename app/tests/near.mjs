// What stands far above or below what you see is no layer of its own and has no buttons
// beside it (drawNear in app.js). Nobody may see that: it runs along with ui-smoke.mjs and
// compares each message of every chat that is drawn there, near and far.
export async function nearAndFar(page) {
  const wrong = new Set(), kinds = new Set();
  await page.exposeFunction('comparedNear', (bad, looked) => { bad.forEach((x) => wrong.add(x)); looked.forEach((x) => kinds.add(x)); });
  await page.addInitScript(() => addEventListener('load', () => {
    const draws = drawNear;
    let soon;
    drawNear = () => { draws(); clearTimeout(soon); soon = setTimeout(compare, 90); };
    const parts = (row) => [row, ...row.querySelectorAll('*')].filter((e) => !e.closest('.answer, .react, .pass, .etc'));
    const places = (all) => all.map((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
    const differ = (a, b) => a.findIndex((r, i) => r.some((x, k) => Math.abs(x - b[i][k]) > 0.05));
    const called = (e) => `${e.localName}.${e.classList}`;
    // A line that the styles draw into a part has no box to ask for. It hangs on the next
    // part around it that is placed, or pressed (smaller for a moment): if none in its
    // message is, on the whole chat.
    const lines = (e) => ['::before', '::after'].filter((x) => { const s = getComputedStyle(e, x); return s.position === 'absolute' && s.content !== 'none'; });
    const holds = (e) => { const s = getComputedStyle(e); return s.position !== 'static' || s.scale !== 'none'; };
    const placed = (e, row) => { while (!holds(e)) { if (e === row) return false; e = e.parentNode; } return true; };
    function compare() {
      if (!document.getElementById('rows') || glide.isOn()) return;
      const bad = [], looked = [];
      for (const row of document.querySelectorAll('#rows > .msg')) {
        if (row.getAnimations({ subtree: true }).length) continue; // pressed just now
        const all = parts(row), is = row.classList.contains('near'), face = row.querySelector(':scope > .avatar');
        row.classList.add('near');
        const near = places(all);
        row.classList.remove('near');
        const far = places(all);
        for (const e of all) for (const x of lines(e)) if (!placed(e, row)) bad.push(`${called(row)} ${called(e)}${x} is drawn around the chat from afar`);
        if ([...row.querySelectorAll(':scope > :is(.answer, .react, .pass, .etc)')].some((e) => e.checkVisibility())) bad.push(`${called(row)} has a button beside it from afar`);
        row.classList.toggle('near', is);
        const at = differ(near, far);
        if (at >= 0) bad.push(`${called(row)} ${called(all[at])}: ${near[at]} and ${far[at]}`);
        looked.push(...all.map(called));
        // The faces in a poll or on a map have nothing of the one beside a message.
        for (const e of row.querySelectorAll(':not(.msg) > .avatar')) { const s = getComputedStyle(e); if (s.float !== 'none' || s.marginTop !== '0px') bad.push(`${called(row)} ${called(e.parentNode)}: its face is moved`); }
        // The face hangs beside the bubble and takes no room in it.
        if (!face?.checkVisibility()) continue;
        const [m, f] = [row, face].map((e) => e.getBoundingClientRect());
        if (Math.abs(f.x - m.x + 42) > 0.05 || Math.abs(f.y - m.y) > 0.05 || f.width !== 30 || f.height !== 30) bad.push(`the face at ${f.x - m.x},${f.y - m.y}`);
        const rest = all.filter((e) => !face.contains(e)), before = places(rest);
        face.style.display = 'none';
        const gone = differ(before, places(rest));
        face.style.display = '';
        if (gone >= 0) bad.push(`the face moves ${called(rest[gone])}`);
      }
      comparedNear(bad, looked);
    }
  }));
  return () => ({ wrong: [...wrong], kinds: kinds.size });
}
