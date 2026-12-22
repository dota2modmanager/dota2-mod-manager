/* Equipment metadata used to build the desktop preview. */
import { blockBounds, eachChild, findItem, itemFields, listItems } from './schema.ts';
import { itemHeroes } from './item-builder-slots.ts';
import type { VpkIndex } from './vpk.ts';
import { itemEffectPatch } from './item-builder.ts';
import { isStockTerrorbladeBlade } from './hero-particle-styles.ts';
import { heroLoadoutParticles } from './particle-spec.ts';
import { normalizeAssetPath } from './item-builder-assets.ts';
import { isSelectorSlot, personaLayouts } from './item-builder-personas.ts';
import type { LibRecord } from './types.ts';
export { wornSkin } from './item-builder-assets.ts';

/** A preview slot with its stock item and an optional unsaved selection. */
export type PreviewSlot = { slot: string; stock: string; tryOn?: { itemId: string; effectId: string; targetItemId?: string } };

/**
 * The model an item puts on in the style picked, and the body it swaps the hero for. The build
 * copies the item's model over the stock one (`stock`); its other copies are particles and other
 * units' models, which the hero does not wear.
 */
export function itemModel(text: string, itemId: string, key: string | undefined, hero: string, stock: string | null, targetItemId?: string): { model: string | null; body: string | null; block?: string; replacements?: Map<string, string> } {
  let body: string | null = null;
  try {
    const patch = itemEffectPatch(text, itemId, key || '', targetItemId);
    const copies = patch.assetCopies;
    const replacements = new Map(copies.flatMap((c) => 'to' in c && /\.vpcf$/i.test(c.to)
      ? [[c.to.toLowerCase(), c.from.toLowerCase()] as const] : []));
    body = copies.find((c) => 'hero' in c && c.hero === hero)?.from ?? null;
    const own = stock ? copies.find((c) => 'to' in c && normalizeAssetPath(c.to) === normalizeAssetPath(stock))?.from : null;
    // an arcana that is the whole hero puts on nothing besides its body
    const item = findItem(text, itemId);
    const model = own || (item && itemFields(text, item).get('model_player')) || null;
    return { model, body, block: patch.block, replacements };
  } catch { /* an item the table has lost: its block's own model, if any */ }
  const item = findItem(text, itemId);
  return { model: item ? itemFields(text, item).get('model_player') || null : null, body };
}

/** Resolve the model for a library pick, including its optional replacement target. */
export function itemModelForPick(text: string, pick: Pick<LibRecord, 'itemId' | 'effectId' | 'targetItemId'>, hero: string, stock: string | null) {
  return itemModel(text, String(pick.itemId), pick.effectId, hero, stock, pick.targetItemId);
}

/** A material group explicitly addressed to the hero body, even on a wearable. */
export function bodySkinFor(visuals: string, hero: string, model: string, implicitBody = false): number | undefined {
  let skin: number | undefined;
  eachChild(visuals, blockBounds(visuals, 0), modifier => {
    if (!modifier.isBlock || !/^asset_modifier\d*$/i.test(modifier.key)) return;
    const fields = new Map<string, string>();
    eachChild(visuals, modifier.body, f => { if (!f.isBlock) fields.set(f.key.toLowerCase(), f.value); });
    const target = normalizeAssetPath(fields.get('asset')).replace(/_c$/, '');
    const value = fields.get('skin');
    if (fields.get('type')?.toLowerCase() === 'model_skin' && (fields.get('style') ?? '0') === '0' &&
        (target === hero || target === 'npc_dota_hero_' + hero || target === model || (!target && implicitBody)) && value !== undefined && /^\d+$/.test(value)) skin = Number(value);
  });
  return skin;
}

/**
 * The arcana level an item gives the hero worn in `style`: its "arcana_level" modifier for that
 * style, or one for every style; 0 for none. Planetfall is level 1 in its first style and 2 in its
 * second, and the game takes every worn model's "arcana" body group to that choice
 * (src/model-bodygroups.ts arcanaGroups).
 */
export function arcanaLevel(visuals: string | null, style: number): number {
  let level = 0;
  if (visuals) eachChild(visuals, blockBounds(visuals, 0), modifier => {
    if (!modifier.isBlock || !/^asset_modifier\d*$/i.test(modifier.key)) return;
    const fields = new Map<string, string>();
    eachChild(visuals, modifier.body, f => { if (!f.isBlock) fields.set(f.key.toLowerCase(), f.value); });
    const at = fields.get('style');
    if (fields.get('type')?.toLowerCase() === 'arcana_level' && (at === undefined || Number(at) === style)) level = Math.max(level, Number(fields.get('level')) || 0);
  });
  return level;
}

