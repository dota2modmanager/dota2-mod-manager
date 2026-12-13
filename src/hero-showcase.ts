/* How the game stages a hero on its loadout, for the 3D preview (issue #417), out of the game's
 * own files rather than tuned by eye:
 *
 *  - the camera is panorama/layout/models/loadout/loadout_camera.vmdl's "loadout_camera_fullbody":
 *    straight in front of the hero, 668 units out and 80 up, looking level (read out of the model on
 *    2026-11-05; it is one keyframe, so it is written here);
 *  - the hero stands at the origin at its script's LoadoutScale (Juggernaut 0.85, Pudge 0.98);
 *  - its light, ambient, background colour and pedestal are its entry in
 *    scripts/npc/portraits_showcase.txt, where an arcana's own model has an entry of its own.
 *
 * Positions and directions go to the window in the GLB's space: the toolchain turns Source's
 * (x forward, y left, z up, inches) into (y, z, x) metres, which is why a hero faces +Z there. */
import { blockBounds, eachChild } from './schema.ts';
import type { StageBackdrop, StageLighting } from '../renderer/api/preview3d.ts';

// the panels behind the hero, which every stage carries
export { backdropOf } from './hero-backdrop.ts';

/** Inches to the GLB's metres. */
const METRE = 0.0254;
/** The loadout camera, in Source units: loadout_camera_fullbody's one keyframe. */
export const LOADOUT_CAMERA = { x: 668.17529, y: 0, z: 79.86814 };

/** A point or a direction, in Source's axes or the GLB's as the name using it says. */
export type Vec3 = [number, number, number];
/** A linear colour, 1 being the game's 255. */
export type Rgb = [number, number, number];

/** What the window stages the hero with. Colours are linear, 1 is the game's 255. */
export interface HeroStage {
  /** the painted panels behind the hero on the game's hero page (src/hero-backdrop.ts) */
  backdrop?: StageBackdrop | null;
  /** the loadout page's light and camera for this hero, as the game's numbers; null when its entry has no light */
  lighting?: StageLighting | null;
  /** the hero's LoadoutScale, else its ModelScale */
  scale: number;
  /** the camera, in the GLB's metres */
  camera: Vec3;
  /** where the key light comes from, as a direction toward it, and its colour times its scale */
  key: { from: Vec3; color: Rgb } | null;
  ambient: { from: Vec3; color: Rgb } | null;
  /** the colour behind the hero */
  background: Rgb | null;
  /** the model the hero stands on, as items_game would name it */
  pedestal: string | null;
  /** the pedestal moved up (or down) from the hero's feet, in the game's units (src/hero-pedestals.ts) */
  pedestalLift?: number;
}

/** A point or direction in Source's axes, in the GLB's. */
export const toGlb = ([x, y, z]: Vec3, scale = 1): Vec3 => [y * scale, z * scale, x * scale];

const numbers = (s: string | undefined): number[] => (s || '').trim().split(/\s+/).map(Number).filter((n) => Number.isFinite(n));
const vec = (s: string | undefined): Vec3 | null => { const n = numbers(s); return n.length >= 3 ? [n[0], n[1], n[2]] : null; };
const unit = (v: Vec3): Vec3 => { const l = Math.hypot(...v) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };

/** The fields of the first of `keys` that portraits_showcase.txt has an entry for, or null. */
export function showcaseEntry(text: string, keys: string[]): Map<string, string> | null {
  const found = new Map<string, Map<string, string>>();
  try {
    eachChild(text, blockBounds(text, 0), (c) => {
      if (!c.isBlock) return;
      const fields = new Map<string, string>();
      // a block inside reads as "block/key" ("cameras/default/PortraitFOV"), as main's fields_of
      const walk = (body: typeof c.body, prefix: string): void => eachChild(text, body, (f) => {
        if (f.isBlock) walk(f.body, `${prefix}${f.key}/`);
        else fields.set(`${prefix}${f.key}`, f.value);
      });
      walk(c.body, '');
      found.set(c.key.toLowerCase().replace(/\\/g, '/'), fields);
    });
  } catch {
    return null;
  }
  for (const k of keys) {
    const hit = found.get(k.toLowerCase().replace(/\\/g, '/'));
    if (hit) return hit;
  }
  return null;
}

