'use strict';

/* Where a catalog mod's archive is. mods.json says what a mod is; its archive lies in the releases
 * of h6rd/Dota2PornFx, and that repository's manifest.json has the address of each. The app reads
 * it the same way (crates/mm-core/src/catalog/manifest.rs). */

const MANIFEST_URLS = [
  'https://raw.githubusercontent.com/h6rd/Dota2PornFx/main/manifest.json',
  'https://huggingface.co/datasets/hrdq/Dota2PornFx/resolve/main/manifest.json',
  'https://cdn.jsdelivr.net/gh/h6rd/Dota2PornFx@main/manifest.json',
];

const keyOf = (category, name) => `${String(category).toLowerCase()}/${name}`;
// GitHub writes the spaces of an asset's name as dots, and some entries carry that name as theirs
const dotted = (name) => String(name).replace(/ /g, '.');

/** The address of a mod's archive out of a parsed manifest: (category, file name) -> url or null. */
function releaseFiles(manifest) {
  const maps = [new Map(), new Map(), new Map()];
  const put = (map, key, f) => {
    const old = map.get(key);
    // a name repeated under another tag is the newest one
    if (!old || (f.date || 0) >= (old.date || 0)) map.set(key, f);
  };
  for (const f of manifest.files) {
    if (!f.category || !f.name || !/^https:\/\//.test(f.url || '')) continue;
    const asset = f.asset || f.name;
    put(maps[0], keyOf(f.category, f.name), f);
    put(maps[1], keyOf(f.category, asset), f);
    put(maps[2], keyOf(f.category, dotted(f.name)), f);
    put(maps[2], keyOf(f.category, dotted(asset)), f);
  }
  return (category, name) => {
    const found = maps[0].get(keyOf(category, name)) || maps[1].get(keyOf(category, name))
      || maps[2].get(keyOf(category, dotted(name)));
    return found ? found.url : null;
  };
}

/** Whether so many downloads failed that the sources must have moved, not a file or two. */
const sourcesMoved = (failed, tried) => failed >= 20 && failed * 2 > tried;

module.exports = { MANIFEST_URLS, releaseFiles, sourcesMoved };
