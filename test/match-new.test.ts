/* The "New" tag beside "Plan to play as" and the dot on the match mode pill (renderer/shell/match-new.ts):
 * new until the player has opened the dialog, kept per machine, told to whoever draws it, and harmless
 * where the window has no storage. */
import test from 'node:test';
import assert from 'node:assert/strict';

const g = globalThis as unknown as Record<string, unknown>;
const store = new Map<string, string>();
g.localStorage = {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
};
// the window's document, as far as the module uses it: one event, listened to and told
const listeners = new Set<() => void>();
let told = 0;
g.CustomEvent = class { type: string; constructor(type: string) { this.type = type; } };
g.document = {
  addEventListener: (_: string, f: () => void) => { listeners.add(f); },
  removeEventListener: (_: string, f: () => void) => { listeners.delete(f); },
  dispatchEvent: () => { told += 1; for (const f of [...listeners]) f(); return true; },
};

const { planIsNew, markPlanSeen, onPlanSeen } = await import('../renderer/shell/match-new.ts');

test('the section is new until it has been seen, and stays seen', () => {
  store.clear();
  assert.equal(planIsNew(), true);
  markPlanSeen();
  assert.equal(planIsNew(), false);
  markPlanSeen();
  assert.equal(planIsNew(), false, 'seen twice is still seen');
});

test('it is remembered in the window\'s storage, under its own key', () => {
  store.clear();
  markPlanSeen();
  assert.deepEqual([...store.keys()], ['matchPlanSeen']);
});

test('whoever draws the tag or the dot is told once, when it was seen, and not after', () => {
  store.clear();
  told = 0;
  let calls = 0;
  const stop = onPlanSeen(() => { calls += 1; });
  markPlanSeen();
  markPlanSeen();
  assert.equal(calls, 1, 'told when it turned seen, not again');
  assert.equal(told, 1);
  stop();
  store.clear();
  markPlanSeen();
  assert.equal(calls, 1, 'one that stopped listening is not told');
  assert.equal(listeners.size, 0);
});

test('without usable storage the section stays new and nothing throws', () => {
  const had = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { get() { throw new Error('denied'); }, configurable: true });
  try {
    assert.equal(planIsNew(), true);
    assert.doesNotThrow(() => markPlanSeen());
    assert.equal(planIsNew(), true);
  } finally {
    if (had) Object.defineProperty(globalThis, 'localStorage', had);
  }
});

test('where there is no document nothing throws either', () => {
  const had = Object.getOwnPropertyDescriptor(globalThis, 'document');
  delete g.document;
  try {
    store.clear();
    const stop = onPlanSeen(() => {});
    assert.doesNotThrow(() => markPlanSeen());
    assert.doesNotThrow(() => stop());
  } finally {
    if (had) Object.defineProperty(globalThis, 'document', had);
  }
});
