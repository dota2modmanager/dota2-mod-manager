// Another of the game's maps' ground on the Optimization window's 3D map (src/map-ground.ts,
// src/ground-facets.ts, and decor:ground in src/map-terrain.ts), as main's map_ground.rs and
// ground_facets.rs test them.
import './helpers/no-steam.ts';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk, entryAt } from '../src/vpk.ts';
import { openVpkIndex } from '../src/vpk-read.ts';
import { encodePng, decodePng } from '../src/png-strip.ts';
import { encodeKv3, resource, type V } from './helpers/kv3-build.ts';
import { roleOf, groundPairs, blendsOf, terrainMaps, groundsFor, terrainItems, weatherItems } from '../src/map-ground.ts';
import { listItems } from '../src/schema-items.ts';
import { parseVideo, videoFile, videoSettings } from '../src/video-settings.ts';
import { facetPng, styleOf, tintFactor, tintOf, parseFacets, Rng, triangles, owners, points } from '../src/ground-facets.ts';
import { createMapTerrain } from '../src/map-terrain.ts';

const s = (v: string[]) => v.map((x) => `materials/blends/${x}.vmat`);
const picture = (w: number, h: number, f: (x: number, y: number) => number[]) => {
  const rgba = Buffer.alloc(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) rgba.set(f(x, y), (y * w + x) * 4);
  return encodePng(w, h, rgba);
};

test('a role is the name without the map and the number', () => {
  assert.equal(roleOf('materials/blends/mod_dire_winter_path_000.vmat', 'winter'), 'dire_path');
  assert.equal(roleOf('materials/blends/radiant_desert_000.vmat', 'desert'), 'radiant');
  assert.equal(roleOf('materials/blends/mod_radiant_dire_000.vmat', ''), 'radiant_dire');
});

test('our grounds pair with the other map\'s by role and fall back to a broader one', () => {
  const ours = s(['mod_radiant_000', 'mod_radiant_path_destruction_000', 'mod_dire_path_000', 'dire_lava', 'stone_path009']);
  const theirs = s(['mod_radiant_winter_000', 'mod_radiant_winter_path_000', 'mod_dire_winter_path_000', 'dire_lava', 'mod_radiant_path_000']);
  const p = groundPairs(ours, theirs, 'winter');
  assert.equal(p.get('materials/blends/mod_radiant_000.vmat'), 'materials/blends/mod_radiant_winter_000.vmat');
  assert.equal(p.get('materials/blends/mod_radiant_path_destruction_000.vmat'), 'materials/blends/mod_radiant_winter_path_000.vmat', 'no destruction path in winter: its path, its own over the default map\'s');
  assert.equal(p.get('materials/blends/mod_dire_path_000.vmat'), 'materials/blends/mod_dire_winter_path_000.vmat');
  assert.ok(!p.has('materials/blends/dire_lava.vmat'), 'lava stays lava');
  assert.ok(!p.has('materials/blends/stone_path009.vmat'), 'no role in common: as it is');
  assert.equal(groundPairs(s(['mod_radiant_000']), s(['mod_radiant_000']), '').size, 0, 'a ground the map has itself is none to give');
});

test('a style from its names', () => {
  assert.deepEqual(styleOf(['grass', 'tint:ff8000', 'facets:small']), { tint: [255, 128, 0], facets: 'small' });
  assert.deepEqual(styleOf(['tint:ffffff', 'facets:huge', 'tint:zz']), { tint: null, facets: null });
  assert.equal(tintOf('12345'), null);
  assert.equal(parseFacets('large'), 'large');
});

test('facets are flat and keep the colours', () => {
  // left half green, right half brown: facets of both, few colours, same size
  const out = decodePng(facetPng(picture(64, 64, (x) => (x < 32 ? [40, 160, 40, 255] : [150, 100, 50, 255])), 'large'))!;
  assert.deepEqual([out.width, out.height], [64, 64]);
  const colours = new Set<string>(), px = out.rgba;
  let green = 0;
  for (let i = 0; i < px.length; i += 4) { colours.add(`${px[i]},${px[i + 1]},${px[i + 2]}`); if (px[i + 1] > px[i]) green++; }
  assert.ok(colours.size <= 50, `${colours.size} colours`);
  assert.ok(green > 64 * 64 / 4 && green < 64 * 64 * 3 / 4, String(green));
  assert.throws(() => facetPng(Buffer.from('no'), 'small'));
});

test('facets drop the heights as the game does', () => {
  const out = decodePng(facetPng(picture(32, 32, (x, y) => [120, 120, 120, (x + y) % 8 === 0 ? 10 : 230]), 'small'))!;
  for (let i = 3; i < out.rgba.length; i += 4) assert.equal(out.rgba[i], 255);
});

