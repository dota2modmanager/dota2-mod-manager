/* A hero recoloured part by part, as one record in My mods (issue #422; what the parts are is
 * src/recolor-layers.ts). The window lists the hero's layers and sends a colour for each one that is
 * on; the pak is built from the game's own pak01, a file at a time, and goes early in the load order
 * with the hero items, so it wins over a catalog mod of the same hero.
 *
 * Particles take the colour through src/recolor.ts. A picture is a compiled texture. Most of the
 * hero's are block-compressed (all his small icons, nearly every ability icon): ValveResourceFormat
 * reads one out as a PNG, it is repainted (`repaint`, Electron's image codec in the app), and
 * Valve's compiler builds it again, as the child of a stylesheet that names it, which is how
 * Panorama compiles a picture. The body's textures go the same way, as the colour of a material of
 * the hero shader, and come back under the game's own names. A texture with a PNG inside
 * (src/vtex.ts) needs neither tool: its PNG is repainted and put back behind the same header.
 *
 * A Dota update that reached the record builds it again with the same colours, a step at a time,
 * after the update's repair has answered; the record's mark goes when that is done. */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { heroAbilities, heroLayers, heroModelFolder, itemModelPaths, modelColorTextures, withChildren, withShares, type RecolorLayer } from './recolor-layers.ts';
import { recolorResource } from './recolor.ts';
import { Recipe, parseLook, partOf, splitKey } from './paint-recipe.ts';
import { dirOf, materialsByColor, partPictures, partsView, type MaterialOf, type PartView } from './hero-paint-parts.ts';
import { allArt, composeArt, loadArt, repaintPng, saveArt } from './paint-art.ts';
import { outputs, paintPictures, type Picture } from './hero-paint-pictures.ts';
import { references } from './resource.ts';
import { pngFromVtex } from './vtex.ts';
import { localizationTokens } from './cosmetic-names.ts';
import { findItem } from './schema-items.ts';
import { iconModifiers } from './ability-icons.ts';
import { moveAhead, widenIconLayers } from './icon-paint.ts';
import type { Installer } from './installer.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { buildVpk, entryAt, entryPath, sharedVpkIndex, type VpkEntry } from './vpk.ts';
import { runTool } from './toolchain.ts';
import type { CompileJob } from './resource-compiler.ts';
import { PAUSE, runSteps } from './steps.ts';
import { t } from './i18n.ts';
import { errorText } from './error-text.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** What a hero's paint record was built from: the hero, each layer's colour as '#rrggbb[:mode]', and the stock items he wore. */
export interface PaintGenerated { paint: string; label: string; layers: Record<string, string>; items?: string[]; left?: number }

/** A model layer's textures and their copies: the textures in the same folder that are the same
 *  part (one name, another hash), each once, in the order met. */
function withCopies(files: string[], byPart: Map<string, string[]>): string[] {
  const out: string[] = [];
  for (const f of files) for (const p of [f, ...(byPart.get(`${dirOf(f)}|${partOf(f)}`) ?? [])]) if (!out.includes(p)) out.push(p);
  return out;
}

/** One layer as the window lists it; an effect layer with its particles, for the 3D preview to tint. */
export interface PaintLayerView { id: string; kind: RecolorLayer['kind']; name: string | null; files: number; particles?: string[]; shares?: string[]; parts?: PartView[] }

const HERO = /^[a-z0-9_]{2,40}$/;
const ITEM_ID = /^\d{1,9}$/;
const LANG_FILE: Record<string, string> = { ru: 'russian', en: 'english', 'zh-CN': 'schinese' };
/** The worn items as the window hands them: item ids, no more than a hero has slots for. */
const wornOf = (items: unknown): string[] => (Array.isArray(items) ? [...new Set(items.filter((x): x is string => typeof x === 'string' && ITEM_ID.test(x)))].slice(0, 24) : []);
// the item's own particles, as its visuals name them
const PARTICLE = /"(?:modifier|asset)"\s+"(particles\/[^"]+\.vpcf)"/gi;

