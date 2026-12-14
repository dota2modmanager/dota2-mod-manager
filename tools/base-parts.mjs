#!/usr/bin/env node
/**
 * Which arcana bases carry a stock model at the path of one of their own parts (src/arcana-bases.ts).
 *
 *   npm run base-parts
 *   npm run base-parts -- --bases <...>/hero-base-fixes/src --game "<...>/dota 2 beta/game"
 *
 * A pick of a base's part leaves the base's file at that slot's stock path (withoutBaseFiles): the
 * base is meant to have the part, fixed, there. Planetfall's had Earthshaker's stock totem and
 * bracers instead, compiled before Valve split the set into pieces, so Planetfall Weapon and Bracers
 * showed up in game as the stock red totem and bracers (2026-12-14).
 *
 * For every base and every stock item of its hero, a model the base has at that item's path is:
 *   stock  every material it names is one the game's stock model names
 *   empty  it names no material (a persona's hidden slot)
 *   own    it names some other material: the part's, or one made for the base
 * A stock model at the slot of one of the base's parts is a problem, and the run exits 1.
 *
 * Read only: the base files and the game's pak01 are read, nothing is written.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (name) => { const i = process.argv.indexOf(name); return i === -1 ? null : process.argv[i + 1]; };

const settingsGame = () => {
  const dirs = [process.env.APPDATA, path.join(os.homedir(), '.config')].filter(Boolean);
  for (const d of dirs) {
    try { return JSON.parse(fs.readFileSync(path.join(d, 'Dota 2 Mod Manager', 'settings.json'), 'utf8')).dotaGamePath; } catch { /* next */ }
  }
  return null;
};
const game = arg('--game') || settingsGame();
// the assets repository sits beside this one; a worktree of it sits beside it too
const bases = arg('--bases') || [path.join(root, '..', 'hero-base-fixes', 'src'), path.join(root, '..', '..', 'hero-base-fixes', 'src')].find((d) => fs.existsSync(d));
if (!game || !bases) {
  console.error('usage: npm run base-parts -- [--bases <...>/hero-base-fixes/src] [--game "<...>/dota 2 beta/game"]');
  process.exit(2);
}

const { ARCANA_BASES } = await import('../src/arcana-bases.ts');
const { readGameSchema, listItems } = await import('../src/schema-items.ts');
const { itemVisuals } = await import('../src/item-visuals.ts');
const { sharedVpkIndex } = await import('../src/vpk.ts');
const { references } = await import('../src/resource.ts');

const { text } = readGameSchema(game);
const pak = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
const compiled = (model) => `${model.toLowerCase().replace(/\\/g, '/')}_c`;
const materials = (file) => (file ? references(file).filter((r) => r.endsWith('.vmat')) : []);
const short = (m) => m.replace(/^materials\//, '');
// a weapon's slot is the table's default, so most stock weapons and many parts write none
const slotOf = (slot) => slot || 'weapon';

// every hero's stock items: their slot and model, as the table has them
const stock = new Map();
for (const i of listItems(text)) {
  if (i.prefab !== 'default_item' || !i.model) continue;
  for (const hero of itemVisuals(text, i.id)?.heroes ?? []) {
    const h = hero.replace(/^npc_dota_hero_/, '');
    stock.set(h, [...(stock.get(h) ?? []), { id: i.id, slot: slotOf(i.slot), model: compiled(i.model) }]);
  }
}

let problems = 0;
for (const base of ARCANA_BASES) {
  const dir = path.join(bases, base.id);
  if (!fs.existsSync(dir)) { console.log(`${base.id}: no folder in ${bases}`); continue; }
  const parts = base.parts.map((id) => ({ id, v: itemVisuals(text, id) }));
  const lines = [];
  for (const s of stock.get(base.hero) ?? []) {
    const file = path.join(dir, s.model);
    if (!fs.existsSync(file)) continue;
    const data = fs.readFileSync(file);
    const game = pak.read(s.model);
    const have = materials(data);
    const stockMats = new Set(materials(game));
    const kind = !have.length ? 'empty' : have.every((m) => stockMats.has(m)) ? 'stock' : 'own';
    const mine = parts.filter((p) => p.v && slotOf(p.v.slot) === s.slot);
    const bad = kind === 'stock' && mine.length > 0;
    if (bad) problems++;
    const who = mine.length ? `part ${mine.map((p) => `${p.id} ${p.v.name}`).join(', ')}` : 'no part: a pick goes over it';
    lines.push(`  ${bad ? 'STOCK!' : kind.padEnd(6)} ${s.slot.padEnd(9)} ${s.model}  (${who})`);
    lines.push(`         names ${have.map(short).join(', ') || '-'}${game?.equals(data) ? "  (the game's own file)" : ''}`);
    if (bad) for (const p of mine) lines.push(`         ${p.id}'s own model names ${materials(pak.read(compiled(p.v.model))).map(short).join(', ') || '-'}`);
  }
  console.log(`${base.id} (${base.hero}, parts ${base.parts.join(' ')})`);
  console.log(lines.length ? lines.join('\n') : '  nothing at a stock item path');
}
console.log(problems ? `\n${problems} part path(s) carry the stock model: a pick of that part shows the stock item in game` : '\nno base has a stock model at a part\'s path');
process.exit(problems ? 1 : 0);
