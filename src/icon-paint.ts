/**
 * What a hero's ability icon layer paints, past what the file names say (src/recolor-layers.ts),
 * from main's #805.
 *
 * Two kinds of icon slipped by in Discord after 4.5.0. A cosmetic's icon whose name is not the
 * ability's: the item table says which ability each such picture stands for (its ability_icon
 * modifiers), so the layer takes those too. And an icon picked in Ability icons: that record copies
 * the picked picture over the ability's files and sat ahead of the paint in the load order, so the
 * paint never showed. The layer now paints the picked picture onto those same files, and the paint
 * record goes ahead of that hero's icon record, which no longer steps in front of it.
 */
import path from 'node:path';
import { forcedFiles, iconFile, type IconModifier } from './ability-icons.ts';
import { sharedVpkIndex } from './vpk-shared.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { RecolorLayer } from './recolor-layers.ts';
import type { LibRecord } from './types.ts';

/**
 * Each icon layer with every picture the item table draws for its ability, and, for an ability the
 * player picked an icon for, the files that pick covers.
 * @returns the file each painted file is read from, where that is not the file itself
 */
export function widenIconLayers(layers: RecolorLayer[], modifiers: IconModifier[], picks: Record<string, string>, has: (file: string) => boolean): Map<string, string> {
  const from = new Map<string, string>();
  for (const l of layers) {
    if (l.kind !== 'abilityIcon' || !l.name) continue;
    const ability = l.name;
    const add = (f: string) => { if (!l.files.includes(f) && has(f)) l.files.push(f); };
    for (const m of modifiers) if (m.asset === ability) add(iconFile(m.modifier));
    const pick = picks[ability];
    if (!pick || !has(iconFile(pick))) continue;
    const source = iconFile(pick);
    for (const f of forcedFiles(ability, pick, modifiers)) {
      add(f);
      if (f !== source && l.files.includes(f)) from.set(f, source);
    }
  }
  return from;
}

/**
 * The record moved ahead of every switched-on mod `over` names that carries one of its files, since
 * the lower pak wins: into a free slot below the first such mod, or in its place (swapped).
 */
export function moveAhead({ installer, library, log }: {
  installer: Pick<Installer, 'slotBase' | 'langFolder' | 'usedPakNames' | 'moveToSlot' | 'swapSlots'>;
  library: Pick<Library, 'list' | 'update'>;
  log: (msg: string) => void;
}, rec: LibRecord, files: string[], over: (other: LibRecord) => boolean = () => true): LibRecord {
  const slotOf = (r: Pick<LibRecord, 'files'>) => Number(/^pak(\d+)$/.exec(installer.slotBase(r as LibRecord) ?? '')?.[1] ?? NaN);
  const mine = slotOf(rec);
  if (!Number.isFinite(mine)) return rec;
  const lang = installer.langFolder();
  let first: LibRecord | null = null;
  for (const other of library.list()) {
    if (other.id === rec.id || other.enabled === false || !over(other)) continue;
    const n = slotOf(other);
    if (!Number.isFinite(n) || n >= mine || (first && n >= slotOf(first))) continue;
    const covers = (other.files || []).some((f) => {
      if (f.root !== 'lang' || !/_dir\.vpk$/i.test(f.relPath)) return false;
      try { const pak = sharedVpkIndex(path.join(lang, f.relPath)); return files.some((p) => pak.has(p)); } catch { return false; }
    });
    if (covers) first = other;
  }
  if (!first) return rec;
  const used = installer.usedPakNames();
  let free: string | null = null;
  for (let i = slotOf(first) - 1; i >= 2 && !free; i--) {
    const base = `pak${String(i).padStart(2, '0')}`;
    if (!used.has(`${base}_dir.vpk`)) free = base;
  }
  log(`${rec.name}: ${first.name} covered its icons from a lower slot, moving ahead of it`);
  if (free) return library.update(rec.id, { files: installer.moveToSlot(rec, free) }) as LibRecord;
  let out = rec;
  for (const m of installer.swapSlots(rec, first)) {
    const updated = library.update(m.id, { files: m.files }) as LibRecord;
    if (m.id === rec.id) out = updated;
  }
  return out;
}
