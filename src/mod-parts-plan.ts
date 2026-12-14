/**
 * Which item each piece of a hero pack is, and the pack without the items switched off
 * (src/mod-parts.ts). A piece is an item's by its materials (src/mod-parts-game.ts); an item off has
 * its draw calls cut out of every model (src/model-parts.ts), its rows out of a model's particle
 * list and the ability files it swaps out of the pack; an arcana's own body off is the hero's own
 * again, with the items still on sewn into it. From main's `crates/mm-core/src/install/mod_parts.rs`.
 */
import { t } from './i18n.ts';
import { slotDisplayLabel } from './item-builder-slots.ts';
import { mergedModel } from './model-merge.ts';
import { modelParticleEntries, withMoreParticles, withoutParticles } from './model-particles.ts';
import { materialsDrawn, withoutMaterials } from './model-parts.ts';
import { bodily, heroFolder, isBodyModel, isModel, push, readGame, type Game, type Known } from './mod-parts-game.ts';
import { crc32 } from './vpk-write.ts';
import { entryPath, type VpkEntry, type VpkIndex } from './vpk-read.ts';

/** An item inside a pack, for the window: switched on or off as one. */
export interface Part {
  /** `item:<id>`, `mat:<folder>` for a piece the game has no item for, `empty:<slot>` for a slot the pack only empties */
  key: string;
  itemId: string | null;
  name: string;
  slot: string;
  slotLabel: string;
  image: string;
  /** the hero it is worn by, for a pack of several */
  hero: string;
  /** sewn into a hero's body */
  inBody: boolean;
  /** a model of its own: at its slot's path, its item's, or one the pack adds */
  inSlot: boolean;
  /** the game's files of abilities it puts its own in place of, and effects it creates on the hero */
  fx: number;
  on: boolean;
}

/** What switching parts off does to the files of the pack. */
interface Plan {
  parts: Part[];
  /** part -> its model in the game, to sew it into a body again */
  models: Map<string, string>;
  /** part -> (model, material) pieces */
  pieces: Map<string, [string, string][]>;
  /** slot -> empty models at that slot's paths */
  empties: Map<string, string[]>;
  emptyHero: Map<string, string>;
  /** part -> files of the pack that go with it (an ability's effect or icon it replaces) */
  files: Map<string, string[]>;
  /** part -> (model, particle) rows of a model's particle list that are the item's effect */
  cfg: Map<string, [string, string][]>;
  /** part (an arcana that changes the body) -> the bodies drawn as that arcana's */
  bodies: Map<string, string[]>;
}

/** A slot as the person reads it; a persona's (`armor_persona_1`) as the plain slot, marked. */
function slotLabel(slot: string): string {
  const m = /^(.+)_persona_(\d+)$/.exec(slot);
  return m ? t('{0} · персона', slotDisplayLabel(m[1])) : slotDisplayLabel(slot);
}

const folderOf = (material: string) => {
  const dir = material.includes('/') ? material.slice(0, material.lastIndexOf('/')) : material;
  return dir.split('/').pop() || dir;
};

const itemPart = (k: Known): Part => ({
  key: `item:${k.id}`, itemId: k.id, name: k.name, slot: k.slot, slotLabel: slotLabel(k.slot), image: k.image,
  hero: k.hero, inBody: false, inSlot: false, fx: 0, on: true,
});

