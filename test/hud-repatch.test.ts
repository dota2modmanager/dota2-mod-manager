/* A HUD carried over to a patched game (src/hud-repatch.ts): its layouts and scripts the patch
 * changed give way to the game's, its styles are the game's new ones with its own rules in them. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex } from '../src/vpk.ts';
import { readStyle } from '../src/panorama-files.ts';
import { carryOverFor, mergeCss, repatchEntries } from '../src/hud-repatch.ts';
import { script, style } from './helpers/panorama.ts';

const NEW = '/* the game */\n#Hud { width: 100%; }\n.Bar { height: 4px; }\n.Item { margin: 0; }\n.Item { margin: 2px; }\n@define gold: #fc0;\n';
const MOD = '#Hud { width: 100%; }\n.Bar { height: 9px; }\n.Item { margin: 0; }\n.Item { margin: 7px; }\n.Mine { color: red; }\n';

test('the mod\'s edit wins, the new game\'s own rule stays, and a rule only the mod has goes at the end once', () => {
  const out = mergeCss(NEW, MOD);
  assert.equal(out, '#Hud { width: 100%; }\n.Bar { height: 9px; }\n.Item { margin: 0; }\n.Item { margin: 7px; }\n@define gold: #fc0;\n.Mine { color: red; }\n');
  assert.equal(mergeCss(NEW, NEW), statementsOf(NEW), 'merged with itself, the game\'s style comes back');
  // with the style the mod was made on, only its edits carry: .Bar was the game's 4px there
  const base = '#Hud { width: 50%; }\n.Bar { height: 9px; }\n';
  assert.match(mergeCss(NEW, MOD, base), /\.Bar \{ height: 4px; \}/, 'not the mod\'s edit: the new game\'s');
  assert.match(mergeCss(NEW, MOD, base), /\.Mine \{ color: red; \}/);
});

/** The statements of a style, one a line, without comments. */
const statementsOf = (css: string) => `${css.replace(/\/\*.*?\*\/\n?/g, '').trim()}\n`;

test('layouts and scripts the patch changed leave the mod, untouched ones and pictures stay, styles merge', () => {
  const entries = [
    entryAt('panorama/layout/hud/hud_reborn.vxml_c', Buffer.from('old layout')),
    entryAt('panorama/scripts/hud.vjs_c', script()),
    entryAt('panorama/layout/hud/untouched.vxml_c', Buffer.from('kept')),
    entryAt('panorama/images/hud/bar_png.vtex_c', Buffer.from('a picture')),
    entryAt('panorama/styles/hud/hud_reborn.vcss_c', style(MOD)),
    entryAt('panorama/styles/hud/broken.vcss_c', Buffer.from('not a style')),
  ];
  const game = new Map([['panorama/styles/hud/hud_reborn.vcss_c', style(NEW)], ['panorama/styles/hud/broken.vcss_c', style(NEW)]]);
  const changed = ['panorama/layout/hud/hud_reborn.vxml_c', 'PANORAMA/scripts/hud.vjs_c', 'panorama/images/hud/bar_png.vtex_c', 'panorama/styles/hud/hud_reborn.vcss_c', 'panorama/styles/hud/broken.vcss_c'];
  const r = repatchEntries(entries, changed, (p) => game.get(p) ?? null);
  assert.deepEqual(r.kept.map(entryPath), ['panorama/layout/hud/untouched.vxml_c', 'panorama/images/hud/bar_png.vtex_c', 'panorama/styles/hud/hud_reborn.vcss_c']);
  assert.deepEqual(r.dropped, ['panorama/layout/hud/hud_reborn.vxml_c', 'panorama/scripts/hud.vjs_c', 'panorama/styles/hud/broken.vcss_c']);
  assert.deepEqual(r.merged, ['panorama/styles/hud/hud_reborn.vcss_c']);
  const css = readStyle(r.kept[2].data).css;
  assert.match(css, /\.Bar \{ height: 9px; \}/);
  assert.match(css, /@define gold/);
});

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-repatch-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('panorama/styles/hud/hud_reborn.vcss_c', style(NEW))]));
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  return { dir, game, lang, installer, library };
}

test('the mod\'s pak is built again in its own slot, and a mod of nothing but old layouts has nothing to keep', (t) => {
  const s = stand(t);
  fs.writeFileSync(path.join(s.lang, 'pak30_dir.vpk'), buildVpk([entryAt('panorama/layout/hud/hud_reborn.vxml_c', Buffer.from('old')), entryAt('panorama/styles/hud/hud_reborn.vcss_c', style(MOD))]));
  const hud = s.library.add({ name: 'Golden HUD', categoryId: 'huds', fileRef: 'g', files: [{ root: 'lang', relPath: 'pak30_dir.vpk' }] } as never);
  const carry = carryOverFor({ installer: s.installer, library: s.library, gamePath: () => s.game });
  assert.equal(carry(hud, ['panorama/layout/hud/hud_reborn.vxml_c', 'panorama/styles/hud/hud_reborn.vcss_c']), true);
  const rec = s.library.find(hud.id)!;
  assert.equal(rec.files[0].relPath, 'pak30_dir.vpk', 'the load order does not move');
  const pak = openVpkIndex(path.join(s.lang, 'pak30_dir.vpk'));
  assert.equal(pak.has('panorama/layout/hud/hud_reborn.vxml_c'), false);
  assert.match(readStyle(pak.read('panorama/styles/hud/hud_reborn.vcss_c')!).css, /height: 9px/);

  fs.writeFileSync(path.join(s.lang, 'pak31_dir.vpk'), buildVpk([entryAt('panorama/layout/hud/hud_reborn.vxml_c', Buffer.from('old'))]));
  const bare = s.library.add({ name: 'Layout only', categoryId: 'huds', fileRef: 'b', files: [{ root: 'lang', relPath: 'pak31_dir.vpk' }] } as never);
  assert.equal(carry(bare, ['panorama/layout/hud/hud_reborn.vxml_c']), false);
  assert.ok(fs.existsSync(path.join(s.lang, 'pak31_dir.vpk')), 'left for the repair to switch off');
  assert.throws(() => carryOverFor({ installer: s.installer, library: s.library, gamePath: () => null })(hud, []), /no game folder/);
  assert.throws(() => carry({ ...hud, files: [] }, []), /no pak/);
});