test('every pixel has a triangle and the picture tiles', () => {
  const tris = triangles(5, new Rng(7n));
  assert.ok(owners(40, 40, 5, tris).every((t) => t < tris.length));
  const p = points(5, new Rng(9n));
  for (let i = 0; i < 6; i++) assert.ok(Math.abs(p[i][5][0] - p[i][0][0] - 5) < 1e-9 && Math.abs(p[5][i][1] - p[0][i][1] - 5) < 1e-9);
  // a fixed sequence: the same seed gives the same numbers, in [0, 1)
  const [a, b] = [new Rng(7n), new Rng(7n)];
  for (let i = 0; i < 5; i++) { const x = a.next(); assert.ok(x >= 0 && x < 1 && x === b.next()); }
});

test('a tint is linear', () => {
  assert.deepEqual(tintFactor([255, 0, 255]), [1, 0, 1]);
  assert.ok(Math.abs(tintFactor([128, 128, 128])[0] - 0.2158) < 0.001);
});

const row = (name: string, v: V): [string, V][] => [['m_name', { str: name }], ['m_value', v]];
const blend = (textures: Record<string, string>) => resource([['DATA', encodeKv3({ obj: [['m_shaderName', { str: 'multiblend.vfx' }],
  ['m_textureParams', { objs: Object.entries(textures).map(([k, v]) => row(k, { str: v })) }]] })]]);

/** A game with a default map naming three blends, a winter map naming its own, and their materials in pak01. */
function game() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-ground-'));
  const g = path.join(root, 'game'), maps = path.join(g, 'dota', 'maps');
  fs.mkdirSync(maps, { recursive: true });
  const names = (xs: string[]) => Buffer.from(s(xs).join('\0'));
  fs.writeFileSync(path.join(maps, 'dota.vpk'), buildVpk([entryAt('maps/dota/world.vwrld_c', names(['mod_radiant_000', 'mod_radiant_path_000', 'mod_dire_000']))]));
  fs.writeFileSync(path.join(maps, 'dota_winter.vpk'), buildVpk([entryAt('maps/dota_winter/world.vwrld_c', names(['mod_radiant_winter_000', 'mod_radiant_winter_path_000', 'mod_dire_winter_000']))]));
  fs.writeFileSync(path.join(maps, 'dota_loadout.vpk'), buildVpk([entryAt('maps/x.txt', Buffer.from('x'))]));
  fs.writeFileSync(path.join(maps, 'dota_reef.vpk'), buildVpk([entryAt('maps/reef/world.vwrld_c', names(['mod_radiant_000']))]));
  const mat = (t: string) => blend({ g_tColor0: `materials/${t}.vtex`, g_tColor1: 'materials/shared.vtex' });
  fs.writeFileSync(path.join(g, 'dota', 'pak01_dir.vpk'), buildVpk([
    ...['mod_radiant_000', 'mod_radiant_path_000', 'mod_dire_000', 'mod_radiant_winter_000', 'mod_radiant_winter_path_000'].map((m) => entryAt(`materials/blends/${m}.vmat_c`, mat(m))),
  ]));
  return { root, g, maps };
}

test('the game\'s terrains with a ground to give, the tools\' maps and one with too few roles left out', () => {
  const { maps } = game();
  assert.deepEqual(terrainMaps(maps).map(([w]) => w), ['reef', 'winter']);
  assert.deepEqual(blendsOf(openVpkIndex(path.join(maps, 'dota.vpk'))), s(['mod_dire_000', 'mod_radiant_000', 'mod_radiant_path_000']));
  const grounds = groundsFor(blendsOf(openVpkIndex(path.join(maps, 'dota.vpk'))), maps, openVpkIndex);
  assert.deepEqual(grounds.map(([w, p]) => [w, p.size]), [['winter', 3]]);
  assert.deepEqual(terrainMaps(path.join(maps, 'none')), []);
});

