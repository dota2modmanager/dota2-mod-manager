/* What match mode holds back (src/match-hold.ts) and the file it gives Dota (src/match-gsi.ts). The
 * Tauri build's match_hold.rs and gsi.rs tests, ported. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { asBuilt, heldCount, looksOf, slotHeroes, storedTargets, targets } from '../src/match-hold.ts';
import { cfgText, launchFlag, parse, ports, PORT, PORT_SPAN } from '../src/match-gsi.ts';
import type { LibRecord } from '../src/types.ts';

const pick = (slot: string, enabled = true) => ({ id: slot, name: slot, categoryId: 'cosmetic', slot, itemId: '1', enabled, files: [] }) as unknown as LibRecord;
const settings = (o: Record<string, unknown>) => ({ get: (k: string) => o[k] ?? null });

test("a slot names the heroes it dresses, and a slot of nobody's none", () => {
  assert.deepEqual(slotHeroes('item:luna:head'), ['luna']);
  assert.deepEqual(slotHeroes('item:axe+npc_dota_hero_lina:weapon'), ['axe', 'lina']);
  assert.deepEqual(slotHeroes('item::courier'), []);
  assert.deepEqual(slotHeroes('hud'), []);
});

test('the targets are the plan, else the one hero, and none with match mode off', () => {
  assert.deepEqual(storedTargets(settings({ matchPlanHeroes: ['luna', 'luna', 'npc_dota_hero_axe'], matchHero: 'lina' })), ['luna', 'axe']);
  assert.deepEqual(storedTargets(settings({ matchPlanHeroes: [], matchHero: 'lina' })), ['lina']);
  assert.deepEqual(targets(settings({ matchHero: 'lina' })), []);
  assert.deepEqual(targets(settings({ matchMode: true, matchHero: 'lina' })), ['lina']);
});

test("as built, every other hero's picks are off and marked, and the library's own are untouched", () => {
  const records = [pick('item:luna:head'), pick('item:axe:head'), pick('item:axe:back', false), pick('item::courier'), { id: 'm', name: 'm', categoryId: 'hud' } as unknown as LibRecord];
  const built = asBuilt(records, settings({ matchMode: true, matchHero: 'luna' }));
  assert.deepEqual(built.map((r) => [r.enabled, (r as { heldForMatch?: boolean }).heldForMatch ?? false]), [[true, false], [false, true], [false, false], [true, false], [undefined, false]]);
  assert.equal(records[1]!.enabled, true);
  assert.equal(heldCount(records, 'luna'), 1);
  assert.equal(looksOf(records, 'axe'), 1);
  assert.equal(asBuilt(records, settings({ matchHero: 'luna' }))[1]!.enabled, true, 'match mode off holds nothing');
});

test("the file asks for the match, never the player's section, and the ports start at the last one", () => {
  const text = cfgText(53177, 'tok');
  assert.ok(text.includes('"http://127.0.0.1:53177/"'));
  assert.ok(text.includes('"tok"'));
  assert.ok(!text.includes('"player"'));
  assert.equal(ports(null)[0], PORT);
  assert.equal(ports(PORT + 3)[0], PORT + 3);
  assert.equal(new Set(ports(PORT + 3)).size, PORT_SPAN);
  assert.equal(ports(80)[0], PORT, 'a port outside the span is not tried');
});

test('a report needs the token, and its hero is a hero', () => {
  const body = { map: { game_state: 'X', matchid: 5 }, hero: { id: 1, name: 'npc_dota_hero_luna' }, auth: { token: 't' } };
  assert.equal(parse(JSON.stringify(body), 'other'), null);
  assert.equal(parse('not json', 't'), null);
  const r = parse(JSON.stringify(body), 't')!;
  assert.equal(r.hero, 'npc_dota_hero_luna');
  assert.equal(r.matchId, '5');
  assert.ok(!r.sections.includes('auth'));
  assert.equal(parse(JSON.stringify({ ...body, hero: { name: 'npc_dota_hero_' } }), 't')!.hero, null);
});

test("Steam's launch options say whether Dota is started with the flag", () => {
  assert.equal(launchFlag('-novid -gamestateintegration', true), true);
  assert.equal(launchFlag('-novid', true), false);
  assert.equal(launchFlag(null, false), null);
});
