/* A catalog hero or item mod shown in 3D before it goes in: the mod window's stage (main's
 * models/mod_look.rs).
 *
 * The mod's archive is the catalog's own download, the one an install would use. Its files are
 * unpacked loose into a little game folder whose gameinfo.gi sends the toolchain to the real game
 * for whatever the mod does not bring (src/model-glb.ts looseGlb). The hero preview
 * (src/hero-preview.ts) then reads every file through the mod first: a model the mod replaces is
 * exported from its loose copy, a material or a particle it brings is the one read, a texture it
 * brings is decoded out of its folder. So a recolour shows its colours, an item mod its item on the
 * stock slot, and a model mod its model, without touching the game.
 */
import fs from 'node:fs';
import path from 'node:path';

import { openZip, safeJoin } from './safe-zip.ts';
import { openVpkIndex, type VpkIndex } from './vpk.ts';
import { gameInfo, modelFile, sourceOf, type createModelGlb } from './model-glb.ts';
import { heroModelPath } from './item-builder-assets.ts';
import { heroIdFromName } from './hero-names.ts';
import { shrinkPng } from './paint-art.ts';
import { isVolume, stampOf } from './mod-sounds.ts';
import { listItems, inferredItemSlot } from './schema.ts';
import { canonicalHeroId, canonicalItemSlot, isPersonaItem, itemHeroes, itemSlotId } from './item-builder-slots.ts';

/** What an unpacking leaves last: its presence says it finished. Named as main names it, so the two
 *  builds never take each other's unpackings for their own. */
export const LIST = 'look-2.json';

/** The folders a loose game file of a mod sits under, wherever the author packed it. */
const ROOTS = ['models/', 'materials/', 'particles/', 'scripts/'];

/** The largest side of a picture on a catalog mod's stage. */
export const PICTURE_MAX = 1024;

/**
 * A path inside one of the mod's VPKs the stage may need: any but sounds, the interface and the map,
 * which it never draws and which are the largest part of many mods. A material names its pictures
 * where its author put them ("qizlik/material/image_1_png.vtex"), so a list of folders to take would
 * drop them, and the model came out black.
 */
export function wanted(p: string): boolean {
  const l = p.toLowerCase();
  return !['sounds/', 'soundevents/', 'panorama/', 'resource/', 'maps/', 'videos/', 'cfg/'].some((x) => l.startsWith(x));
}

/** A path of the archive as the game names it, from its first game folder on, whatever folder the
 *  author packed it in ("Pudge/game/dota/models/x.vmdl_c" is "models/x.vmdl_c"); null for the rest. */
export function gamePathOf(rel: string): string | null {
  const low = rel.replace(/\\/g, '/').toLowerCase();
  const at = ROOTS.map((k) => (low.startsWith(k) ? 0 : (low.indexOf(`/${k}`) + 1) || -1)).filter((i) => i >= 0);
  return at.length ? low.slice(Math.min(...at)) : null;
}

function writeAt(source: string, p: string, bytes: Buffer): void {
  const to = safeJoin(source, p);
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.writeFileSync(to, bytes);
}

/**
 * The mod's archive unpacked into `root`: the game files of every VPK in it and its loose ones (a
 * loose file wins over the same path in a VPK, as it does in the game), gameinfo.gi beside them, and
 * the list. Answers the paths unpacked, lower case.
 */
export function unpack(zip: string, root: string, dota: string): string[] {
  fs.rmSync(root, { recursive: true, force: true });
  const source = sourceOf(root), vpks = path.join(root, 'vpk');
  fs.mkdirSync(source, { recursive: true });
  fs.mkdirSync(vpks, { recursive: true });
  const loose: [string, Buffer][] = [];
  const dirs: string[] = [];
  for (const f of openZip(zip).files) {
    const name = f.path.split('/').pop()!;
    if (name.toLowerCase().endsWith('.vpk')) {
      // side by side under their own names, so a _dir.vpk finds its volumes
      const to = safeJoin(vpks, name);
      fs.writeFileSync(to, f.read());
      if (!isVolume(name)) dirs.push(to);
    } else {
      const p = gamePathOf(f.path);
      if (p) loose.push([p, f.read()]);
    }
  }
  const written = new Set<string>();
  for (const dir of dirs.sort()) {
    const ix = openVpkIndex(dir);
    for (const p of [...ix.paths()].filter(wanted)) {
      const bytes = ix.read(p);
      if (!bytes) continue;
      writeAt(source, p.toLowerCase(), bytes);
      written.add(p.toLowerCase());
    }
  }
  for (const [p, bytes] of loose) { writeAt(source, p, bytes); written.add(p); }
  fs.rmSync(vpks, { recursive: true, force: true });
  fs.writeFileSync(path.join(source, 'gameinfo.gi'), gameInfo(dota, source));
  const files = [...written].sort();
  fs.writeFileSync(path.join(root, LIST), JSON.stringify({ stamp: stampOf(zip), files }));
  return files;
}