function makePlan(entries: VpkEntry[], game: Game, pak01: VpkIndex): Plan {
  const plan: Plan = { parts: [], models: new Map(), pieces: new Map(), empties: new Map(), emptyHero: new Map(), files: new Map(), cfg: new Map(), bodies: new Map() };
  const index = new Map<string, number>();
  const add = (part: Part, model = ''): Part => {
    let at = index.get(part.key);
    if (at === undefined) { at = plan.parts.push(part) - 1; index.set(part.key, at); if (model) plan.models.set(part.key, model); }
    return plan.parts[at];
  };
  const hasPart = (i: number) => index.has(`item:${game.items[i].id}`);
  // bodies that draw what is not the hero's and no item's: an arcana's own body
  const foreign = new Set<string>();
  for (const e of entries) {
    const p = entryPath(e);
    if (!isModel(p)) continue;
    let mats: string[];
    try { mats = materialsDrawn(e.data); } catch { continue; }
    const own = game.byModel.get(p);
    const body = isBodyModel(p);
    if (!mats.length) {
      // the invisible box a slot is emptied with, at one of the game's own slot paths
      if (own !== undefined && pak01.has(p)) {
        const k = game.items[own];
        push(plan.empties, k.slot, p);
        if (!plan.emptyHero.has(k.slot)) plan.emptyHero.set(k.slot, k.hero);
      }
      continue;
    }
    for (const m of mats) {
      if (game.body.has(m)) continue;
      const item = game.byMaterial.get(m);
      // a body, or a model that is no item's, only gives up the items it carries: what else a body
      // draws is the body, an arcana's own torso among it, which no item of the table names
      if (item === undefined && (bodily(m) || body || own === undefined)) {
        if (body && !bodily(m)) foreign.add(p);
        continue;
      }
      let part: Part;
      if (item !== undefined) part = add(itemPart(game.items[item]), game.items[item].model);
      else {
        // a material of the author's own: its folder names it, the slot the model's path says
        const slot = own !== undefined ? game.items[own].slot : '';
        const folder = folderOf(m);
        part = add({
          key: `mat:${folder}`, itemId: null, name: folder.replace(/_/g, ' '), slot,
          slotLabel: slot ? slotLabel(slot) : t('Своё'), image: '',
          hero: own !== undefined ? game.items[own].hero : '', inBody: false, inSlot: false, fx: 0, on: true,
        });
      }
      if (body) part.inBody = true; else part.inSlot = true;
      push(plan.pieces, part.key, [p, m]);
    }
  }
  // the effects an item creates, listed on a model of the hero: of the items that create one, the
  // item in the pack whose own piece that model carries, else the one item of them in the pack, else
  // the only one there is; a row many items could have put there and none in the pack stays
  for (const e of entries) {
    const p = entryPath(e);
    if (!isModel(p)) continue;
    for (const l of modelParticleEntries(e.data)) {
      const raw = game.creates.get(l.path);
      if (!raw) continue;
      const cands = raw.filter((v, i) => i === 0 || raw[i - 1] !== v);
      const keyOf = (i: number) => `item:${game.items[i].id}`;
      const here = cands.filter((i) => (plan.pieces.get(keyOf(i)) ?? []).some(([m]) => m === p));
      const there = cands.filter(hasPart);
      const pick = here.length === 1 ? here[0] : there.length === 1 ? there[0] : cands.length === 1 ? cands[0] : undefined;
      if (pick === undefined) continue;
      const part = add(itemPart(game.items[pick]), game.items[pick].model);
      part.fx++;
      push(plan.cfg, part.key, [p, l.path]);
    }
  }
  // an ability's effect or icon at the game's path: the item's whose file it is, by its bytes, else
  // the one item that swaps that file and is in the pack already
  for (const e of entries) {
    const p = entryPath(e);
    const cands = game.swaps.get(p);
    if (!cands) continue;
    const byBytes = cands.find(([, own]) => { const b = pak01.read(own); return !!b && crc32(b) === e.crc; })?.[0];
    const there = [...new Set(cands.map((c) => c[0]).filter(hasPart))];
    const pick = byBytes ?? (there.length === 1 ? there[0] : undefined);
    if (pick === undefined) continue;
    const part = add(itemPart(game.items[pick]), game.items[pick].model);
    part.fx++;
    push(plan.files, part.key, p);
  }
  // an arcana's own body: the hero's arcana that changes the body (slot hero_base), the one in the
  // pack, else the only one the hero has; switched off, the hero's own body is back
  for (const body of [...foreign].sort()) {
    const f = heroFolder(body);
    const hero = f ? game.folderHero.get(f) : undefined;
    if (!hero) continue;
    const arcanas = game.items.map((_, i) => i).filter((i) => game.items[i].slot === 'hero_base' && game.items[i].heroes.includes(hero));
    const present = arcanas.filter(hasPart);
    const pick = present.length === 1 ? present[0] : arcanas.length === 1 ? arcanas[0] : undefined;
    if (pick === undefined || !pak01.has(body)) continue;
    const part = add(itemPart(game.items[pick]), game.items[pick].model);
    part.inBody = true;
    push(plan.bodies, part.key, body);
  }
  // a slot only emptied, with no item of the pack in it: a part of its own
  const slots = new Set(plan.parts.map((p) => p.slot));
  for (const slot of [...plan.empties.keys()].filter((s) => !slots.has(s)).sort()) {
    plan.parts.push({
      key: `empty:${slot}`, itemId: null, name: t('Пустой слот'), slot, slotLabel: slotLabel(slot), image: '',
      hero: plan.emptyHero.get(slot) ?? '', inBody: false, inSlot: true, fx: 0, on: true,
    });
  }
  const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  plan.parts.sort((a, b) => cmp(a.slot, b.slot) || cmp(a.name, b.name));
  return plan;
}

