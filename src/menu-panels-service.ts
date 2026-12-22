/* The service the menupanels:* channels call (src/menu-panels.ts): what the game's main menu has
 * that can be hidden, and a pak with the chosen ones off. The pak starts every file from the copy in
 * force, a mod's if one replaces it, and takes the slot before the earliest mod it started from, so
 * the first copy the game finds is its own. It follows the mods: built again after the background's
 * pak is in step (src/background-fit-service.ts) and after a Dota update. */
import fs from 'node:fs';
import path from 'node:path';
import { ART, BLOCK, menuEntries, menuItems, type MenuBuilt } from './menu-panels.ts';
import { movieInForce } from './background-fit.ts';
import { fileInForce, swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { sharedVpkIndex } from './vpk-shared.ts';
import { buildVpk, type VpkIndex } from './vpk.ts';
import { errorText } from './error-text.ts';
import { t } from './i18n.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

const hiddenOf = (rec: LibRecord): string[] => {
  const list = (rec.generated as { menuPanels?: unknown } | undefined)?.menuPanels;
  return Array.isArray(list) ? list.filter((h): h is string => typeof h === 'string') : [];
};
const isMine = (r: LibRecord) => Array.isArray((r.generated as { menuPanels?: unknown } | undefined)?.menuPanels);

/**
 * @param deps.lang  the window's language: the tiles are titled in Russian for 'ru', else English
 */
export function createMenuPanels({ gamePath, installer, library, lang, log = () => {} }: {
  gamePath: () => string | null | undefined;
  installer: PakInstaller & Pick<Installer, 'slotNumber' | 'swapSlots' | 'langFileOnDisk'>;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  lang: () => string;
  log?: (msg: string) => void;
}) {
  const mine = () => library.list().find(isMine) ?? null;
  const game = (): string => {
    const g = gamePath();
    if (!g) throw new Error(t('Не указана папка игры'));
    return g;
  };
  const pak01 = (): VpkIndex => sharedVpkIndex(path.join(game(), 'dota', 'pak01_dir.vpk'));
  let tableFor: { ix: VpkIndex; lang: string; text: string } | null = null;

  /** The game's words in the window's language: `dota_<lang>` first, then the files events keep
   *  their own in. Kept while pak01 and the language stay. */
  function table(ix: VpkIndex): string {
    const word = lang() === 'ru' ? 'russian' : 'english';
    if (tableFor?.ix === ix && tableFor.lang === word) return tableFor.text;
    const end = `_${word}.txt`;
    const files = [...ix.paths()].filter((p) => p.startsWith('resource/localization/') && p.endsWith(end))
      .sort((a, b) => Number(!a.endsWith(`/dota${end}`)) - Number(!b.endsWith(`/dota${end}`)) || (a < b ? -1 : a > b ? 1 : 0));
    const text = files.map((f) => `${ix.read(f)?.toString('utf8') ?? ''}\n`).join('');
    tableFor = { ix, lang: word, text };
    return text;
  }

  /** The pak's files over the mods as they are now, and which mods' copies they started from. */
  function build(hidden: string[]): { built: MenuBuilt; sources: LibRecord[] } {
    const ix = pak01();
    const own = mine()?.id ?? null;
    const sources: LibRecord[] = [];
    const held = (file: string): Buffer | null => {
      const got = fileInForce({ game: game(), langFolder: installer.langFolder(), records: library.list(), own, file });
      if (got?.from) sources.push(got.from);
      return got?.data ?? null;
    };
    const built = menuEntries((p) => ix.read(p), held, table(ix), hidden, movieInForce(installer, library));
    return { built, sources };
  }

  /** Whether the record already is this build. */
  function holds(rec: LibRecord, hidden: string[], vpk: Buffer): boolean {
    if (rec.enabled === false || hiddenOf(rec).join('\n') !== hidden.join('\n') || !rec.files[0]) return false;
    try { return fs.readFileSync(installer.langFileOnDisk(rec.files[0].relPath)).equals(vpk); } catch { return false; }
  }

  /** The first copy of a file wins: this pak takes the slot of the earliest mod it started from
   *  that is before it. */
  function above(rec: LibRecord, sources: LibRecord[]): LibRecord | null {
    const ours = installer.slotNumber(rec);
    const first = sources
      .map((r) => ({ r, n: installer.slotNumber(r) }))
      .filter((s): s is { r: LibRecord; n: number } => s.n !== null && ours !== null && s.n < ours)
      .sort((a, b) => a.n - b.n)[0];
    if (first) for (const { id, files } of installer.swapSlots(rec, first.r)) library.update(id, { files });
    return library.list().find((r) => r.id === rec.id) ?? null;
  }

  /** Build the pak with `hidden` off and put it above the mods it started from; with nothing to
   *  change, the record goes. Answers the record, or null. */
  function install(hidden: string[]): LibRecord | null {
    const { built, sources } = build(hidden);
    for (const file of built.skipped) log(`menu panels: ${file} of a mod could not be read, left as it is`);
    const old = mine();
    if (!built.entries.length && !hidden.length) {
      if (old) {
        installer.remove(old.files, { recId: old.id });
        library.removeRecord(old.id);
      }
      return null;
    }
    const vpk = buildVpk(built.entries);
    const generated = { menuPanels: hidden };
    if (old && holds(old, hidden, vpk)) return above(old, sources);
    let rec: LibRecord;
    if (old) rec = library.update(old.id, { files: swapPak(installer, old, vpk, false), generated, enabled: true }) as LibRecord;
    else {
      const made = library.add({ name: t('Плашки главного меню'), categoryId: 'backgrounds', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
      rec = library.update(made.id, { generated }) as LibRecord;
    }
    return above(rec, sources);
  }

  /** Built again over the mods as they are now: after the background's pak is in step, and after a
   *  Dota update. Whether it was. */
  function refresh(): boolean {
    const rec = mine();
    if (!rec || rec.enabled === false || !gamePath()) return false;
    try {
      install(hiddenOf(rec));
      return true;
    } catch (err) {
      log(`menu panels: could not build again: ${errorText(err)}`);
      return false;
    }
  }

  return {
    /** What the window shows: each thing the game has, and whether it is shown. */
    state() {
      const rec = mine();
      // with no pick yet, a movie behind the menu already keeps the event's parts away
      const hidden = rec ? hiddenOf(rec) : movieInForce(installer, library) ? [ART, BLOCK] : [];
      const ix = pak01();
      const items = menuItems((p) => ix.read(p), table(ix));
      return {
        installed: !!rec && rec.enabled !== false,
        items: items.map((i) => ({ ...i, shown: !hidden.includes(i.key) })),
      };
    },
    install,
    refresh,
    /** After a Dota update: the record among `ids` built again from the new layouts; the ids built. */
    rebuild(ids: string[]): string[] {
      const id = mine()?.id;
      return id && ids.includes(id) && refresh() ? [id] : [];
    },
  };
}
