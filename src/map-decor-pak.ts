/* The pak of the Optimization groups asked for (main's looks/map_decor.rs decor_pak): each file of
 * theirs with what goes in its place (src/map-optimize-files.ts). The map of one's own builds its pak
 * here too, with a look: another map's ground in place of this one's, the ground in a colour, and
 * files that go in under or over everything else. */
import { buildVpk, entryAt, entryPath, type VpkEntry, type VpkIndex } from './vpk.ts';
import { GROUPS, type Group, type Plan } from './map-optimize.ts';
import { darkenMaterial, sameFill, silentFrom, tintMaterial, type Fill } from './map-optimize-files.ts';
import { tintFactor } from './ground-facets.ts';
import { t } from './i18n.ts';

/** The material every decor material becomes: the game's own, which draws nothing. */
export const BLANK = 'materials/dev/transparent.vmat_c';

/** The ground's look a build puts in: its tint over the map's own grounds (their materials), files
 * that go in last as they are (the ground in polygons), and files that go in first (a catalog
 * terrain's pak). */
export interface Look {
  tint?: [number, number, number] | null;
  grounds?: string[];
  extra?: VpkEntry[];
  under?: VpkEntry[];
}

/** The pak: `ground` (each of the map's grounds and the other map's in its place) written first, so the
 * dusk and the dark darken the ground that is there; a file two groups take goes as the later has it. */
export function decorPak(pak: VpkIndex, plan: Plan, groups: readonly string[], ground: [string, string][] = [], look: Look = {}): Buffer {
  const blank = pak.read(BLANK);
  if (!blank) throw new Error(t('В игре нет файла {0}', BLANK));
  const wanted = (f: Fill) => groups.some((g) => plan.get(g as Group)?.some(([, x]) => sameFill(x, f)));
  const particles = [...plan.values()].flat().filter(([, f]) => f.kind === 'particle').map(([p]) => p);
  const silent = wanted({ kind: 'particle' }) ? silentFrom(pak, particles) : null;
  const models = new Map<string, Buffer>();
  const entries = new Map<string, VpkEntry>();
  const written = new Map<string, Buffer>();
  const put = (p: string, d: Buffer) => { written.set(p, d); entries.set(p, entryAt(p, d)); };
  const current = (p: string) => written.get(p) ?? pak.read(p);
  for (const e of look.under ?? []) { const p = entryPath(e); written.set(p, e.data); entries.set(p, e); }
  for (const [ours, theirs] of ground) {
    const d = pak.read(`${theirs}_c`);
    if (d) put(`${ours}_c`, d);
  }
  // the ground in a colour: its tints multiplied, over another map's ground where there is one
  if (look.tint) {
    const k = tintFactor(look.tint) as [number, number, number];
    for (const m of look.grounds ?? []) {
      const p = `${m}_c`, file = current(p);
      if (!file) continue;
      try { put(p, tintMaterial(file, k)); } catch { /* no tint to colour */ }
    }
  }
  for (const g of GROUPS.filter((x) => groups.includes(x))) {
    for (const [p, fill] of plan.get(g) ?? []) {
      let data: Buffer | null = null;
      if (fill.kind === 'material') data = blank;
      else if (fill.kind === 'particle') data = silent;
      else if (fill.kind === 'bytes') data = fill.data;
      else if (fill.kind === 'darken') {
        const file = current(p);
        try { data = file ? darkenMaterial(file, fill.k) : null; } catch { data = null; }
      } else {
        data = models.get(fill.from) ?? pak.read(fill.from);
        if (data) models.set(fill.from, data);
      }
      if (!data) continue;
      entries.set(p, entryAt(p, data));
    }
  }
  for (const e of look.extra ?? []) { entries.set(entryPath(e), e); }
  return buildVpk([...entries.values()]);
}
