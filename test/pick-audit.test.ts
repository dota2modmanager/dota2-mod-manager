/* The pick audit (tools/pick-audit.mjs): its reading of a model, its judgment of who sits at a
 * pick's stock path, of the files a model names, of a style's material set and of an arcana's body
 * group, the picks it builds, and the ranking. On models made here; the run on the game's files is
 * `npm run pick-audit`. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import { modelFacts, shownChoice } from '../tools/pick-audit/model-facts.mjs';
import { judgeArcanaGroup, judgeBase, judgeOwnPath, judgeSkin, unresolved } from '../tools/pick-audit/checks.mjs';
import { auditPicks, pickRecord } from '../tools/pick-audit/picks.mjs';
import { markdown, rankKinds } from '../tools/pick-audit/report.mjs';
import { tableEntries } from '../tools/pick-audit/build.mjs';
import { entryAt } from '../src/vpk.ts';

const str = (s: string): V => ({ str: s });

/** A compiled model: its name, the files it names, its body groups (shown by `mask`), material sets, and what its mesh draws with. */
function vmdl({ name, refs = [], groups = [], mask = 0, sets = [], drawn = [] }: {
  name: string; refs?: string[]; groups?: string[]; mask?: number; sets?: string[][]; drawn?: string[];
}): Buffer {
  return resource([
    ['MDAT', encodeKv3({ obj: [['m_drawCalls', { arr: drawn.map((m): V => ({ obj: [['m_material', str(m)]] })) }]] })],
    ['RERL', rerl(refs)],
    ['DATA', encodeKv3({ obj: [
      ['m_name', str(name)],
      ['m_meshGroups', { arr: groups.map(str) }],
      ['m_nDefaultMeshGroupMask', { int: mask }],
      ['m_materialGroups', { arr: sets.map((mats, i): V => ({ obj: [['m_name', str(String(i))], ['m_materials', { arr: mats.map(str) }]] })) }],
    ] })],
  ]);
}
const facts = (o: Parameters<typeof vmdl>[0]) => modelFacts(vmdl(o))!;

const ES = 'models/heroes/earthshaker';
const ARMS = 'materials/models/items/earthshaker/earthshaker_arcana/arms/earthshaker_arcana_arms.vmat';
const stockBracers = facts({ name: `${ES}/bracers.vmdl`, refs: [`materials/${ES}/bracers.vmat`], groups: ['default_@0_#&es_bracer_right', 'arcana_@0_#&es_bracer_left', 'arcana_@1_#&empty'], mask: 0b11 });
const planetfallBracers = facts({ name: 'models/items/earthshaker/earthshaker_arcana/earthshaker_arcana_bracers.vmdl', refs: [ARMS] });

test("a model's facts: its name, the files it names, the choices it shows, its material sets and what its meshes draw", () => {
  const f = facts({ name: 'Models/X.vmdl', refs: ['materials/a.vmat', 'models/x.vmesh'], groups: ['default_@0_#&body', 'arcana_@0_#&_dummy', 'arcana_@1_#&arms'], mask: 0b101, sets: [['materials/a.vmat'], ['materials/b.vmat']], drawn: ['materials/A.vmat'] });
  assert.equal(f.name, 'models/x.vmdl');
  assert.deepEqual(f.materials, ['materials/a.vmat']);
  assert.deepEqual(f.shown.map((c: { group: string; choice: number }) => `${c.group}@${c.choice}`), ['default@0', 'arcana@1']);
  assert.equal(shownChoice(f, 'arcana'), 1);
  assert.equal(shownChoice(f, 'head'), null, 'no such group');
  assert.deepEqual(f.groups.map((g: { materials: string[] }) => g.materials), [['materials/a.vmat'], ['materials/b.vmat']]);
  assert.deepEqual(f.drawn, ['materials/a.vmat']);
  assert.deepEqual(f.parts, ['body', 'arms'], 'a dummy part says nothing');
  assert.equal(modelFacts(null), null);
  assert.match(modelFacts(Buffer.from('not a model'))!.error!, /./);
});

test("at a pick's stock path: its own model by name, whatever the build changed in it; else the stock model, nothing, or another", () => {
  const want = [planetfallBracers];
  const worn = facts({ name: planetfallBracers.name, refs: [ARMS, 'particles/added.vpcf'] });
  assert.deepEqual(judgeOwnPath({ x: worn, want, stock: stockBracers, base: null }), { ok: true, kind: 'own', detail: planetfallBracers.name });
  assert.equal(judgeOwnPath({ x: null, want, stock: stockBracers, base: null }).kind, 'missing');
  assert.equal(judgeOwnPath({ x: stockBracers, want, stock: stockBracers, base: null }).kind, 'stock');
  assert.equal(judgeOwnPath({ x: facts({ name: 'models/other.vmdl' }), want, stock: stockBracers, base: null }).kind, 'other');
});