/** The text of the first portrait file with an entry for one of `keys`. */
export function portraits(read: (p: string) => Buffer | null, keys: string[]): string | null {
  for (const f of ['scripts/npc/portraits_full_body_loadout.txt', 'scripts/npc/portraits_showcase.txt']) {
    const t = read(f)?.toString('utf8');
    if (t && showcaseEntry(t, keys)) return t;
  }
  return null;
}

/** The first `"Key" "number"` of a script, its key in any case; 0 counts as 1, as main's key_number. */
function keyNumber(script: string, key: string): number | null {
  const m = new RegExp(`"${key}"[\\t\\n\\v\\f\\r \\u00a0]+"([\\d.]+)"`, 'i').exec(script);
  return m ? Number(m[1]) || 1 : null;
}

/** The hero's size on its loadout: its LoadoutScale, else its ModelScale (Viper has only that). */
export function loadoutScale(script: string): number {
  return keyNumber(script, 'LoadoutScale') ?? keyNumber(script, 'ModelScale') ?? 1;
}

/**
 * The stage for a hero.
 * @param showcase  the portraits file (portraits() picks it), or null when the game has none
 * @param script    the hero's script, for its LoadoutScale
 * @param keys      the entries to look for, the most particular first
 */
export function heroStage(showcase: string | null, script: string | null, keys: string[]): HeroStage {
  const scale = loadoutScale(script || '');
  const e = showcase ? showcaseEntry(showcase, keys) : null;
  const get = (k: string) => e?.get(k);
  const orOne = (k: string) => Number(get(k)) || 1;
  const rgb = (k: string, mult = 1): Rgb | null => { const n = vec(get(k)); return n ? [n[0] / 255 * mult, n[1] / 255 * mult, n[2] / 255 * mult] : null; };
  const lightAt = vec(get('PortraitLightPosition'));
  const keyColor = rgb('PortraitLightColor', orOne('PortraitLightScale'));
  // a direction toward the light, not angles: client.dll reads it with V_StringToVector (the
  // shared template's "-27.23 -113.79 24.22" is a light from the hero's right, a little above)
  const ambientDir = vec(get('PortraitAmbientDirection'));
  const ambientColor = rgb('PortraitAmbientColor', orOne('PortraitAmbientScale'));
  const bg = vec(get('PortraitBackgroundColor1'));
  const model = get('PortraitBackgroundModel') || '';
  // the loadout page's camera first (its hero window is DOTAUIEconSetPreview), then the portrait's default one
  const cam = (k: string) => get(`cameras/econ_set_preview/${k}`) ?? get(`cameras/default/${k}`);
  const angles = vec(get('PortraitLightAngles')), color = vec(get('PortraitLightColor'));
  const fov = Number(cam('PortraitFOV'));
  const lighting: StageLighting | null = angles && color ? {
    light: { angles, color, scale: orOne('PortraitLightScale') },
    ambient: { direction: ambientDir ?? [-27.23, -113.79, 24.22], color: vec(get('PortraitAmbientColor')) ?? [79, 93, 93], scale: orOne('PortraitAmbientScale') },
    shadow: { color: vec(get('PortraitShadowColor')) ?? [56, 56, 56], scale: orOne('PortraitShadowScale') },
    camera: { position: vec(cam('PortraitPosition')), angles: vec(cam('PortraitAngles')), fov: Number.isFinite(fov) && fov > 0 ? fov : null },
  } : null;
  return {
    lighting,
    scale,
    camera: toGlb([LOADOUT_CAMERA.x, LOADOUT_CAMERA.y, LOADOUT_CAMERA.z], METRE),
    // the light is aimed at the hero's middle, not its feet
    key: lightAt && keyColor ? { from: toGlb(unit([lightAt[0], lightAt[1], lightAt[2] - 80])), color: keyColor } : null,
    ambient: ambientDir && ambientColor ? { from: toGlb(unit(ambientDir)), color: ambientColor } : null,
    background: bg ? [bg[0], bg[1], bg[2]] : null,
    pedestal: /^models\/[\w/.-]+\.vmdl$/i.test(model) ? model.toLowerCase() : null,
  };
}