/** The service the paint:* channels call. */
export function createHeroPaint({ gamePath, installer, library, vanilla, repaint = repaintPng, artDir = null, vrf = () => null, compile, decode = vrfPng, lang = () => 'en', onRebuilt = () => {}, log = () => {} }: {
  gamePath: () => string | null | undefined;
  installer: PakInstaller & Pick<Installer, 'swapSlots'>;
  library: Pick<Library, 'list' | 'add' | 'update'>;
  /** the game's own item table */
  vanilla: () => string;
  /** a PNG painted by a recipe (src/paint-recipe.ts); by default this app's own codec */
  repaint?: (png: Buffer, recipe: Recipe) => Buffer;
  /** the app's data, where the player's drawings are (src/paint-art.ts); none: no drawings */
  artDir?: string | null;
  /** ValveResourceFormat's CLI, when it is downloaded: it reads the compressed pictures */
  vrf?: () => string | null;
  /** Valve's compiler, which builds those pictures again */
  compile?: (job: CompileJob) => Promise<VpkEntry[]>;
  /** a compressed picture read out as a PNG; tests hand one in */
  decode?: (exe: string, vtex: Buffer) => Promise<Buffer>;
  lang?: () => string;
  onRebuilt?: (id: string) => void;
  log?: (msg: string) => void;
}) {
  const pak01 = () => {
    const game = gamePath();
    if (!game) throw new Error(t('Не указана папка игры'));
    return sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
  };
  const mine = (hero: string): LibRecord | null => library.list().find((r) => (r.generated as PaintGenerated | undefined)?.paint === hero) ?? null;

  /**
   * The items picked for the hero in the item builder, and the stock ones the window says he wears,
   * with the particles they name and their model's colour textures.
   */
  function picked(hero: string, worn: string[]): { id: string; name: string; particles: string[]; textures: string[] }[] {
    const ids = [...new Set([...library.list()
      .filter((r) => r.categoryId === 'cosmetic' && r.enabled !== false && String(r.slot || '').startsWith(`item:${hero}:`) && r.itemId)
      .map((r) => String(r.itemId)), ...worn])];
    if (!ids.length) return [];
    const text = vanilla();
    const index = pak01();
    return ids.flatMap((id) => {
      const block = findItem(text, id)?.text;
      const name = block && /"name"\s+"([^"]+)"/.exec(block)?.[1];
      if (!block) return [];
      // its own model and the units it dresses: a mount, a ward, a bear, a hex (src/recolor-layers.ts)
      const models = itemModelPaths(block);
      return [{ id, name: name || id, particles: [...block.matchAll(PARTICLE)].map((m) => m[1]), textures: modelColorTextures(models, (p) => index.read(p) as Buffer | null) }];
    });
  }

  function layers(hero: string, worn: string[] = []): RecolorLayer[] {
    return layersFrom(hero, worn).all;
  }

  /** The layers, and the file each painted icon is read from where that is another (src/icon-paint.ts). */
  function layersFrom(hero: string, worn: string[]): { all: RecolorLayer[]; from: Map<string, string> } {
    if (!HERO.test(hero)) throw new Error(t('Нет такого героя: {0}', hero));
    const index = pak01();
    const script = index.read(`scripts/npc/heroes/npc_dota_hero_${hero}.txt`);
    if (!script) throw new Error(t('Нет такого героя: {0}', hero));
    const text = script.toString('utf8');
    const all = heroLayers(index.paths(), hero, heroAbilities(text), picked(hero, worn), heroModelFolder(text));
    // an item's particles create others: those are its effect too
    const refs = (p: string) => { try { return references(index.read(p) as Buffer).map((r) => (r.toLowerCase().endsWith('_c') ? r.toLowerCase() : `${r.toLowerCase()}_c`)); } catch { return []; } };
    for (const l of all) if (l.kind === 'item') l.files = withChildren(l.files, refs).filter((p) => index.read(p));
    // every picture the item table draws for an ability, and the icon picked for it in Ability icons
    const picks = (library.list().find((r) => (r.generated as { abilityIcons?: string } | undefined)?.abilityIcons === hero)?.generated as { picks?: Record<string, string> } | undefined)?.picks ?? {};
    const from = widenIconLayers(all, iconModifiers(vanilla()), picks, (p) => index.has(p));
    // a model's texture has copies of the same name for other materials of the item: the armory's and
    // the dissolve's (an arcana's dissolve materials drew its shoulders from one left as the game has it)
    const models = all.filter((l) => l.kind === 'body' || l.kind === 'itemModel');
    if (models.length) {
      const dirs = new Set(models.flatMap((l) => l.files.map(dirOf)));
      const byPart = new Map<string, string[]>();
      for (const p of index.paths()) {
        if (!p.endsWith('.vtex_c') || !dirs.has(dirOf(p))) continue;
        const key = `${dirOf(p)}|${partOf(p)}`;
        byPart.set(key, [...(byPart.get(key) ?? []), p]);
      }
      for (const l of models) l.files = withCopies(l.files, byPart);
    }
    return { all, from };
  }

  /** Ability names in the app's language, out of the game's abilities_*.txt. */
  function abilityNames(): Map<string, string> {
    try {
      const data = pak01().read(`resource/localization/abilities_${LANG_FILE[lang()] || 'english'}.txt`);
      return data ? localizationTokens(data) : new Map();
    } catch { return new Map(); }
  }

  type Built = { entries: Map<string, VpkEntry>; compressed: Picture[] };
  function* buildSteps(hero: string, colors: Record<string, string>, worn: string[]): Generator<typeof PAUSE, Built> {
    const index = pak01();
    const entries = new Map<string, VpkEntry>();
    const compressed: Picture[] = [];
    let since = Date.now();
    // what each file gets; a later layer's wins, as an item's own colour over the body's
    const plans = new Map<string, { recipe: Recipe; art: Buffer | null }>();
    const { all, from } = layersFrom(hero, worn);
    for (const layer of all) {
      const model = layer.kind === 'body' || layer.kind === 'itemModel';
      for (const p of layer.files) {
        const part = model ? partOf(p) : '';
        const recipe = Recipe.of(colors, layer.id, part);
        const art = model && artDir ? loadArt(artDir, hero, `${layer.id}@${part}`) : null;
        if (!recipe.isEmpty() || art) plans.set(p, { recipe, art });
      }
    }
    const withMats = [...plans].filter(([, v]) => v.recipe.hasMats()).map(([p]) => p);
    const mats: Map<string, MaterialOf[]> = withMats.length ? materialsByColor(index, withMats) : new Map();
    for (const [p, { recipe, art }] of plans) {
      if (Date.now() - since > 40) { yield PAUSE; since = Date.now(); }
      const file = index.read(from.get(p) ?? p) as Buffer | null;
      if (!file) continue;
      try {
        if (p.endsWith('.vpcf_c')) {
          if (!recipe.base.color) continue;
          const r = recolorResource(file, recipe.base.color.rgb, { own: true });
          if (r.changed) entries.set(p, entryAt(p, r.file));
          continue;
        }
        const png = pngFromVtex(file);
        if (png) {
          if (recipe.hasColor() || art) entries.set(p, entryAt(p, Buffer.concat([file.subarray(0, file.length - png.length), repaint(art ? composeArt(png, art) : png, recipe)])));
          continue;
        }
        const masks: Picture['masks'] = [];
        for (const m of mats.get(p) ?? []) {
          for (const [kind, mp] of [[1, m.masks1], [2, m.masks2]] as const) {
            if (!mp || masks.some((x) => x.path === mp)) continue;
            const f = index.read(mp) as Buffer | null;
            if (f) masks.push({ path: mp, file: f, kind });
          }
        }
        if (recipe.hasMats() && !masks.length) log(`hero paint: ${p}: no material with masks is drawn from it, its material stays`);
        if (recipe.hasColor() || art || masks.length) compressed.push({ path: p, file, recipe, masks, art });
      } catch (e) {
        log(`hero paint: ${p} left as it is: ${(e as Error).message}`);
      }
    }
    return { entries, compressed };
  }

  async function put(hero: string, label: string, colors: Record<string, string>, keepOff: boolean, worn: string[]): Promise<LibRecord> {
    const { entries, compressed } = await runSteps(buildSteps(hero, colors, worn));
    const done = await paintPictures(compressed, { vrf: vrf(), compile, decode, repaint, log });
    for (const e of done.entries) entries.set(entryPath(e), e);
    // the player is told what stood in the way, not only that no file took the colour
    if (!entries.size) throw new Error(done.why ? t('Ни один файл не взял цвет: {0}', done.why) : t('Ни один файл не взял цвет'));
    const vpk = buildVpk([...entries.values()]);
    const count = entries.size;
    // pictures the tools could not build again stay as the game has them; the window says how many
    const left = compressed.filter((c) => outputs(c).some((o) => !entries.has(o))).length;
    const g: PaintGenerated = { paint: hero, label, layers: colors, ...(worn.length ? { items: worn } : {}), ...(left ? { left } : {}) };
    const name = t('Перекраска: {0}', label);
    const old = mine(hero);
    log(`hero paint: ${hero}, ${Object.keys(colors).length} layer(s), ${count} file(s)`);
    let rec: LibRecord;
    if (old) {
      const off = keepOff && old.enabled === false;
      rec = library.update(old.id, { name, files: swapPak(installer, old, vpk, off), generated: g, enabled: !off, updatedAt: Date.now() }) as LibRecord;
    } else {
      const made = library.add({ name, categoryId: 'hero-items', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
      rec = library.update(made.id, { generated: g }) as LibRecord;
    }
    // the hero's Ability icons record copies its picks over these same files: the paint goes first
    const icons = [...entries.keys()].filter((p) => p.startsWith('panorama/images/spellicons/'));
    return icons.length ? moveAhead({ installer, library, log }, rec, icons, (o) => (o.generated as { abilityIcons?: string } | undefined)?.abilityIcons === hero) : rec;
  }

  return {
    /** The hero's layers and the colours on now. */
    state(hero: string, items?: unknown): { layers: PaintLayerView[]; installed: { id: string; layers: Record<string, string>; enabled: boolean } | null; vrf: boolean } {
      const names = abilityNames();
      const rec = mine(hero);
      const g = rec?.generated as PaintGenerated | undefined;
      const all = layers(hero, wornOf([...wornOf(items), ...(g?.items ?? [])]));
      const modelFiles = all.filter((l) => l.kind === 'body' || l.kind === 'itemModel').flatMap((l) => l.files);
      const mats = modelFiles.length ? materialsByColor(pak01(), modelFiles) : new Map<string, MaterialOf[]>();
      return {
        layers: withShares(all).map(({ layer: l, shares }) => ({
          id: l.id, kind: l.kind, files: l.files.length,
          ...(shares.length ? { shares } : {}),
          name: l.kind === 'item' || l.kind === 'itemModel' ? l.name! : l.name ? names.get(`dota_tooltip_ability_${l.name}`) || l.name : null,
          // what the 3D preview may play of an effect layer, to show it in its colour there
          ...(l.kind === 'item' || l.kind === 'effects' ? { particles: l.files.slice(0, 400) } : {}),
          ...(l.kind === 'body' || l.kind === 'itemModel' ? { parts: partsView(l.files, mats) } : {}),
        })),
        installed: rec && g ? { id: rec.id, layers: g.layers, enabled: rec.enabled !== false } : null,
        vrf: !!vrf(),
      };
    },

    /**
     * The hero in the colours given, one '#rrggbb' or '#rrggbb:mode' per layer that is on, in place of the record before.
     * @param label the hero's name as the window shows it, for the record's
     * @param items the items he wears, stock ones too: their own colours are layers
     */
    async install(hero: unknown, colors: unknown, label?: unknown, items?: unknown): Promise<LibRecord> {
      if (typeof hero !== 'string' || !HERO.test(hero)) throw new Error(t('Нет такого героя: {0}', String(hero)));
      const picked = Object.fromEntries(Object.entries((colors || {}) as Record<string, unknown>).filter((e): e is [string, string] => !!splitKey(e[0]) && !!parseLook(e[1])));
      const drawn = !!artDir && Object.keys(allArt(artDir, hero)).length > 0;
      if (!Object.keys(picked).length && !drawn) throw new Error(t('Выбери цвет хотя бы для одного слоя'));
      return put(hero, typeof label === 'string' && label.trim() ? label.trim().slice(0, 80) : hero, picked, false, wornOf(items));
    },

    /** The model's colour textures named in `files` as small pictures with their colour zones, the
     *  drawings of `layer` laid on (src/hero-paint-parts.ts). */
    async parts(files: string[], hero: string, layer: string) {
      let index;
      try { index = pak01(); } catch { return {}; }
      const exe = vrf();
      const art = (f: string) => (artDir && HERO.test(hero) ? loadArt(artDir, hero, `${layer}@${partOf(f)}`) : null);
      return partPictures(index, files, art, (f) => (exe ? decode(exe, f) : Promise.reject(new Error('no ValveResourceFormat'))), log);
    },

    /** One part's texture whole, as the game has it: what the window draws on (src/paint-art.ts). */
    async artBase(file: string): Promise<string> {
      if (!file.startsWith('materials/') || !file.endsWith('.vtex_c')) throw new Error('not a texture');
      const data = pak01().read(file);
      if (!data) throw new Error('not in the game');
      const exe = vrf();
      const png = pngFromVtex(data) ?? (exe ? await decode(exe, data) : null);
      if (!png) throw new Error('no ValveResourceFormat');
      return `data:image/png;base64,${png.toString('base64')}`;
    },

    /** Every drawing of a hero, by its part's key. */
    art(hero: string): Record<string, string> { return artDir ? allArt(artDir, hero) : {}; },

    /** A part's drawing kept, or dropped with null; a data URI as the window sends it. */
    saveArt(hero: string, key: string, url: string | null): void {
      if (!artDir) throw new Error('no place for drawings');
      let png: Buffer | null = null;
      if (url !== null) {
        if (!url.startsWith('data:image/png;base64,')) throw new Error('not a PNG');
        png = Buffer.from(url.slice('data:image/png;base64,'.length), 'base64');
      }
      try { saveArt(artDir, hero, key, png); } catch (err) { throw new Error(errorText(err)); }
    },

    /** After a Dota update: the records among `ids` built again with their colours, after this returns. */
    rebuild(ids: string[]): string[] {
      for (const rec of library.list().filter((r) => ids.includes(r.id) && (r.generated as PaintGenerated | undefined)?.paint)) {
        const g = rec.generated as PaintGenerated;
        setTimeout(() => {
          put(g.paint, g.label || g.paint, g.layers, true, wornOf(g.items)).then(() => onRebuilt(rec.id), (err) => log(`hero paint: could not build again after the update: ${(err as Error).message}`));
        }, 0);
      }
      return [];
    },
  };
}

/** A compressed picture read out as a PNG by ValveResourceFormat, in a folder of its own that goes after. */
export async function vrfPng(exe: string, vtex: Buffer): Promise<Buffer> {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-paint-'));
  try {
    const src = path.join(dir, 'picture.vtex_c');
    const out = path.join(dir, 'picture.png');
    fs.writeFileSync(src, vtex);
    await runTool(exe, ['-i', src, '-o', out, '-d']);
    return fs.readFileSync(out);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}
