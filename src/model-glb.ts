// Models out of the installed game as glTF, for a 3D preview of a hero in the chosen items (issue #417).
//
// The Source 2 toolchain (src/toolchain.ts) turns a compiled model straight out of pak01 into a
// GLB with its textures as PNG files beside it, and with the clips asked for. Measured on the
// real game (2026-11-03): Techies with its idle 1.2 s and 2.3 MB, a wearable 1.1 s, and most of
// that is the program starting, so the models a preview asks for go out in one call, the way
// src/game-icons.ts fetches its pictures.
//
// The export runs as a child process, which keeps the main process free. The cache lives in
// userData under the game's build: a new build can change any model, so the old cache goes.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { withSkin } from './model-skin.ts';
import { modelFile, glbAt, foundGlb, gameInfo, sourceOf, looseTexture, exportArgs, spriteAt, cubeAt } from './model-glb-files.ts';
import crypto from 'node:crypto';
import { runTool } from './toolchain.ts';
import { gameSchemaStamp } from './schema-items.ts';
import { spriteFrames } from './sprite-frames.ts';

type Run = (exe: string, args: string[]) => Promise<void>;

export { modelFile, glbAt, foundGlb, gameInfo, sourceOf, looseTexture, exportArgs, spriteAt, cubeAt } from './model-glb-files.ts';

/**
 * How many exports run at once: half the machine's cores, two to six. Most of an export is the
 * program opening the game's archive (about 3 s), which is work for a core, not the disk: with two,
 * a hero's third model (a pedestal, an immortal with clips of its own) and its pictures waited in
 * line, and a cold Terrorblade took 8.8 s where its slowest single export is 3.4 s.
 */
const MAX_EXPORTS = Math.max(2, Math.min(6, Math.floor(os.availableParallelism() / 2)));

