/* The hero paint's compressed pictures (src/hero-paint-service.ts): read out as PNGs by
 * ValveResourceFormat, the player's drawing laid on, repainted by their recipe, and compiled again by
 * Valve's compiler: a panorama picture as the child of a stylesheet that names it, a model's texture
 * as the colour of a material of the hero shader. The masks of the materials drawn from a painted
 * texture (the material: metalness, gloss, shine, rim, detail) are set where the recipe says and
 * packed again from their channels as a material of the hero shader packs them. From main's
 * looks/hero_paint_service.rs.
 */
import { editMask, type Recipe } from './paint-recipe.ts';
import { channelPng, composeArt, decodeRgba } from './paint-art.ts';
import { entryAt, entryPath, type VpkEntry } from './vpk.ts';
import { t } from './i18n.ts';
import type { CompileJob, SourceFile } from './resource-compiler.ts';

/** A compressed picture still to do: the game's file, what it gets, the masks of the materials drawn
 *  from it when the recipe sets a material, and the player's drawing on it. */
export interface Picture { path: string; file: Buffer; recipe: Recipe; masks: { path: string; file: Buffer; kind: number }[]; art: Buffer | null }

/** Whether a picture takes a colour of its own, not only its masks. */
export const painted = (p: Picture): boolean => p.recipe.hasColor() || !!p.art;
/** The files a picture should come back as. */
export const outputs = (p: Picture): string[] => [...(painted(p) ? [p.path] : []), ...p.masks.map((m) => m.path)];

/** The inputs of the hero shader a mask is packed from, channel by channel, and a short name for each. */
const MASK_INPUTS: [string, string][][] = [
  [['TextureDetailMask', 'detail'], ['TextureDiffuseWarpMask', 'warp'], ['TextureMetalnessMask', 'metal'], ['TextureSelfIllumMask', 'illum']],
  [['TextureSpecularMask', 'spec'], ['TextureRimMask', 'rim'], ['TextureTintByBaseMask', 'tint'], ['TextureSpecularExponent', 'exp']],
];

/** The tools the pictures need. */
export interface PictureTools {
  vrf: string | null;
  compile?: (job: CompileJob) => Promise<VpkEntry[]>;
  decode: (exe: string, vtex: Buffer) => Promise<Buffer>;
  repaint: (png: Buffer, recipe: Recipe) => Buffer;
  log: (msg: string) => void;
}

/** The compressed pictures built again; none without both tools, and then why, in words for the player. */
export async function paintPictures(list: Picture[], { vrf, compile, decode, repaint, log }: PictureTools): Promise<{ entries: VpkEntry[]; why: string | null }> {
  if (!list.length) return { entries: [], why: null };
  if (!vrf || !compile) {
    log(`hero paint: ${list.length} compressed picture(s) left as they are, ${vrf ? 'no compiler' : 'no ValveResourceFormat'}`);
    return { entries: [], why: vrf
      ? t('Нужны Dota 2 Workshop Tools, бесплатное дополнение в Steam. Открой свойства Dota 2, вкладку «Доп. контент», отметь Dota 2 Workshop Tools и дождись загрузки')
      : t('Не скачался ValveResourceFormat, он нужен, чтобы перекрасить картинки') };
  }
  try {
    const files: SourceFile[] = [];
    const rules: string[] = [];
    const compileList: string[] = [];
    // a model's texture comes back under a name of the compiler's, a mask under its first channel's: put each under the game's
    const textures = new Map<string, string>();
    const masks = new Map<string, string>();
    for (const pic of list) {
      let decoded = await decode(vrf, pic.file);
      // the drawing first: the paint, the zones and the masks all see the picture with it
      if (pic.art) decoded = composeArt(decoded, pic.art);
      if (pic.masks.length) {
        const { rgba: color, width: cw } = decodeRgba(decoded);
        for (const m of pic.masks) {
          if ([...masks.values()].includes(m.path)) continue;
          const { rgba: px, width: mw, height: mh } = decodeRgba(await decode(vrf, m.file));
          editMask(px, mw, m.kind, color, cw, pic.recipe);
          const n = masks.size;
          const inputs = MASK_INPUTS[Math.min(Math.max(m.kind, 1), 2) - 1];
          let vmat = `Layer0\n{\n\tshader "hero.vfx"\n\tF_MASKS_${m.kind} 1\n`;
          inputs.forEach(([input, short], ch) => {
            const source = `materials/d2mm_paint/m${n}_${short}.png`;
            files.push({ path: source, data: channelPng(px, mw, mh, ch) });
            vmat += `\t${input} "${source}"\n`;
          });
          const name = `materials/d2mm_paint/m${n}.vmat`;
          files.push({ path: name, data: Buffer.from(`${vmat}}\n`) });
          compileList.push(name);
          masks.set(`m${n}_${inputs[0][1]}`, m.path);
        }
      }
      if (!painted(pic)) continue;
      const png = repaint(decoded, pic.recipe);
      if (pic.path.startsWith('panorama/images/')) {
        const source = pic.path.replace(/_png\.vtex_c$/, '.png');
        rules.push(`.p${rules.length} { background-image: url("file://{images}/${source.slice('panorama/images/'.length)}"); }`);
        files.push({ path: source, data: png });
      } else {
        // a model's texture compiles as the colour of a material of the hero shader
        const n = textures.size;
        const source = `materials/d2mm_paint/t${n}.png`;
        const vmat = `materials/d2mm_paint/t${n}.vmat`;
        files.push({ path: source, data: png }, { path: vmat, data: Buffer.from(`Layer0\n{\n\tshader "hero.vfx"\n\tTextureColor "${source}"\n}\n`) });
        compileList.push(vmat);
        textures.set(`t${n}`, pic.path);
      }
    }
    // Panorama compiles a picture as the child of a style that names it
    if (rules.length) {
      const css = 'panorama/styles/d2mm_hero_paint.css';
      files.push({ path: css, data: Buffer.from(rules.join('\n')) });
      compileList.push(css);
    }
    const job = { id: 'hero_paint', files, compile: compileList };
    // Valve's compiler now and then dies after it has written its output: one more try
    const out = await compile(job).catch((e: Error) => { log(`hero paint: compiling again after: ${e.message.slice(0, 200)}`); return compile(job); });
    const wanted = new Set(list.map((p) => p.path));
    const entries = out.flatMap((e) => {
      const p = entryPath(e);
      const own = /^materials\/d2mm_paint\/(t\d+)_png_[0-9a-f]+\.vtex_c$/.exec(p);
      if (own) return textures.has(own[1]) ? [entryAt(textures.get(own[1])!, e.data)] : [];
      const mask = /^materials\/d2mm_paint\/(m\d+_(?:detail|spec))_png_[0-9a-f]+\.vtex_c$/.exec(p);
      if (mask) return masks.has(mask[1]) ? [entryAt(masks.get(mask[1])!, e.data)] : [];
      return wanted.has(p) ? [e] : [];
    });
    return { entries, why: null };
  } catch (e) {
    // no Workshop Tools, or the tool failed: the particles still go in
    log(`hero paint: ${list.length} compressed picture(s) left as they are: ${(e as Error).message}`);
    return { entries: [], why: (e as Error).message };
  }
}
