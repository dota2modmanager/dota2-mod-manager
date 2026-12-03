/* What a mod's window says about a Dota update that reached the mod after its upload
 * (crates/mm-core/src/catalog/patch_impact.rs). Plain rules, kept apart from the fetch in
 * core/patch-impact.ts so the tests can read them.
 *
 * The catalog's cards say nothing: most mods a patch reached keep working, and a mark on every old
 * one would steer players away from mods that are fine. Only the window speaks, and only of a
 * Panorama layout or script of an older game, the kind that stopped Dota at start after 7.42
 * (game_repair.rs breaks_start). It is a guess from two dates, never a verdict: a note for the
 * person already looking at the mod, with a way to tell its author. A model or anything else the
 * update changed is left unsaid. */
import { fmtDate } from '../ui/format.ts';
import type { PatchMark } from '../api/content.ts';

const day = (ms: number) => fmtDate(Math.round(ms / 1000));

/** What the window says, one paragraph, or null for an update the window keeps quiet about. */
export function patchNote(m: PatchMark | null | undefined): string | null {
  if (!m || m.level !== 'layout') return null;
  return L`Dota ${m.build} (${day(m.date)}) поменяла файлы интерфейса, которые подменяет этот мод: ${m.layout}. Мод загружен раньше (${day(m.uploaded)}). Многие такие моды работают и дальше; если меню выглядит не так или Dota не запускается с ним, причина может быть в этом, и автору стоит об этом знать.`;
}

/**
 * The text a player pastes where the mod's author reads (the catalog's Discord): which mod and
 * look, which update, and the dates, so nobody has to ask. Nothing about the player or the machine.
 * English, because that is the one language every author there reads.
 */
export function reportText(categoryId: string, name: string, look: string | null, m: PatchMark): string {
  const iso = (ms: number) => new Date(ms).toISOString().slice(0, 10);
  const what = m.level === 'layout' ? `${m.layout} interface (layout or script)` : m.level === 'models' ? `${m.models} model` : `${m.changed + m.removed}`;
  return [
    `Mod after a Dota update: ${name}${look ? ` [${look}]` : ''} (${categoryId})`,
    `Dota ${m.build} (${iso(m.date)}) changed ${what} file(s) this mod replaces; the catalog file is from ${iso(m.uploaded)}.`,
    'Does it still work for you? It may need a rebuild on the new game files.',
  ].join('\n');
}
