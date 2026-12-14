/* A pak copied in by hand as pakNN.vpk is named as the game reads it (src/dir-names.ts), in a
 * language folder in a temp directory: only a real VPK, only where the name is free. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk } from '../src/vpk.ts';
import { entry } from './helpers/vpk-entry.ts';
import { fixDirNames } from '../src/dir-names.ts';

test('a pak copied in without its _dir is named as the game reads it', (t) => {
  const lang = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-dir-names-'));
  t.after(() => fs.rmSync(lang, { recursive: true, force: true }));
  const vpk = buildVpk([entry('materials/a.vmat_c', 'x')]);
  fs.writeFileSync(path.join(lang, 'pak43.vpk'), vpk);
  fs.writeFileSync(path.join(lang, 'pak44.vpk.off'), vpk);
  fs.writeFileSync(path.join(lang, 'pak48.VPK.moff'), vpk);
  // the name it would take is a mod already there, switched off: left alone
  fs.writeFileSync(path.join(lang, 'pak45.vpk'), vpk);
  fs.writeFileSync(path.join(lang, 'pak45_dir.vpk.off'), vpk);
  // not a VPK, a data volume, a folder and a file too short to tell: left alone
  fs.writeFileSync(path.join(lang, 'pak46.vpk'), 'text');
  fs.writeFileSync(path.join(lang, 'pak49.vpk'), 'ab');
  fs.writeFileSync(path.join(lang, 'pak47_000.vpk'), vpk);
  fs.mkdirSync(path.join(lang, 'pak50.vpk'));
  const said: string[] = [];

  const fixed = fixDirNames(lang, (m) => said.push(m));

  assert.deepEqual(fixed.sort((a, b) => a.from.localeCompare(b.from)), [
    { from: 'pak43.vpk', to: 'pak43_dir.vpk' },
    { from: 'pak44.vpk.off', to: 'pak44_dir.vpk.off' },
    { from: 'pak48.VPK.moff', to: 'pak48_dir.vpk.moff' },
  ]);
  assert.deepEqual(fs.readdirSync(lang).sort(), ['pak43_dir.vpk', 'pak44_dir.vpk.off', 'pak45.vpk', 'pak45_dir.vpk.off', 'pak46.vpk',
    'pak47_000.vpk', 'pak48_dir.vpk.moff', 'pak49.vpk', 'pak50.vpk']);
  assert.ok(said.includes('named pak43.vpk as the game reads a pak: pak43_dir.vpk'));
  assert.deepEqual(fixDirNames(lang), [], 'a second look has nothing to do');
  assert.deepEqual(fixDirNames(path.join(lang, 'missing')), [], 'no folder, nothing done');
});
