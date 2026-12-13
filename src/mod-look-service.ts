/* A catalog mod in 3D before it goes in (main's owner/owner_mod_look.rs): a hero or an item of one
 * (src/mod-look.ts), or a model of the world, a ward, a creep, a tower and the like
 * (src/mod-props.ts). The mod window's stage. The archive is downloaded as an install would, unpacked
 * once per version, and the item builder's hero preview draws the hero with the mod's files read
 * before the game's. The user's installed looks stay off it: the stage shows this mod alone.
 */
import path from 'node:path';

import { t } from './i18n.ts';
import { errorText } from './error-text.ts';
import { sharedVpkIndex, type VpkIndex } from './vpk.ts';
import { createHeroPreview, type HeroModels, type PreviewSlot } from './hero-preview.ts';
import { heroOf, listed, lookAt, lookExporter, overlay, stockSlotsOf, unpack, type Look } from './mod-look.ts';
import { stampOf } from './mod-sounds.ts';
import { listedTrees, unpackTrees } from './map-mod-trees.ts';
import { embedGlb } from './glb-embed.ts';
import { clipOf, distinct, effectsFor, groupsOf, modelsFor, noEffects, PROPS } from './mod-props.ts';
import { loadoutModels, loadoutResources } from './loadout-resources.ts';
import { modelParticleEntries } from './model-particles.ts';
import { references } from './resource.ts';
import { bindItemParticle, modelAttachments, particleDef, particleTextures, type ParticleDef } from './particle-spec.ts';
import { heroStage } from './hero-showcase.ts';
import type { createModelGlb } from './model-glb.ts';
import type { AppProgress } from './app-context.ts';
import type { LoadoutResources } from '../renderer/api/preview3d.ts';

/** The catalog's categories whose mods the stage can show a hero for: a hero, and an item of a hero. */
const SHOWN = ['heroes', 'hero-items'];

type Glb = Pick<ReturnType<typeof createModelGlb>, 'glbs' | 'sprites' | 'skinned' | 'looseRoot' | 'looseGlb' | 'looseSprites'>;

/** What modProps answers: the stage's models, with every group's first model named for the window's tabs. */
type PropsAnswer = (Extract<HeroModels, { ok: true }> & { companions: { model: string; clip: string | null; glb: Uint8Array }[]; models: string[]; index: number })
  | { ok: false; reason: string; error?: string };