test("Planetfall's base at its Bracers' path was the stock bracers compiled again: a base file that is not the part fails", () => {
  // the base names the stock path, as the game's file does, and only the stock material (2026-12-14)
  const baseBracers = facts({ name: `${ES}/bracers.vmdl`, refs: [`materials/${ES}/bracers.vmat`], groups: ['default_@0_#&es_bracer_right'], mask: 1 });
  const v = judgeOwnPath({ x: baseBracers, want: [planetfallBracers], stock: stockBracers, base: baseBracers, textures: () => [] });
  assert.equal(v.kind, 'base-stock');
  assert.equal(v.ok, false);
  // compiled again from the part: it names the part's material
  const rebuilt = facts({ name: `${ES}/bracers.vmdl`, refs: [ARMS] });
  assert.deepEqual(judgeBase({ x: rebuilt, want: [planetfallBracers], stock: stockBracers }), { ok: true, kind: 'base-part', detail: "names the part's materials" });
  // a texture the stock material and the part's both name says nothing (the first audit passed Planetfall's on one)
  const textures = (f: { materials: string[] }) => (f.materials.includes(ARMS) ? ['textures/arms.vtex', 'textures/shared_mask.vtex'] : ['textures/stock.vtex', 'textures/shared_mask.vtex']);
  assert.equal(judgeBase({ x: baseBracers, want: [planetfallBracers], stock: stockBracers, textures }).kind, 'base-stock');
  const ownMaterial = facts({ name: `${ES}/bracers.vmdl`, refs: ['materials/base/arms.vmat'] });
  assert.equal(judgeBase({ x: ownMaterial, want: [planetfallBracers], stock: stockBracers, textures: (f: { materials: string[] }) => (f === ownMaterial ? ['textures/arms.vtex'] : textures(f)) }).kind, 'base-part', "the part's texture under a material of the base's");
  assert.equal(judgeBase({ x: ownMaterial, want: [planetfallBracers], stock: stockBracers }).kind, 'base-unsure');
});

test("a base's empty model at a part's path: fine for a part that draws nothing, invisible for one that draws", () => {
  const empty = facts({ name: 'models/heroes/axe/axe_weapon.vmdl' });
  assert.equal(judgeBase({ x: empty, want: [facts({ name: 'models/items/axe/invisible.vmdl' })], stock: null }).ok, true);
  assert.equal(judgeBase({ x: empty, want: [planetfallBracers], stock: stockBracers }).kind, 'base-empty');
  // Windranger's and Spectre's bases draw the set in the body and empty the slots
  const body = facts({ name: `${ES}/earthshaker.vmdl`, refs: ['materials/body.vmat', ARMS] });
  assert.deepEqual(judgeBase({ x: empty, want: [planetfallBracers], stock: stockBracers, body }), { ok: true, kind: 'base-body', detail: "the base's body carries the part" });
  assert.equal(judgeOwnPath({ x: empty, want: [planetfallBracers], stock: stockBracers, base: empty, body }).ok, true);
});

test('a file named that no pak has fails by its kind; one the game itself misses, and a texture of the game\'s own material, are Valve\'s', () => {
  const pak = new Set(['materials/base/own.vmat_c']);
  const game = new Set(['materials/game.vmat_c', 'models/x.vmesh_c']);
  const has = (p: string) => pak.has(p) || game.has(p);
  const where = { has, inPak: (p: string) => pak.has(p), materialRefs: (m: string) => (m === 'materials/base/own.vmat' ? ['textures/gone.vtex'] : ['textures/also_gone.vtex']) };
  const f = facts({ name: 'models/x.vmdl', refs: ['materials/game.vmat', 'materials/base/own.vmat', 'models/x.vmesh', 'models/gone.vmesh', 'materials/gone.vmat', 'models/valve_gone.vmesh'] });
  const original = facts({ name: 'models/x.vmdl', refs: ['models/valve_gone.vmesh'] });
  assert.deepEqual(unresolved(f, where, original), [
    { kind: 'unresolved-texture', ref: 'textures/gone.vtex (in materials/base/own.vmat)' },
    { kind: 'unresolved-mesh', ref: 'models/gone.vmesh' },
    { kind: 'unresolved-material', ref: 'materials/gone.vmat' },
  ]);
});

