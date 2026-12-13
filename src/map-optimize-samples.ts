/* What the Optimization window's 3D scene shows for each group (main's looks/map_optimize.rs samples):
 * the map's own models the group takes away (or, for the trees, each tree and the one it becomes),
 * the materials it turns transparent, and a few of its effects. */
import { GROUPS, materialGroup, type Group, type MapNames, type Plan } from './map-optimize.ts';
import type { VpkIndex } from './vpk.ts';

/** What the scene stands for one group. */
export interface Sample {
  models: string[];
  particles: string[];
  after?: string;
  /** the materials the group turns transparent, as the game names them (no _c) */
  materials?: string[];
  /** the trees' groups: each tree model the map stands (no _c) and the one it becomes */
  swaps?: [string, string][];
}

const MATERIAL = /materials\/[A-Za-z0-9_/.-]+?.vmat/g;
const LAMP = /(lamp|torch|lantern|brazier|candle)/;
/** What reads as the group at a glance first: bushes before cliffs, bones before crystals. */
const TYPICAL = ['bush', 'grass', 'flower', 'fern', 'plant', 'bones', 'banner', 'debris', 'rock', 'stone', 'cliff', 'water', 'lamp', 'torch', 'lantern'];
const plain = (p: string) => (p.endsWith('_c') ? p.slice(0, -2) : p);

/** A few of each group's things to stand in the scene, read off the map's names and the plan. */
export function samples(names: MapNames, pak: VpkIndex, plan: Plan): Record<Group, Sample> {
  const out = Object.fromEntries(GROUPS.map((g) => [g, { models: [], particles: [] } as Sample])) as Record<Group, Sample>;
  for (const m of names.models) {
    if (m.startsWith('models/props_tree/')) continue;
    let group: Group | null = null;
    if (LAMP.test(m)) group = 'fires';
    else {
      // a model all of whose materials one group takes is that group's
      const data = pak.read(`${m}_c`);
      if (!data) continue;
      const groups = new Set([...data.toString('latin1').matchAll(MATERIAL)].map((x) => materialGroup(x[0].toLowerCase())));
      if (groups.size === 1) group = [...groups][0];
    }
    if (group) out[group].models.push(m);
  }
  const rank = (m: string) => { const i = TYPICAL.findIndex((w) => m.includes(w)); return i < 0 ? TYPICAL.length : i; };
  for (const s of Object.values(out)) s.models = s.models.map((m, i) => [m, i] as const).sort((a, b) => rank(a[0]) - rank(b[0]) || a[1] - b[1]).map(([m]) => m).slice(0, 4);
  for (const [g, list] of plan) {
    const mats = list.filter(([p, f]) => f.kind === 'material' && p.endsWith('.vmat_c')).map(([p]) => plain(p));
    if (mats.length) out[g].materials = mats;
  }
  for (const g of ['trees', 'treesSimple'] as const) {
    const swaps = (plan.get(g) ?? []).flatMap(([p, f]) => (f.kind === 'model' ? [[plain(p), plain(f.from)] as [string, string]] : []));
    if (swaps.length) out[g].swaps = swaps;
  }
  const first = plan.get('trees')?.[0]?.[1];
  if (first?.kind === 'model') out.trees.after = plain(first.from);
  for (const g of ['mapFx', 'rays', 'fires', 'towerFx', 'courierFx', 'eventFx', 'weather'] as const) {
    // the parents rather than their children: a name with a few parts, ambient ones first
    const fx = (plan.get(g) ?? []).filter(([, f]) => f.kind === 'particle').map(([p]) => p);
    const key = (p: string) => [p.includes('ambient') ? 0 : 1, p.split('_').length - 1, p.length];
    fx.sort((a, b) => { const x = key(a), y = key(b); return x[0] - y[0] || x[1] - y[1] || x[2] - y[2]; });
    out[g].particles = fx.slice(0, 3).map(plain);
  }
  return out;
}
