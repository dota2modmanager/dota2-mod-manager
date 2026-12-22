/* What the map's entity lumps (maps/dota/entities/*.vents_c) say about its light, for the
 * Optimization window's 3D map (main's looks/map_build.rs, the read side): what the whole map shares
 * (the clouds, the fog's shape), the picture of the way its water runs, and the world layers it
 * starts with switched off. Each lump is a compiled resource whose DATA block is KV3: a list of
 * entities, each with its values.
 */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { numberOf } from './kv3-cells.ts';
import { resourceBlock } from './resource.ts';

type Json = string | number | number[];

/** A member of an object node. */
export const member = (n: Kv3Node | undefined, key: string): Kv3Node | undefined => (n?.kind === 'object' ? n.members.get(key) : undefined);
/** An array node's items, none for anything else. */
export const itemsOf = (n: Kv3Node | undefined): Kv3Node[] => (n?.kind === 'array' ? n.items : []);
/** A string node's text. */
export const textOf = (n: Kv3Node | undefined): string | undefined => (n?.kind === 'string' ? n.value : undefined);
/** A number node's value. */
export const numOf = (kv: Kv3Block, n: Kv3Node | undefined): number | undefined => (n?.kind === 'number' ? numberOf(kv, n) : undefined);
/** A boolean node's value (KV3 types 13 and 14, or 2 with its byte). */
export function boolOf(n: Kv3Node | undefined): boolean | undefined {
  if (n?.kind !== 'other') return undefined;
  return n.type === 13 ? true : n.type === 14 ? false : n.type === 2 ? n.value === 1 : undefined;
}
/** A number the entity may keep as text ("120"). */
export function numberIn(kv: Kv3Block, n: Kv3Node | undefined): number | undefined {
  if (n?.kind === 'string') { const v = Number(n.value.trim()); return n.value.trim() && Number.isFinite(v) ? v : undefined; }
  return numOf(kv, n);
}

/** Each lump's KV3, those that read. */
export function lumpBlocks(lumps: Buffer[]): Kv3Block[] {
  return lumps.flatMap((file) => { try { return [readKv3(resourceBlock(file, 'DATA').data)]; } catch { return []; } });
}

/** The values of every entity in the lumps, with the block that holds them. */
export function* entities(lumps: Buffer[]): Generator<{ kv: Kv3Block; values: Kv3Node }> {
  for (const kv of lumpBlocks(lumps)) {
    for (const e of itemsOf(member(kv.root, 'm_entityKeyValues'))) {
      const values = member(member(e, 'keyValues3Data'), 'values');
      if (values) yield { kv, values };
    }
  }
}

/** The fields of a zone that are the zone itself, not its look: kept when a look is copied in. */
export const OWN = ['classname', 'targetname', 'weather_type', 'weather_effect', 'origin', 'angles', 'scales', 'inner_radius', 'outer_radius',
  'compile_source_id', 'hammerUniqueId', 'preview_day_or_night', 'height_fog_textureOpacity', 'fog_flow_map_texture', 'water_flow_map_texture'];

/** An entity's values as JSON: strings, numbers and lists of numbers, its OWN fields left out. */
export function lookJson(kv: Kv3Block, node: Kv3Node): Record<string, Json> {
  const out: Record<string, Json> = {};
  if (node.kind !== 'object') return out;
  for (const [k, n] of node.members) {
    if (OWN.includes(k)) continue;
    if (n.kind === 'string') out[k] = n.value;
    else if (n.kind === 'number') out[k] = numberOf(kv, n);
    else if (n.kind === 'array') {
      const v = n.items.map((i) => numOf(kv, i));
      if (v.every((x): x is number => x !== undefined)) out[k] = v;
    }
  }
  return out;
}

/** The first entity of a class in the lumps, its values (lookJson), with its booleans, or null. */
export function entityOf(lumps: Buffer[], cls: string): { values: Record<string, Json>; flag: (k: string) => boolean | undefined } | null {
  for (const { kv, values } of entities(lumps)) {
    if (textOf(member(values, 'classname')) === cls) return { values: lookJson(kv, values), flag: (k) => boolOf(member(values, k)) };
  }
  return null;
}

/** A number the entity may keep as text ("120", "0 165 0"), as one number or a list of them. */
export function numbers(v: Json | undefined): number | number[] | undefined {
  if (typeof v === 'string') {
    const n = v.split(/\s+/).filter(Boolean).map(Number).filter((x) => Number.isFinite(x));
    return n.length === 0 ? undefined : n.length === 1 ? n[0] : n;
  }
  return v;
}

/**
 * What the whole map shares, from its global light (env_global_light) and fog (env_fog_controller):
 * the clouds whose shadows drift over the ground (their picture, size, each layer's way and speed),
 * the specular power a zone of -1 takes, and the shape of the fog. Keys as the window reads them.
 */
export function globalLight(lumps: Buffer[]): Record<string, string | number | number[]> {
  const light = entityOf(lumps, 'env_global_light'), fog = entityOf(lumps, 'env_fog_controller');
  const out: Record<string, string | number | number[]> = {};
  const pairs: [typeof light, string, string][] = [
    [light, 'texturename', 'cloud_texture'], [light, 'cloudscale', 'cloud_scale'],
    [light, 'cloud1direction', 'cloud1_direction'], [light, 'cloud1speed', 'cloud1_speed'],
    [light, 'cloud2direction', 'cloud2_direction'], [light, 'cloud2speed', 'cloud2_speed'],
    [light, 'specularpower', 'global_specular_power'], [fog, 'fogexponent', 'fog_exponent'], [fog, 'fogmaxdensity', 'fog_max_density'],
  ];
  for (const [from, key, name] of pairs) {
    const v = from?.values[key];
    if (v === undefined) continue;
    const got = key === 'texturename' ? (typeof v === 'string' ? v : undefined) : numbers(v);
    if (got !== undefined) out[name] = got;
  }
  if (light?.flag('dota_no_clouds') === true) delete out.cloud_texture;
  return out;
}

/** The picture of the way the map's water runs: the first light zone's water_flow_map_texture. */
export function waterFlowMap(lumps: Buffer[]): string | null {
  for (const { values } of entities(lumps)) {
    if (textOf(member(values, 'classname')) !== 'ent_dota_lightinfo') continue;
    const t = textOf(member(values, 'water_flow_map_texture'));
    if (t) return t;
  }
  return null;
}

/** The world layers the map starts with switched off: each info_world_layer without the "visible
 *  at spawn" flag (spawnflags 1), the two bases' destruction layers on the default map. */
export function hiddenLayers(lumps: Buffer[]): Set<string> {
  const out = new Set<string>();
  for (const { kv, values } of entities(lumps)) {
    if (textOf(member(values, 'classname')) !== 'info_world_layer') continue;
    const name = textOf(member(values, 'layerName'));
    if (!name) continue;
    const flags = numberIn(kv, member(values, 'spawnflags')) ?? 0;
    if ((Math.trunc(flags) & 1) === 0) out.add(name);
  }
  return out;
}
