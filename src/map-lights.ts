/* The light of a map's zones for the Optimization window's 3D map (main's looks/map_build.rs
 * weather_lights and what it reads, looks/map_global_light.rs, owner_studios.rs map_lights): the
 * everyday look of the Radiant's forest zone and each weather's look there, cut to what the window's
 * light reads (renderer/catalog/decor/map-light.ts), with what the whole map shares, the map's small
 * lights, its standing effects and where each zone stands. The default map's, or a catalog terrain's
 * whole map, which lights itself.
 */
import fs from 'node:fs';
import { openVpkIndex } from './vpk-read.ts';
import { entities, entityOf, globalLight, itemsOf, lookJson, member, numbers, numOf, textOf } from './map-entities.ts';
import type { Kv3Block, Kv3Node } from './kv3.ts';

type Json = string | number | number[];
type Look = Record<string, unknown>;

/** The game's weathers, in the order the default map numbers its zones (weather_type 1..9). */
export const WEATHERS = ['particles/rain_fx/econ_snow.vpcf', 'particles/rain_fx/econ_rain.vpcf', 'particles/rain_fx/econ_moonlight.vpcf',
  'particles/rain_fx/econ_weather_pestilence.vpcf', 'particles/rain_fx/econ_weather_harvest.vpcf', 'particles/rain_fx/econ_weather_sirocco.vpcf',
  'particles/rain_fx/econ_weather_spring.vpcf', 'particles/rain_fx/econ_weather_ash.vpcf', 'particles/rain_fx/econ_weather_aurora.vpcf'];
/** Each weather by the key the window and the record name it, in WEATHERS' order. */
export const WEATHER_KEYS = ['snow', 'rain', 'moonbeam', 'pestilence', 'harvest', 'sirocco', 'spring', 'ash', 'aurora'];

/** What the window's light reads of a zone: the sun, the light around and in the shadows, the fog,
 *  the lightning and the shine, each by day and by night. */
export const LIGHT_KEYS = ['ambient_shadow_amount', 'color_day', 'color_night', 'light_scale_day', 'light_scale_night', 'light_direction_day',
  'light_direction_night', 'ambient_color_day', 'ambient_color_night', 'ambient_scale_day', 'ambient_scale_night', 'ambient_direction_day',
  'ambient_direction_night', 'shadow_color_day', 'shadow_color_night', 'shadow_secondary_color_day', 'shadow_secondary_color_night',
  'shadow_scale_day', 'shadow_scale_night', 'shadow_ground_scale_day', 'shadow_ground_scale_night', 'fog_color_day', 'fog_color_night',
  'fog_start_day', 'fog_start_night', 'fog_end_day', 'fog_end_night', 'fog_height_day', 'fog_height_night', 'fog_hight_color_day',
  'fog_hight_color_night', 'lightning_intensity_max', 'lightning_period_min', 'lightning_period_max', 'specular_color_day',
  'specular_color_night', 'specular_independence_day', 'specular_independence_night', 'specular_direction_day', 'specular_direction_night',
  'specular_power_day', 'specular_power_night'];

/** A zone's place on the map, the end of its name: RF, RB, DF, DT. */
const zoneOf = (values: Kv3Node) => { const n = textOf(member(values, 'targetname')) ?? ''; const i = n.lastIndexOf('_'); return i < 0 ? '' : n.slice(i + 1).toUpperCase(); };

function weatherType(kv: Kv3Block, values: Kv3Node): number {
  const n = member(values, 'weather_type');
  if (n?.kind === 'string') return /^\s*[+-]?\d+\s*$/.test(n.value) ? parseInt(n.value, 10) : 0;
  const v = numOf(kv, n);
  return v === undefined ? 0 : Math.trunc(v);
}

/** Every light zone in the lumps, with its block. */
function* lightinfos(lumps: Buffer[]): Generator<{ kv: Kv3Block; values: Kv3Node }> {
  for (const e of entities(lumps)) if (textOf(member(e.values, 'classname')) === 'ent_dota_lightinfo') yield e;
}

/** A list of numbers as an array node or text ("1 2 3") keeps them. */
function three(kv: Kv3Block, n: Kv3Node | undefined): number[] {
  if (n?.kind === 'array') return n.items.map((i) => numOf(kv, i)).filter((v): v is number => v !== undefined);
  if (n?.kind === 'string') return n.value.split(/\s+/).filter(Boolean).map(Number).filter((v) => Number.isFinite(v));
  return [];
}