/** The paths an earlier unpacking of this very archive left, if it finished. */
export function listed(root: string, stamp: string): string[] | null {
  try {
    const l = JSON.parse(fs.readFileSync(path.join(root, LIST), 'utf-8')) as { stamp?: string; files?: unknown };
    return l.stamp === stamp && Array.isArray(l.files) ? l.files.map(String) : null;
  } catch { return null; }
}

const norm = (p: string) => p.replace(/\\/g, '/').replace(/^\/+/, '').toLowerCase();

/** A mod unpacked: what it brings, read before the game's own. */
export interface Look {
  root: string;
  has(p: string): boolean;
  read(p: string): Buffer | null;
  paths(): string[];
  /** the item table the mod brings, which outranks the game's in the game too */
  itemsGame(): string | null;
}

/** The mod unpacked at `root` with these files. */
export function lookAt(root: string, files: string[]): Look {
  const set = new Set(files.map(norm));
  const read = (p: string) => {
    const n = norm(p);
    if (!set.has(n)) return null;
    try { return fs.readFileSync(path.join(sourceOf(root), ...n.split('/'))); } catch { return null; }
  };
  return {
    root,
    has: (p) => set.has(norm(p)),
    read,
    paths: () => files,
    itemsGame: () => read('scripts/items/items_game.txt')?.toString('latin1') ?? null,
  };
}

/** The game's index with the mod's files over it: what the hero preview reads (src/hero-preview.ts pak). */
export function overlay(look: Look, game: VpkIndex): VpkIndex {
  return {
    size: game.size,
    has: (p) => look.has(p) || game.has(p),
    read: (p) => look.read(p) ?? game.read(p),
    *paths() { const mine = new Set(look.paths()); yield* mine; for (const p of game.paths()) if (!mine.has(p)) yield p; },
  };
}

const letters = (s: string) => s.replace(/[^a-z0-9]/gi, '').toLowerCase();

/** The folder a hero's model is in ("models/heroes/shadowshaman/shadowshaman.vmdl": shadowshaman). */
function modelFolder(model: string): string | null {
  const m = norm(model);
  if (!m.startsWith('models/heroes/')) return null;
  return m.slice('models/heroes/'.length).split('/')[0] || null;
}

/** The hero folder a file of a mod belongs to, by letters alone: its model's folder, or its particles' "hero_" folder. */
function folderOf(p: string): string | null {
  const n = norm(p);
  let rest: string | null = null;
  for (const pre of ['models/heroes/', 'materials/models/heroes/']) if (n.startsWith(pre)) { rest = n.slice(pre.length); break; }
  if (rest === null && n.startsWith('particles/units/heroes/')) rest = n.slice('particles/units/heroes/'.length).replace(/^hero_/, '');
  if (rest === null || !rest.includes('/')) return null;
  return letters(rest.split('/')[0]) || null;
}

/**
 * The hero a mod is for (npc_dota_hero_shadow_shaman): the one most of its files belong to, else the
 * one the catalog's name for it means (`hint`, "Shadow Shaman Purple" or its group's "Shadow Shaman").
 * `gamePaths` and `read` are the game's own files.
 */
export function heroOf(modPaths: Iterable<string>, gamePaths: string[], read: (p: string) => Buffer | null, hint: string): string | null {
  const heroes = gamePaths
    .map((p) => /^scripts\/npc\/heroes\/(npc_dota_hero_[\w]+)\.txt$/.exec(p)?.[1])
    .filter((h): h is string => !!h);
  // each hero by the letters of its id and of its model's folder
  const byFolder = new Map<string, string>();
  for (const h of heroes) {
    const short = letters(h.replace(/^npc_dota_hero_/, ''));
    if (!byFolder.has(short)) byFolder.set(short, h);
    let model: string | null = null;
    try { model = heroModelPath({ read }, h); } catch { /* a hero with no script reads no model */ }
    const f = model ? modelFolder(model) : null;
    if (f && !byFolder.has(letters(f))) byFolder.set(letters(f), h);
  }
  const counts = new Map<string, number>();
  for (const p of modPaths) {
    const f = folderOf(p);
    const h = f ? byFolder.get(f) : undefined;
    if (h) counts.set(h, (counts.get(h) ?? 0) + 1);
  }
  let best: string | null = null, most = 0;
  for (const [h, n] of counts) if (n > most) { best = h; most = n; }
  if (best) return best;
  // the catalog's name: its words from the first on, the longest that names a hero
  const words = hint.split(/\s+/).filter(Boolean);
  for (let n = words.length; n >= 1; n--) {
    const id = heroIdFromName(words.slice(0, n).join(' '));
    if (id && heroes.includes(`npc_dota_hero_${id}`)) return `npc_dota_hero_${id}`;
  }
  return null;
}