/** GLB files of the game's models, made on demand and kept per game build. */
export function createModelGlb({ userDataDir, toolchain, getGamePath, run = runTool, log = () => {} }: {
  userDataDir: string; toolchain: { pathOf: (name: string) => string | null };
  getGamePath: () => string | null; run?: Run; log?: (msg: string) => void;
}) {
  const base = path.join(userDataDir, 'models3d');
  let runs = 0;
  // a few exports at once (MAX_EXPORTS), the rest wait their turn
  let running = 0;
  const waiting: (() => void)[] = [];
  const limited = async (work: () => Promise<void>) => {
    if (running >= MAX_EXPORTS) await new Promise<void>((go) => waiting.push(go));
    running++;
    try { await work(); } finally { running--; waiting.shift()?.(); }
  };
  // A file on its way is waited for, not exported a second time over itself.
  const exporting = new Map<string, Promise<void>>();
  const exportOnce = async (root: string, files: string[], work: (fresh: string[]) => Promise<void>) => {
    const key = (file: string) => `${root}|${file}`;
    const busy = files.flatMap((file) => exporting.get(key(file)) ?? []);
    const fresh = files.filter((file) => !exporting.has(key(file)));
    const job = fresh.length ? limited(() => work(fresh)) : null;
    if (job) for (const file of fresh) exporting.set(key(file), job);
    await Promise.all([...busy, ...(job ? [job] : [])]);
    for (const file of fresh) exporting.delete(key(file));
  };

  /** This build's folder, made empty the first time a build is seen. */
  function buildRoot(game: string): string {
    let stamp = 'unknown';
    try { stamp = gameSchemaStamp(game); } catch { /* unreadable: one folder for all */ }
    const dir = path.join(base, crypto.createHash('sha1').update(stamp).digest('hex').slice(0, 12));
    if (!fs.existsSync(dir)) {
      fs.rmSync(base, { recursive: true, force: true });
      fs.mkdirSync(dir, { recursive: true });
    }
    return dir;
  }

  /**
   * The GLB of each model, exported if it is not in the cache yet; a model the game lacks, or
   * any model when the toolchain is not downloaded, comes back as null.
   * @param models model paths as items_game names them, "models/heroes/techies/techies.vmdl"
   * @param clips animation clips to keep, for the hero's body; wearables follow its bones. 'all' is every clip and no pictures
   */
  async function glbs(models: string[], clips: string[] | 'all' = [], materials = false): Promise<Record<string, string | null>> {
    const game = getGamePath();
    const exe = toolchain.pathOf('vrf');
    const out: Record<string, string | null> = Object.fromEntries(models.map((m) => [m, null]));
    if (!game || !exe) return out;
    const pakFile = path.join(game, 'dota', 'pak01_dir.vpk');
    // the clips are part of the file: a body with its idle is another cache entry than one without
    const root = path.join(buildRoot(game), clips === 'all' ? (materials ? 'full' : 'motions') : clips.length ? `clips-${clips.join('-').replace(/[^\w-]/g, '')}` : 'bones');
    const files = new Map(models.map((m) => [m, modelFile(m)]));
    const missing = () => [...new Set([...files.values()].filter((f): f is string => !!f && !foundGlb(root, f)))];
    if (missing().length) {
      await exportOnce(root, missing(), async (wanted) => {
        const started = Date.now();
        try {
          // one model alone, the toolchain takes -o for the file itself, not a folder to lay it out in
          const to = wanted.length === 1 ? glbAt(root, wanted[0]) : root;
          fs.mkdirSync(wanted.length === 1 ? path.dirname(to) : root, { recursive: true });
          await run(exe, exportArgs(pakFile, to, wanted, clips, materials));
          log(`models 3d: ${wanted.length} exported in ${Date.now() - started} ms`);
        } catch (err) {
          log(`models 3d: export failed (${(err as Error)?.message || err})`);
        }
      });
    }
    for (const [m, f] of files) if (f) out[m] = foundGlb(root, f);
    return out;
  }

  /**
   * The GLB of a model in another material set, or null where it has no such set. The archive holds
   * the model in its first set, and the toolchain draws what the model's own meshes say, so the
   * file exported is the model with the set made its own (src/model-skin.ts). It lies alone in a
   * little game folder whose gameinfo.gi points at the real game, which is where the toolchain
   * finds its materials and pictures.
   * @param model  as items_game names it
   * @param bytes  the model's file out of the archive
   * @param clip   a clip of its own to keep, for a wearable that has one
   */
  async function skinned(model: string, skin: number, bytes: Buffer | null, clip: string | string[] | null = null): Promise<string | null> {
    const game = getGamePath();
    const exe = toolchain.pathOf('vrf');
    const file = modelFile(model);
    if (!game || !exe || !file || !bytes) return null;
    const clips = Array.isArray(clip) ? clip : clip ? [clip] : [];
    const cacheKey = crypto.createHash('sha1').update(JSON.stringify([skin, clips])).digest('hex').slice(0, 12);
    const root = path.join(buildRoot(game), 'skins', cacheKey);
    const found = foundGlb(root, file);
    if (found) return found;
    const worn = withSkin(bytes, skin);
    if (!worn || worn === bytes) return null;
    await exportOnce(root, [file], async () => {
      try {
        const folder = path.join(root, 'source', 'game', 'mm');
        const at = path.join(folder, ...file.split('/'));
        fs.mkdirSync(path.dirname(at), { recursive: true });
        fs.writeFileSync(at, worn);
        fs.writeFileSync(path.join(folder, 'gameinfo.gi'), gameInfo(path.join(game, 'dota')));
        const to = glbAt(root, file);
        fs.mkdirSync(path.dirname(to), { recursive: true });
        await run(exe, exportArgs(at, to, [], clips));
      } catch (err) {
        log(`models 3d: skin export failed (${(err as Error)?.message || err})`);
      }
    });
    return foundGlb(root, file);
  }

  /**
   * PNG textures plus every exported sheet frame, keyed by sequence and frame number.
   * The base key remains available to older callers. Null for one the game lacks.
   * @param textures texture paths as a particle names them, "materials/particle/smoke/wispy.vtex"
   */
  async function sprites(textures: string[]): Promise<Record<string, Buffer | null>> {
    const game = getGamePath();
    const exe = toolchain.pathOf('vrf');
    const out: Record<string, Buffer | null> = Object.fromEntries(textures.map((t) => [t, null]));
    const valid = textures.filter((t) => /^materials\/[\w/.-]+\.vtex$/.test(t) && !t.includes('..'));
    if (!game || !exe || !valid.length) return out;
    const root = path.join(buildRoot(game), 'sprites');
    const missing = () => [...new Set(valid.filter((t) => !spriteAt(root, t)))];
    if (missing().length) {
      await exportOnce(root, missing(), async (wanted) => {
        const started = Date.now();
        try {
          fs.mkdirSync(root, { recursive: true });
          await run(exe, ['-i', path.join(game, 'dota', 'pak01_dir.vpk'), '-o', root, '-d', '-f', wanted.map((t) => `${t}_c`).join(',')]);
          log(`sprites: ${wanted.length} exported in ${Date.now() - started} ms`);
        } catch (err) {
          log(`sprites: export failed (${(err as Error)?.message || err})`);
        }
      });
    }
    for (const t of valid) {
      const at = spriteAt(root, t) ?? cubeAt(root, t);
      out[t] = at ? fs.readFileSync(at) : null;
      for (const frame of spriteFrames(root, t)) out[frame.key] = fs.readFileSync(frame.file);
    }
    return out;
  }

  /**
   * The pictures of textures out of any archive (a catalog terrain's pak, src/map-paint.ts) as PNG,
   * cached under `key`; the list is cut into pieces exported side by side, since a run is mostly one
   * core reading the archive. Null for a texture the archive has not got.
   */
  async function spritesIn(vpk: string, key: string, textures: string[]): Promise<Record<string, Buffer | null>> {
    const out: Record<string, Buffer | null> = Object.fromEntries(textures.map((t) => [t, null]));
    const ok = (t: string) => t.endsWith('.vtex') && !t.includes('..') && /^[\w/.-]+$/.test(t);
    const game = getGamePath(), exe = toolchain.pathOf('vrf');
    if (!game || !exe) return out;
    const root = path.join(buildRoot(game), `sprites-${key}`);
    const wanted = [...new Set(textures.filter((t) => ok(t) && !spriteAt(root, t)))];
    if (wanted.length) {
      const started = Date.now();
      fs.mkdirSync(root, { recursive: true });
      const size = Math.ceil(wanted.length / Math.max(1, Math.min(MAX_EXPORTS, wanted.length)));
      const pieces = Array.from({ length: Math.ceil(wanted.length / size) }, (_, i) => wanted.slice(i * size, (i + 1) * size));
      await Promise.all(pieces.map((chunk) => run(exe, ['-i', vpk, '-o', root, '-d', '-f', chunk.map((t) => `${t}_c`).join(',')])
        .catch((err) => log(`sprites: export failed (${(err as Error)?.message || err})`))));
      log(`sprites: ${wanted.length} of ${key} in ${pieces.length} runs, ${Date.now() - started} ms`);
    }
    for (const t of textures.filter(ok)) { const at = spriteAt(root, t); out[t] = at ? fs.readFileSync(at) : null; }
    return out;
  }

  /** The folder of a mod unpacked loose (src/mod-look.ts), by a key naming the mod and its version;
   *  under this build's folder, so a Dota update takes it with the rest. Null without a game. */
  function looseRoot(key: string): string | null {
    const game = getGamePath();
    return game ? path.join(buildRoot(game), 'mods', crypto.createHash('sha1').update(key).digest('hex').slice(0, 12)) : null;
  }

  /**
   * The GLB of a model a mod brings, exported out of its loose copy under `root` (sourceOf), the mod's
   * folder searched before the game's for its materials; null when the mod has no such model.
   * @param clips the clips to keep, or 'all': every clip, with the pictures
   */
  async function looseGlb(root: string, model: string, clips: string[] | 'all'): Promise<string | null> {
    const exe = toolchain.pathOf('vrf');
    const file = modelFile(model);
    if (!exe || !file) return null;
    const out = path.join(root, clips === 'all' ? 'glb-all' : clips.length ? `glb-${clips.join('-').replace(/[^\w-]/g, '')}` : 'glb');
    const found = foundGlb(out, file);
    if (found) return found;
    const at = path.join(sourceOf(root), ...file.split('/'));
    if (!fs.existsSync(at)) return null;
    await exportOnce(out, [file], async () => {
      const to = glbAt(out, file);
      try {
        fs.mkdirSync(path.dirname(to), { recursive: true });
        // one file in, so no list of files to pick out of it
        await run(exe, clips === 'all'
          ? ['-i', at, '-o', to, '-d', '--gltf_export_format', 'glb', '--gltf_export_animations', '--gltf_export_materials']
          : exportArgs(at, to, [], clips));
      } catch (err) {
        log(`models 3d: mod export failed (${(err as Error)?.message || err})`);
      }
    });
    return foundGlb(out, file);
  }

  /** The pictures of the textures a mod brings, decoded out of its loose folder; null for one it lacks. */
  async function looseSprites(root: string, textures: string[]): Promise<Record<string, Buffer | null>> {
    const out: Record<string, Buffer | null> = Object.fromEntries(textures.map((t) => [t, null]));
    const exe = toolchain.pathOf('vrf');
    if (!exe) return out;
    const source = sourceOf(root), decoded = path.join(root, 'sprites');
    const at = (t: string) => path.join(source, ...`${t}_c`.split('/'));
    const wanted = [...new Set(textures.filter((t) => looseTexture(t) && !spriteAt(decoded, t) && fs.existsSync(at(t))))];
    if (wanted.length) {
      await exportOnce(decoded, wanted, async (fresh) => {
        const started = Date.now();
        // a folder per run: two of a mod's lists decode side by side (the body's and the particles')
        const pending = path.join(root, `pending-${process.pid}-${++runs}`);
        try {
          for (const t of fresh) {
            const to = path.join(pending, ...`${t}_c`.split('/'));
            fs.mkdirSync(path.dirname(to), { recursive: true });
            fs.copyFileSync(at(t), to);
          }
          fs.mkdirSync(decoded, { recursive: true });
          await run(exe, ['-i', pending, '--recursive', '-e', 'vtex_c', '-o', decoded, '-d', '--threads', String(MAX_EXPORTS)]);
          log(`sprites: ${fresh.length} of a mod in ${Date.now() - started} ms`);
        } catch (err) {
          log(`sprites: mod export failed (${(err as Error)?.message || err})`);
        } finally {
          fs.rmSync(pending, { recursive: true, force: true });
        }
      });
    }
    for (const t of textures.filter(looseTexture)) {
      const found = spriteAt(decoded, t) ?? cubeAt(decoded, t);
      out[t] = found ? fs.readFileSync(found) : null;
      for (const frame of spriteFrames(decoded, t)) out[frame.key] = fs.readFileSync(frame.file);
    }
    return out;
  }

  /** Everything exported so far, gone. */
  /** This build's cache folder `key` (src/map-world.ts keeps the map there); null without a game. */
  function cacheRoot(key: string): string | null {
    const game = getGamePath();
    return game ? path.join(buildRoot(game), key) : null;
  }

  function clear(): void { fs.rmSync(base, { recursive: true, force: true }); }

  return { glbs, skinned, sprites, looseRoot, looseGlb, looseSprites, spritesIn, cacheRoot, once: exportOnce, clear };
}
