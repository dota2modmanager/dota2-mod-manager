/* The item hub's "Dress all" channels and the effects a hero's slots offer (src/ipc-dress.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerDressIpc } from '../src/ipc-dress.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

function stand({ stop = null as object | null, text = 'table' } = {}) {
  let built = 0, refreshed = 0;
  const recs: Record<string, unknown>[] = [{ id: 'a', categoryId: 'cosmetic', slot: 'item:axe:head', enabled: true, dressedAll: 'new' }];
  const schemaService = {
    vanilla: () => text,
    refreshInBackground: async () => { refreshed++; },
    cosmeticSlotsSteps: function* () { built++; return { slots: [{ slot: 'item:axe:head', effects: [{ id: 'e1' }] }, { slot: 'courier' }], sets: [] }; },
    pickSet: () => null, pickCosmetic: () => null,
  };
  const library = { list: () => recs, update: () => null, removeRecord: (id: string) => recs.splice(recs.findIndex((r) => r.id === id), 1), setEnabled: () => null, save: () => {} };
  const channels = registerAgainst(() => registerDressIpc({ blocked: () => stop, library, schemaService } as never));
  const call = (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args) as Promise<Record<string, unknown>>;
  return { call, built: () => built, refreshed: () => refreshed, recs };
}

test("a slot's effects are read with the slots once per table, and only the slots asked for come back", async () => {
  const f = stand();
  assert.deepEqual(await f.call('cosmetics:effects', ['item:axe:head', 'courier', 'nope']), { 'item:axe:head': [{ id: 'e1' }] });
  assert.deepEqual(await f.call('cosmetics:effects', ['item:axe:head']), { 'item:axe:head': [{ id: 'e1' }] });
  assert.equal(f.built(), 1);
});

test('undressing takes the marked rows off and builds once; with Dota open nothing changes', async () => {
  const f = stand();
  assert.deepEqual(await f.call('cosmetics:undressAll'), { ok: true, heroes: 1 });
  assert.equal(f.recs.length, 0);
  assert.equal(f.refreshed(), 1);
  assert.deepEqual(await f.call('cosmetics:undressAll'), { ok: true, heroes: 0 });
  assert.equal(f.refreshed(), 1, 'nothing taken off, nothing built');
  const stop = { error: 'Dota is running' };
  const held = stand({ stop });
  assert.deepEqual(await held.call('cosmetics:dressAll', true), stop);
  assert.deepEqual(await held.call('cosmetics:undressAll'), stop);
  assert.equal(held.recs.length, 1);
});

test('a table that cannot be read comes back as the reason', async () => {
  const f = stand({ text: 'not a table' });
  assert.ok('error' in await f.call('cosmetics:dressAll', false));
});