/**
 * The body an item's "entity_model" modifier puts the hero in: a persona's, which the item's own
 * copies leave out because a persona goes on through its base (src/item-builder-personas.ts).
 */
export function entityModel(block: string, hero: string): string | null {
  for (const m of block.matchAll(/"asset_modifier\d*"\s*\{([^{}]*)\}/gi)) {
    const field = (k: string) => new RegExp(`"${k}"\\s+"([^"]*)"`, 'i').exec(m[1])?.[1];
    if (field('type')?.toLowerCase() === 'entity_model' && (field('style') ?? '0') === '0' && field('asset') === hero && /\.vmdl$/i.test(field('modifier') || '')) return field('modifier')!;
  }
  return null;
}

/** What an item wears besides its model, in the first style: second models, the body groups it sets,
 *  and the hero's size on the loadout ("hero_scale", by unit): the game reads a modifier's
 *  LoadoutScale there, else its ModelScale, as it does a hero's script, so Vengeful Spirit in her
 *  arcana stands at 0.9, not her own 0.98. */
export function wornExtras(visuals: string): { models: string[]; groups: { model: string; group: string; value: number }[]; scales: Map<string, number> } {
  const models: string[] = [];
  const groups: { model: string; group: string; value: number }[] = [];
  const scales = new Map<string, number>();
  for (const m of visuals.matchAll(/"asset_modifier\d*"\s*\{([^{}]*)\}/gi)) {
    const field = (k: string) => new RegExp(`"${k}"\\s+"([^"]*)"`, 'i').exec(m[1])?.[1];
    if (Number(field('style') || 0) !== 0) continue;
    const type = field('type')?.toLowerCase();
    const asset = field('asset');
    if (type === 'additional_wearable' && asset) models.push(normalizeAssetPath(asset));
    if (type === 'bodygroup_visibility' && asset && field('modifier')) groups.push({ model: normalizeAssetPath(asset), group: (field('modifier') as string).toLowerCase(), value: Number(field('value')) || 0 });
    if (type === 'hero_scale' && asset) {
      const size = (k: string) => { const v = Number(field(k)); return v > 0 ? v : null; };
      const s = size('LoadoutScale') ?? size('ModelScale');
      if (s !== null) scales.set(asset.toLowerCase(), s);
    }
  }
  return { models, groups, scales };
}



/** The separately authored crown that accompanies Great Sage's Reckoning. */
export function monkeyKingCrown(text: string, hero: string, equipped: { itemId?: string | number | null }[]) {
  if (hero !== 'npc_dota_hero_monkey_king' || !equipped.some(row => String(row.itemId) === '9050')) return null;
  return findItem(text, '34183');
}

/** Use the selected style's replacements even when they affect a different model's ambient. */
export function previewParticleReplacements(visuals: string, includeSnapshots = false): Map<string, string> {
  const replacements = new Map<string, string>();
  eachChild(visuals, blockBounds(visuals, 0), modifier => {
    if (!modifier.isBlock || !/^asset_modifier\d*$/i.test(modifier.key)) return;
    const fields = new Map<string, string>();
    eachChild(visuals, modifier.body!, f => { if (!f.isBlock) fields.set(f.key.toLowerCase(), f.value); });
    const type = fields.get('type') ?? '';
    if ((fields.get('style') ?? '0') !== '0') return;
    const suffix = type === 'particle_snapshot' && includeSnapshots ? '.vsnap'
      : ['particle', 'particle_combined'].includes(type) ? '.vpcf' : null;
    const from = normalizeAssetPath(fields.get('asset')).replace(/_c$/, '');
    const to = normalizeAssetPath(fields.get('modifier')).replace(/_c$/, '');
    if (suffix && from.endsWith(suffix) && to.endsWith(suffix)) replacements.set(from, to);
  });
  return replacements;
}

/** Resolves blade model replacements for Terrorblade's 3D cosmetic preview. */
export function previewBladeReplacements(existing: Map<string, string> | undefined, visuals: string | null | undefined) {
  return visuals ? new Map([...previewParticleReplacements(visuals, true), ...existing ?? []]) : existing;
}

/** Economy replacements can target a nested child as well as the equipped effect's root. */
export function previewParticleReader(read: (path: string) => Buffer | null, replacements: Map<string, string>, own?: Map<string, string>, suppressStockBlades = false) {
  return (file: string) => {
    const key = file.replace(/_c$/i, '');
    const selected = own?.get(key) ?? replacements.get(key) ?? key;
    if (suppressStockBlades && isStockTerrorbladeBlade(selected)) return null;
    return selected === key ? read(file) : read(selected + '_c');
  };
}

