/* The channels that put several of a hero's picks on in one write (src/ipc-looks.ts): a saved look,
 * and what the builder's hero window chose on several slots. What goes on and what comes off is
 * src/schema-cosmetics.ts's, tested in test/item-builder.test.ts; here it is a stand-in that records
 * what it was asked, and the channels refuse while cosmetics are switched off, build once in the
 * background, and answer a failure with its reason. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { registerLooksIpc } from '../src/ipc-looks.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

function stand(fail = false) {
  const asked: string[] = [];
  let off = false;
  const worn = (what: string) => (hero: string, picks: unknown[], opts: { write: boolean }) => {
    if (fail) throw new Error(`no ${what}`);
    asked.push(`${what} ${hero} ${picks.length} write=${opts.write}`);
    return { applied: picks.length, picks: picks.length };
  };
  const ctx = {
    blocked: (feature: string) => (off && feature === 'cosmetics' ? { error: 'cosmetics is off today', blocked: true } : null),
    schemaService: {
      wearLook: worn('look'),
      pickMany: worn('slots'),
      refreshInBackground: async () => { asked.push('build'); },
    },
  };
  const channels = registerAgainst(() => registerLooksIpc(ctx as never));
  return { call: (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args), asked, switchOff: () => { off = true; } };
}

test("the hero window's slots and a saved look go on with one build, and neither while cosmetics are switched off", async () => {
  const s = stand();
  const picks = [{ slot: 'item:axe:head', itemId: '7365' }, { slot: 'item:axe:weapon', itemId: '' }];
  assert.deepEqual(await s.call('cosmetics:pickMany', 'item:axe:', picks), { ok: true, applied: 2, picks: 2 });
  assert.deepEqual(await s.call('cosmetics:wearLook', 'item:axe:', picks.slice(0, 1)), { ok: true, applied: 1, picks: 1 });
  assert.deepEqual(s.asked, ['slots item:axe: 2 write=false', 'build', 'look item:axe: 1 write=false', 'build'],
    'the service changes the picks without writing, and the channel builds once in the background');
  s.switchOff();
  assert.equal((await s.call('cosmetics:pickMany', 'item:axe:', picks)).blocked, true);
  assert.equal((await s.call('cosmetics:wearLook', 'item:axe:', picks)).blocked, true);
  assert.equal(s.asked.length, 4, 'nothing asked of the service once switched off');
});

test('a failure comes back as its reason, not a thrown error the window would leave on "Equipping…"', async () => {
  const s = stand(true);
  assert.deepEqual(await s.call('cosmetics:pickMany', 'item:axe:', []), { error: 'no slots' });
  assert.deepEqual(await s.call('cosmetics:wearLook', 'item:axe:', []), { error: 'no look' });
});
