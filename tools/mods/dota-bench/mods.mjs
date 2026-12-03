/**
 * The mods already in the game, which a bench run has to go without: a picture of one mod is
 * read as that mod alone, and on 2026-12-03 four others sat in the language folder beside it.
 */
import fs from 'node:fs';
import path from 'node:path';

/**
 * Of the names in the language folder (`lang`, maps as "maps/<file>") and in the app's item-table
 * folder (`table`), those that are mods: a pak past the game's own pak01, a map, an item table.
 */
export function modsAmong(lang, table) {
  const paks = lang.filter((f) => {
    const m = /^pak(\d+)_dir\.vpk$/i.exec(f);
    return m && Number(m[1]) !== 1;
  });
  const maps = lang.filter((f) => /^maps\/.+\.vpk$/i.test(f));
  const tables = table.filter((f) => /^pak\d+_dir\.vpk$/i.test(f)).map((f) => `../dota_mods/${f}`);
  return [...paks, ...maps, ...tables];
}

const names = (dir) => { try { return fs.readdirSync(dir); } catch { return []; } };

/** The mods in `game` (its `game` folder) for the language folder `dota_<lang>`, as paths inside that folder. */
export function modsIn(game, lang) {
  const folder = path.join(game, `dota_${lang}`);
  return modsAmong(
    [...names(folder), ...names(path.join(folder, 'maps')).map((f) => `maps/${f}`)],
    names(path.join(game, 'dota_mods')),
  );
}
