// How busy the Mac is, for instant.mjs: whether something was too slow, or nobody can say.
// The same piece of work, over and over, in a window of its own beside what is measured.
// The app has no part in it, so if that takes longer than it does on a Mac at rest, it is
// the Mac.
const REST = 11; // ms it takes on an M1 Pro with nothing else to do
export const BUSY = 1.3; // so many times as long, and the Mac is busy

export async function yardstick(browser) {
  const page = await browser.newPage();
  await page.setContent('<body></body>');
  // What a window does for a picture: words in boxes, and where each of them goes.
  await page.evaluate(() => {
    const words = 'the boat leaves at nine and we still need bread for the way there maybe also some apples'.split(' ');
    const work = () => {
      const t = performance.now(), box = document.createElement('div');
      box.style.cssText = 'width: 600px; font: 14px system-ui';
      for (let i = 0; i < 900; i++) { const p = document.createElement('p'); p.textContent = Array.from({ length: 3 + (i * 7) % 22 }, (_, k) => words[(i * 5 + k * 3) % words.length]).join(' '); box.append(p); }
      document.body.append(box);
      void box.offsetHeight;
      box.style.width = '500px';
      void box.offsetHeight;
      box.remove();
      return performance.now() - t;
    };
    for (let i = 0; i < 20; i++) work(); // WebKit compiles what runs often
    window.took = [];
    setInterval(() => { took.push(work()); }, 120);
  });
  const part = (all, p) => [...all].sort((a, b) => a - b)[Math.floor(all.length * p)];

  // What `press` measures, and how much longer everything took meanwhile.
  async function beside(press) {
    await page.evaluate(() => { took.length = 0; });
    const all = await press();
    let took;
    while ((took = await page.evaluate(() => took)).length < 8) await new Promise((r) => setTimeout(r, 200));
    return { all, half: part(took, 0.5) / REST, quick: part(took, 0.25) / REST };
  }

  // Too slow on a Mac that isn't busy is too slow. On a busy one the half of them says
  // nothing, but the quickest do: now and then nothing came in between. If even a quarter of
  // them wasn't within the limit, and the Mac accounts only for a part of that, it is the app.
  // Else nobody can say, and that is never a yes.
  function verdict({ ok, at_once }, { all, half, quick }, limit) {
    if (ok) return 'ok';
    if (!at_once || half < BUSY) return 'too slow';
    return part(all.map((x) => x.ms), 0.25) > limit * Math.max(1, quick) ? 'too slow' : 'no result';
  }
  return { beside, verdict };
}