test("a style's material set: set 0 has to carry it, and no mesh may draw what it replaces", () => {
  const sets = [['materials/plain.vmat', 'materials/eyes.vmat'], ['materials/gold.vmat', 'materials/eyes.vmat']];
  const want = facts({ name: 'models/x.vmdl', sets, drawn: sets[0] });
  assert.equal(judgeSkin(facts({ name: 'models/x.vmdl', sets: [sets[1], sets[1]], drawn: sets[1] }), want, 1).ok, true);
  assert.equal(judgeSkin(facts({ name: 'models/x.vmdl', sets, drawn: sets[0] }), want, 1).kind, 'style-skin');
  assert.equal(judgeSkin(facts({ name: 'models/x.vmdl', sets: [sets[1], sets[1]], drawn: sets[0] }), want, 1).kind, 'style-skin', 'the mesh still draws the plain one');
  assert.equal(judgeSkin(want, want, 0).ok, true, 'set 0 asks for nothing');
  // Golden Ripper's Reel: the bracer carried inside the hook adds the plain, gold and witness ones after
  const merged = (drawn: string[]) => facts({ name: 'models/x.vmdl', sets: [[...sets[1], 'materials/plain.vmat', 'materials/gold.vmat'], sets[1]], drawn });
  assert.equal(judgeSkin(merged(sets[1]), want, 1).ok, true, "a second model's materials after the set's own");
  assert.equal(judgeSkin(merged([...sets[1], 'materials/plain.vmat']), want, 1).kind, 'style-skin', 'the second model drawn plain');
});

test('an "arcana" body group shows the worn arcana\'s level, or its last choice past it', () => {
  const refit = (mask: number) => facts({ name: 'models/refit.vmdl', groups: ['arcana_@0_#&_dummy', 'arcana_@1_#&arms', 'arcana_@2_#&arms_style1'], mask });
  assert.equal(judgeArcanaGroup(refit(0b001), 1).kind, 'arcana-group', 'the dummy: nothing drawn');
  assert.equal(judgeArcanaGroup(refit(0b010), 1).ok, true);
  assert.equal(judgeArcanaGroup(refit(0b010), 2).kind, 'arcana-group', 'the first style in the second');
  assert.equal(judgeArcanaGroup(stockBracers, 2).kind, 'arcana-group', 'the stock left bracer left on at level 2');
  assert.equal(judgeArcanaGroup(facts({ name: 'models/x.vmdl', groups: ['arcana_@0_#&blade'], mask: 1 }), 2).ok, true, 'a level past the last choice is the last');
  assert.equal(judgeArcanaGroup(planetfallBracers, 1).ok, true, 'no such group');
});

const slot = (s: Record<string, unknown>) => ({ kind: 'item-effect', base: '', equipSlot: '', heroLabel: '', slotLabel: '', label: '', icon: '', ...s });
const SLOTS = ([
  slot({ slot: 'item:earthshaker:head', targetId: '1', heroIds: ['earthshaker'], options: [{ id: '12692', name: 'Planetfall', styles: ['a', 'b'] }] }),
  slot({ slot: 'item:earthshaker:arms', targetId: '2', heroIds: ['earthshaker'], options: [{ id: '34379', name: 'Planetfall - Bracers' }, { id: '500', name: 'Other bracers', styles: ['a', 'b'] }] }),
  slot({ slot: 'item:earthshaker:belt', targetId: '3', heroIds: ['earthshaker'], options: [{ id: '600', name: 'A belt' }] }),
  slot({ slot: 'item:earthshaker:ability_effects_1', targetId: '4', heroIds: ['earthshaker'], abilityFx: 1, options: [{ id: '700', name: 'Fx' }] }),
  slot({ slot: 'item:pudge:persona_selector', targetId: '5', heroIds: ['pudge'], persona: { hero: 'pudge', part: false }, options: [{ id: '13786', name: 'Toy Butcher' }] }),
  slot({ slot: 'item:pudge:weapon_persona_1', targetId: '6', heroIds: ['pudge'], persona: { hero: 'pudge', part: true }, options: [{ id: '800', name: 'Toy cleaver' }] }),
] as unknown) as Parameters<typeof auditPicks>[0];
const BASES = [
  { id: 'planetfall', hero: 'earthshaker', item: '12692', styles: [0], parts: ['12692'] },
  { id: 'planetfall_v2', hero: 'earthshaker', item: '12692', styles: [1], parts: ['12692'] },
  { id: 'the_toy_butcher', hero: 'pudge', item: '13786', parts: ['13786'], persona: true as const },
];
const stockPath = (id: string) => ({ 1: `${ES}/head.vmdl_c`, 2: `${ES}/bracers.vmdl_c`, 3: `${ES}/belt.vmdl_c` } as Record<string, string>)[id] ?? null;
const basePaths = () => new Set([`${ES}/earthshaker.vmdl_c`, `${ES}/bracers.vmdl_c`]);

