/**
 * An arcana's level in its hero's models, for the picks' pak without the item table (src/item-files.ts).
 *
 * The game sets the "arcana" body group of every model a hero wears from the `arcana_level` of the
 * hero_base item worn: Planetfall is level 1 in its first style and 2 in its second. That item is
 * the table's, and the picks' pak goes without the table, so the game reads level 0 and each model
 * shows its group's first choice. Planetfall's own pieces have a dummy there: its refit bracers and
 * weapon, its belt and head drew nothing, and every other bracer and totem kept the left bracer and
 * saddle Planetfall's level takes off (npm run pick-audit, 2026-12-14). So the choice the level makes
 * is made each model's default, as the 3D preview makes it (src/model-bodygroups.ts arcanaGroups).
 */
import { itemVisuals } from './item-builder.ts';
import { itemHeroes, stockModels } from './item-builder-slots.ts';
import { compiledAssetPath } from './item-builder-assets.ts';
import { arcanaGroups } from './model-bodygroups.ts';
import { arcanaLevel } from './hero-preview-picks.ts';

/**
 * The "arcana" choice each model of a hero with an arcana picked has to show by default, by path.
 * A pick's block is in its chosen style, made its first (src/item-builder-styles.ts withStyle).
 * @param list  the picks; one that is not worn as files (a persona's, through the table) gives no level
 * @param text  the game's item table, for the hero's stock models: read only when a level is there
 * @param current  a model as the build has it so far, else the game's
 * @param bodyAt  the hero's own model's path
 */
export function arcanaChoices(list: { block: string; item?: boolean }[], text: () => string, current: (at: string) => Buffer | null | undefined, bodyAt: (hero: string) => string | null): Map<string, Map<string, number>> {
  const levels = new Map<string, number>();
  for (const pick of list) {
    if (!pick.item) continue;
    const level = arcanaLevel(itemVisuals(pick.block, { start: 0 }), 0);
    if (level) for (const hero of itemHeroes(pick.block, { start: 0 })) levels.set(hero, Math.max(levels.get(hero) ?? 0, level));
  }
  const out = new Map<string, Map<string, number>>();
  for (const [hero, level] of levels) {
    const paths = [...stockModels(text(), [hero]).map(compiledAssetPath), bodyAt(hero)].filter((p): p is string => !!p);
    for (const at of new Set(paths)) {
      let groups: Map<string, number> | undefined;
      try { groups = arcanaGroups(current(at) ?? null, undefined, level); } catch { /* a model this cannot read keeps its own */ }
      if (groups) out.set(at, groups);
    }
  }
  return out;
}
