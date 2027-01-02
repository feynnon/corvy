// How the end of a chat makes room for what comes (app/ui/glide.js), part of instant.mjs:
// the message is there in the first picture, whatever you saw sets out from where you saw
// it, nothing jumps or moves twice, and whoever scrolls has the chat in hand. Why:
// docs/research/2027-01-01-send-motion.md
export async function gliding({ page, say, start, pause }) {
  // Each time something is drawn: where a row is right before and right after. Both in
  // the same moment, so whatever differs is a jump.
  const watched = async (how) => {
    await start(how);
    await page.evaluate(() => {
      const sees = () => {
        const view = $('msgs').getBoundingClientRect(), many = {}, tops = new Map();
        for (const e of $('rows').children) {
          const text = e.matches('.msg') ? inside(e)[0].from + inside(e)[0].text : e.textContent, k = text + (many[text] = (many[text] || 0) + 1), r = e.getBoundingClientRect();
          if (r.bottom > view.top && r.top < $('chat').getBoundingClientRect().bottom) tops.set(k, r.top);
        }
        return tops;
      };
      const { from, to } = glide, times = window.times = [];
      let was;
      glide.from = (...a) => { was = sees(); return from(...a); };
      glide.to = (...a) => {
        const before = was, on = glide.isOn();
        to(...a);
        const after = sees(), m = $('msgs');
        const far = [...before].filter(([k]) => after.has(k)).map(([k, top]) => Math.abs(after.get(k) - top));
        times.push({ on, glides: glide.isOn(), kept: far.length, seen: before.size, jump: Math.round(Math.max(0, ...far)), end: fromEnd(m), long: m.scrollHeight, lies: document.querySelectorAll('.lifted .msg').length });
      };
      // So slow that something can happen meanwhile, however busy the Mac is.
      window.slowly = () => { const s = document.documentElement.style; s.setProperty('--glide', '4000ms'); s.setProperty('--glide-most', '4000ms'); };
      window.send = (text) => { pressing.write(text); const whole = pressing.shows('!c0:x', text); $('reply').form.requestSubmit(); return whole(); };
      window.scrolledUp = (by) => { const m = $('msgs'); m.scrollTop = m.scrollHeight - m.clientHeight - by; };
      window.part = (p) => { for (const a of document.getAnimations()) a.currentTime = p * a.effect.getTiming().duration; };
      // The index has what you sent.
      window.indexed = () => { for (const p of world.posts.splice(0)) world.messages.push({ id: `$of-${p.id}`, txn: p.id, from: 'me', at: new Date(p.at || Date.now()).toISOString(), ts: p.at || Date.now(), text: p.text, got: 'waiting' }); return refreshMessages(); };
      window.theirs = (n, age = 0) => { for (let i = 0; i < n; i++) { const ts = Date.now() - age; world.messages.push({ id: `$their${world.n++}`, from: 'Tom Berger', at: new Date(ts).toISOString(), ts, text: `Coming ${world.n}` }); } return refreshMessages(); };
      window.rests = () => ({ on: glide.isOn(), moves: document.getAnimations().filter((a) => a.effect.target?.closest?.('.chat')).length, lies: document.querySelectorAll('.lifted, .above').length, end: fromEnd($('msgs')) });
    });
  };
  const run = (f, arg) => page.evaluate(f, arg);
  const times = () => run(() => times.splice(0));
  const WHOLE = 'bubble, in sight, empty field, list';
  const rests = async () => { await page.waitForFunction(() => !glide.isOn()); const r = await run(() => rests()); return !r.moves && !r.lies && r.end < 1; };

  // Each way to get to the end with ↩. At the start nothing you saw has moved, and what
  // you sent is there as a whole; halfway too.
  await watched();
  const ways = {
    'one line': () => 0, 'several lines': () => 0, 'an answer': () => { quoted.set('!c0:x', { id: '$2990', from: 'Tom Berger', text: 'the boat leaves at nine' }); drawQuoted(); return 0; },
    'a little further up': () => scrolledUp(260),
  };
  const how = {};
  for (const [name, before] of Object.entries(ways)) {
    await run(before);
    await pause(60);
    await times();
    how[name] = await run((text) => {
      const long = $('msgs').scrollHeight, seen = [send(text)], sign = () => pressing.inSight([...document.querySelectorAll('#msgs .msg')].at(-1));
      for (const p of [0.25, 0.5, 0.9]) { part(p); seen.push(sign()); }
      const grown = $('msgs').scrollHeight, m = $('msgs');
      glide.land();
      return { seen, exact: m.scrollHeight === grown && grown > long };
    }, name === 'several lines' ? 'Bread\nApples\nAnd something\nfor the way there' : 'I bring the bread');
    how[name].time = (await times())[0];
    await pause(60);
  }
  const wrong = Object.entries(how).filter(([, { seen, exact, time }]) => !(seen[0] === WHOLE && seen.slice(1).every(Boolean) && exact && time?.glides && time.jump <= 1 && time.end < 1 && time.kept > 3));
  say(!wrong.length, `↩ glides from where everything was: ${Object.keys(ways).join(', ')}${wrong.length ? '. Wrong: ' + JSON.stringify(wrong) : ''}`);

  // From far up it is the last piece of the way, no higher than the chat.
  await run(() => { $('msgs').scrollTop = 0; });
  await pause(60);
  await times();
  const far = await run(() => { const seen = send('From far up'); return { seen, most: Math.max(...document.getAnimations().map((a) => Math.abs(new DOMMatrix(a.effect.getKeyframes()[0].transform).m42))) <= $('msgs').clientHeight, ms: document.getAnimations()[0]?.effect.getTiming().duration }; });
  say(far.seen === WHOLE && far.most && far.ms <= 200 && await rests(), `from far up too, in ${far.ms} ms, and then everything rests`);

  await run(() => scrolledUp(900));
  await page.locator('#toend .btn').waitFor();
  await times();
  const down = await run(() => { document.querySelector('#toend .btn').click(); return [fromEnd($('msgs')) < 1, glide.isOn(), document.querySelectorAll('.lifted').length].join(); });
  say(down === 'true,true,0', 'and so does the button that brings you to the end');

  // Three in a row, each while the one before is on its way.
  await watched();
  await run(() => slowly());
  const row = [];
  for (const t of ['One', 'Two', 'Three']) { row.push(await run((t) => send(t), t)); await pause(150); }
  const three = await times();
  say(row.every((x) => x === WHOLE) && three.length === 3 && three.every((t) => t.jump <= 1 && t.glides) && three.slice(1).every((t) => t.on), `three in a row: each is there at once, none waits, nothing jumps (${three.map((t) => t.jump)} px)`);
  // And then the index has them, one after the other, while they are on their way.
  const left = () => run(() => document.getAnimations()[0]?.effect.getComputedTiming().progress);
  const before = await left();
  await run(() => indexed());
  const echo = (await times())[0], after = await left();
  say(echo?.on && echo.glides && echo.jump <= 1 && echo.kept === echo.seen && after >= before && (await run(() => !going.get('!c0:x')?.length)), `the index has them meanwhile: the same glide goes on (${echo?.jump} px)`);
  // And then they are sent, delivered, read: a tick moves nothing, and no glide ends for it.
  const sent = await run(async () => {
    const all = [], mine = world.messages.slice(-3), widths = () => mine.map((m) => $(`m-${m.id}`).offsetWidth).join();
    for (const got of ['sent', 'delivered', 'read']) { const was = widths(); for (const m of mine) Object.assign(m, { got, ...(got === 'read' ? { readers: 2 } : {}) }); await refreshMessages(); all.push([was === widths(), $(`m-${mine[2].id}`).querySelector('.ticks').ariaLabel]); }
    return all;
  });
  const ticked = await times();
  say(ticked.length === 3 && ticked.every((t) => t.on && t.glides && t.jump <= 1 && t.kept === t.seen) && sent.join() === 'true,Sent,true,Delivered,true,Read by 2', `so it does when they are sent, delivered and read: ${sent.join()} (${ticked.map((t) => t.jump)} px)`);
  // Someone writes meanwhile.
  await run(() => theirs(1));
  const both = (await times())[0];
  say(both?.on && both.glides && both.jump <= 1 && both.kept > 3, `and so it does if someone writes in that moment (${both?.jump} px)`);
  // A message above gets taller, and while that glides in something there is drawn anew.
  await page.waitForFunction(() => !glide.isOn());
  const redrawn = await run(async () => {
    const m = world.messages.at(-3), ends = [], words = () => document.createTreeWalker(document.querySelectorAll('#msgs .msg')[70], 4).nextNode();
    m.text += '\nand\nsome\nmore\nlines';
    await refreshMessages();
    for (let i = 0; i < 10 && glide.isOn(); i++) { await new Promise((r) => setTimeout(r, 150)); const w = words(); w.data = w.data.slice(0, -1) + 'nu'[i % 2]; await new Promise(requestAnimationFrame); await new Promise(requestAnimationFrame); ends.push(fromEnd($('msgs'))); }
    return { on: glide.isOn(), most: Math.max(...ends), times: ends.length };
  });
  await times();
  say(redrawn.on && redrawn.times === 10 && redrawn.most < 1, `nor does it end, or leave the end of the chat, when something there is drawn anew: ${redrawn.times}, ${redrawn.most} px`);
  await page.mouse.move(700, 300);
  await page.mouse.wheel(0, -200);
  await page.waitForFunction(() => !glide.isOn());
  await pause(100);
  const wheel = await run(() => ({ ...rests(), lifted: document.querySelectorAll('.lifted').length }));
  say(!wheel.moves && !wheel.lifted && wheel.end > 100, `whoever scrolls has the chat in hand at once: ${Math.round(wheel.end)} px from the end`);

  const open = () => run(() => { send('And this'); const on = glide.isOn(), all = [...document.querySelectorAll('#msgs .msg')].slice(-2); all[0].click(); return on && !glide.isOn() && !rests().moves; });
  say(await open(), 'what opens with a click finds the message in its place');

  // From further up what you sent is there before the rest: the answer comes in between.
  await watched();
  await run(() => { slowly(); scrolledUp(700); });
  await pause(60);
  const ahead = await run(() => { const seen = [send('Ahead of them')]; part(0.05); redrawSent('!c0:x'); seen.push(pressing.shows('!c0:x', 'Ahead of them')()); return seen; });
  await run(() => indexed());
  ahead.push(await run(() => pressing.inSight([...document.querySelectorAll('#msgs .msg')].at(-1))));
  const passing = (await times()).slice(-2);
  const ok = ahead[0] === WHOLE && ahead[1] === WHOLE && ahead[2] && passing.every((t) => t.on && t.glides && t.jump <= 1);
  say(ok, `what you sent stays in sight while the rest passes below it${ok ? '' : ': ' + JSON.stringify([ahead, passing])}`);

  // Nothing moves a second time.
  await watched();
  await run(() => send('Once'));
  const first = await rests();
  await times();
  await run(() => indexed());
  const second = (await times())[0];
  say(first && !second.glides && second.jump === 0 && second.kept === second.seen, 'the message that takes its place moves nothing');

  // From others: from below the field, never over it. Many at once, old ones, or while
  // nobody looks: they stand there.
  const comes = async (n, age) => { await run(() => glide.land()); await times(); await run(([n, age]) => theirs(n, age), [n, age]); return (await times())[0]; };
  await run(() => slowly());
  const one = await comes(1), under = await run(() => [...document.querySelectorAll('#msgs .msg')].at(-1).getBoundingClientRect().top >= $('msgs').getBoundingClientRect().bottom - 20);
  const many = await comes(4), old = await comes(1, 3600e3);
  await run(() => Object.defineProperty(document, 'hidden', { get: () => true, configurable: true }));
  const unseen = await comes(1);
  await run(() => { delete document.hidden; });
  say(one.glides && one.jump <= 1 && !one.lies && under, 'what others write comes from below the field');
  say([many, old, unseen].every((t) => !t.glides && t.end < 1), `many at once, old ones and what comes while nobody looks stand there: ${[many, old, unseen].map((t) => t.glides)}`);

  // Somebody is typing: the dots come like a message. What you send goes above them, and they
  // stay where they are; the message they stand for takes their place.
  await watched();
  await run(() => { slowly(); typing.told({ chat_id: '!c0:x', people: [{ name: 'Tom Berger' }] }); });
  await page.locator('.typing').waitFor({ state: 'attached' });
  const typed = { come: (await times())[0] };
  const place = () => run(() => Math.round(document.querySelector('.typing').getBoundingClientRect().top));
  await run(() => glide.land());
  const stood = await place();
  typed.seen = await run(() => send('While you type'));
  typed.send = (await times())[0];
  typed.stay = (await place()) - stood;
  await run(() => { glide.land(); scrolledUp(400); });
  await pause(60);
  await times();
  typed.up = await run(() => send('And from further up'));
  typed.again = (await times())[0];
  await run(() => { glide.land(); return theirs(1); });
  typed.there = (await times())[0];
  // In the list stands that they are typing, not what you sent.
  const good = [typed.seen, typed.up].every((x) => WHOLE.startsWith(x) && x.includes('in sight, empty field')) && !typed.stay && [typed.come, typed.send, typed.again, typed.there].every((t) => t?.glides && t.jump <= 1 && t.end < 1) && !(await page.locator('.typing').count());
  say(good, `the dots of who is typing glide along, and never lie in the way of what you send${good ? '' : ': ' + JSON.stringify(typed)}`);

  // Another chat meanwhile: nothing of it stays.
  await run(() => { glide.land(); send('And over'); return openChat('!c1:x'); });
  say(await run(() => !rests().lies && !rests().moves && !glide.isOn()), 'in another chat nothing of it is left');

  // Whoever wants no motion gets none.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await watched();
  const still = await run(() => { const seen = send('Without'); return { seen, ...rests() }; });
  await page.emulateMedia({ reducedMotion: null });
  say(still.seen === WHOLE && !still.on && !still.moves, 'with reduced motion nothing moves');
}