test('the picks: every item in each style, a persona\'s own items with the persona, and an arcana with each item over its base', () => {
  const picks = auditPicks(SLOTS, { bases: BASES, basePaths, stockPath });
  const keys = picks.map((p) => p.key);
  assert.ok(keys.includes('item:earthshaker:head:12692:0') && keys.includes('item:earthshaker:head:12692:1'), 'the arcana alone in both styles');
  assert.deepEqual(picks.find((p) => p.key === 'item:earthshaker:head:12692:1')!.focus, pickRecord('item:earthshaker:head', '12692', 1));
  assert.equal(pickRecord('item:earthshaker:head', '12692', 1).effectId, 'style-1');
  assert.ok(keys.includes('item:earthshaker:ability_effects_1:700:0'));
  const cleaver = picks.find((p) => p.focus.itemId === '800')!;
  assert.deepEqual(cleaver.records.map((r) => r.itemId), ['13786', '800'], 'with the persona picked');
  // the bracers' path is the base's; the belt's is not, so the belt does not meet it
  const combos = picks.filter((p) => p.combo).map((p) => p.key);
  assert.deepEqual(combos.sort(), [
    'planetfall:0:item:earthshaker:arms:34379:0', 'planetfall:0:item:earthshaker:arms:500:0',
    'planetfall_v2:1:item:earthshaker:arms:34379:0', 'planetfall_v2:1:item:earthshaker:arms:500:0', 'planetfall_v2:1:item:earthshaker:arms:500:1',
  ]);
  assert.deepEqual(picks.find((p) => p.key === 'planetfall_v2:1:item:earthshaker:arms:500:1')!.records.map((r) => r.effectId), ['style-1', 'style-1']);
  assert.equal(auditPicks(SLOTS, { bases: BASES, basePaths, stockPath, item: (id: string) => id === '34379' }).length, 3, 'the item alone and over both bases');
  assert.equal(auditPicks(SLOTS, { bases: BASES, basePaths: () => null, stockPath, combos: true }).filter((p) => p.combo).length, 0, 'no base here, no combination');
});

test('the ranking: weight times picks broken, one cause however many picks it breaks', () => {
  const pick = (key: string, hero = 'earthshaker') => ({ key, hero, focus: pickRecord('item:x', key) });
  const results = [
    { pick: pick('a'), mode: 'files', findings: [{ kind: 'unresolved-other', path: 'p', detail: 'x.vanim' }] },
    { pick: pick('b'), mode: 'files', findings: [{ kind: 'unresolved-other', path: 'p', detail: 'x.vanim' }] },
    { pick: pick('c'), mode: 'table', findings: [{ kind: 'base-stock', path: 'q', detail: 'stock' }] },
  ];
  const ranked = rankKinds(results);
  assert.deepEqual(ranked.map((k) => [k.kind, k.score, k.causes.size]), [['base-stock', 3, 1], ['unresolved-other', 2, 1]]);
});

test('a table cell keeps a backslash and a pipe as written, and a line break does not split the row', () => {
  const kind = 'base-stock';
  const results = [{ pick: { key: 'a', hero: 'x', focus: pickRecord('item:x', 'a'), context: 'a\\|b' }, mode: 'files', findings: [{ kind, path: 'p\\q', detail: 'r|s\nt' }] }];
  const row = markdown(rankKinds(results), { title: 't', facts: [] }).split('\n').find((l) => l.startsWith('| x |'));
  assert.ok(row, 'the row is there');
  assert.ok(row.includes('a\\\\\\|b'), 'a backslash doubled, then the pipe escaped after it');
  assert.ok(row.includes('p\\\\q') && row.includes('r\\|s t'), 'the path and the detail as written');
});

test("the table's pak keeps the first file of a path, every pick's ahead of the bases'", () => {
  const out = tableEntries([{ assets: [entryAt('a.txt', Buffer.from('pick'))] }, { assets: [entryAt('a.txt', Buffer.from('second'))] }], [entryAt('a.txt', Buffer.from('base')), entryAt('b.txt', Buffer.from('base b'))]);
  assert.deepEqual(out.map((e) => e.data.toString()), ['pick', 'base b']);
});
