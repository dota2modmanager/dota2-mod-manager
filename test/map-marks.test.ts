/* The map's ground marks (src/map-marks.ts, src/map-marks-extract.ts, src/map-marks-ward.ts; main's
 * looks/map_marks.rs and map_marks_ward.rs): where each goes read off a hand-built map's entity lumps,
 * brush models and world node, and each layer laid as its own model. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { addMapMarks, dashedCircle, flagsOf, LAYERS, parseUnitProperty, pickMarkMaterials, wardHills, WARD_VISION_DASHES } from '../src/map-marks.ts';
import { convexHull2d, extractBrushClass, extractCampBorders, extractRuneSpots, extractTormentors, extractWardSpots, polygonArea } from '../src/map-marks-extract.ts';
import { circlePolyline, wardSpotOutline, WARD_SPOT_SEGMENTS } from '../src/map-marks-ward.ts';
import { parseGridNav, parseHeightGrid } from '../src/highground.ts';
import { lineStyleOf, CAMP_BORDERS, WARD_VISION, RUNE_SPOTS } from '../src/map-line-style.ts';
import { references } from '../src/resource.ts';
import { entryAt, entryPath, type VpkEntry } from '../src/vpk.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import { fake, gnv, template, vhcg, whiteMaterial } from './helpers/highground-fixture.ts';

const ent = (pairs: [string, V][]): V => ({ obj: [['keyValues3Data', { obj: [['values', { obj: pairs }]] }]] });
const lump = (ents: V[]) => resource([['DATA', encodeKv3({ obj: [['m_entityKeyValues', { arr: ents }]] })]]);
const verts = (pts: number[][]) => { const b = Buffer.alloc(pts.length * 12); pts.flat().forEach((v, i) => b.writeFloatLE(v, i * 4)); return b; };
/** A brush model whose physics are the given hulls, each its points or its bounds. */
const brush = (hulls: ({ pts: number[][] } | { lo: number[]; hi: number[] })[]) => resource([['PHYS', encodeKv3({ obj: [['m_parts', { arr: [{ obj: [['m_rnShape', { obj: [
  ['m_hulls', { arr: hulls.map((h): V => ({ obj: [['m_Hull', { obj: 'pts' in h ? [['m_VertexPositions', { blob: verts(h.pts) }]]
    : [['m_Bounds', { obj: [['m_vMinBounds', { f64s: h.lo }], ['m_vMaxBounds', { f64s: h.hi }]] }]] }]] })) }]] }]] }] }]] })]]);
const eye = (x: number, y: number, z: number): V => ({ obj: [['m_renderableModel', { ref: 'models/props_structures/wardspot_eye.vmdl' }],
  ['m_vTransform', { arr: [{ f64s: [1, 0, 0, x] }, { f64s: [0, 1, 0, y] }, { f64s: [0, 0, 1, z] }] }]] });
const so = (model: string): V => ({ obj: [['m_renderableModel', { ref: model }], ['m_nObjectTypeFlags', { str: 'OBJECT_TYPE_OVERLAY' }],
  ['m_vTransform', { arr: [{ f64s: [1, 0, 0, 0] }, { f64s: [0, 1, 0, 0] }, { f64s: [0, 0, 1, 0] }] }]] });
/** A world node with two ward spots on the base layer (one twice), one on the destruction layer, and an overlay. */
const node = () => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
  ['m_layerNames', { arr: [{ str: 'world_layer_base' }, { str: 'destruction_layer' }] }],
  ['m_sceneObjects', { arr: [so('models/overlay.vmdl'), eye(300, 300, 0), eye(305, 300, 0), eye(600, 600, 0), eye(900, 100, 0)] }],
  ['m_sceneObjectLayerIndices', { arr: [{ int: 0 }, { int: 0 }, { int: 0 }, { int: 0 }, { int: 1 }] }],
] })]]);

