// Item pictures taken from the installed game instead of scraped off a wiki.
//
// The cosmetics picker needs a thumbnail for every item it offers, and until now those came
// from the Dota wiki: matched by name, rate-limited, wrong when two items are named alike,
// missing for anything the wiki never covered, and useless offline. The game already ships
// every one of them - the item table says where each picture lives (`image_inventory`), and
// the picture itself sits in the game's own pak01 as a compiled texture.
//
// Almost all of them need no decoding at all. Panorama's images are authored as PNG and
// compiled with the format left as PNG, so the .vtex_c is a short header with the PNG file
// appended (see src/vtex.ts): of 3000 item icons in the installed game, 2877 come out whole
// by slicing the header off. Those cost one seek each and work offline, on a fresh install,
// with nothing downloaded.
//
// The rest are DXT or plain pixels, read here too (src/vtex.ts pictureFromVtex, #745): on the
// game of 2026-12-13 all 11 481 item icons in pak01 come out without the Source 2 toolchain
// (src/toolchain.ts). It is still asked for whatever is left, and a picture it found no file for
// is listed beside the cache and not looked for again in that build.
//
// Measured on the real game (2026-08-07): 10 299 items carry a picture, every option in every
// slot the picker offers has one, and their names are unique, so a name is a safe key. One
// CLI call for nine icons costs 898 ms while one call for one costs 865 - the price is
// starting the program, not the icons - so misses are always fetched in one batch.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import crypto from 'node:crypto';
import * as schema from './schema.ts';
import { openVpkIndex, type VpkIndex } from './vpk.ts';
import { pictureFromVtex } from './vtex.ts';
import { runTool } from './toolchain.ts';
import { folderSize } from './folder-size.ts';

// Enough to fill a screen of tiles in one go; the renderer asks in batches of 24.
const MAX_PER_CALL = 60;
/** The picture the game gives an item it has none for: the empty slot. */
const STAND_IN = /(^|\/)testitem_slot_empty$/i;
/** The pictures the toolchain found no file for in this build, beside the cache (#745). */
const ABSENT = 'absent.txt';

const safeName = (imagePath: string) => `${crypto.createHash('sha1').update(imagePath).digest('hex').slice(0, 16)}.png`;

