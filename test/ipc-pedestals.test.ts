/* The Pedestal tab's channels (src/ipc-pedestals.ts): the game's pedestals, and the pictures kept. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { registerPedestalsIpc } from '../src/ipc-pedestals.ts';
import { buildVpk, entryAt } from '../src/vpk.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

const TABLE = '"items_game"\n{\n\t"items"\n\t{\n\t\t"6996"\n\t\t{\n\t\t\t"name"\t\t"Demon Eater"\n\t\t\t"visuals"\n\t\t\t{\n\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"portrait_background_model"\n\t\t\t\t\t"asset"\t\t"models/heroes/shadow_fiend/sf_pedestal.vmdl"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n';

function stand(t: TestContext, game: string | null) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-pedestals-ipc-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const channels = registerAgainst(() => registerPedestalsIpc({
    schemaService: { vanilla: () => TABLE },
    settings: { get: (k: string) => (k === 'dotaGamePath' ? game : undefined) },
  } as never), { app: { getPath: () => dir } });
  return (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args);
}

test("the game's pedestals are listed, and without a game the answer says why", async (t) => {
  const game = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-pedestals-game-'));
  t.after(() => fs.rmSync(game, { recursive: true, force: true }));
  fs.mkdirSync(path.join(game, 'dota'));
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('models/heroes/pedestal/pedestal_1.vmdl_c', Buffer.from('m'))]));
  const got = await stand(t, game)('cosmetics:pedestals') as { options: { model: string }[] };
  assert.deepEqual(got.options.map((o) => o.model), ['models/heroes/shadow_fiend/sf_pedestal.vmdl', 'models/heroes/pedestal/pedestal_1.vmdl']);
  assert.ok('error' in (await stand(t, null)('cosmetics:pedestals') as object));
  assert.ok('error' in (await stand(t, path.join(game, 'gone'))('cosmetics:pedestals') as object));
});

test('a picture kept comes back as a data URI, and what is no picture is refused', async (t) => {
  const call = stand(t, null);
  const model = 'models/heroes/pedestal/pedestal_1.vmdl';
  assert.equal(await call('preview3d:pedestalPicture', model), null);
  const webp = new Uint8Array(Buffer.from('RIFF\x10\0\0\0WEBPVP8 data', 'latin1'));
  assert.deepEqual(await call('preview3d:keepPedestalPicture', model, webp), { ok: true });
  assert.equal(await call('preview3d:pedestalPicture', model), `data:image/webp;base64,${Buffer.from(webp).toString('base64')}`);
  assert.ok('error' in (await call('preview3d:keepPedestalPicture', model, new Uint8Array(4)) as object));
});
