/* What a hero's ability icon layer paints past what the file names say (src/icon-paint.ts): the
 * pictures the item table draws for the ability, and the icon picked by hand, painted over the files
 * that pick covers, with the paint's pak ahead of the hero's icon record. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt } from '../src/vpk.ts';
import { iconFile, type IconModifier } from '../src/ability-icons.ts';
import { moveAhead, widenIconLayers } from '../src/icon-paint.ts';
import type { RecolorLayer } from '../src/recolor-layers.ts';

const layer = (ability: string, files: string[]): RecolorLayer => ({ id: `abilityIcon:${ability}`, kind: 'abilityIcon', name: ability, files: files.map(iconFile) });
const modifier = (asset: string, m: string): IconModifier => ({ asset, modifier: m, style: null, at: 0 });
const IMMORTAL = 'phoenix/phoenix_ti10_immortal_ability_icon/phoenix_ti10_immortal_fire_spirit';

test('a cosmetic\'s icon named otherwise is painted with its ability, if the game has it', () => {
  const layers = [layer('phoenix_fire_spirits', ['phoenix_fire_spirits']), { id: 'portrait', kind: 'portrait', files: [] } as RecolorLayer];
  const from = widenIconLayers(layers, [modifier('phoenix_fire_spirits', IMMORTAL), modifier('phoenix_fire_spirits', 'gone/icon')], {}, (f) => f !== iconFile('gone/icon'));
  assert.deepEqual(layers[0].files, [iconFile('phoenix_fire_spirits'), iconFile(IMMORTAL)]);
  assert.equal(from.size, 0);
});

test('a picked icon is what the layer paints over the ability\'s files', () => {
  const layers = [layer('tinker_march_of_the_machines', ['tinker_march_of_the_machines'])];
  const mods = [modifier('tinker_march_of_the_machines', 'tinker/rollermawster/march'), modifier('tinker_march_of_the_machines', 'tinker/astrarium/march')];
  const from = widenIconLayers(layers, mods, { tinker_march_of_the_machines: 'tinker/astrarium/march' }, () => true);
  const src = iconFile('tinker/astrarium/march');
  assert.equal(from.get(iconFile('tinker_march_of_the_machines')), src);
  assert.equal(from.get(iconFile('tinker/rollermawster/march')), src);
  assert.ok(layers[0].files.includes(src) && !from.has(src), 'the picked picture is painted from itself');
  const gone = [layer('a_b', ['a_b'])];
  assert.equal(widenIconLayers(gone, [], { a_b: 'x/y' }, (f) => f === iconFile('a_b')).size, 0, 'a pick the game no longer has');
  assert.deepEqual(gone[0].files, [iconFile('a_b')]);
});

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-iconpaint-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const pak = (slot: string, generated: Record<string, unknown>) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk([entryAt(iconFile('pudge_meat_hook'), Buffer.from(slot))]));
    const rec = library.add({ name: slot, categoryId: 'hero-items', fileRef: null, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }] } as never);
    return library.update(rec.id, { generated } as never)!;
  };
  return { installer, library, pak };
}

test('a record goes ahead only of the mods it is told to', (t) => {
  const s = stand(t);
  const icons = s.pak('pak03', { abilityIcons: 'pudge' });
  const paint = s.pak('pak05', { paint: 'pudge' });
  const lines: string[] = [];
  const ctx = { installer: s.installer, library: s.library, log: (m: string) => lines.push(m) };
  // the icon record leaves the hero's paint in front
  const stays = moveAhead(ctx, s.library.find(paint.id)!, [iconFile('pudge_meat_hook')], (o) => (o.generated as { abilityIcons?: string })?.abilityIcons !== 'pudge');
  assert.deepEqual(stays.files, paint.files);
  const moved = moveAhead(ctx, s.library.find(paint.id)!, [iconFile('pudge_meat_hook')], (o) => (o.generated as { abilityIcons?: string })?.abilityIcons === 'pudge');
  assert.equal(moved.files[0].relPath, 'pak02_dir.vpk', 'into the free slot below the icons');
  assert.equal(s.library.find(icons.id)!.files[0].relPath, 'pak03_dir.vpk');
  assert.match(lines[0], /pak03 covered its icons/);
  assert.deepEqual(moveAhead(ctx, s.library.find(icons.id)!, ['nothing/else.vtex_c']).files, s.library.find(icons.id)!.files, 'covering nothing, it stays');
});
