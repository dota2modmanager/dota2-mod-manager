/* One menu background at a time (src/background-choice.ts): the game reads the first copy of the
 * menu's background layouts, so a background installed or switched on takes the others' place,
 * as a cursor set does. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk } from '../src/vpk.ts';
import { LAYOUTS } from '../src/menu-background.ts';
import { disableOtherBackgrounds, isMenuBackground } from '../src/background-choice.ts';
import { entry } from './helpers/vpk-entry.ts';

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-bgchoice-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const pak = (slot: string, file: string, rec: Record<string, unknown>) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk([entry(file, slot)]));
    return library.add({ name: slot, fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }], ...rec } as never);
  };
  return { lang, installer, library, pak };
}

test('a background is a catalog or imported pak with the manager\'s layout, or the player\'s own', (t) => {
  const s = stand(t);
  const catalog = s.pak('pak30', LAYOUTS.manager, { categoryId: 'backgrounds' });
  const imported = s.pak('pak31', LAYOUTS.manager, { categoryId: 'imported' });
  const music = s.pak('pak32', 'sounds/music/menu.vsnd_c', { categoryId: 'backgrounds' });
  const hero = s.pak('pak33', LAYOUTS.manager, { categoryId: 'heroes' });
  assert.equal(isMenuBackground(s.installer, catalog), true);
  assert.equal(isMenuBackground(s.installer, imported), true);
  assert.equal(isMenuBackground(s.installer, music), false, 'a background-category pak without the layout');
  assert.equal(isMenuBackground(s.installer, hero), false, 'other categories are not opened');
  assert.equal(isMenuBackground(s.installer, { ...catalog, generated: { background: { dim: 0 } } }), true, 'the player\'s own');
  assert.equal(isMenuBackground(s.installer, { ...catalog, generated: { fit: true } }), false, 'the app\'s other paks are not a choice');
  s.installer.setEnabled(catalog.files, false, catalog.id);
  assert.equal(isMenuBackground(s.installer, catalog), true, 'read switched off too');
  fs.writeFileSync(path.join(s.lang, 'pak30_dir.vpk.off'), 'not a pak');
  assert.equal(isMenuBackground(s.installer, catalog), false, 'a pak that will not open');
  assert.equal(isMenuBackground(s.installer, { categoryId: 'backgrounds', files: [] }), false);
});

test('choosing one switches the other backgrounds off and names them, and leaves the rest alone', (t) => {
  const s = stand(t);
  const old = s.pak('pak30', LAYOUTS.manager, { categoryId: 'backgrounds' });
  const own = s.pak('pak31', LAYOUTS.manager, { categoryId: 'backgrounds' });
  s.library.update(own.id, { generated: { background: { dim: 0.3 } } } as never);
  const hero = s.pak('pak32', 'models/heroes/axe/axe.vmdl_c', { categoryId: 'heroes' });
  const chosen = s.pak('pak33', LAYOUTS.manager, { categoryId: 'backgrounds' });
  assert.deepEqual(disableOtherBackgrounds(s, chosen.id).sort(), ['pak30', 'pak31']);
  assert.equal(s.library.find(old.id)!.enabled, false);
  assert.equal(s.library.find(own.id)!.enabled, false);
  assert.equal(s.library.find(hero.id)!.enabled, true);
  assert.equal(s.library.find(chosen.id)!.enabled, true);
  assert.ok(fs.existsSync(path.join(s.lang, 'pak30_dir.vpk.off')));
  // one that will not switch stays on, unnamed
  const stuck = { ...s.installer, langFolder: () => s.lang, setEnabled: () => { throw new Error('held'); } };
  s.library.setEnabled(old.id, true);
  assert.deepEqual(disableOtherBackgrounds({ installer: stuck, library: s.library }, chosen.id), []);
});
