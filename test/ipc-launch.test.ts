/* Play (src/ipc-launch.ts): the game put right and started through Steam, unless match mode is in the
 * middle of closing, building and starting Dota itself, when Play waits and says why. */
import test from 'node:test';
import assert from 'node:assert/strict';
import Module from 'node:module';

import { registerLaunchIpc } from '../src/ipc-launch.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

type Loader = { _load: (this: unknown, request: string, ...rest: unknown[]) => unknown };

/** Electron's shell stood in for while `fn` runs, awaits included: Play opens Steam's link after a wait. */
async function withShell<T>(opened: string[], fn: () => Promise<T>): Promise<T> {
  const loader = Module as unknown as Loader;
  const load = loader._load;
  loader._load = function stubbed(request, ...rest) {
    return request === 'electron' ? { shell: { openExternal: async (url: string) => { opened.push(url); } } } : load.call(this, request, ...rest);
  };
  try { return await fn(); } finally { loader._load = load; }
}

function play(restarting: { error: string } | null) {
  const steps: string[] = [];
  const channels = registerAgainst(() => registerLaunchIpc({
    schemaService: { settled: async () => { steps.push('settled'); }, heal: () => { steps.push('heal'); } } as never,
    settings: { get: () => null } as never,
    gameLaunched: () => { steps.push('launched'); },
    matchMode: { restarting: () => restarting } as never,
  }));
  return { steps, launch: channels.get('game:launch')! };
}

test('Play puts the game right, tells the crash watch and opens Steam’s own link', async () => {
  const { steps, launch } = play(null);
  const opened: string[] = [];
  const answer = await withShell(opened, () => launch({})) as { ok: boolean };
  assert.equal(answer.ok, true);
  assert.deepEqual(steps, ['settled', 'heal', 'launched']);
  assert.deepEqual(opened, ['steam://rungameid/570']);
});

test('Play waits while match mode restarts Dota, and says why', async () => {
  const { steps, launch } = play({ error: 'Dota is restarting' });
  const opened: string[] = [];
  const answer = await withShell(opened, async () => launch({}));
  assert.deepEqual(answer, { error: 'Dota is restarting' });
  assert.deepEqual(steps, []);
  assert.deepEqual(opened, []);
});