const ents = lump([
  ent([['classname', { str: 'npc_dota_neutral_spawner' }], ['VolumeName', { str: 'camp_a' }]]),
  ent([['classname', { str: 'trigger_multiple' }], ['targetname', { str: 'camp_a' }], ['model', { str: 'maps/dota/entities/camp_a.vmdl' }],
    ['origin', { str: '100 100 5' }], ['angles', { f64s: [0, 90, 0] }]]),
  ent([['classname', { str: 'trigger_multiple' }], ['targetname', { str: 'camp_b' }], ['model', { str: 'maps/dota/entities/camp_a.vmdl' }], ['StartDisabled', { str: '1' }]]),
  ent([['classname', { str: 'trigger_multiple' }], ['targetname', { str: 'shop' }], ['model', { str: 'maps/dota/entities/camp_a.vmdl' }]]),
  ent([['classname', { str: 'trigger_no_wards' }], ['model', { str: 'resource_name:"maps\\dota\\entities\\fountain.vmdl"' }], ['origin', { f64s: [0, 0, 0] }]]),
  ent([['classname', { str: 'trigger_no_wards' }], ['model', { str: 'maps/dota/entities/missing.vmdl' }]]),
  ent([['classname', { str: 'trigger_boss_attackable' }], ['model', { str: 'maps/dota/entities/pit.vmdl' }], ['scales', { f64s: [2, 2, 1] }]]),
  ent([['classname', { str: 'dota_item_rune_spawner_powerup' }], ['origin', { f64s: [500, 500, 0] }]]),
  ent([['classname', { str: 'dota_item_rune_spawner_powerup' }], ['origin', { f64s: [508, 500, 0] }]]),
  ent([['classname', { str: 'dota_item_rune_spawner_bounty' }], ['origin', { f64s: [700, 100, 0] }], ['disabled', { bool: true }]]),
  ent([['classname', { str: 'npc_dota_miniboss_spawner' }], ['origin', { f64s: [800, 800, 0] }]]),
  ent([['classname', { str: 'info_player_start_dota' }], ['targetname', { str: 'miniboss_location_2' }], ['origin', { f64s: [820, 800, 0] }]]),
  ent([['classname', { str: 'info_player_start_dota' }], ['targetname', { str: 'miniboss_location_3' }], ['origin', { f64s: [200, 900, 0] }]]),
  ent([['notaclass', { int: 1 }]]),
]);
const flat = (w: number) => vhcg(w, w, () => 0);
const pakOf = (more: Record<string, Buffer> = {}) => fake({
  'maps/dota.vhcg': flat(8), 'maps/dota.gnv': gnv(16, 16, (x, y) => (x >= 4 && x <= 5 && y >= 4 && y <= 5 ? 1 : 0x10)),
  'maps/dota/entities/default_ents.vents_c': ents, 'maps/dota/worldnodes/n0.vwnod_c': node(),
  'maps/dota/entities/camp_a.vmdl_c': brush([{ pts: [[0, 0, 0], [50, 0, 0], [50, 20, 0], [0, 20, 8], [25, 10, 4]] }]),
  'maps/dota/entities/fountain.vmdl_c': brush([{ lo: [0, 0, 0], hi: [100, 50, 10] }, { lo: [0, 50, 0], hi: [100, 100, 10] }, { lo: [5, 5, 0], hi: [5, 9, 1] }]),
  'maps/dota/entities/pit.vmdl_c': brush([{ lo: [0, 0, 0], hi: [10, 10, 1] }, { lo: [50, 0, 0], hi: [60, 10, 1] }]),
  ...more,
});
const near = (pts: number[][]) => pts.map((p) => p.map((v) => Math.round(v)));

