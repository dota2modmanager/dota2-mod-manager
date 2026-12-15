/* The hero preview drawn by Dota's own shaders, on this side (main's src-tauri/src/render3d.rs):
 * the game's files read, a hero dressed and made into a scene whose shaders are written as GLSL,
 * and the bones and camera of each moment. The window draws (src/page/render3d-gl.js). Nothing is
 * read until the list of heroes asks to prepare, or the first hero opens. */
import fs from 'node:fs';
import path from 'node:path';
import type { PreviewSlot } from './hero-preview-picks.ts';
import type { Motion } from './model-loadout.ts';
import { assemble, bonesBuffer, BONES_BUFFER, facesPicture, facesSize, FACES_IMAGE, VIEW_BUFFER, type Draw, type Files, type Scene } from './render3d-assembly.ts';
import { decodeImage, DECODED } from './render3d-decode.ts';
import { translateProgram, type Program as GlslProgram } from './render3d-glsl.ts';
import { Library } from './render3d-library.ts';
import { Air, dress, Dressed, type PlanLike } from './render3d-loadout.ts';
import { modelCodecReady } from './render3d-model.ts';
import { viewBuffer } from './render3d-stage.ts';
import { sharedVpkIndex } from './vpk.ts';

/** How long the shaders stay read with no hero open: they hold some hundred megabytes. */
const KEPT_MS = 60_000;
/** A page that went away without closing its heroes leaves them here; the oldest go first. */
const MOST_OPEN = 3;

/** Dota's Vulkan support on Steam: an add-on of its own on Windows, free with the game. Linux's
 *  copy of the game has the shaders without it. */
export const VULKAN_DLC = 476580;

/** The game's shaders for Vulkan and the library with the dictionary they are packed with. */
export function vulkanParts(game: string): { shaders: string; library: string } | null {
  const shaders = path.join(game, 'dota', 'shaders_vulkan_dir.vpk');
  const library = ['bin/win64/materialsystem2.dll', 'bin/linuxsteamrt64/libmaterialsystem2.so'].map((p) => path.join(game, p)).find((p) => fs.existsSync(p));
  return library && fs.existsSync(shaders) ? { shaders, library } : null;
}

/** Whether the game's shaders can be drawn with, and when not, what is missing and what Steam can
 *  do about it: install the Vulkan add-on, or check the game's files (the shaders come with Linux's
 *  game, and the library with every one). */
export type Render3dStatus = { ready: true } | { ready: false; missing: 'game' | 'shaders' | 'library'; fix: 'dlc' | 'verify' | null };

/** What `game` lacks for Dota's shaders, and the Steam fix on `platform`. */
export function render3dStatus(game: string | null, platform: string = process.platform): Render3dStatus {
  if (!game) return { ready: false, missing: 'game', fix: null };
  if (vulkanParts(game)) return { ready: true };
  if (!fs.existsSync(path.join(game, 'dota', 'shaders_vulkan_dir.vpk'))) return { ready: false, missing: 'shaders', fix: platform === 'win32' ? 'dlc' : 'verify' };
  return { ready: false, missing: 'library', fix: 'verify' };
}

/** The Steam link that brings the missing part: the add-on's install, or a check of the game's files. */
export const steamFix = (fix: 'dlc' | 'verify'): string => (fix === 'dlc' ? `steam://install/${VULKAN_DLC}` : 'steam://validate/570');

/** A frame's moment: a clip ('' for the one the hero stands in), seconds into it, the hero's turn in
 *  radians, the camera, and the size of the picture. */
export interface Shot { clip?: string; seconds?: number; turn?: number; width?: number; height?: number; position?: number[]; angles?: number[] }

/** What a draw takes on the GPU, with its program's index in `programs`. */
export type SceneDraw = Omit<Draw, 'vertexShader' | 'pixelShader'> & { program: number };

/** A scene as the window draws it: the programs already GLSL. */
export type GlScene = Omit<Scene, 'shaders' | 'draws'> & { programs: GlslProgram[]; draws: SceneDraw[] };

