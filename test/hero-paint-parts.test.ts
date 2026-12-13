/* The hero paint by part, zone and material (src/hero-paint-service.ts with src/paint-recipe.ts,
 * src/hero-paint-parts.ts, src/hero-paint-pictures.ts and src/paint-art.ts): a body texture and its
 * copy of the same name painted by one key, the mask of the material drawn from it set and compiled
 * again under the game's name, the parts the window is told, their pictures with their zones, and a
 * drawing that is enough to build. On a game folder made here; the tools are fakes. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, openVpkIndex } from '../src/vpk.ts';
import { encodePng } from '../src/png-strip.ts';
import { createHeroPaint } from '../src/hero-paint-service.ts';
import type { CompileJob } from '../src/resource-compiler.ts';
import type { LibRecord } from '../src/types.ts';
import { encodeKv3, rerl, resource } from './helpers/kv3-build.ts';

const DIR = 'materials/models/heroes/juggernaut/';
const TORSO = `${DIR}juggernaut_torso_color_psd_4087f5cf.vtex_c`;
const COPY = `${DIR}juggernaut_torso_color_psd_99999999.vtex_c`;
const MASK2 = `${DIR}juggernaut_torso_specmask_psd_1234abcd.vtex_c`;
const SCRIPT = '"DOTAHeroes"\n{\n\t"npc_dota_hero_juggernaut"\n\t{\n\t\t"Model"\t\t"models/heroes/juggernaut/juggernaut.vmdl"\n\t}\n}\n';
const material = resource([['RERL', rerl([TORSO.replace(/_c$/, '')])], ['DATA', encodeKv3({ obj: [
  ['m_shaderName', { str: 'hero.vfx' }],
  ['m_textureParams', { objs: [
    [['m_name', { str: 'g_tColor' }], ['m_pValue', { str: TORSO.replace(/_c$/, '') }]],
    [['m_name', { str: 'g_tMasks2' }], ['m_pValue', { str: MASK2.replace(/_c$/, '') }]],
  ] }],
] })]]);
// what ValveResourceFormat reads out of every compressed picture here: a grey pixel and a red one
const DECODED = encodePng(2, 1, Buffer.from([150, 150, 150, 255, 200, 30, 30, 255]));

function world(t: TestContext, tools: Partial<Parameters<typeof createHeroPaint>[0]> = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-paint-parts-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt('scripts/npc/heroes/npc_dota_hero_juggernaut.txt', Buffer.from(SCRIPT)),
    entryAt(TORSO, Buffer.alloc(64, 9)), entryAt(COPY, Buffer.alloc(64, 8)), entryAt(MASK2, Buffer.alloc(64, 7)),
    entryAt(`${DIR}juggernaut_torso.vmat_c`, material),
  ]));
  const ud = path.join(dir, 'ud');
  const installer = new Installer({ userDataDir: ud, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(ud);
  const jobs: CompileJob[] = [];
  const lines: string[] = [];
  const paint = createHeroPaint({ gamePath: () => game, installer, library, vanilla: () => '', artDir: ud, log: (m) => lines.push(m),
    vrf: () => 'vrf.exe', decode: async () => DECODED,
    compile: async (job) => {
      jobs.push(job);
      return job.compile.flatMap((p) => {
        const m = /^materials\/d2mm_paint\/(t\d+|m\d+)\.vmat$/.exec(p);
        if (!m) return [];
        const first = m[1].startsWith('t') ? m[1] : `${m[1]}_spec`;
        return [entryAt(`materials/d2mm_paint/${first}_png_0badc0de.vtex_c`, Buffer.from(`compiled ${first}`))];
      });
    },
    ...tools });
  const pakOf = (rec: LibRecord) => openVpkIndex(path.join(lang, rec.files[0].relPath));
  return { paint, jobs, lines, pakOf };
}

test('the body\'s parts are told with their materials, and a part\'s key paints it, its copy and its material\'s mask', async (t) => {
  const w = world(t);
  const body = w.paint.state('juggernaut').layers.find((l) => l.kind === 'body')!;
  assert.equal(body.files, 2, 'the texture and its copy of the same name');
  assert.deepEqual(body.parts, [{ id: 'juggernaut_torso_color', file: TORSO, materials: [`${DIR}juggernaut_torso.vmat`], masks: true }]);

  const rec = await w.paint.install('juggernaut', { 'body@juggernaut_torso_color~light': '#ff0000;s=50', 'body@Bad/Key': '#00ff00', body: 'nonsense' }, 'Juggernaut');
  assert.deepEqual((rec.generated as { layers: object }).layers, { 'body@juggernaut_torso_color~light': '#ff0000;s=50' });
  const pak = w.pakOf(rec);
  assert.equal(pak.read(TORSO)?.toString(), 'compiled t0');
  assert.equal(pak.read(COPY)?.toString(), 'compiled t1', 'the copy of the same name takes the same paint');
  assert.equal(pak.read(MASK2)?.toString(), 'compiled m0_spec', 'the mask, once, under the game\'s name');
  const job = w.jobs[0];
  const vmat = job.files.find((f) => f.path === 'materials/d2mm_paint/m0.vmat')!.data.toString();
  assert.ok(vmat.includes('F_MASKS_2 1') && vmat.includes('TextureSpecularMask "materials/d2mm_paint/m0_spec.png"') && vmat.includes('TextureSpecularExponent'), vmat);
  assert.equal(job.files.filter((f) => /^materials\/d2mm_paint\/m\d+\.vmat$/.test(f.path)).length, 1);
  assert.equal((rec.generated as { left?: number }).left, undefined);
});

test('a material alone sets the mask and leaves the colour, and one with no mask to set is told', async (t) => {
  const w = world(t);
  const rec = await w.paint.install('juggernaut', { 'body~light': 'keep;g=100' }, 'Juggernaut');
  assert.equal(w.pakOf(rec).read(MASK2)?.toString(), 'compiled m0_spec');
  assert.equal(w.pakOf(rec).read(TORSO), null, 'no colour: the texture stays the game\'s');
  assert.equal(w.jobs[0].files.filter((f) => f.path.endsWith('.png') && f.path.includes('/t')).length, 0);

  const none = world(t, { vrf: () => null });
  await assert.rejects(none.paint.install('juggernaut', { body: '#ff0000' }, 'J'), /ValveResourceFormat/);
  const noCompiler = world(t, { compile: undefined });
  await assert.rejects(noCompiler.paint.install('juggernaut', { body: '#ff0000' }, 'J'), /Workshop Tools/);
});

test('the parts\' pictures carry their zones, the base to draw on is the whole texture, and a drawing alone builds', async (t) => {
  const w = world(t);
  const pics = await w.paint.parts([TORSO, 'scripts/not_a_texture.txt', `${DIR}gone_color_psd_1.vtex_c`], 'juggernaut', 'body');
  assert.deepEqual(Object.keys(pics), [TORSO]);
  assert.deepEqual(pics[TORSO].zones.map((z) => z[0]), ['light', 'red']);
  assert.ok(w.lines.some((l) => l.startsWith(`hero paint: no picture of ${DIR}gone_color_psd_1.vtex_c`)));
  assert.match(await w.paint.artBase(TORSO), /^data:image\/png;base64,/);
  await assert.rejects(w.paint.artBase('panorama/x.vtex_c'), /not a texture/);
  await assert.rejects(w.paint.artBase(`${DIR}nothing.vtex_c`), /not in the game/);

  await assert.rejects(w.paint.install('juggernaut', {}, 'J'), /цвет|colour|color/i);
  const drawing = encodePng(2, 1, Buffer.from([0, 0, 255, 255, 0, 0, 0, 0]));
  w.paint.saveArt('juggernaut', 'body@juggernaut_torso_color', `data:image/png;base64,${drawing.toString('base64')}`);
  assert.deepEqual(Object.keys(w.paint.art('juggernaut')), ['body@juggernaut_torso_color']);
  // the drawing is part of the picture: its colour gets a zone
  const drawn = await w.paint.parts([TORSO], 'juggernaut', 'body');
  assert.deepEqual(drawn[TORSO].zones.map((z) => z[0]), ['red', 'blue']);
  const rec = await w.paint.install('juggernaut', {}, 'J');
  assert.equal(w.pakOf(rec).read(TORSO)?.toString(), 'compiled t0', 'the drawing alone is a change');
  assert.throws(() => w.paint.saveArt('juggernaut', 'body@x', 'data:text/plain,hi'), /PNG/);
  w.paint.saveArt('juggernaut', 'body@juggernaut_torso_color', null);
  assert.deepEqual(w.paint.art('juggernaut'), {});
  const noArt = world(t, { artDir: null });
  assert.deepEqual(noArt.paint.art('juggernaut'), {});
  assert.throws(() => noArt.paint.saveArt('juggernaut', 'body@x', null), /no place/);
});
