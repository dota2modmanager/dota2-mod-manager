/* The author's channels (src/ipc-creator.ts): publishing a mod from My mods starts a draft around
 * its VPK, only when the mod is the user's own work; the upload terms are recorded once accepted. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { registerCreatorIpc } from '../src/ipc-creator.ts';
import { VPK_SIGNATURE } from '../src/vpk-read.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

const VPK = Buffer.alloc(12);
VPK.writeUInt32LE(VPK_SIGNATURE, 0);

function stand(t: TestContext, records: Record<string, unknown>[], dialog: Record<string, unknown> = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-ipc-creator-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const merged: unknown[] = [];
  const channels = registerAgainst(() => registerCreatorIpc({
    win: () => null,
    library: { find: (id: string) => records.find((r) => r.id === id) ?? null },
    installer: { analyzeRecord: (r: { fp?: string }) => ({ fp: r.fp ?? 'mine' }), mergeToSingleVpk: (r: unknown) => { merged.push(r); return VPK; } },
    fingerprints: { match: (fp: string) => (fp === 'catalog-fp' ? [{ name: 'Pudge Red' }] : null) },
    social: { signedIn: () => false }, settings: { get: () => null }, diag: () => {},
  } as never), { app: { getPath: () => dir }, dialog });
  const call = (channel: string, ...args: unknown[]) => channels.get(channel)!({}, ...args);
  return { call, merged, dir };
}

test('a mod of the user’s own starts a draft around its VPK, without a shelf for its category', async (t) => {
  const s = stand(t, [{ id: 'a', name: 'My Glow', categoryId: 'imported', files: [] }, { id: 'b', name: 'Pudge Sounds', categoryId: 'hero-sounds', files: [], generated: { sounds: 'pudge', edits: [{}, {}, {}] } }]);
  const a = await s.call('creator:fromRecord', 'a');
  assert.equal(a.ok, true);
  assert.equal(a.draft.name, 'My Glow');
  assert.equal(a.draft.category, '', '"imported" is this app’s shelf, not a catalog category');
  assert.ok(a.draft.styles[0].vpk, 'the VPK is in style one');
  assert.ok(!a.draft.missing.includes('VPK'));
  assert.equal((await s.call('creator:fromRecord', 'b')).draft.category, 'hero-sounds');
  assert.equal(s.merged.length, 2);
});

test('a catalog mod, a thin one or a missing one is refused in words', async (t) => {
  const s = stand(t, [
    { id: 'c', name: 'Pudge Red', categoryId: 'imported', files: [], fp: 'catalog-fp' },
    { id: 'h', name: 'HUD', categoryId: 'huds', files: [], generated: { hud: 90 } },
  ]);
  assert.match((await s.call('creator:fromRecord', 'c')).error, /не ты|not yours|author/i);
  assert.match((await s.call('creator:fromRecord', 'h')).error, /мало своей работы|own work/i);
  assert.ok((await s.call('creator:fromRecord', 'gone')).error);
  assert.equal(s.merged.length, 0, 'nothing is packed for a refusal');
});

test('the terms are asked once and then listed as accepted', async (t) => {
  const s = stand(t, []);
  assert.equal((await s.call('creator:list')).consent.accepted, false);
  assert.equal((await s.call('creator:accept')).consent.accepted, true);
  const listed = await s.call('creator:list');
  assert.equal(listed.consent.accepted, true);
  assert.deepEqual(listed.drafts, []);
  assert.equal(listed.uploader, false, 'this build does not send yet');
});

test('sending is refused before the terms, and in a build that carries no token', async (t) => {
  const s = stand(t, [{ id: 'a', name: 'My Glow', categoryId: 'imported', files: [] }]);
  const { draft } = await s.call('creator:fromRecord', 'a');
  assert.match((await s.call('creator:upload', draft.id)).error, /условия|terms/i);
  await s.call('creator:accept');
  assert.match((await s.call('creator:upload', draft.id)).error, /токен|token/i);
});

test('with no token and nobody signed in, the history is empty and asks nobody', async (t) => {
  const s = stand(t, []);
  assert.deepEqual(await s.call('creator:history'), { ok: true, items: [] });
});

test('a draft is saved, given a picture the form shows, and removed; a closed dialog changes nothing', async (t) => {
  const pick: { open: string | null; save: string | null } = { open: null, save: null };
  const s = stand(t, [], {
    showOpenDialog: async () => (pick.open ? { canceled: false, filePaths: [pick.open] } : { canceled: true, filePaths: [] }),
    showSaveDialog: async () => (pick.save ? { canceled: false, filePath: pick.save } : { canceled: true }),
  });
  const saved = await s.call('creator:save', null, { name: 'My Glow' });
  assert.equal(saved.ok, true);
  const id = saved.draft.id;
  assert.equal((await s.call('creator:attach', id, 0, 'picture')).cancelled, true);
  // the smallest PNG there is: the form shows it inline
  pick.open = path.join(s.dir, 'shot.png');
  fs.writeFileSync(pick.open, Buffer.from('89504e470d0a1a0a0000000d4948445200000001000000010806000000', 'hex'));
  const attached = await s.call('creator:attach', id, 0, 'picture');
  assert.match(attached.draft.pictures[0], /^data:image\/png;base64,/);
  assert.ok(attached.draft.missing.length, 'a draft with no VPK still says what it lacks');
  assert.equal((await s.call('creator:export', id)).ok, undefined, 'an unfinished draft is not packed');
  assert.deepEqual((await s.call('creator:list')).drafts.map((d: { id: string }) => d.id), [id]);
  assert.deepEqual(await s.call('creator:remove', id), { ok: true });
  assert.deepEqual((await s.call('creator:list')).drafts, []);
});
