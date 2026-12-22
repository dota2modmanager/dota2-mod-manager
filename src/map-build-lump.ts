/* What the map record writes into a map's entity lumps (main's looks/map_build.rs and map_light.rs):
 * the weather, the dark look's light, and the trees.
 *
 * The weather is how the game draws its own weather items: every lighting zone of the map
 * (`ent_dota_lightinfo`) that is the map's everyday light (weather_type 0, or -1 for always) gets the
 * weather's particle as its `weather_effect`, and the light, fog and colours of the default map's zone
 * made for that weather (the default map carries a zone per weather and side: RF, RB, DF, DT at the end
 * of its name). The dark look lowers every zone's light, day and night, and nothing else of the map.
 * The trees: each at its model's own size and straight, or each on its side's model. */
import { readKv3, numberOf, setNumber, type Kv3Block, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock } from './resource.ts';
import { detached } from './kv3-detach.ts';
import { itemsOf, member, OWN, textOf } from './map-entities.ts';
import { WEATHERS } from './map-lights.ts';
import { DEFAULT_TREES } from './tree-sets.ts';

/** How much of its light the map keeps in the dusk and in the dark look: the window's 3D map lowers its sun by the same. */
export const DUSK = 0.75;
/** The dark look's share of the light. */
export const DARK = 0.5;
const SCALES = ['light_scale_day', 'light_scale_night', 'ambient_scale_day', 'ambient_scale_night'];
type Num = Extract<Kv3Node, { kind: 'number' }>;

/** A zone's side and lane, the end of its name: "..._RF" is RF. */
const zoneOf = (values: Kv3Node) => { const n = textOf(member(values, 'targetname')) ?? ''; const i = n.lastIndexOf('_'); return i < 0 ? '' : n.slice(i + 1).toUpperCase(); };

function weatherType(kv: Kv3Block, values: Kv3Node): number {
  const n = member(values, 'weather_type');
  if (n?.kind === 'string') { const v = n.value.trim(); return /^[+-]?\d+$/.test(v) ? parseInt(v, 10) : 0; }
  return n?.kind === 'number' ? Math.trunc(numberOf(kv, n)) : 0;
}

const entityList = (kv: Kv3Block) => itemsOf(member(kv.root, 'm_entityKeyValues'));
const valuesOf = (e: Kv3Node) => member(member(e, 'keyValues3Data'), 'values');
const isClass = (v: Kv3Node | undefined, cls: string): v is Kv3Node => textOf(member(v, 'classname')) === cls;
const lightinfos = (kv: Kv3Block) => entityList(kv).map(valuesOf).filter((v): v is Kv3Node => isClass(v, 'ent_dota_lightinfo'));
const read = (file: Buffer) => readKv3(resourceBlock(file, 'DATA').data);
const written = (file: Buffer, kv: Kv3Block) => resourceBlock(file, 'DATA').replace(writeKv3(kv));

/** A zone's look: the block it is read in, and its values. */
export interface ZoneLook { kv: Kv3Block; values: Kv3Node }

/** The default map's zone for this weather, by zone: the look the weather has there. */
export function weatherLooks(defaultLumps: Buffer[], particle: string): Map<string, ZoneLook> {
  const out = new Map<string, ZoneLook>();
  const want = WEATHERS.indexOf(particle) + 1;
  if (!want) return out;
  for (const file of defaultLumps) {
    let kv: Kv3Block;
    try { kv = read(file); } catch { continue; }
    for (const v of lightinfos(kv)) {
      const z = zoneOf(v);
      if (weatherType(kv, v) === want && ['RF', 'RB', 'DF', 'DT'].includes(z) && !out.has(z)) out.set(z, { kv, values: v });
    }
  }
  return out;
}

/** The weather types of an entity lump's zones. */
export function zoneTypes(file: Buffer): number[] {
  try { const kv = read(file); return lightinfos(kv).map((v) => weatherType(kv, v)); } catch { return []; }
}

/** A copy of a node in the same block: its numbers still where they lie. */
function cloned(n: Kv3Node): Kv3Node {
  if (n.kind === 'object') return { ...n, members: new Map([...n.members].map(([k, v]) => [k, cloned(v)])) };
  if (n.kind === 'array') return { ...n, items: n.items.map(cloned) };
  return { ...n };
}

/** A number node of the same kind with the value 0 (its bytes zeroed, or the type that is 0), or "0" for text. */
function zeroLike(kv: Kv3Block, node: Kv3Node): Kv3Node {
  const d = detached(kv, node);
  if (d.kind === 'number' && d.raw) d.raw.fill(0);
  else if (d.kind === 'number') d.type = ({ 16: 15, 18: 17, 27: 26 } as Record<number, number>)[d.type] ?? d.type;
  else if (d.kind === 'string') d.value = '0';
  return d;
}

/** An entity lump with the weather in every everyday zone, and how many zones took it. A map with no
 * everyday zone at all (the winter one: its zones are its snow's) first gets a copy of each zone of
 * `fallback`'s weather made everyday, as Dota Effect Studio does, the zones themselves kept. */
