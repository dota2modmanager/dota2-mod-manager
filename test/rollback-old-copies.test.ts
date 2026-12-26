/* The two rollback checks that run the 2.6.12 module as it actually shipped.
 *
 * Every other rollback rule is tested in Rust (gpui/crates/mm-ci/src/rollback/tests.rs). What only
 * JavaScript can prove is that copies already in the field — running the exact 2.6.12 module in
 * test/fixtures/remote-config-2.6.12.js — ignore a block written for newer releases and still
 * honour the fallback switch.
 */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import shipped from './fixtures/remote-config-2.6.12.js';

const ROOT = path.resolve(import.meta.dirname, '..');
const EXE = process.platform === 'win32' ? 'mm-ci.exe' : 'mm-ci';
const BUILD_HINT = 'build it with: cargo build --release -p mm-ci --manifest-path gpui/Cargo.toml';

function findMmCi(): string | null {
  const places = process.env.MM_CI ? [process.env.MM_CI] : [
    path.join(ROOT, 'gpui', 'target', 'release', EXE),
    ...(process.env.CARGO_TARGET_DIR ? [path.resolve(process.env.CARGO_TARGET_DIR, 'release', EXE)] : []),
  ];
  return places.find((p) => fs.existsSync(p)) || null;
}

function mmCiPath(): string {
  const found = findMmCi();
  if (!found) throw new Error(`mm-ci is not built; ${BUILD_HINT}`);
  return found;
}

const noMmCi = findMmCi() ? false : `mm-ci is not built, ${BUILD_HINT}`;

/** What the module 2.6.12 shipped answers. */
type Copy = {
  feature(name: string, lang?: string): { off: boolean; note: string };
  notices(lang?: string): { id: string; text: string; level: string }[];
};
type Generation = { createRemoteConfig(opts: { userDataDir: string; appVersion: () => string; now: () => number }): Copy };

function tempDir(t: TestContext): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-rollback-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** Run `mm-ci rollback ... --file <file>` without touching any CATALOG_KEY in the environment. */
function runRollback(args: string[], file: string): void {
  const env = { ...process.env };
  delete env.CATALOG_KEY;
  execFileSync(mmCiPath(), ['rollback', ...args, '--file', file], {
    env, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true,
  });
}

/** A copy of 2.6.12, reading a config it has cached. */
function oldCopy(t: TestContext, config: object, now: number): Copy {
  const dir = tempDir(t);
  fs.writeFileSync(path.join(dir, 'remote-config.json'), JSON.stringify(config));
  return (shipped as Generation).createRemoteConfig({ userDataDir: dir, appVersion: () => '2.6.12', now: () => now });
}

test('copies already in the field ignore a block, running their own code', { skip: noMmCi }, (t) => {
  const file = path.join(tempDir(t), 'app.json');
  fs.writeFileSync(file, JSON.stringify({ features: {}, notices: [] }));
  runRollback([
    'block', 'install', '--versions', '2.7.0', '--until', '2099-12-31',
    '--en', 'Installing is paused in 2.7.0. Update to 2.7.1.',
    '--ru', 'В 2.7.0 установка на паузе. Обнови до 2.7.1.',
  ], file);
  const config = JSON.parse(fs.readFileSync(file, 'utf8'));

  const old = oldCopy(t, config, Date.now());
  assert.equal(old.feature('install').off, false, 'a copy of 2.6.12 switched installing off');
  assert.deepEqual(old.notices(), [], 'a copy of 2.6.12 was shown a notice meant for 2.7.0');
  assert.deepEqual(shipped.normalize(config).features, {}, 'the block leaked into what old copies act on');
});

test('the fallback for old copies reaches them, and so does taking it back', { skip: noMmCi }, (t) => {
  const file = path.join(tempDir(t), 'app.json');
  fs.writeFileSync(file, JSON.stringify({ features: {}, notices: [] }));
  runRollback(['everywhere', 'voice', '--en', 'Voices are paused.', '--ru', 'Озвучка на паузе.'], file);
  const off = JSON.parse(fs.readFileSync(file, 'utf8'));

  assert.equal(oldCopy(t, off, Date.now()).feature('voice').off, true, '2.6.12 did not honour the switch');

  runRollback(['restore', 'voice'], file);
  const on = JSON.parse(fs.readFileSync(file, 'utf8'));
  assert.equal(oldCopy(t, on, Date.now()).feature('voice').off, false);
});
