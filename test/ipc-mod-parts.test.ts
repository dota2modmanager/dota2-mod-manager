/* The Library's "Items in the pack" channels (src/ipc-mod-parts.ts): a mod nobody has, a game not
 * set, Dota open, and a pack read and written through them. The parts themselves are
 * test/mod-parts.test.ts. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { registerModPartsIpc } from '../src/ipc-mod-parts.ts';
import { buildVpk, entryAt } from '../src/vpk.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

const TABLE = '"items_game"\n{\n\t"items"\n\t{\n\t}\n}\n';

function stand(t: TestContext, { game = null as string | null, stop = null as object | null } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-parts-ipc-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const lang = path.join(dir, 'lang');
  fs.mkdirSync(lang);
  fs.writeFileSync(path.join(lang, 'pak05_dir.vpk'), buildVpk([entryAt('models/heroes/zeus/zeus_head.vmdl_c', Buffer.from('m'))]));
  const recs = [{ id: 'm1', name: 'Storm', files: [{ root: 'lang', relPath: 'pak05_dir.vpk' }] }];
  const channels = registerAgainst(() => registerModPartsIpc({
    blocked: () => stop,
    installer: { langFolder: () => lang, getGamePath: () => game, log: () => {} },
    library: { find: (id: string) => recs.find((r) => r.id === id) ?? null, list: () => recs, update: (id: string, f: object) => Object.assign(recs.find((r) => r.id === id)!, f) },
    schemaService: { vanilla: () => TABLE },
  } as never), { app: { getPath: () => dir } });
  return (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args) as Promise<Record<string, unknown>>;
}

test('a mod nobody has, and a game that is not set, come back as the reason', async (t) => {
  const call = stand(t);
  assert.ok('error' in await call('mods:parts', 'nope'));
  assert.ok('error' in await call('mods:setParts', 'nope', []));
  assert.match(String((await call('mods:parts', 'm1')).error), /Dota 2/);
  assert.match(String((await call('mods:setParts', 'm1', [])).error), /Dota 2/);
});

test('with Dota open nothing is written, and the answer says why', async (t) => {
  const stop = { error: 'Dota is running' };
  assert.deepEqual(await stand(t, { stop })('mods:setParts', 'm1', []), stop);
});

test("a pack with no item of the game's has no parts, and is written back as it was", async (t) => {
  const game = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-parts-game-'));
  t.after(() => fs.rmSync(game, { recursive: true, force: true }));
  fs.mkdirSync(path.join(game, 'dota'));
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('models/heroes/zeus/zeus.vmdl_c', Buffer.from('b'))]));
  const call = stand(t, { game });
  assert.deepEqual(await call('mods:parts', 'm1'), { ok: true, parts: [] });
  assert.deepEqual(await call('mods:setParts', 'm1', ['item:1']), { ok: true, parts: [] });
});