test('the marks\' places are read off the map\'s lumps, brushes and world node', () => {
  const pak = pakOf();
  const camps = extractCampBorders([], pak);
  assert.equal(camps.length, 1);
  assert.equal(camps[0].name, 'camp_a');
  assert.deepEqual(near(camps[0].points), [[80, 100], [100, 100], [100, 150], [80, 150]], 'turned a quarter about its origin');
  assert.equal(camps[0].fallbackZ, 5);
  const noWard = extractBrushClass([], pak, 'TRIGGER_NO_WARDS');
  assert.equal(noWard.length, 1, 'two halves of one box are one outline, a missing model none');
  assert.equal(polygonArea(noWard[0].points), 10_000);
  const pits = extractBrushClass([], pak, 'trigger_boss_attackable');
  assert.deepEqual(pits.map((p) => polygonArea(p.points)), [400, 400], 'two apart stay two, scaled');
  assert.deepEqual(extractRuneSpots([], pak).map((s) => s.pos), [[500, 500, 0]]);
  assert.deepEqual(extractTormentors([], pak).map((s) => s.name), ['npc_dota_miniboss_spawner', 'miniboss_location_3']);
  assert.deepEqual(extractWardSpots([], pak), [[300, 300, 0], [600, 600, 0]]);
  // the built map's own lumps and node come first
  const own = [entryAt('maps/dota/entities/x.vents_c', lump([ent([['classname', { str: 'dota_item_rune_spawner_bounty' }], ['origin', { str: '1 2 3' }]])])),
    entryAt('maps/dota/worldnodes/n0.vwnod_c', resource([['DATA', encodeKv3({ obj: [['m_sceneObjects', { arr: [eye(7, 8, 9)] }]] })]]))];
  assert.deepEqual(extractRuneSpots(own, pak).map((s) => s.pos), [[1, 2, 3]]);
  assert.deepEqual(extractWardSpots(own, pak), [[7, 8, 9]]);
  // no spawner names a volume: the camps are the triggers named neutralcamp
  const named = fake({ 'e.vents_c': lump([ent([['classname', { str: 'trigger_multiple' }], ['targetname', { str: 'NeutralCamp_1' }], ['model', { str: 'c.vmdl' }]])]),
    'c.vmdl_c': brush([{ lo: [0, 0, 0], hi: [1, 1, 1] }]) });
  assert.equal(extractCampBorders([], named).length, 1);
  assert.deepEqual(extractWardSpots([], fake({})), []);
});

test('a hull drops repeated and inner points; a short list stays as it is', () => {
  assert.deepEqual(convexHull2d([[0, 0], [2, 0], [1, 1], [2, 2], [0, 2], [0, 0.001], [1, 0]]), [[0, 0], [2, 0], [2, 2], [0, 2]]);
  assert.deepEqual(convexHull2d([[1, 1], [0, 0]]), [[0, 0], [1, 1]]);
  assert.equal(polygonArea([[0, 0], [1, 1]]), 0);
});

test('a ward spot is outlined round its cliff top, by the navigation grid, else the height grid, else a circle', () => {
  const grid = parseHeightGrid(flat(8));
  const nav = parseGridNav(gnv(16, 16, (x, y) => (x >= 4 && x <= 5 && y >= 4 && y <= 5 ? 1 : 0x11)));
  const top = wardSpotOutline([300, 300, 0], nav, grid);
  assert.deepEqual(top.points, [[256, 256], [384, 256], [384, 384], [256, 384]]);
  assert.ok(top.closed);
  // a plateau of the height grid, no navigation grid
  const mesa = parseHeightGrid(vhcg(4, 4, (x, y) => (x >= 192 && x <= 288 && y >= 192 && y <= 288 ? 100 : 0)));
  assert.deepEqual(wardSpotOutline([240, 240, 0], null, mesa).points, [[192, 192], [288, 192], [288, 288], [192, 288]]);
  // flat all round: too wide to be a cliff top
  const round = wardSpotOutline([600, 600, 3], nav, grid);
  assert.equal(round.points.length, WARD_SPOT_SEGMENTS);
  assert.deepEqual(near([round.points[0]]), [[664, 600]]);
  // an L of cells: its corner turns, its straight runs single sides
  const ell = parseGridNav(gnv(16, 16, (x, y) => ((x === 4 && y >= 4 && y <= 6) || (y === 4 && x >= 4 && x <= 6) ? 1 : 0)));
  assert.equal(wardSpotOutline([300, 300, 0], ell, grid).points.length, 6);
  assert.equal(circlePolyline([0, 0, 0], 10, 3).points.length, 8);
});