/** One zone's everyday look and its look in the weather `particle`, as the build copies it in. */
export function weatherLight(lumps: Buffer[], particle: string | null, zone: string): { plain: Record<string, Json> | null; weather: Record<string, Json> | null } {
  const i = particle ? WEATHERS.indexOf(particle) : -1;
  const want = i < 0 ? null : i + 1;
  let plain: Record<string, Json> | null = null, weather: Record<string, Json> | null = null;
  for (const { kv, values } of lightinfos(lumps)) {
    if (zoneOf(values) !== zone) continue;
    const t = weatherType(kv, values);
    if ((t === 0 || t === -1) && !plain) plain = lookJson(kv, values);
    else if (t === want && !weather) weather = lookJson(kv, values);
  }
  return { plain, weather };
}

/** The map's small lights (env_deferred_light_client_only) as [x, y, z, r, g, b, intensity, radius]. */
export function localLights(lumps: Buffer[]): number[][] {
  const out: number[][] = [];
  for (const { kv, values } of entities(lumps)) {
    if (textOf(member(values, 'classname')) !== 'env_deferred_light_client_only') continue;
    const v = lookJson(kv, values);
    const list = (k: string): number[] => { const n = numbers(v[k]); return Array.isArray(n) ? n : n === undefined ? [] : [n]; };
    const at = three(kv, member(values, 'origin'));
    const [colour, strength, reach] = [list('lightcolor'), list('intensity'), list('radius')];
    if (at.length < 3 || colour.length < 3 || !(reach[0] > 0)) continue;
    out.push([at[0], at[1], at[2], colour[0], colour[1], colour[2], strength[0] ?? 1, reach[0]]);
  }
  return out;
}

/** The Optimization group that takes a standing effect of the map away. */
export function mapParticleGroup(fx: string): 'rays' | 'fires' | 'mapFx' {
  // fireflies are lights in the air, not fire
  if (/(firefl|light|glow|ray)/.test(fx)) return 'rays';
  if (/(fire|flame|torch|lamp|candle|brazier|ember|lantern)/.test(fx)) return 'fires';
  return 'mapFx';
}

/** The map's standing effects that start on: each system's path, where it stands, how it is turned, and its group. */
export function worldEffects(lumps: Buffer[]): { fx: string; at: number[]; turn: number[]; group: string }[] {
  const out: { fx: string; at: number[]; turn: number[]; group: string }[] = [];
  for (const { kv, values } of entities(lumps)) {
    const cls = textOf(member(values, 'classname'));
    if (cls !== 'dota_world_particle_system' && cls !== 'info_particle_system') continue;
    const s = member(values, 'start_active');
    const on = s?.kind === 'other' ? (s.value === undefined ? undefined : s.value !== 0)
      : s?.kind === 'number' ? numOf(kv, s) !== 0 : s?.kind === 'string' ? !['0', 'false'].includes(s.value) : undefined;
    if (on === false) continue;
    const fx = (textOf(member(values, 'effect_name')) ?? '').replace(/^(resource_name:)+/, '').trim();
    if (!fx) continue;
    const at = three(kv, member(values, 'origin')), turn = three(kv, member(values, 'angles'));
    if (at.length < 3) continue;
    out.push({ fx, at: at.slice(0, 3), turn: turn.length >= 3 ? turn.slice(0, 3) : [0, 0, 0], group: mapParticleGroup(fx) });
  }
  return out;
}

const cutTo = (look: Record<string, unknown>) => Object.fromEntries(LIGHT_KEYS.filter((k) => look[k] !== undefined).map((k) => [k, look[k]]));

/** Every zone of one weather (null: the everyday ones) with where it stands, how far it reaches, and its light. */
export function zonePlaces(lumps: Buffer[], want: number | null): { zone: string; at: number[]; inner: number; outer: number; light: Look }[] {
  const out: { zone: string; at: number[]; inner: number; outer: number; light: Look }[] = [];
  for (const { kv, values } of lightinfos(lumps)) {
    const t = weatherType(kv, values);
    const fits = want === null ? t === 0 || t === -1 : t === want;
    const zone = zoneOf(values);
    if (!fits || out.some((z) => z.zone === zone)) continue;
    const inner = numOf(kv, member(values, 'inner_radius')), outer = numOf(kv, member(values, 'outer_radius'));
    const at = itemsOf(member(values, 'origin')).map((i) => numOf(kv, i)).filter((v): v is number => v !== undefined);
    if (inner === undefined || outer === undefined || at.length < 2) continue;
    out.push({ zone, at: [at[0], at[1]], inner, outer, light: cutTo(lookJson(kv, values)) });
  }
  return out;
}

