// The portable build's own update path, the half CI writes.
//
// A portable copy cannot install over itself, so the app downloads the new build and puts it beside
// the current one. Everything that makes that safe lives in one manifest: the name, the size and the
// hash of the exe that release produced. What the app accepts and refuses is tested where it reads
// it, gpui/crates/mm-core/src/app/portable_update.rs, on the very file this writes.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import portableManifestJs from '../tools/portable-manifest.js';
const { build } = portableManifestJs;

test('the manifest CI writes is the one the app\'s test reads', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-portable-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.writeFileSync(path.join(dir, 'Dota-2-Mod-Manager-Portable.exe'), 'pretend this is a 100 MB portable exe');

  const { text } = build(dir, 'v2.3.0');
  const pinned = path.join(import.meta.dirname, '..', 'gpui', 'crates', 'mm-core', 'tests', 'fixtures', 'portable.yml');
  assert.equal(text, fs.readFileSync(pinned, 'utf8').replace(/\r\n/g, '\n'));
  assert.equal(fs.readFileSync(path.join(dir, 'portable.yml'), 'utf8'), text);
  assert.match(text, /^version: 2\.3\.0$/m, 'the leading v is dropped');
});
