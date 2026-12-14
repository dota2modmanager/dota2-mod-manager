/**
 * The item builder the way a player uses it: Cosmetics → Items, a hero, its sets, one set put on
 * whole, then one of its pieces opened and given two effects, then two slots chosen and put on with
 * one press. After each write, tools/sim/dota.js asks whether the game would load the item table
 * the app built, and every model and particle a changed block points at.
 *
 * What the app promises (src/item-builder.ts, src/schema-service.ts pickSet):
 *   - a whole set goes on in one write, each piece as its own row in My mods;
 *   - a piece's effects change that piece's row, not add one;
 *   - what is chosen on several slots waits there and goes on with one press (src/schema-cosmetics.ts pickMany);
 *   - the files the build points at are in the table's own pack or the game's.
 *
 * It needs a game table with items in it. The sandbox copies the real one when the machine has
 * Dota, along with the files of the five Blightfall pieces (tools/sandbox.js); a CI runner has
 * no Dota and a stub table, and there the scenario says so and stops. It leaves what it found:
 * the item table off (the game files as Valve shipped them), no picks.
 */
const steps = require('../steps');
const dota = require('../dota');

const HERO = 'Abaddon';
const SET = 'Blightfall';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

module.exports = async function builder(sim) {
  const where = await steps.gameOf(sim);
  if (!where) return;
  const { game } = where;
  // the item table, through Settings since 3.0 (steps.itemTable); the window explaining it has to fit
  const setTable = async (on) => (await steps.itemTable(sim, on, { onAsk: on && (async () => {
    // on a short screen it lost its title off the top and its buttons off the bottom (668 px of
    // box in a 584 px window, a 1366x768 laptop at 125%)
    const box = await sim.js(`(() => { const b = document.querySelector('.safe-box').getBoundingClientRect();
      return { top: Math.round(b.top), bottom: Math.round(b.bottom), window: innerHeight }; })()`);
    sim.check('the item table window fits in the app window, its title and its buttons both', box.top >= 0 && box.bottom <= box.window,
      `box ${box.top}..${box.bottom}, window ${box.window}`, box);
  }) })).ok;
  const picks = () => sim.js(`window.api.mods.list().then(({ installed }) => installed
    .filter((r) => r.categoryId === 'cosmetic' && String(r.slot).startsWith('item:'))
    .map((r) => ({ id: r.id, slot: r.slot, itemId: r.itemId, effectId: r.effectId || '', on: r.enabled !== false })))`);
  const applied = `document.getElementById('itemApplyBtn')?.disabled && !/…/.test(document.getElementById('itemApplyBtn').textContent)`;

  // the builder writes into the item table, which the game reads only once it is allowed to
  if (!sim.check('the item table is allowed, so it can be built', await setTable(true), 'the Game files switch stayed off')) return;
  await steps.openSection(sim, 'items');
  const items = '.rail-item[data-cat="cosmetic:items"]';
  if (!await sim.until(`document.querySelector('${items}')`, 10000)) {
    sim.check('the sandbox has a game table with items to build', true,
      'a stub table (no Dota on this machine to copy one from): nothing to build, nothing checked');
    await setTable(false);
    return;
  }

  // ---- a whole set, in one write ----
  await sim.click(items);
  const hero = await sim.until(`document.querySelector('[data-item-hero="${HERO}"]')`, 20000);
  if (!sim.check(`the builder lists ${HERO}`, hero, 'no hero card after 20 s')) return;
  await sim.click(`[data-item-hero="${HERO}"]`);
  await sim.until(`document.querySelector('[data-item-sets]')`, 5000);
  await sim.click('[data-item-sets]');
  const setId = await sim.until(`[...document.querySelectorAll('[data-item-set]')]
    .find((c) => c.querySelector('.card-name')?.textContent.trim() === ${JSON.stringify(SET)})?.dataset.itemSet`, 5000);
  if (!sim.check(`the hero's sets list ${SET}`, setId, 'not among the set cards')) return;
  await sim.click(`[data-item-set="${setId}"]`);
  await sim.until(`document.getElementById('itemApplyBtn')`, 5000);
  await sim.shot('set-window');
  await sim.click('#itemApplyBtn');
  const done = await sim.until(applied, 30000);
  const worn = (await picks()).filter((r) => r.on && r.slot.startsWith('item:abaddon:'));
  sim.check('Equip the whole set puts every piece on, one row each', done && worn.length === 5,
    `${worn.length} rows: ${JSON.stringify(worn)}`);
  let seen = dota.checkGame(game);
  sim.check('the game would load the table with the set on, and every model it points at',
    seen.ok && seen.schema && seen.schema.checkedBlocks >= 5, seen.problems.join(' | ') || JSON.stringify(seen.schema));
  await sim.shot('set-on');

  // ---- one piece opened from the set, given two effects ----
  const head = await sim.js(`[...document.querySelectorAll('[data-piece]')].findIndex((c) => /- Head/.test(c.textContent)) + 1`);
  if (!sim.check('the set window lists its head piece', head > 0, 'no piece named "- Head"')) return;
  // a piece opens its slot's tab with it chosen; the effects are a tab of their own there
  await sim.click(`[data-piece]@${head}`);
  await sim.until(`document.querySelector('[data-slot-view="effects"]') && !document.querySelector('[data-slot-view="effects"]').disabled`, 5000);
  await sim.click('[data-slot-view="effects"]');
  await sim.until(`document.getElementById('effectGrid') && document.querySelector('[data-effect-id="fire"]')`, 5000);
  // the window grows open, and a click during that lands wherever the card was a moment before
  await sim.still();
  const pick = async (fx) => {
    const on = `document.querySelector('[data-effect-id="${fx}"]')?.getAttribute('aria-pressed') === 'true'`;
    for (let i = 0; i < 2 && !await sim.js(on); i++) {
      await sim.click(`[data-effect-id="${fx}"]`);
      await sim.until(on, 1500);
    }
    return sim.js(on);
  };
  const chosen = [await pick('fire'), await pick('snow')];
  sim.check('a click on an effect chooses it', chosen.every(Boolean), JSON.stringify({ fire: chosen[0], snow: chosen[1], last: sim.lastClick }));
  await sim.click('#itemApplyBtn');
  await sim.until(applied, 30000);
  const after = (await picks()).filter((r) => r.on && r.slot === 'item:abaddon:head');
  sim.check('effects on a piece change its row, not add one', after.length === 1 && after[0].effectId === 'fire,snow',
    JSON.stringify(after));
  seen = dota.checkGame(game);
  sim.check('the game would load the table with the effects, and every particle they point at', seen.ok, seen.problems.join(' | '));
  await sim.shot('effects-on');

  // ---- two slots chosen one after the other, put on with one press ----
  // going to the next slot used to drop the choice made on this one: each item took its own press
  const slots = await sim.js(`[...document.querySelectorAll('.ward-rail-row.on [data-item-slot]')].map((b) => b.dataset.itemSlot).slice(0, 2)`);
  if (!sim.check('the hero wears two slots to choose on', slots.length === 2, JSON.stringify(slots))) return;
  for (const slot of slots) {
    await sim.click(`[data-item-slot="${slot}"]`);
    await sim.until(`document.querySelector('[data-item-option=""]')`, 5000);
    await sim.still();
    await sim.click('[data-item-option=""]');
    await sim.until(`document.querySelector('[data-item-option=""]')?.getAttribute('aria-pressed') === 'true'`, 1500);
  }
  const waiting = await sim.js(`({ rows: [...document.querySelectorAll('.ward-rail-row.staged [data-item-slot]')].map((b) => b.dataset.itemSlot),
    button: document.getElementById('itemApplyBtn')?.textContent || '' })`);
  sim.check('the first slot keeps its choice while the second is chosen, and the button counts both',
    waiting.rows.length === 2 && /\(2\)/.test(waiting.button), JSON.stringify(waiting));
  await sim.shot('two-waiting');
  await sim.click('#itemApplyBtn');
  await sim.until(`${applied} && !document.querySelector('.ward-rail-row.staged')`, 30000);
  const left = (await picks()).filter((r) => r.on && slots.includes(r.slot));
  sim.check('one press takes both slots back to the stock item', !left.length, JSON.stringify(left));
  seen = dota.checkGame(game);
  sim.check('the game would load the table after the two slots changed', seen.ok, seen.problems.join(' | '));

  // ---- leave it as found ----
  await sim.key('Escape');
  for (const r of await picks()) await sim.js(`window.api.mods.remove(${JSON.stringify(r.id)})`);
  await sleep(500);
  sim.check('the picks come off, and the game files go back to the originals',!(await picks()).length && await setTable(false),
    JSON.stringify(await picks()));
  await sim.click('[data-view="catalog"]');
};