test('decor:ground: another map\'s layers by our grounds, in facets if asked; one with a picture missing left out', async () => {
  const { g, root } = game();
  const png = picture(8, 8, () => [10, 200, 10, 128]);
  const asked: string[][] = [];
  const mt = createMapTerrain({ userData: root, toolchain: { pathOf: () => '/vrf' }, getGamePath: () => g, langFolder: () => path.join(root, 'lang'),
    world: { world: async () => null, worldAt: async () => null }, download: async () => '',
    glb: { cacheRoot: () => null, once: async () => {}, spritesIn: async () => ({}),
      sprites: async (t) => { asked.push(t); return Object.fromEntries(t.map((x) => [x, x.includes('dire') ? null : png])); } } });
  assert.deepEqual(mt.grounds().map(([w]) => w), ['winter']);
  const winter = (await mt.ground('winter'))!;
  assert.deepEqual(Object.keys(winter.materials).sort(), s(['mod_radiant_000', 'mod_radiant_path_000']), 'the dire ground\'s picture is missing: left out');
  assert.ok(asked[0].includes('materials/mod_radiant_winter_000.vtex'));
  assert.deepEqual(winter.materials['materials/blends/mod_radiant_000.vmat'][0].png, png);
  const own = (await mt.ground(undefined, 'small'))!;
  assert.ok(Object.keys(own.materials).includes('materials/blends/mod_radiant_000.vmat'), 'no word: the map\'s own grounds');
  assert.equal(decodePng(own.materials['materials/blends/mod_radiant_000.vmat'][0].png)!.rgba[3], 255, 'in facets, opaque');
  assert.deepEqual((await mt.ground('desert'))!.materials, {}, 'a map with no ground to give');
  assert.equal(await createMapTerrain({ userData: root, toolchain: { pathOf: () => null }, getGamePath: () => null, langFolder: () => '', download: async () => '',
    glb: { cacheRoot: () => null, once: async () => {}, spritesIn: async () => ({}), sprites: async () => ({}) } }).ground('winter'), null);
});

test('the game\'s terrain and weather items, the default weather said apart', () => {
  const text = `"items_game"\n{\n\t"items"\n\t{\n${[
    ['11171', 'Seasonal Terrain - Spring', 'terrain', '', '"map" "maps/dota_spring.vmap"'],
    ['11172', 'No Map Terrain', 'terrain', '', ''],
    ['555', 'Default Weather', 'weather', '', ''],
    ['10704', 'Weather Snow', '', 'weather', ''],
    ['20000', 'Weather New', '', 'weather', '"fx" "particles/rain_fx/econ_weather_ash.vpcf"'],
    ['20001', 'Weather Unknown', '', 'weather', ''],
  ].map(([id, name, prefab, slot, extra]) => `\t\t"${id}"\n\t\t{\n\t\t\t"name" "${name}"\n\t\t\t"prefab" "${prefab}"\n\t\t\t"item_slot" "${slot}"\n\t\t\t${extra}\n\t\t}\n`).join('')}\t}\n}\n`;
  const items = listItems(text);
  assert.deepEqual(terrainItems(items, text), [['11171', 'Seasonal Terrain - Spring', 'spring']]);
  const { weathers, plain } = weatherItems(items, text);
  assert.deepEqual(weathers, [['10704', 'Weather Snow', 'snow'], ['20000', 'Weather New', 'ash']]);
  assert.deepEqual(plain, ['555', 'Default Weather']);
});

test('a video.txt reads as its convars; an account without Dota takes the newest one', () => {
  const v = parseVideo('"video.cfg"\n{\n\t"setting.r_deferred_specular"\t\t"false"\n\t"setting.cl_globallight_shadow_mode"\t\t"2"\n\t"setting.mat_viewportscale"\t\t"0.994231"\n\t"Version"\t\t"0"\n\t"setting.odd"\t\t"low"\n\t"setting.on"\t\t"true"\n}\n');
  assert.deepEqual(v, { r_deferred_specular: false, cl_globallight_shadow_mode: 2, mat_viewportscale: 0.994231, odd: 'low', on: true });
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-video-'));
  const txt = (id: string) => path.join(dir, id, '570', 'local', 'cfg', 'video.txt');
  for (const [id, at] of [['1', 1000], ['2', 2000]] as const) {
    fs.mkdirSync(path.dirname(txt(id)), { recursive: true });
    fs.writeFileSync(txt(id), id);
    fs.utimesSync(txt(id), at, at);
  }
  fs.mkdirSync(path.join(dir, '3'));
  assert.equal(videoFile(path.join(dir, '1')), txt('1'));
  assert.equal(videoFile(path.join(dir, '3')), txt('2'));
  assert.equal(videoFile(path.join(dir, 'gone', 'x')), null);
  assert.equal(videoSettings(null), null);
});

test('decor:state\'s extras: the default map\'s light, the items, no other map\'s ground offered', () => {
  const { g, root } = game();
  const glb = { cacheRoot: () => null, once: async () => {}, spritesIn: async () => ({}), sprites: async () => ({}) };
  const base = { userData: root, toolchain: { pathOf: () => null }, langFolder: () => '', download: async () => '', glb };
  const x = createMapTerrain({ ...base, getGamePath: () => g, vanilla: () => { throw new Error('no table'); } }).stateExtras();
  assert.deepEqual([x.terrains, x.weathers, x.defaultWeather, x.grounds], [[], [], null, []]);
  assert.deepEqual(x.weatherLight, { plain: { local_lights: [], world_effects: [], zones: [] } }, 'a map with no lumps: an everyday look of nothing, as main');
  const none = createMapTerrain({ ...base, getGamePath: () => null }).stateExtras();
  assert.deepEqual([none.weatherLight, none.video], [null, null]);
});