/** The stage's catalog mods, unpacked and drawn. */
export function createModLook({ glb, gamePath, vanilla, hasTool, download, progress, log }: {
  glb: Glb;
  gamePath: () => string | null;
  /** the game's own item table */
  vanilla: () => string;
  hasTool: () => boolean;
  /** the catalog's archive, the one an install would use */
  download: (category: string, file: string) => Promise<string>;
  progress: (evt: AppProgress) => void;
  log: (msg: string) => void;
}) {
  /** One unpacking at a time: the window asks for the hero and then the models of the same mod. */
  let unpacking: Promise<unknown> = Promise.resolve();
  const oneAtATime = <T>(job: () => Promise<T> | T): Promise<T> => {
    const run = unpacking.then(job, job);
    unpacking = run.catch(() => {});
    return run;
  };

  const pak01 = (game: string) => sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));

  /** The mod unpacked, downloaded the first time and again when the catalog has a new version. */
  async function look(category: string, file: string): Promise<Look> {
    if (!SHOWN.includes(category) && !(PROPS as readonly string[]).includes(category)) throw new Error(`no 3D for ${category}`);
    let zip: string;
    try {
      zip = await download(category, file);
      // the download's bar is the install's, which an install closes; the stage has no install after it
      progress({ type: 'done', label: file });
    } catch (err) {
      progress({ type: 'error', label: file, message: errorText(err) });
      throw err;
    }
    const stamp = stampOf(zip);
    // each version of the archive in a folder of its own: the models exported out of the last one
    // are never taken for this one's, and nothing is deleted from under a running export
    const root = glb.looseRoot(`look/${category}/${file}/${stamp}`);
    const game = gamePath();
    if (!root || !game) throw new Error(t('Не указана папка игры'));
    return oneAtATime(() => lookAt(root, listed(root, stamp) ?? unpack(zip, root, path.join(game, 'dota'))));
  }

  /** `{hero: "shadow_shaman"}` for the hero the mod is for, by its files or else by `hint`, the
   *  catalog's name for it; `{hero: null}` for a mod of no hero; `{error}`. */
  async function hero(category: string, file: string, hint: string): Promise<{ hero?: string | null; error?: string }> {
    let mod: Look;
    try { mod = await look(category, file); } catch (err) {
      log(`mod look: ${errorText(err)}`);
      return { error: errorText(err) };
    }
    const game = gamePath();
    let ix: VpkIndex;
    try { ix = pak01(game!); } catch { return { error: t('Не указана папка игры') }; }
    const read = (p: string) => mod.read(p) ?? ix.read(p);
    const gamePaths = [...ix.paths()].filter((p) => p.startsWith('scripts/npc/heroes/'));
    const h = heroOf(mod.paths(), gamePaths, read, hint);
    return { hero: h ? h.replace(/^npc_dota_hero_/, '') : null };
  }

  /** The hero in the slots' stock items as preview3d:models answers, with the mod's files over the game's. */
  async function models(category: string, file: string, heroName: string, asked: PreviewSlot[]): Promise<HeroModels | { ok: false; reason: 'no-mod' | 'no-body'; error: string }> {
    const started = Date.now();
    if (!hasTool()) return { ok: false, reason: 'no-tool' };
    let mod: Look;
    try { mod = await look(category, file); } catch (err) {
      log(`mod look: ${errorText(err)}`);
      return { ok: false, reason: 'no-mod', error: errorText(err) };
    }
    const text = mod.itemsGame() ?? vanilla();
    const slots = stockSlotsOf(text, heroName) ?? asked;
    // its own preview: the item builder's keeps the game's models under the same names
    const preview = createHeroPreview({
      glb: lookExporter(glb, mod), library: { list: () => [] }, gamePath, vanilla: () => text,
      pak: (game) => overlay(mod, pak01(game)), log,
    });
    const got = await preview.models(heroName, slots, true);
    if (got.ok) log(`mod look: ${file} answered in ${Date.now() - started} ms`);
    return got;
  }

  /**
   * A catalog mod of the world as the hero stage answers preview3d:models: the model at `index` of
   * the mod's models stands as the body, in its idle, dressed with its pictures (the mod's over the
   * game's), with its attachments and the particles its model lists; the others stand beside it.
   */
  async function props(category: string, file: string, at: number): Promise<PropsAnswer> {
    if (!(PROPS as readonly string[]).includes(category)) return { ok: false, reason: 'no-mod', error: `no 3D for ${category}` };
    const started = Date.now();
    if (!hasTool()) return { ok: false, reason: 'no-tool' };
    let mod: Look;
    try { mod = await look(category, file); } catch (err) {
      log(`mod look: ${errorText(err)}`);
      return { ok: false, reason: 'no-mod', error: errorText(err) };
    }
    let ix: VpkIndex;
    try { ix = pak01(gamePath()!); } catch { return { ok: false, reason: 'no-game' }; }
    const read = (p: string) => mod.read(p) ?? ix.read(p);
    const units = ix.read('scripts/npc/npc_units.txt')?.toString('latin1') ?? null;
    const all = distinct(modelsFor(category, mod.paths(), units), read);
    if (!all.length) return { ok: false, reason: 'no-models' };
    const groups = groupsOf(category, all);
    const index = Math.min(Math.max(0, Math.trunc(at) || 0), groups.length - 1);
    const exporter = lookExporter(glb, mod);
    // one model after another: two models of one mod share pictures, and the toolchain exporting
    // both at once wrote the same files from two processes and failed on them
    const dressed = new Map<string, { clip: string | null; glb: Buffer }>();
    for (const model of all) {
      const clip = clipOf(read(`${model}_c`));
      const f = (await exporter.glbs([model], clip ? [clip] : []))[model];
      if (!f) continue;
      const [bytes] = await loadoutModels([{ file: f, model, skin: 0 }], read, exporter).catch(() => [null]);
      if (bytes) dressed.set(model, { clip, glb: bytes });
    }
    const group = groups[index];
    const first = dressed.get(group[0]);
    if (!first) return { ok: false, reason: 'no-models' };
    const bodyFile = read(`${group[0]}_c`);
    // the particles its model lists, and the category's and the mod's at the game's paths
    const named = (p: string) => { const b = read(`${p}_c`); try { return b ? references(b).filter((r) => r.endsWith('.vpcf')) : []; } catch { return []; } };
    const more = effectsFor(category, group[0], mod.paths(), (p) => ix.has(p), named);
    const listedFx = noEffects(category) ? [] : [...modelParticleEntries(bodyFile), ...more.map((p) => ({ path: p, config: '' }))];
    const budget = { left: 256 };
    const particles = listedFx.flatMap((l) => {
      const def = particleDef(read, l.path, budget);
      return def ? [{ part: -1, def: bindItemParticle(def, undefined, l.config) }] : [];
    });
    const defs = particles.map((x) => x.def);
    const resources = await loadoutResources(defs, read, exporter);
    const sprites = await spritesOf(exporter, defs, resources);
    const parts = group.slice(1).flatMap((m) => {
      const d = dressed.get(m);
      return d ? [{ slot: 'prop', name: m, glb: new Uint8Array(d.glb), attachments: modelAttachments(read(`${m}_c`)), hidden: [] as string[] }] : [];
    });
    const companions = groups.flatMap((g, i) => {
      const d = i === index ? undefined : dressed.get(g[0]);
      return d ? [{ model: g[0], clip: d.clip, glb: new Uint8Array(d.glb) }] : [];
    });
    log(`mod look: ${file}, group ${index + 1} of ${groups.length} (${group.length} models), ${particles.length} effects, in ${Date.now() - started} ms`);
    return {
      ok: true, body: new Uint8Array(first.glb), clip: first.clip ?? '', model: group[0], motions: [], stage: heroStage(null, null, []), pedestal: null,
      parts, missing: [], hidden: [], attachments: modelAttachments(bodyFile), particles, sprites, resources, companions,
      models: groups.map((g) => g[0]), index,
    };
  }

  /** A catalog Trees mod for the map's 3D view: `{models}`, the tree models it brings (its archive
   *  downloaded as an install would and unpacked once), `{error}`, or null without a game. */
  async function trees(file: string): Promise<{ models?: string[]; error?: string } | null> {
    const root = glb.looseRoot(`trees/${file}`), game = gamePath();
    if (!root || !game) return null;
    const had = listedTrees(root);
    if (had) return { models: had };
    let zip: string;
    try {
      zip = await download('trees', file);
      progress({ type: 'done', label: file });
    } catch (err) {
      progress({ type: 'error', label: file, message: errorText(err) });
      return { error: errorText(err) };
    }
    try { return { models: await oneAtATime(() => unpackTrees(zip, root, path.join(game, 'dota'))) }; } catch (err) {
      log(`decor mod trees: ${errorText(err)}`);
      return { error: errorText(err) };
    }
  }

  /** One of a Trees mod's models as GLB bytes with its pictures inside; null when it has none. */
  async function treeModel(file: string, model: string): Promise<Buffer | null> {
    const root = glb.looseRoot(`trees/${file}`);
    const at = root ? await glb.looseGlb(root, model, []) : null;
    if (!at) return null;
    try { return embedGlb(at); } catch (err) { log(`decor mod model: ${errorText(err)}`); return null; }
  }

  return { hero, models, props, trees, treeModel };
}

/** The pictures these systems draw with, as the window takes them (src/hero-preview.ts spritesOf). */
async function spritesOf(exporter: { sprites: (t: string[]) => Promise<Record<string, Buffer | null>> }, defs: ParticleDef[], res: LoadoutResources): Promise<Record<string, Uint8Array>> {
  const wanted = [...new Set([...defs.flatMap(particleTextures), ...Object.keys(res.sheets), ...Object.values(res.materials).flatMap((m) => Object.values(m.textures))])];
  const got = wanted.length ? await exporter.sprites(wanted) : {};
  return Object.fromEntries(Object.entries(got).filter((e): e is [string, Buffer] => !!e[1]).map(([k, v]) => [k, new Uint8Array(v)]));
}

/** What createModLook gives. */
export type ModLook = ReturnType<typeof createModLook>;
