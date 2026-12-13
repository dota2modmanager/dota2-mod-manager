/* The game's whole map, light enough for the Optimization window (main's model_glb.rs map_world):
 * the Source 2 toolchain exports maps/dota.vpk's world once per game build, src/map-scene.ts makes it
 * light, and the heavy export goes. The light copy waits in the build's cache (src/model-glb.ts), so a
 * Dota update takes it with the rest. The first time takes minutes; after that it is a file read.
 */
import fs from 'node:fs';
import path from 'node:path';
import { runTool } from './toolchain.ts';
import { openVpkIndex, readVpkEntryFile } from './vpk-read.ts';
import { readLoadoutMaterial } from './loadout-material.ts';
import { globalLight, hiddenLayers, waterFlowMap } from './map-entities.ts';
import { WORLD_NODE, materialSwaps, vmatJson, type GltfJson } from './map-world-node.ts';
import { LIGHT_FILE, worldExportArgs, slim, cloudPng } from './map-scene.ts';

type Run = (exe: string, args: string[]) => Promise<void>;

/** How long the world's export may run: minutes on a slow disk, not the toolchain's usual minute. */
const WORLD_TIMEOUT_MS = 15 * 60 * 1000;

/**
 * The PNG the toolchain writes of the game's texture `name` into `dir`, out of the map's own archive
 * when it has the texture, else out of pak01; the PNG's path inside `dir`.
 */
export async function texturePng(run: Run, exe: string, game: string, map: string, name: string, dir: string): Promise<string> {
  const lower = name.replace(/\\/g, '/').toLowerCase();
  const stem = (lower.endsWith('_c') ? lower.slice(0, -2) : lower);
  if (!stem.endsWith('.vtex')) throw new Error(`not a texture: ${lower}`);
  const bare = stem.slice(0, -'.vtex'.length);
  if (bare.includes('..') || bare.includes(':')) throw new Error(`not a texture: ${lower}`);
  const file = `${bare}.vtex_c`;
  const ix = openVpkIndex(map);
  const inMap = [...ix.paths()].some((p) => p.toLowerCase() === file);
  const pak = inMap ? map : path.join(game, 'dota', 'pak01_dir.vpk');
  // the toolchain writes into a folder that is there, not one it would have to make
  fs.mkdirSync(dir, { recursive: true });
  await run(exe, ['-i', pak, '-f', file, '-o', dir, '-d']);
  return `${bare}.png`;
}

/** A picture of the map's light (the clouds, the water's flow) as a PNG at most 512 pixels across. */
async function lightPicture(run: Run, exe: string, game: string, map: string, name: string, dir: string): Promise<Buffer> {
  const png = path.join(dir, await texturePng(run, exe, game, map, name, dir));
  const got = cloudPng(fs.readFileSync(png));
  if (!got) throw new Error(`${png} will not read`);
  return got;
}

/**
 * The materials the map's world node swaps in, by vmat path: the vmat as the export would carry it,
 * and the uri of its colour picture, which the toolchain writes into `dir` out of the game. One that
 * will not read is left out.
 */
export async function swapMaterialsOf(run: Run, exe: string, game: string, map: string, vwnod: Buffer, dir: string): Promise<Map<string, [GltfJson, string]>> {
  const pak = path.join(game, 'dota', 'pak01_dir.vpk');
  const out = new Map<string, [GltfJson, string]>();
  for (const s of materialSwaps(vwnod)) {
    if (out.has(s.material)) continue;
    const file = `${s.material.toLowerCase()}_c`;
    const read = readVpkEntryFile(map, file) ?? readVpkEntryFile(pak, file);
    const m = readLoadoutMaterial(read?.data ?? null);
    const colour = m?.textures.g_tColor;
    if (!m || !colour) continue;
    try { out.set(s.material, [vmatJson(s.material, m), await texturePng(run, exe, game, map, colour, dir)]); } catch { /* left out */ }
  }
  return out;
}

/** A word naming another of the game's maps ("winter" for dota_winter.vpk), or null for the default one. */
export function mapWord(word: unknown): string | null {
  return typeof word === 'string' && /^[A-Za-z0-9]{1,16}$/.test(word) ? word : null;
}