test('ward spots near each other are one hill, and a ward\'s vision is drawn dashed round each', () => {
  assert.deepEqual(wardHills([[300, 300, 0], [600, 600, 0]]), [[300, 300, 0], [600, 600, 0]]);
  assert.deepEqual(wardHills([[300, 300, 0], [600, 600, 30], [500, 450, 0]]), [[f3(1400 / 3), 450, 10]]);
  const dashes = dashedCircle([0, 0, 5], 100, WARD_VISION_DASHES);
  assert.equal(dashes.length, 72);
  assert.deepEqual(near(dashes[0].points.slice(0, 1)), [[100, 0]]);
  assert.ok(dashes.every((d) => !d.closed && d.points.length === 5 && d.fallbackZ === 5));
  assert.equal(dashedCircle([0, 0, 0], 1, 1).length, 4);
});
function f3(x: number) { return Math.fround(x); }

test('a ward\'s vision is read off the game\'s units, and each asked-for layer gets its tinted material', () => {
  const units = Buffer.from('"DOTAUnits"\n{\n "npc_dota_observer_wards"\n {\n  "visiondaytimerange" "1500 // day"\n }\n "x" { "VisionDaytimeRange" "-4" }\n}\n');
  assert.equal(parseUnitProperty(units.toString(), 'NPC_DOTA_OBSERVER_WARDS', 'VisionDaytimeRange'), 1500);
  assert.equal(parseUnitProperty(units.toString(), 'x', 'VisionDaytimeRange'), null);
  assert.equal(parseUnitProperty('{', 'x', 'y'), null);
  const pak = fake({ 'materials/dev/white.vmat_c': whiteMaterial(), 'scripts/npc/npc_units.txt': units });
  const mats = pickMarkMaterials(pak, flagsOf([WARD_VISION, RUNE_SPOTS]), lineStyleOf({}));
  assert.deepEqual(Object.keys(mats.materials), ['runeSpots', 'wardVision']);
  assert.equal(mats.materials.runeSpots?.path, LAYERS.runeSpots.material);
  assert.equal(mats.wardVisionRadius, 1500);
  assert.equal(pickMarkMaterials(fake({}), { wardVision: true }, lineStyleOf({})).wardVisionRadius, 1600);
  assert.equal(pickMarkMaterials(fake({}), {}, lineStyleOf({})).wardVisionRadius, null);
  assert.deepEqual(flagsOf([CAMP_BORDERS]).campBorders, true);
});

test('each asked-for layer goes into the map as its own model, and none asked lays nothing', () => {
  const pak = pakOf({ 'materials/dev/white.vmat_c': whiteMaterial() });
  const map = (): VpkEntry[] => [
    entryAt('maps/dota/worldnodes/n0.vwnod_c', node()), entryAt('maps/dota/worldnodes/n0_lr4_mesh_overlay4.vmdl_c', template()),
    entryAt('maps/dota.vmap_c', resource([['RERL', rerl(['maps/dota/worldnodes/n0.vwnod'])]])),
  ];
  const all = flagsOf(Object.values(LAYERS).map((l) => l.name));
  const entries = map();
  const counts = addMapMarks(entries, pak, all, pickMarkMaterials(pak, all, lineStyleOf({ width: 2 })), lineStyleOf({ width: 2 }));
  assert.deepEqual(counts, { campBorders: 1, wardSpots: 2, noWardZones: 1, runeSpots: 1, wardHills: 2, roshanPit: 2, tormentorArea: 2 });
  const paths = new Set(entries.map(entryPath));
  for (const l of Object.values(LAYERS)) assert.ok(paths.has(`${l.model}_c`) && paths.has(`${l.material}_c`), l.name);
  assert.equal(references(entries.find((e) => entryPath(e) === 'maps/dota.vmap_c')!.data).length, 8);
  const none = map();
  assert.deepEqual(addMapMarks(none, pak, {}, { materials: {}, wardVisionRadius: null }, lineStyleOf({})), {});
  assert.equal(none.length, 3);
  // a layer with nothing to lay: no model
  const bare = fake({ 'maps/dota.vhcg': flat(2) });
  const e = map();
  assert.deepEqual(addMapMarks(e, bare, { runeSpots: true, wardSpots: true }, { materials: {}, wardVisionRadius: null }, lineStyleOf({})), { runeSpots: 0, wardSpots: 2 });
  assert.throws(() => addMapMarks([], fake({}), { runeSpots: true }, { materials: {}, wardVisionRadius: null }, lineStyleOf({})), /vhcg not found/);
});
