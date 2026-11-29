/* What a catalog card and a mod's window say about a Dota update that reached the mod after its
 * upload (crates/mm-core/src/catalog/patch_impact.rs). Plain rules, kept apart from the fetch in
 * core/patch-impact.ts so the tests can read them.
 *
 * Three levels, by what kind of the mod's files the update changed. A Panorama layout or script of
 * an older game is what stopped Dota at start after 7.42 (game_repair.rs breaks_start); it is the
 * one the card says in warning colours. A model of an older game can lose animations: the card
 * names it, quietly. Anything else (a style, a picture, a sound) is usually invisible, so the card
 * says nothing and only the window mentions it, for the person already asking why something looks
 * off. A mark is a guess from two dates, never a verdict, and each line says the author's rebuild
 * ends it. */
import { fmtDate } from '../ui/format.ts';
import type { PatchMark } from '../api/content.ts';

export interface PatchTag {
  cls: string;
  text: string;
  title: string;
}

const day = (ms: number) => fmtDate(Math.round(ms / 1000));

/** What the window says, one paragraph: which update, what it changed, what that can do. */
export function patchNote(m: PatchMark): string {
  const when = day(m.date);
  const up = day(m.uploaded);
  if (m.level === 'layout') {
    return L`Dota ${m.build} (${when}) поменяла файлы интерфейса, которые подменяет этот мод: ${m.layout}. Мод загружен раньше (${up}). Старая разметка поверх новой игры может не дать Dota запуститься или сломать меню, пока автор не пересоберёт мод.`;
  }
  if (m.level === 'models') {
    return L`Dota ${m.build} (${when}) поменяла модели, которые подменяет этот мод: ${m.models}. Мод загружен раньше (${up}). Со старой моделью могут пропасть анимации или части модели, пока автор не пересоберёт мод.`;
  }
  return L`Dota ${m.build} (${when}) поменяла файлы, которые подменяет этот мод: ${m.changed + m.removed}. Мод загружен раньше (${up}). Обычно этого не видно, но если в игре что-то выглядит не так, причина может быть в этом.`;
}

/** The card's tag, or null for an update the card keeps quiet about. */
export function patchTag(m: PatchMark | null | undefined): PatchTag | null {
  if (!m || m.level === 'minor') return null;
  return { cls: m.level === 'layout' ? 'mtag warn' : 'mtag', text: L`до патча`, title: patchNote(m) };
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