type Glb = Pick<ReturnType<typeof createModelGlb>, 'glbs' | 'sprites' | 'skinned' | 'looseGlb' | 'looseSprites'>;

/** The pictures made small, by their bytes: a few hundred at most, then it starts again. */
const shrunk = new Map<string, Buffer | null>();
function smallPicture(png: Buffer): Buffer | null {
  const key = png.length + ':' + png.subarray(0, 64).toString('base64') + png.subarray(-64).toString('base64');
  if (shrunk.has(key)) return shrunk.get(key)!;
  const s = shrinkPng(png, PICTURE_MAX);
  if (shrunk.size > 512) shrunk.clear();
  shrunk.set(key, s);
  return s;
}

/**
 * The preview's exporter with a mod over the game: what the mod brings is exported or decoded out of
 * its folder, the rest is the game's, from the same cache as the item builder's.
 */
export function lookExporter(glb: Glb, look: Look) {
  const ours = (model: string) => { const f = modelFile(model); return !!f && look.has(f); };
  return {
    async glbs(models: string[], clips: string[] | 'all' = [], materials = false): Promise<Record<string, string | null>> {
      // every clip of a body is the motions list, which the game's body answers; but a model an effect
      // draws (all its clips, dressed) is the mod's own when the mod brings it: the game's exporter
      // reads the game's archive alone, and lost a mod's dragon round its ancient
      const mine = clips !== 'all' || materials ? models.filter(ours) : [];
      const theirs = models.filter((m) => !mine.includes(m));
      const [game, made] = await Promise.all([
        theirs.length ? glb.glbs(theirs, clips, materials) : Promise.resolve({} as Record<string, string | null>),
        Promise.all(mine.map(async (m) => [m, await glb.looseGlb(look.root, m, clips)] as const)),
      ]);
      const out: Record<string, string | null> = Object.fromEntries(models.map((m) => [m, null]));
      for (const [m, f] of [...Object.entries(game), ...made]) out[m] = f;
      return out;
    },
    async sprites(textures: string[]): Promise<Record<string, Buffer | null>> {
      const mine = textures.filter((t) => look.has(`${t}_c`)), theirs = textures.filter((t) => !look.has(`${t}_c`));
      const [game, made] = await Promise.all([glb.sprites(theirs), glb.looseSprites(look.root, mine)]);
      const out = { ...game, ...made };
      // the stage is a few hundred pixels: a model's 4096-pixel pictures were most of the answer
      for (const [k, v] of Object.entries(out)) if (v) out[k] = smallPicture(v) ?? v;
      return out;
    },
    skinned(model: string, skin: number, bytes: Buffer | null, clip: string | string[] | null = null): Promise<string | null> {
      // the skins' cache is keyed by the game's model: the mod's would be taken for it
      return ours(model) ? Promise.resolve(null) : glb.skinned(model, skin, bytes, clip);
    },
  };
}

/**
 * Every slot of one hero in its stock item, out of the item table: what a catalog mod's stage dresses
 * the hero in (src/mod-look-service.ts). src/item-builder-slots.ts itemSlots leaves out a slot with nothing to pick (a hero
 * with no paid items yet): there the stage had no weapon, and a mod of that weapon showed nothing.
 * Null when the hero has none.
 */
export function stockSlotsOf(text: string, hero: string): { slot: string; stock: string }[] | null {
  const short = canonicalHeroId(hero.replace(/^npc_dota_hero_/, ''));
  const out = new Map<string, string>();
  for (const item of listItems(text)) {
    const equipSlot = canonicalItemSlot(inferredItemSlot(item));
    if (item.prefab !== 'default_item' || !equipSlot || isPersonaItem(item)) continue;
    const heroIds = itemHeroes(text, item).map(canonicalHeroId);
    if (heroIds.includes(short)) out.set(itemSlotId(heroIds, equipSlot), item.id);
  }
  return out.size ? [...out].map(([slot, stock]) => ({ slot, stock })) : null;
}