export function putWeather(file: Buffer, particle: string, looks: Map<string, ZoneLook>, fallback: number | null): [Buffer, number] {
  const kv = read(file);
  const list = member(kv.root, 'm_entityKeyValues');
  if (fallback !== null && list?.kind === 'array') {
    const copies: Kv3Node[] = [];
    list.items.forEach((e, k) => {
      const v = valuesOf(e);
      if (!isClass(v, 'ent_dota_lightinfo') || weatherType(kv, v) !== fallback) return;
      const copy = cloned(e), values = valuesOf(copy);
      const wt = member(v, 'weather_type');
      if (values?.kind === 'object') {
        if (wt) values.members.set('weather_type', zeroLike(kv, wt));
        values.members.set('targetname', { kind: 'string', value: `mm_weather_${k}_${zoneOf(v)}` });
        values.members.delete('compile_source_id');
      }
      copies.push(copy);
    });
    list.items.push(...copies);
  }
  let n = 0;
  for (const v of lightinfos(kv)) {
    const t = weatherType(kv, v);
    if (!(t === 0 || t === -1) || v.kind !== 'object') continue;
    const look = looks.get(zoneOf(v));
    if (look?.values.kind === 'object') {
      for (const [k, node] of look.values.members) if (!OWN.includes(k)) v.members.set(k, detached(look.kv, node));
    }
    v.members.set('weather_effect', { kind: 'string', value: particle, flag: 0 });
    n++;
  }
  return n ? [written(file, kv), n] : [file, 0];
}

/** The entity lump with the light of every lightinfo times `k`, and how many lightinfos it touched. */
export function dimLights(file: Buffer, k: number): [Buffer, number] {
  const kv = read(file);
  let touched = 0;
  for (const v of lightinfos(kv)) {
    let any = false;
    for (const key of SCALES) {
      const x = member(v, key);
      if (x?.kind === 'number') any = setNumber(kv, x, numberOf(kv, x) * k) || any;
    }
    if (any) touched++;
  }
  if (!touched) throw new Error('no light on the map to dim');
  return [written(file, kv), touched];
}

const trees = (kv: Kv3Block) => entityList(kv).map(valuesOf).filter((v): v is Kv3Node => isClass(v, 'ent_dota_tree'));

/** An entity lump with every tree at its model's own size, and straight: the default map draws some
 * smaller and turns each its own way, so a tree mod of one model comes out of one size, square on the
 * grid. The lump, and how many trees it changed. */
export function oneSizeTrees(file: Buffer): [Buffer, number] {
  const kv = read(file);
  let n = 0;
  for (const v of trees(kv)) {
    let any = false;
    for (const [key, to] of [['scales', 1], ['angles', 0]] as const) {
      for (const x of itemsOf(member(v, key))) {
        if (x.kind === 'number' && Math.abs(numberOf(kv, x) - to) > 1e-6) any = setNumber(kv, x as Num, to) || any;
      }
    }
    if (any) n++;
  }
  return n ? [written(file, kv), n] : [file, 0];
}

/** Rust's round: halves away from zero. */
const roundAway = (x: number) => Math.sign(x) * Math.round(Math.abs(x));

/** One of `set` by FNV-1a over the origin, rounded: the same map gives the same trees every build. */
export function pickTreeForOrigin(set: string[], origin: number[]): string {
  let h = 0xcbf29ce484222325n;
  const b = Buffer.alloc(8);
  for (const c of origin.slice(0, 3)) {
    b.writeBigInt64LE(BigInt(roundAway(c)));
    for (const byte of b) h = ((h ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return set[Number(h % BigInt(set.length))];
}

/** An entity lump with every tree on its side's model: the Dire half (x + y > 0) on the Dire trees,
 * the Radiant half on the Radiant ones. The default map mixes them, so a tree mod with a look per side
 * showed the wrong side's look on those. The lump, and how many trees changed. */
export function sideTrees(file: Buffer): [Buffer, number] {
  const kv = read(file);
  let n = 0;
  for (const v of trees(kv)) {
    const o = member(v, 'origin');
    const at = o?.kind === 'array' ? o.items.filter((i): i is Num => i.kind === 'number').map((i) => numberOf(kv, i))
      : o?.kind === 'string' ? o.value.split(/\s+/).filter(Boolean).map(Number).filter((x) => !Number.isNaN(x)) : [];
    const model = member(v, 'model');
    if (at.length < 2 || model?.kind !== 'string') continue;
    const low = model.value.replace(/\\/g, '/').toLowerCase();
    if (!low.startsWith('models/props_tree/')) continue;
    const dire = at[0] + at[1] > 0;
    if (low.slice('models/props_tree/'.length).includes('dire_') === dire) continue;
    model.value = pickTreeForOrigin(DEFAULT_TREES[dire ? 'dire' : 'radiant'], at);
    n++;
  }
  return n ? [written(file, kv), n] : [file, 0];
}
