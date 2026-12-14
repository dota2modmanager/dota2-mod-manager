/* The shared pack (src/shared-pack.ts): a game folder whose normal pak slots are all taken but
 * one, a real installer and library over it, and an install asking for room. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, listVpkPaths, readVpkIndexFile } from '../src/vpk.ts';
import { entry } from './helpers/vpk-entry.ts';
import { APP_PAK, NORMAL_FIRST, freeSlots } from '../src/slot-zones.ts';
import { RESERVED_PAKS } from '../src/minify.ts';
import { autoPackOn, makeRoom, packed } from '../src/shared-pack.ts';
import type { LibRecord } from '../src/types.ts';

const pakName = (n: number) => `pak${String(n).padStart(2, '0')}_dir.vpk`;

/** Every normal slot taken but one: every tenth mod off, the second-to-last the app's own map,
 *  the third-to-last named by a preset, and a tree mod in a priority slot. */
function fullGame(t: TestContext) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-shared-pack-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const game = path.join(root, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([]));
  const installer = new Installer({ userDataDir: path.join(root, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(root, 'userdata'));
  const slots: number[] = [];
  for (let n = NORMAL_FIRST; n <= 99; n++) if (!RESERVED_PAKS.includes(n) && n !== APP_PAK) slots.push(n);
  const put = (n: number, categoryId = 'heroes'): LibRecord => {
    fs.writeFileSync(path.join(lang, pakName(n)), buildVpk([entry(`materials/mod${n}.vtex_c`, `mod ${n}`)]));
    const rec = library.add({ name: `Mod ${n}`, categoryId, styleLabel: null, fileRef: null, preview: null, files: [{ root: 'lang', relPath: pakName(n) }] });
    return library.update(rec.id, { installedAt: n, ...(n % 10 === 0 ? { enabled: false } : {}) })!;
  };
  const tree = put(5, 'trees');
  const mods = slots.slice(0, -1).map((n) => put(n));
  const own = mods.at(-1)!;
  library.update(own.id, { generated: { map: 'terrain' } });
  const named = mods.at(-2)!;
  const deploys: string[] = [];
  const deployAndApply = (pack: LibRecord) => {
    const { files } = installer.deployPack(pack);
    library.update(pack.id, { files, members: pack.members });
    deploys.push(pack.id);
  };
  return { lang, installer, library, tree, own, named, slots, deploys, deps: { installer, library, deployAndApply } };
}

test('the last free slot folds mods into one shared pack and leaves room, off ones first and none it must keep', (t) => {
  const s = fullGame(t);
  // the preset names one mod: it is never folded
  const presets = s.library.listPresets();
  const keepId = s.named.id;
  s.library.listPresets = () => [...presets, { id: 'p1', name: 'Mine', modIds: [keepId] } as never];
  assert.equal(freeSlots('normal', s.installer.usedPakNames()), 1);

  const names = makeRoom(s.deps, true, false, 1);

  assert.equal(names.length, 10, 'ten freed, and one more for the pack\'s own slot');
  assert.equal(freeSlots('normal', s.installer.usedPakNames()), 10);
  const pack = s.library.list().find((r) => r.kind === 'pack')!;
  assert.equal(pack.name, 'Shared pack');
  assert.equal(pack.auto, true);
  const held = pack.members || [];
  assert.equal(held.filter((m) => m.enabled === false).length, 7, 'every mod that is off (30, 40 ... 90) went first');
  for (const kept of [s.tree.id, s.own.id, s.named.id]) assert.ok(s.library.find(kept), 'priority, generated and preset mods stay');
  const on = held.find((m) => m.enabled !== false)!;
  const n = on.name.replace('Mod ', '');
  assert.equal(on.name, `Mod ${Math.max(...held.filter((m) => m.enabled !== false).map((m) => Number(m.name.slice(4))))}`, 'then the newest');
  const base = pack.files[0].relPath;
  assert.ok(listVpkPaths(readVpkIndexFile(path.join(s.lang, base))).includes(`materials/mod${n}.vtex_c`), 'the pack is in the game with the switched-on members');
  assert.equal(packed(s.library, 'heroes', on.name, null)?.id, pack.id, 'a folded mod still counts as installed');
  assert.equal(packed(s.library, 'heroes', 'Somebody else', null), null);

  assert.deepEqual(makeRoom(s.deps, true, false, 1), [], 'room enough now: nothing more is folded');
  const more = makeRoom(s.deps, true, false, 10);
  assert.ok(more.length > 0, 'a bigger install folds more into the same pack');
  assert.equal(s.library.list().filter((r) => r.kind === 'pack').length, 1);
});

test('with the switch off, or no folder, nothing is folded', (t) => {
  const s = fullGame(t);
  const count = s.library.list().length;
  assert.deepEqual(makeRoom(s.deps, false, false, 1), []);
  assert.equal(s.library.list().length, count);
  assert.equal(autoPackOn({ get: () => undefined } as never), true, 'on unless switched off');
  assert.equal(autoPackOn({ get: () => false } as never), false);
  fs.rmSync(s.lang, { recursive: true, force: true });
  assert.deepEqual(makeRoom(s.deps, true, false, 1), []);
  assert.deepEqual(s.deploys, []);
});