/** The light map of the game's own maps, made on demand and kept per game build. */
export function createMapWorld({ glb, toolchain, getGamePath, run = (exe, args) => runTool(exe, args, { timeoutMs: WORLD_TIMEOUT_MS }), log = () => {} }: {
  glb: { cacheRoot: (key: string) => string | null; once: (root: string, files: string[], work: (fresh: string[]) => Promise<void>) => Promise<void> };
  toolchain: { pathOf: (name: string) => string | null };
  getGamePath: () => string | null; run?: Run; log?: (msg: string) => void;
}) {
  /** The light copy of the map archive `map`, cached under `key`; null without the game or the toolchain, or when the export failed (said in the log). */
  async function worldAt(map: string, key: string): Promise<string | null> {
    const game = getGamePath();
    const exe = toolchain.pathOf('vrf');
    const root = glb.cacheRoot(key);
    if (!game || !exe || !root) return null;
    const light = path.join(root, LIGHT_FILE);
    if (fs.existsSync(light)) return light;
    if (!fs.existsSync(map)) return null;
    await glb.once(root, ['maps/dota/world'], async () => {
      if (fs.existsSync(light)) return;
      const started = Date.now();
      const raw = path.join(root, 'export');
      try {
        fs.mkdirSync(raw, { recursive: true });
        const world = path.join(raw, 'world.glb');
        await run(exe, worldExportArgs(map, world));
        // each copy's tint, its layer and its swaps, from the map's world node beside the world
        const node = readVpkEntryFile(map, WORLD_NODE)?.data ?? null;
        const ix = openVpkIndex(map);
        const lumps = [...ix.paths()].filter((p) => p.endsWith('.vents_c')).flatMap((p) => ix.read(p) ?? []);
        // and the pictures of the map's light: the clouds the global light casts, the way the water runs
        const own: [string, Buffer][] = [];
        const clouds = globalLight(lumps).cloud_texture;
        for (const [texture, name] of [[typeof clouds === 'string' ? clouds : null, 'clouds'], [waterFlowMap(lumps), 'waterFlow']] as const) {
          if (!texture) continue;
          try { own.push([name, await lightPicture(run, exe, game, map, texture, path.join(raw, name))]); } catch (err) {
            log(`map 3d: the ${name} picture failed (${(err as Error)?.message || err})`);
          }
        }
        const swaps = node ? await swapMaterialsOf(run, exe, game, map, node, raw) : new Map<string, [GltfJson, string]>();
        const bytes = await slim(world, node, lumps, hiddenLayers(lumps), swaps, own, 256);
        const part = `${light}.part`;
        fs.writeFileSync(part, bytes);
        fs.renameSync(part, light);
        log(`map 3d: made in ${Date.now() - started} ms`);
      } catch (err) {
        log(`map 3d: export failed (${(err as Error)?.message || err})`);
      } finally {
        // the heavy export is a few hundred megabytes the light copy no longer needs, and so is a
        // light copy made the old way
        fs.rmSync(raw, { recursive: true, force: true });
        for (const name of fs.existsSync(root) ? fs.readdirSync(root) : []) {
          if (name.endsWith('.glb') && name !== LIGHT_FILE) fs.rmSync(path.join(root, name), { force: true });
        }
      }
    });
    return fs.existsSync(light) ? light : null;
  }

  /** The light copy of the default map, or of another of the game's maps by its word ("winter"). */
  function world(word?: unknown): Promise<string | null> {
    const game = getGamePath();
    if (!game) return Promise.resolve(null);
    const w = mapWord(word);
    return worldAt(path.join(game, 'dota', 'maps', w ? `dota_${w}.vpk` : 'dota.vpk'), w ? `map-${w}` : 'map');
  }

  /** decor:scene's answer: whether the map is ready (made now, if need be), and whether the toolchain is here at all. */
  async function scene(word?: unknown): Promise<{ ready: boolean; tool: boolean; size?: number }> {
    if (!toolchain.pathOf('vrf')) return { ready: false, tool: false };
    const p = await world(word);
    return p ? { ready: true, tool: true, size: fs.statSync(p).size } : { ready: false, tool: true };
  }

  /** decor:map's answer: the light map's bytes, made first if need be; null when there is none. */
  async function bytes(word?: unknown): Promise<Buffer | null> {
    const p = await world(word);
    return p ? fs.readFileSync(p) : null;
  }

  return { worldAt, world, scene, bytes };
}