/** The hero's own body in place of an arcana's, from the game, with the items of the pack that are
 *  still on and were sewn into the arcana's body sewn into it again and their effects listed on it;
 *  null when the game has no such body, and then the pack's goes. */
function ownBody(p: string, plan: Plan, off: Set<string>, pak01: VpkIndex): Buffer | null {
  const stock = pak01.read(p);
  if (!stock) return null;
  let body: Buffer = stock;
  for (const part of plan.parts) {
    if (off.has(part.key)) continue;
    const model = plan.models.get(part.key);
    if (!model || !(plan.pieces.get(part.key) ?? []).some(([m]) => m === p)) continue;
    const item = pak01.read(model);
    let next: Buffer | null = null;
    try { next = item ? mergedModel(body, item) : null; } catch { /* a body this cannot sew into stays as the game's */ }
    if (next) body = next;
  }
  const effects = plan.parts
    .filter((part) => !off.has(part.key))
    .flatMap((part) => plan.cfg.get(part.key) ?? [])
    .filter(([m]) => m === p)
    .map(([, fx]) => fx);
  if (effects.length) body = withMoreParticles(body, effects) ?? body;
  return body;
}

/** The pack's entries with the parts in `off` taken out. */
function trimmed(entries: VpkEntry[], plan: Plan, off: Set<string>, pak01: VpkIndex): VpkEntry[] {
  const cut = new Map<string, Set<string>>();
  const dropped = new Set<string>();
  const unlisted = new Map<string, string[]>();
  const reborn = new Set<string>();
  for (const key of off) {
    for (const [model, material] of plan.pieces.get(key) ?? []) {
      const s = cut.get(model) ?? new Set<string>();
      s.add(material);
      cut.set(model, s);
    }
    for (const f of plan.files.get(key) ?? []) dropped.add(f);
    for (const [model, particle] of plan.cfg.get(key) ?? []) push(unlisted, model, particle);
    for (const b of plan.bodies.get(key) ?? []) reborn.add(b);
  }
  for (const [slot, files] of plan.empties) {
    const parts = plan.parts.filter((p) => p.slot === slot);
    if (parts.length && parts.every((p) => off.has(p.key))) for (const f of files) dropped.add(f);
  }
  const out: VpkEntry[] = [];
  for (const e of entries) {
    const p = entryPath(e);
    if (dropped.has(p)) continue;
    let data: Buffer;
    let changed = false;
    if (reborn.has(p)) {
      const b = ownBody(p, plan, off, pak01);
      if (!b) continue;
      data = b;
      changed = true;
    } else {
      data = e.data;
      const mats = cut.get(p);
      const next = mats ? withoutMaterials(data, mats) : null;
      if (next) {
        // nothing of it left to draw at one of the game's paths: the game's own file is back
        if (!materialsDrawn(next).length && pak01.has(p)) continue;
        data = next;
        changed = true;
      }
      const drop = unlisted.get(p);
      const fewer = drop ? withoutParticles(data, drop) : null;
      if (fewer) { data = fewer; changed = true; }
    }
    out.push(changed ? { ...e, data, crc: crc32(data), preload: Buffer.alloc(0) } : e);
  }
  return out;
}

/** Entries with their preload bytes ahead of their data, so each holds its whole file. */
const whole = (entries: VpkEntry[]) =>
  entries.map((e) => (e.preload.length ? { ...e, data: Buffer.concat([e.preload, e.data]), preload: Buffer.alloc(0) } : e));

/** A pack's parts with their switches, read from the pack as it was installed. */
export function partsOf(all: VpkEntry[], table: string, pak01: VpkIndex, off: Set<string>): Part[] {
  const entries = whole(all);
  const game = readGame(table, pak01, entries.map(entryPath));
  return makePlan(entries, game, pak01).parts.map((p) => ({ ...p, on: !off.has(p.key) }));
}

/** The pack with the parts in `off` taken out, and its parts with their switches. */
export function trimPack(all: VpkEntry[], table: string, pak01: VpkIndex, off: Set<string>): { parts: Part[]; entries: VpkEntry[]; off: Set<string> } {
  const entries = whole(all);
  const game = readGame(table, pak01, entries.map(entryPath));
  const plan = makePlan(entries, game, pak01);
  const keys = new Set(plan.parts.map((p) => p.key));
  const kept = new Set([...off].filter((k) => keys.has(k)));
  return { parts: plan.parts.map((p) => ({ ...p, on: !kept.has(p.key) })), entries: kept.size ? trimmed(entries, plan, kept, pak01) : entries, off: kept };
}
