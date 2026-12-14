/* An arcana's level in its hero's models without the item table (src/item-files-arcana.ts): the
 * game sets each worn model's "arcana" body group from the hero_base item's arcana_level, which only
 * the table has. In the picks' pak Planetfall's own pieces showed their dummy (nothing) and every
 * other bracer and totem its left bracer and saddle (npm run pick-audit, 2026-12-14). On a game tree
 * made here. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk, entryAt, entryPath, type VpkEntry } from '../src/vpk.ts';
import { itemFilesSteps } from '../src/item-files.ts';
import { arcanaChoices } from '../src/item-files-arcana.ts';
import { drain } from '../src/steps.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import { modelFacts, shownChoice } from '../tools/pick-audit/model-facts.mjs';

const ES = 'models/heroes/earthshaker';
// a mask of 1 as the game's refit holds it, its type alone with no bytes
const model = (name: string, groups: string[], mask: number) => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
  ['m_name', { str: name }], ['m_meshGroups', { arr: groups.map((g): V => ({ str: g })) }], ['m_nDefaultMeshGroupMask', mask === 1 ? { i64one: true } : { i64: mask }],
] })]]);
// the stock bracers and totem: their left bracer and saddle at choice 0, nothing at 1 and 2
const STOCK_BRACERS = model(`${ES}/bracers.vmdl`, ['default_@0_#&es_bracer_right', 'arcana_@0_#&es_bracer_left', 'arcana_@1_#&empty', 'arcana_@2_#&empty_copy'], 0b0011);
const STOCK_TOTEM = model(`${ES}/totem.vmdl`, ['default_@0_#&totem_model', 'arcana_@0_#&es_saddle_model', 'arcana_@1_#&empty'], 0b011);
// Planetfall's bracers as its base wears them: nothing at 0, each style's arms at 1 and 2
const REFIT = model('models/items/earthshaker/earthshaker_arcana/earthshaker_arcana_bracers_refit.vmdl', ['arcana_@0_#&_dummy', 'arcana_@1_#&earthshaker_arcana_arms', 'arcana_@2_#&earthshaker_arcana_arms_style1'], 0b001);

const item = (id: string, lines: string[]) => [`\t\t"${id}"`, '\t\t{', ...lines.map((l) => `\t\t\t${l}`), '\t\t}'].join('\n');
const USED = '"used_by_heroes"\t{ "npc_dota_hero_earthshaker"\t"1" }';
const TABLE = ['"items_game"', '{', '\t"items"', '\t{',
  item('100', ['"name"\t"Bracers"', '"prefab"\t"default_item"', '"item_slot"\t"arms"', `"model_player"\t"${ES}/bracers.vmdl"`, USED]),
  item('101', ['"name"\t"Totem"', '"prefab"\t"default_item"', '"item_slot"\t"weapon"', `"model_player"\t"${ES}/totem.vmdl"`, USED]),
  '\t}', '}', ''].join('\n');

/** A pick's block as the builder writes it: its chosen style made its first. */
const block = (id: string, visuals: string) => `"${id}"\n{\n\t"name"\t"x"\n\t${USED}\n\t"visuals"\n\t{\n${visuals}\n\t}\n}\n`;
const level = (n: number, style?: number) => `"asset_modifier"\n{\n"type"\t"arcana_level"\n"level"\t"${n}"\n${style === undefined ? '' : `"style"\t"${style}"\n`}}\n`;
const planetfall = (n: number) => ({ id: '200', block: block('200', level(n)), assets: [], item: true, own: null });
const bracers = (visuals = '') => ({ id: '100', block: block('100', visuals), assets: [entryAt(`${ES}/bracers.vmdl_c`, REFIT)], item: true, own: `${ES}/bracers.vmdl_c` });

function game(t: TestContext): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-files-arcana-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt('scripts/items/items_game.txt', Buffer.from(TABLE)), entryAt(`${ES}/bracers.vmdl_c`, STOCK_BRACERS), entryAt(`${ES}/totem.vmdl_c`, STOCK_TOTEM),
  ]));
  return dir;
}
const shown = (entries: VpkEntry[], at: string) => {
  const e = entries.find((x) => entryPath(x).toLowerCase() === at);
  return e ? shownChoice(modelFacts(e.data), 'arcana') : 'not in the pak';
};

test("with Planetfall picked, its bracers show the style's arms and the stock totem drops its saddle", (t: TestContext) => {
  const dir = game(t);
  for (const n of [1, 2]) {
    const { entries } = drain(itemFilesSteps([planetfall(n), bracers()], [], dir));
    assert.equal(shown(entries, `${ES}/bracers.vmdl_c`), n, `level ${n}: style ${n - 1}'s arms, not the dummy`);
    assert.equal(shown(entries, `${ES}/totem.vmdl_c`), 1, "the game's totem, with its last choice past level 1");
  }
});

test('without an arcana nothing changes: the stock look keeps its saddle, a pick its own default', (t: TestContext) => {
  const { entries } = drain(itemFilesSteps([bracers()], [], game(t)));
  assert.equal(shown(entries, `${ES}/bracers.vmdl_c`), 0);
  assert.equal(shown(entries, `${ES}/totem.vmdl_c`), 'not in the pak');
});

test("an arcana's level is its chosen style's, and an item's own choice of the group wins", (t: TestContext) => {
  const dir = game(t);
  // the second style's entry, left in a block worn in its first style, is not the pick's
  const twoStyles = { ...planetfall(1), block: block('200', `${level(1, 0)}${level(2, 1)}`) };
  assert.equal(shown(drain(itemFilesSteps([twoStyles, bracers()], [], dir)).entries, `${ES}/bracers.vmdl_c`), 1);
  const own = `"asset_modifier"\n{\n"type"\t"bodygroup_visibility"\n"asset"\t"${ES}/bracers.vmdl"\n"modifier"\t"arcana"\n"value"\t"0"\n}\n`;
  assert.equal(shown(drain(itemFilesSteps([planetfall(2), bracers(own)], [], dir)).entries, `${ES}/bracers.vmdl_c`), 0);
});

test("a base's model takes the level as the game's does, and a hero not worn with the arcana is left alone", () => {
  const base = new Map([[`${ES}/totem.vmdl_c`, STOCK_TOTEM]]);
  const choices = arcanaChoices([planetfall(1), { block: block('300', level(2)), item: false }], () => TABLE, (at) => base.get(at), () => null);
  assert.deepEqual([...choices], [[`${ES}/totem.vmdl_c`, new Map([['arcana', 1]])]], "the bracers are not here; a persona's table pick says nothing");
  assert.equal(arcanaChoices([bracers()], () => { throw new Error('read only with a level'); }, () => null, () => null).size, 0);
});