/** The hidden body_head slot supplies the face independently of a hat or hair. */
export function previewStockHead(text: string, hero: string, body: string, index: Pick<VpkIndex, 'has'>, hatEquipped = false): string | null {
  const name = hero.replace(/^npc_dota_hero_/, '');
  const splitHead = ['arc_warden', 'faceless_void', 'invoker', 'phantom_lancer', 'tinker'].includes(name);
  if (body !== `models/heroes/${name}/${name}.vmdl`) return null;
  const hasModel = (model: string) => index.has(normalizeAssetPath(model) + '_c');
  const heads = listItems(text).filter(item =>
    (item.slot === 'body_head' || (splitHead && item.slot === 'head')) && (item.baseitem || item.prefab === 'default_item')
    && item.model && item.model !== body && !/persona|hair/i.test(item.model) && itemHeroes(text, item).includes(hero)
    && hasModel(item.model));
  const head = heads.find(item => item.slot === 'body_head') ?? (!hatEquipped ? heads[0] : undefined);
  if (head) return normalizeAssetPath(head.model);
  const conventional = `models/heroes/${name}/${name}_head.vmdl`;
  // A conventional face is safe under hats only for the known independent meshes.
  return splitHead && (!hatEquipped || name === 'invoker' || name === 'phantom_lancer') && hasModel(conventional) ? conventional : null;
}

/** Overlay temporary builder picks on the installed loadout, without changing either input. */
export function previewEquipment<T extends { slot?: unknown }>(text: string, installed: readonly T[],
  slots: readonly { slot: string; tryOn?: { itemId: string; effectId: string; targetItemId?: string } }[]) {
  const staged = new Map(slots.flatMap(s => s.tryOn ? [[s.slot, s.tryOn] as const] : []));
  return [
    ...installed.filter(r => !staged.has(String(r.slot))),
    ...[...staged].flatMap(([slot, pick]) => {
      const item = pick.itemId && findItem(text, pick.itemId);
      return item ? [{ ...pick, slot, name: itemFields(text, item).get('name') ?? '' }] : [];
    }),
  ];
}


/** Razor's stock weapon is a particle, so it can exist even without a wearable model. */
export function previewHeroParticles(script: string | null, hero: string, stockWeapon: boolean, index: Pick<VpkIndex, 'has'>): string[] {
  const particles = script ? heroLoadoutParticles(script) : [];
  if (hero !== 'npc_dota_hero_razor' || !stockWeapon) return particles;
  const folder = 'particles/units/heroes/hero_razor/';
  const candidates = ['razor_whip_ambient', 'razor_weapon_ambient', 'razor_whip', 'razor_weapon', 'razor_loadout'];
  const weapon = candidates.map(name => folder + name + '.vpcf').find(path => index.has(path + '_c'));
  return weapon ? [...new Set([...particles, weapon])] : particles;
}

/** Some builds ship the Crest glow separately from the wearable's particle list. */
export function previewCrestParticles(roots: string[], model: string, itemId: string, index: Pick<VpkIndex, 'paths'>): string[] {
  if (itemId !== '6646' || !/razor_helmet_blade/i.test(model)) return roots;
  const folder = 'particles/econ/items/razor/razor_punctured_crest/';
  if (roots.some(root => root.startsWith(folder) && /ambient/i.test(root))) return roots;
  for (const path of index.paths()) {
    if (path.startsWith(folder) && /\/[^/]+_ambient\.vpcf_c$/i.test(path) && !/gold/i.test(path)) {
      return [...roots, path.slice(0, -2)];
    }
  }
  return roots;
}

/**
 * The slots the preview dresses, with a persona's counted: a persona on (worn, or tried on in its
 * slot) is worn with its own items alone, so the plain slots go and each of its own is there; one
 * off takes its own slots with it. The window sends the slots it shows, which are the plain ones
 * while a persona is tried on or still going on, and Invoker's Acolyte stood in the adult's hat,
 * shoulders and cape.
 */
export function personaPreviewSlots<S extends { slot: string; stock: string }>(text: string, hero: string,
  slots: readonly S[], equipped: readonly { slot?: unknown; itemId?: unknown }[]): S[] {
  const layout = personaLayouts(text).get(hero.replace(/^npc_dota_hero_/, ''));
  const selector = slots.find((s) => isSelectorSlot(s.slot));
  if (!layout || !selector) return [...slots];
  const at = selector.slot.slice(0, selector.slot.lastIndexOf(':') + 1);
  const part = (slot: string) => layout.parts.some((p) => slot === at + p.slot);
  const on = equipped.some((r) => String(r.slot) === selector.slot && layout.personas.some((p) => p.id === String(r.itemId)));
  if (!on) return slots.filter((s) => !part(s.slot));
  const kept = slots.filter((s) => s === selector || part(s.slot));
  for (const p of layout.parts) if (!kept.some((s) => s.slot === at + p.slot)) kept.push({ slot: at + p.slot, stock: p.host.id } as S);
  return kept;
}