/** The way the first entity of a class is turned, which lookJson leaves out. */
function anglesOf(lumps: Buffer[], cls: string): number[] | null {
  for (const { kv, values } of entities(lumps)) {
    if (textOf(member(values, 'classname')) !== cls) continue;
    const a = three(kv, member(values, 'angles'));
    return a.length >= 2 ? a : null;
  }
  return null;
}

/** The everyday light of a map without an everyday zone, in a zone's words, from its global light and fog. */
export function globalLookOf(light: Record<string, Json> | null, fog: Record<string, Json> | null, angles: number[] | null): Look | null {
  const out: Look = {};
  const pairs: [Record<string, Json> | null, string, string][] = [
    [light, 'color', 'color_day'], [light, 'lightscale', 'light_scale_day'], [light, 'ambientcolor1', 'ambient_color_day'],
    [light, 'ambientscale1', 'ambient_scale_day'], [light, 'ambientangles', 'ambient_direction_day'], [light, 'ambientcolor2', 'shadow_color_day'],
    [light, 'ambientscale2', 'shadow_scale_day'], [light, 'ambientcolor3', 'shadow_secondary_color_day'], [light, 'groundscale', 'shadow_ground_scale_day'],
    [light, 'specularcolor', 'specular_color_day'], [light, 'specularindependence', 'specular_independence_day'],
    [light, 'specularangles', 'specular_direction_day'], [light, 'specularpower', 'specular_power_day'],
    [fog, 'fogcolor', 'fog_color_day'], [fog, 'fogstart', 'fog_start_day'], [fog, 'fogend', 'fog_end_day'],
  ];
  for (const [from, key, name] of pairs) {
    const v = numbers(from?.[key]);
    if (v !== undefined) out[name] = v;
  }
  if (!Object.keys(out).length) return null;
  if (angles) out.light_direction_day = angles;
  return out;
}

/** The everyday light of a map from its global light and fog (Dota+ Winter has zones only for its weathers). */
export function globalLook(lumps: Buffer[]): Look | null {
  return globalLookOf(entityOf(lumps, 'env_global_light')?.values ?? null, entityOf(lumps, 'env_fog_controller')?.values ?? null, anglesOf(lumps, 'env_global_light'));
}

/** For the window: the Radiant forest zone's everyday look and each weather's, by WEATHER_KEYS. */
export function weatherLights(lumps: Buffer[], keys: string[] = WEATHER_KEYS): Record<string, Look> {
  const global = globalLight(lumps);
  const cut = (v: Look | null): Look => ({ ...global, ...cutTo(v ?? {}) });
  const out: Record<string, Look> = {};
  keys.forEach((key, i) => {
    const v = weatherLight(lumps, WEATHERS[i] ?? null, 'RF');
    if (i === 0) {
      out.plain = { ...(v.plain ? cut(v.plain) : cut(globalLook(lumps))), local_lights: localLights(lumps), world_effects: worldEffects(lumps), zones: zonePlaces(lumps, null) };
    }
    if (v.weather) out[key] = { ...cut(v.weather), zones: zonePlaces(lumps, i + 1) };
  });
  return out;
}

const kept = new Map<string, [string, Record<string, Look>]>();

/** The light of the map archive at `map`, kept while the file stays the same; null when it cannot be read. */
export function mapLights(map: string): Record<string, Look> | null {
  let key = '';
  try { const s = fs.statSync(map); key = `${s.size}|${s.mtimeMs}`; } catch { return null; }
  const was = kept.get(map);
  if (was && was[0] === key) return was[1];
  let lumps: Buffer[];
  try { const ix = openVpkIndex(map); lumps = [...ix.paths()].filter((p) => p.endsWith('.vents_c')).flatMap((p) => ix.read(p) ?? []); } catch { return null; }
  const v = weatherLights(lumps);
  kept.set(map, [key, v]);
  return v;
}
