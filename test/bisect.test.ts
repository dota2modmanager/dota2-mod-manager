/* The hunt for the mod that closes Dota after Play: the machine (src/bisect.ts) and the service
 * that keeps it in settings and switches the mods (src/bisect-service.ts), ported with main's
 * tests from game_watch.rs and owner_bisect.rs. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { bisectFromJson, bisectOutcome, startBisect } from '../src/bisect.ts';
import { createBisect, BISECT_EVENT } from '../src/bisect-service.ts';
import { watchGame } from '../src/game-launch.ts';

const ids = (n: number) => Array.from({ length: n }, (_, i) => `m${i + 1}`);

test('a hunt needs two mods, and its first step switches the second half off', () => {
  assert.equal(startBisect([]), null);
  assert.equal(startBisect(ids(1)), null);
  const r = startBisect(ids(5))!;
  assert.deepEqual(r.state.on, ['m1', 'm2', 'm3']);
  assert.deepEqual(r.step, { on: [], off: ['m4', 'm5'] });
});

test('each verdict narrows the pool, and one mod left is the culprit with the rest back on', () => {
  let { state } = startBisect(ids(5))!;
  let next = bisectOutcome(state, true);
  assert.deepEqual(next.state!.pool, ['m1', 'm2', 'm3']);
  assert.deepEqual(next.step, { on: ['m1', 'm2'], off: ['m3', 'm4', 'm5'] });
  state = next.state!;
  next = bisectOutcome(state, false);
  assert.equal(next.state!.found, 'm3');
  assert.deepEqual(next.step, { on: ['m1', 'm2', 'm4', 'm5'], off: ['m3'] });
  assert.deepEqual(bisectOutcome(next.state!, true).step, { on: [], off: [] }, 'a hunt over switches nothing');
  // nothing left to blame: give up and hand back what it started with
  const two = startBisect(ids(2))!.state;
  const lost = bisectOutcome({ ...two, on: ['m1', 'm2'] }, false);
  assert.equal(lost.state, null);
  assert.deepEqual(lost.step, { on: ['m1', 'm2'], off: [] });
});

test('the shape kept in settings round-trips, and anything else is no hunt', () => {
  const { state } = startBisect(ids(5))!;
  assert.deepEqual(bisectFromJson(JSON.parse(JSON.stringify(state))), state);
  const found = bisectOutcome(bisectOutcome(state, true).state!, false).state!;
  assert.deepEqual(bisectFromJson(found), found);
  for (const bad of [null, 'x', {}, { ...state, step: 0 }, { ...state, pool: ['m1'] }, { ...state, found: 'm1' }, { ...state, on: 'm1' }]) assert.equal(bisectFromJson(bad), null);
});

/** A service over `n` mods, all on. */
function stand(n: number, stop: object | null = null) {
  const recs = ids(n).map((id, i) => ({ id, name: `Mod ${i + 1}`, enabled: true, files: [] }));
  const store: Record<string, unknown> = {};
  const events: unknown[] = [];
  let steps = 0;
  const b = createBisect({
    settings: { get: (k: string) => store[k], set: (k: string, v: unknown) => { store[k] = v; } } as never,
    library: { list: () => recs as never, find: (id) => (recs.find((r) => r.id === id) ?? null) as never },
    switchMany: async (list, on) => { for (const r of recs) if (list.includes(r.id)) r.enabled = on; return { errors: [] }; },
    blocked: () => stop,
    send: (ch, v) => { assert.equal(ch, BISECT_EVENT); events.push(v); },
    diag: () => {},
    afterStep: () => { steps++; },
  });
  return { b, enabled: () => recs.map((r) => r.enabled), events, store, steps: () => steps };
}

test('the hunt halves the mods and each verdict narrows them', async () => {
  const f = stand(5);
  const r = await f.b.start() as { state: object };
  assert.deepEqual(r.state, { step: 1, on: 3, pool: 5, total: 5, found: null });
  assert.deepEqual(f.enabled(), [true, true, true, false, false], 'the second half is off');
  await f.b.outcome(true);
  assert.deepEqual(f.events.at(-1), { step: 2, on: 2, pool: 3, total: 5, found: null });
  assert.deepEqual(f.enabled(), [true, true, false, false, false]);
  await f.b.outcome(false);
  assert.deepEqual((f.events.at(-1) as { found: object }).found, { id: 'm3', name: 'Mod 3' });
  assert.deepEqual(f.enabled(), [true, true, false, true, true], 'the culprit is off, the rest are back on');
  await f.b.outcome(true);
  assert.deepEqual(f.enabled(), [true, true, false, true, true], 'a hunt over is cleared only by the buttons');
  // with a culprit found, "restore" only clears the state: the culprit stays off
  assert.deepEqual(await f.b.restore(), { ok: true, state: null });
  assert.deepEqual(f.enabled(), [true, true, false, true, true]);
  assert.equal(f.store.bisect, null);
  assert.equal(f.events.at(-1), null);
  assert.equal(f.steps(), 3, "the background's fit follows each step that switched");
});

test('restore mid-hunt turns everything back on', async () => {
  const f = stand(4);
  assert.equal(f.b.state(), null);
  await f.b.start();
  assert.deepEqual(f.enabled(), [true, true, false, false]);
  assert.deepEqual(await f.b.restore(), { ok: true, state: null, errors: [] });
  assert.deepEqual(f.enabled(), [true, true, true, true]);
  assert.equal(f.b.state(), null);
  assert.deepEqual(await f.b.restore(), { ok: true, state: null }, 'no hunt, nothing to do');
});

test('a hunt needs two mods, does not start twice, and waits while Dota holds the files', async () => {
  const one = stand(1);
  assert.ok('error' in await one.b.start());
  assert.deepEqual(one.enabled(), [true]);
  const f = stand(3);
  await f.b.start();
  assert.ok('error' in await f.b.start(), 'a second hunt does not start over the first');
  assert.equal(f.b.state()!.total, 3);
  const stop = { error: 'Dota is running' };
  const held = stand(3, stop);
  assert.deepEqual(await held.b.start(), stop);
  held.store.bisect = startBisect(ids(3))!.state;
  assert.deepEqual(await held.b.restore(), stop);
});

test('no hunt in flight means a verdict does nothing', async () => {
  const f = stand(3);
  await f.b.outcome(true);
  await f.b.outcome(false);
  assert.deepEqual(f.enabled(), [true, true, true]);
  assert.deepEqual(f.events, []);
});

test("the game watch's verdict: a quick exit after Play blames, a run of a minute or more clears", async () => {
  const store: Record<string, unknown> = {};
  const verdicts: boolean[] = [];
  let open = false;
  let clock = 1_000_000;
  const realNow = Date.now;
  Date.now = () => clock;
  try {
    const { gameWatch, launched } = watchGame({
      settings: { get: (k: string) => store[k], set: (k: string, v: unknown) => { store[k] = v; } } as never,
      library: { list: () => [] }, diag: () => {}, send: () => {}, isRunning: async () => open, onVerdict: (c) => verdicts.push(c),
    });
    const tick = async () => { await gameWatch.check(); };
    launched();
    open = true; await tick();
    clock += 10_000; open = false; await tick();
    clock += 1_000; open = true; await tick();
    clock += 120_000; open = false; await tick();
    assert.deepEqual(verdicts, [true, false]);
  } finally {
    Date.now = realNow;
  }
});