/** Item and hero pictures out of the installed game, cached in userData. */
export function createGameIcons({ userDataDir, toolchain, getGamePath, log = () => {} }: {
  userDataDir: string; toolchain: { pathOf: (name: string) => string | null };
  getGamePath: () => string | null; log?: (msg: string) => void;
}) {
  const root = path.join(userDataDir, 'icons', 'game');
  let index: Map<string, string> | null = null;      // name -> image_inventory path, built from the installed game
  let indexStamp: string | null = null; // which build of the game it was built from
  let pak: VpkIndex | null = null;        // the game's own archive, opened once: its tree is 384 001 entries
  let pakStamp: string | null = null;

  function pakPath(): string | null {
    const game = getGamePath();
    return game ? path.join(game, 'dota', 'pak01_dir.vpk') : null;
  }

  /** The game's own answer to "where is this item's picture", rebuilt when the game changes. */
  function nameIndex(): Map<string, string> | null {
    const game = getGamePath();
    if (!game) return null;
    let stamp: string | null = null;
    try { stamp = schema.gameSchemaStamp(game); } catch { /* unreadable: rebuild every time */ }
    if (index && stamp && stamp === indexStamp) return index;
    try {
      const { text } = schema.readGameSchema(game);
      const map = new Map<string, string>();
      const items = schema.listItems(text);
      for (const item of items) {
        if (item.image && item.name && !STAND_IN.test(item.image)) map.set(item.name, item.image);
      }
      // a set the game shows with the empty slot's picture (Witch Rylai, a vote-only set) shows its first piece's
      for (const item of items) {
        if (!item.name || map.has(item.name) || !item.bundleItems.length) continue;
        const piece = item.bundleItems.map((n) => map.get(n)).find(Boolean);
        if (piece) map.set(item.name, piece);
      }
      index = map;
      indexStamp = stamp;
      log(`game icons: ${map.size} items know where their picture is`);
    } catch (err) {
      log(`game icons: item table unreadable (${(err as Error)?.message || err})`);
      return null;
    }
    // a new build of the game means new pictures: the old cache is not worth keeping
    if (stamp) {
      const marker = path.join(root, 'stamp');
      let old: string | null = null;
      try { old = fs.readFileSync(marker, 'utf-8'); } catch { /* first run */ }
      if (old !== stamp) {
        fs.rmSync(root, { recursive: true, force: true });
        fs.mkdirSync(root, { recursive: true });
        fs.writeFileSync(marker, stamp);
      }
    }
    return index;
  }

  const cacheFile = (imagePath: string) => path.join(root, safeName(imagePath));
  const texturePath = (imagePath: string) => `panorama/images/${imagePath}_png.vtex_c`;

  /** The game's archive, read once per build rather than once per picture. */
  function pakIndex(): VpkIndex | null {
    const file = pakPath();
    if (!file || !fs.existsSync(file)) return null;
    let stamp: string | null = null;
    try { const st = fs.statSync(file); stamp = `${st.size}:${st.mtimeMs}`; } catch { /* reopen */ }
    if (pak && stamp && stamp === pakStamp) return pak;
    try {
      pak = openVpkIndex(file);
      pakStamp = stamp;
      log(`game icons: pak01 index of ${pak.size} entries`);
    } catch (err) {
      log(`game icons: pak01 unreadable (${(err as Error)?.message || err})`);
      pak = null;
    }
    return pak;
  }

  /** Is this usable right now? The game alone is enough for the pictures it stores as PNG. */
  function ready(): boolean {
    const file = pakPath();
    return !!(file && fs.existsSync(file));
  }

  /**
   * Pull these pictures out of the game and into the cache.
   * @param imagePaths values of image_inventory, e.g. "econ/items/abaddon/..."
   */
  async function extract(imagePaths: string[]): Promise<void> {
    // a picture the toolchain once found no file for is not looked for again: 133 of the game's
    // item pictures are not in its pak at all, and each screen showing one started it anew, for
    // seconds, to find nothing. The list goes with the cache when a new build drops it.
    const absent = absentList();
    const left = takeReadyMade(imagePaths).filter((p) => !absent.has(p));
    if (!left.length) return;
    // whatever is stored compressed rather than as a picture: the toolchain or nothing
    const exe = toolchain.pathOf('vrf');
    const pakFile = pakPath();
    if (!exe || !pakFile) return;
    const imagePathsLeft = left;
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-icons-'));
    try {
      const filter = imagePathsLeft.map(texturePath).join(',');
      await runTool(exe, ['-i', pakFile, '-o', tmp, '-d', '-f', filter]);
      fs.mkdirSync(root, { recursive: true });
      for (const imagePath of imagePathsLeft) {
        // the tool keeps the archive's own layout, with the compiled extension resolved
        const from = path.join(tmp, 'panorama', 'images', ...`${imagePath}_png.png`.split('/'));
        if (fs.existsSync(from)) fs.copyFileSync(from, cacheFile(imagePath));
        else fs.appendFileSync(path.join(root, ABSENT), `${imagePath}\n`);
      }
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  }

  function absentList(): Set<string> {
    try { return new Set(fs.readFileSync(path.join(root, ABSENT), 'utf-8').split('\n').filter(Boolean)); } catch { return new Set(); }
  }

  /**
   * Copy out every picture the game already stores as one, and say which are left.
   * @returns the ones nothing here could read
   */
  function takeReadyMade(imagePaths: string[]): string[] {
    const ix = pakIndex();
    if (!ix) return imagePaths.slice();
    const left: string[] = [];
    fs.mkdirSync(root, { recursive: true });
    for (const imagePath of imagePaths) {
      try {
        // a PNG inside, or DXT or plain pixels: all read here without the toolchain (#745)
        const png = pictureFromVtex(ix.read(texturePath(imagePath)));
        if (png) fs.writeFileSync(cacheFile(imagePath), png);
        else left.push(imagePath);
      } catch (err) {
        log(`game icons: ${imagePath} unreadable (${(err as Error)?.message || err})`);
        left.push(imagePath);
      }
    }
    return left;
  }

  /**
   * Pictures for these item names, as data URIs. Anything the game does not have (or that the
   * toolchain could not read) comes back missing, and the caller falls back to the wiki.
   */
  async function getMany(names: string[]): Promise<Record<string, string>> {
    const out: Record<string, string> = {};
    if (!ready()) return out;
    const map = nameIndex();
    if (!map) return out;

    const wanted = new Map<string, string[]>(); // image path -> [names asking for it]
    for (const name of names) {
      const imagePath = map.get(name);
      if (!imagePath) continue;
      const file = cacheFile(imagePath);
      if (fs.existsSync(file)) {
        out[name] = `data:image/png;base64,${fs.readFileSync(file).toString('base64')}`;
        continue;
      }
      const asking = wanted.get(imagePath);
      if (asking) asking.push(name); else wanted.set(imagePath, [name]);
    }
    if (!wanted.size) return out;

    const paths = [...wanted.keys()];
    for (let i = 0; i < paths.length; i += MAX_PER_CALL) {
      const chunk = paths.slice(i, i + MAX_PER_CALL);
      try {
        await extract(chunk);
      } catch (err) {
        log(`game icons: extraction failed (${(err as Error)?.message || err})`);
        break; // the wiki answers for the rest
      }
    }
    for (const [imagePath, asking] of wanted) {
      const file = cacheFile(imagePath);
      if (!fs.existsSync(file)) continue;
      const uri = `data:image/png;base64,${fs.readFileSync(file).toString('base64')}`;
      for (const name of asking) out[name] = uri;
    }
    return out;
  }

  const size = (): number => folderSize(root);

  function clear(): void {
    fs.rmSync(root, { recursive: true, force: true });
    index = null;
    indexStamp = null;
  }

  /**
   * Each hero's portrait out of the installed game, as data URIs, for the item builder's hub:
   * the player's own copy rather than pictures shipped with the app.
   *
   * The landscape one first. Measured on the game of 2026-09-24, only 24 of 124 are stored as a
   * plain PNG, the rest block-compressed, so the toolchain opens those when it is here. Without
   * it, the portrait from hero selection, which is a PNG for 116 of them. The eight left (the
   * newest heroes) keep their glyph. Both go into the same cache as item pictures.
   * @param ids  hero ids without the npc_dota_hero_ prefix, e.g. "antimage"
   * @param tall  the hero selection portrait first, for the builder's grid laid out like the game's
   * @returns the ones a picture was found for
   */
  async function heroPortraits(ids: unknown[], tall = false): Promise<Record<string, string>> {
    const out: Record<string, string> = {};
    if (!ready()) return out;
    // names, never paths: they go into one
    const valid = [...new Set(ids)].filter((id): id is string => typeof id === 'string' && /^[a-z0-9_]+$/.test(id));
    const wide = (id: string) => `heroes/npc_dota_hero_${id}`;
    const upright = (id: string) => `heroes/selection/npc_dota_hero_${id}`;
    const cached = (imagePath: string) => fs.existsSync(cacheFile(imagePath));
    if (tall) takeReadyMade(valid.map(upright).filter((p) => !cached(p)));
    await extract(valid.filter((id) => !tall || !cached(upright(id))).map(wide).filter((p) => !cached(p)));
    if (!tall) takeReadyMade(valid.filter((id) => !cached(wide(id))).map(upright).filter((p) => !cached(p)));
    for (const id of valid) {
      const hit = (tall ? [upright(id), wide(id)] : [wide(id), upright(id)]).find(cached);
      if (hit) out[id] = `data:image/png;base64,${fs.readFileSync(cacheFile(hit)).toString('base64')}`;
    }
    return out;
  }

  /**
   * Abilities' icons out of the installed game, as data URIs, for the window that recolours a hero:
   * the picture is what the colour is seen on. Most are block-compressed, so without the toolchain
   * only the few stored as a PNG come back.
   * @param names  ability names as the game writes them, e.g. "crystal_maiden_crystal_nova", or a
   *   cosmetic's icon under the same folder, "earthshaker/earthshaker_arcana/earthshaker_fissure"
   */
  async function abilityIcons(names: unknown[]): Promise<Record<string, string>> {
    const out: Record<string, string> = {};
    if (!ready()) return out;
    // names, never paths: no "..", no leading slash, a few folders at most
    const valid = [...new Set(names)].filter((n): n is string => typeof n === 'string' && /^[a-z0-9_]+(?:\/[a-z0-9_]+){0,5}$/.test(n));
    const icon = (n: string) => `spellicons/${n}`;
    const missing = valid.map(icon).filter((p) => !fs.existsSync(cacheFile(p)));
    for (let i = 0; i < missing.length; i += MAX_PER_CALL) await extract(missing.slice(i, i + MAX_PER_CALL));
    for (const n of valid) {
      const file = cacheFile(icon(n));
      if (fs.existsSync(file)) out[n] = `data:image/png;base64,${fs.readFileSync(file).toString('base64')}`;
    }
    return out;
  }

  return { ready, getMany, heroPortraits, abilityIcons, size, clear, root };
}