/** What the window gets for the moment of a frame. */
export interface Pose {
  viewBuffer: number;
  view: Buffer;
  bonesBuffer: number;
  bones: Buffer;
  /** the faces' picture, when it differs from the frame before */
  faces: { image: number; width: number; height: number; data: Buffer } | null;
}

/** A hero kept open: its models, its cloth, the faces of the frame before, and for the log its
 *  name and the shaders of each program. */
interface Viewer { dressed: Dressed; air: Air; faces: Buffer; hero: string; names: string[] }

/** The scene's shaders as GLSL, each pair written once. A pair that will not translate leaves its
 *  draws out and is named in `failed`; `names` are each program's shaders, for the log. */
export function glScene(scene: Scene): { scene: GlScene; failed: string[]; names: string[] } {
  const programs: GlslProgram[] = [];
  const names: string[] = [];
  const failed: string[] = [];
  const known = new Map<string, number>();
  const draws: SceneDraw[] = scene.draws.flatMap(({ vertexShader, pixelShader, ...draw }) => {
    const opaque = draw.bindings.flatMap((b) => (b.resource.kind === 'image' && b.resource.opaque ? [[b.set, b.binding] as [number, number]] : []));
    const key = `${vertexShader}:${pixelShader}:${JSON.stringify(opaque)}`;
    let program = known.get(key);
    if (program === undefined) {
      const name = `${scene.shaders[vertexShader].name} + ${scene.shaders[pixelShader].name}`;
      try {
        programs.push(translateProgram(scene.shaders[vertexShader].spirv, scene.shaders[pixelShader].spirv, opaque));
        names.push(name);
        program = programs.length - 1;
      } catch (e) {
        failed.push(`${name}: did not translate: ${(e as Error).message}`);
        program = -1;
      }
      known.set(key, program);
    }
    return program < 0 ? [] : [{ ...draw, program }];
  });
  const { shaders: _shaders, draws: _draws, ...rest } = scene;
  return { scene: { ...rest, programs, draws }, failed, names };
}

/** The scene with the pictures in `formats` decoded, for a window without their WebGL extension. */
export function decodeScene(scene: GlScene, formats: readonly string[]): GlScene {
  const plain = new Set(formats.filter((f) => DECODED[f]));
  if (!plain.size) return scene;
  const images = scene.images.map((i) => (plain.has(i.format) ? decodeImage(i) : i));
  const draws = scene.draws.map((d) => ({
    ...d,
    bindings: d.bindings.map((b) => (b.resource.kind === 'image' && plain.has(b.resource.format) ? { ...b, resource: { ...b.resource, format: DECODED[b.resource.format] } } : b)),
  }));
  return { ...scene, images, draws };
}

