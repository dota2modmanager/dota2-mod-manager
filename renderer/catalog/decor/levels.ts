/* The Optimization window's levels of detail and its sliders. Each slider is a kind of thing with
 * steps, each step taking out one more group (crates/mm-core/src/looks/map_optimize.rs): the plants lose
 * their flowers and creatures first and their grass after, the trees become the lightest of their
 * kind first and the lightest of the map after. A level of detail is a step for every slider;
 * moving a slider by hand makes the level "custom". */
import type { DecorGroup } from '../../api/content.ts';

export type LevelId = 'original' | 'high' | 'medium' | 'low' | 'minimal';
export type SliderId = 'plants' | 'debris' | 'water' | 'lights' | 'mapFx' | 'courierFx' | 'eventFx' | 'weather' | 'fowEdge' | 'dark';

/** Each slider's groups in the order its steps take them out. */
export const SLIDER_GROUPS: Record<SliderId, DecorGroup[]> = {
  plants: ['critters', 'grass'],
  debris: ['stains', 'smallRocks', 'rocks'],
  water: ['waterfalls', 'river'],
  lights: ['rays', 'fires'],
  mapFx: ['mapFx'],
  courierFx: ['courierFx'],
  eventFx: ['eventFx'],
  weather: ['weather'],
  fowEdge: ['fowEdge', 'fowAghanim'],
  dark: ['dusk', 'dark'],
};

/** How the fog of war looks, not what it costs: a level of detail keeps it as it was. */
export const KEPT_GROUPS: DecorGroup[] = ['fowEdge', 'fowAghanim'];

/** The look of the map, not what it costs: a level of detail leaves it as it is. */
export const LOOK_GROUPS: DecorGroup[] = ['dusk', 'dark'];

export const ALL_GROUPS: DecorGroup[] = ['critters', 'grass', 'stains', 'smallRocks', 'rocks', 'waterfalls', 'river', 'mapFx', 'rays', 'fires',
  'courierFx', 'eventFx', 'weather', 'fowEdge', 'fowAghanim', 'dusk', 'dark'];

/** Each level as a step per slider (a slider left out stays at 0). */
const STEPS: Record<LevelId, Partial<Record<SliderId, number>>> = {
  original: {},
  high: { weather: 1, eventFx: 1 },
  medium: { weather: 1, eventFx: 1, courierFx: 1, plants: 1, debris: 1, lights: 1 },
  low: { weather: 1, eventFx: 1, courierFx: 1, plants: 1, debris: 2, lights: 2, mapFx: 1, water: 1 },
  minimal: { weather: 1, eventFx: 1, courierFx: 1, plants: 2, debris: 3, lights: 2, mapFx: 1, water: 2 },
};

export const LEVELS: LevelId[] = ['original', 'high', 'medium', 'low', 'minimal'];

/** The groups a step of each slider takes out, in the window's order. */
export function groupsOfSteps(steps: Partial<Record<SliderId, number>>): DecorGroup[] {
  const want = new Set<DecorGroup>();
  for (const [id, n] of Object.entries(steps) as [SliderId, number][]) SLIDER_GROUPS[id].slice(0, n).forEach((g) => want.add(g));
  return ALL_GROUPS.filter((g) => want.has(g));
}

export const groupsOf = (id: LevelId): DecorGroup[] => groupsOfSteps(STEPS[id]);

/** A level picked with the groups a level keeps (KEPT_GROUPS) as they were. */
export const withLevel = (id: LevelId, groups: readonly DecorGroup[]): DecorGroup[] =>
  ALL_GROUPS.filter((g) => groupsOf(id).includes(g) || (KEPT_GROUPS.includes(g) && groups.includes(g)));

/** A slider's step for these groups: how many of its groups, from the first, are taken out. */
export function stepOf(id: SliderId, groups: readonly DecorGroup[]): number {
  const list = SLIDER_GROUPS[id];
  let n = 0;
  while (n < list.length && groups.includes(list[n])) n++;
  return n;
}

/** The groups with one slider moved to a step, the others as they were. */
export function withStep(groups: readonly DecorGroup[], id: SliderId, step: number): DecorGroup[] {
  const mine = new Set(SLIDER_GROUPS[id]);
  const steps = Object.fromEntries((Object.keys(SLIDER_GROUPS) as SliderId[]).map((s) => [s, s === id ? step : stepOf(s, groups)]));
  return groupsOfSteps(steps).filter((g) => !mine.has(g) || SLIDER_GROUPS[id].indexOf(g) < step);
}

/** The level whose groups are exactly these (the look aside), or 'custom'. */
export function levelOf(groups: readonly DecorGroup[]): LevelId | 'custom' {
  const set = new Set(groups.filter((g) => !LOOK_GROUPS.includes(g) && !KEPT_GROUPS.includes(g)));
  const hit = LEVELS.find((l) => { const g = groupsOf(l); return g.length === set.size && g.every((x) => set.has(x)); });
  return hit ?? 'custom';
}

/** Groups as a record written before the steps names them (plants, debris, water, lights) opened into the steps, in the window's order. */
/** The dark look's groups in a map's record (map_make.rs LOOKS). The map's build writes the darker
 * step alone ("dark"), and the slider counts its steps from the first group: read as it was, the
 * window opened on a dark map with the slider at "As in the game" and the 3D map dark beside it. */
export function lookOfRecord(names: readonly string[]): DecorGroup[] {
  const last = LOOK_GROUPS.reduce((n, g, i) => (names.includes(g) ? i + 1 : n), 0);
  return LOOK_GROUPS.slice(0, last);
}

export function fromRecord(names: readonly string[]): DecorGroup[] {
  const old: Record<string, DecorGroup[]> = {
    plants: ['critters', 'grass'],
    debris: ['stains', 'smallRocks', 'rocks'],
    rocks: ['smallRocks', 'rocks'],
    water: ['waterfalls', 'river'],
    lights: ['rays', 'fires'],
  };
  const want = new Set<string>(names.flatMap((n) => old[n] ?? [n]));
  return ALL_GROUPS.filter((g) => want.has(g));
}