/** The workshop: the game it reads, its shaders, and the heroes open. */
export function createRender3d({ gamePath, plan, diag }: {
  gamePath: () => string | null;
  /** the item builder's plan for a hero in these slots (src/hero-preview.ts) */
  plan: (hero: string, slots: PreviewSlot[]) => (PlanLike & { motions: Motion[]; read: (p: string) => Buffer | null }) | null;
  diag: (msg: string) => void;
}) {
  let shop: { game: string; library: Library } | null = null;
  const open = new Map<number, Viewer>();
  let last = 0;

  const workshop = (): { game: string; library: Library } => {
    const game = gamePath();
    if (!game) throw new Error('no game');
    if (shop?.game === game) return shop;
    const parts = vulkanParts(game);
    if (!parts) throw new Error('no Vulkan shaders');
    const shaders = sharedVpkIndex(parts.shaders);
    const core = path.join(game, 'core', 'shaders_vulkan_dir.vpk');
    const coreIndex = fs.existsSync(core) ? sharedVpkIndex(core) : null;
    const library = new Library((p) => shaders.read(p) ?? coreIndex?.read(p) ?? null, fs.readFileSync(parts.library));
    shop = { game, library };
    return shop;
  };

  /** Lets go of everything in a while, unless somebody needs it by then. */
  const restLater = () => {
    const was = last;
    setTimeout(() => { if (last === was && !open.size) shop = null; }, KEPT_MS).unref?.();
  };

  return {
    /** Whether the game's shaders for Vulkan are installed, and if not what is missing. */
    status(): Render3dStatus {
      return render3dStatus(gamePath());
    },

    /** The shaders most heroes need, ahead of the first hero. */
    prepare(): void {
      const started = Date.now();
      last++;
      workshop().library.prepare();
      diag(`render 3d: prepared in ${Date.now() - started} ms`);
      restLater();
    },

    /** A hero in these slots, ready to be drawn; the pictures in `decode` made plain, for a window
     *  without their formats. */
    async open(hero: string, slots: PreviewSlot[], decode: readonly string[] = []) {
      const started = Date.now();
      await modelCodecReady;
      const p = plan(hero, slots);
      if (!p) throw new Error('no game');
      const planned = Date.now() - started;
      const w = workshop();
      const files: Files = { game: (f) => p.read(f) };
      const dressed = new Dressed(files, dress(p, files));
      const figures = dressed.figures(new Air(), null, 0, 0);
      const { scene, failed } = assemble(files, w.library, figures, dressed.stage, [16, 16], [0, 0, 16, 16]);
      const translated = glScene(scene);
      for (const f of [...failed, ...translated.failed]) diag(`render 3d: ${hero}: ${f}`);
      if (!translated.scene.draws.length && translated.failed.length) throw new Error(`no shader of the hero translated: ${translated.failed[0]}`);
      const decodeStarted = Date.now();
      const gl = decodeScene(translated.scene, decode);
      if (gl !== translated.scene) diag(`render 3d: ${hero}: decoded ${decode.join(', ')} in ${Date.now() - decodeStarted} ms`);
      const camera = dressed.stage.camera;
      // a name no file of the hero has a clip for is left out
      const motions = p.motions.flatMap((m) => { const length = dressed.length(m.name); return length === null ? [] : [{ ...m, length }]; });
      const id = ++last;
      open.set(id, { dressed, air: new Air(), faces: facesPicture(figures), hero, names: translated.names });
      while (open.size > MOST_OPEN) open.delete(open.keys().next().value!);
      diag(`render 3d: ${hero} planned in ${planned} ms, open in ${Date.now() - started} ms`);
      return {
        ok: true as const, id, motions, missing: dressed.missing,
        camera: { position: camera.position, angles: camera.angles, fov: camera.fov },
        scene: gl,
      };
    },

    /** The bones, camera and faces of one moment of an open hero. */
    pose(id: number, shot: Shot): Pose {
      const v = open.get(id);
      if (!v) throw new Error('closed');
      const width = Math.max(1, Math.round(shot.width ?? 1)), height = Math.max(1, Math.round(shot.height ?? 1));
      const three = (x: number[] | undefined, was: [number, number, number]): [number, number, number] => [0, 1, 2].map((i) => Math.fround(Number(x?.[i] ?? was[i]) || 0)) as [number, number, number];
      const stage = v.dressed.stage;
      stage.camera = { ...stage.camera, position: three(shot.position, stage.camera.position), angles: three(shot.angles, stage.camera.angles) };
      const seconds = Math.fround(Number(shot.seconds) || 0);
      const figures = v.dressed.figures(v.air, shot.clip || null, seconds, Math.fround(Number(shot.turn) || 0));
      const sheet = facesSize(figures);
      const faces = facesPicture(figures);
      const changed = !faces.equals(v.faces);
      v.faces = faces;
      return {
        viewBuffer: VIEW_BUFFER,
        view: viewBuffer(stage, [width, height], [0, 0, width, height], sheet, seconds),
        bonesBuffer: BONES_BUFFER,
        bones: bonesBuffer(figures),
        faces: changed ? { image: FACES_IMAGE, width: sheet[0], height: sheet[1], data: faces } : null,
      };
    },

    /** Programs of an open hero that the window's WebGL would not compile: their draws are left out
     *  there, and named here. */
    report(id: number, programs: { program: number; log: string }[]): void {
      const v = open.get(id);
      for (const p of programs) diag(`render 3d: ${v?.hero ?? id}: ${v?.names[p.program] ?? `program ${p.program}`}: did not compile here: ${p.log.trim().slice(0, 500)}`);
    },

    /** Lets a hero go; the shaders a while later when it was the last. */
    close(id: number): void {
      if (open.delete(id) && !open.size) restLater();
    },
  };
}
