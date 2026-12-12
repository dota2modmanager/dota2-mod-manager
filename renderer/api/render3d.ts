/* The hero preview drawn by Dota's own shaders (src-tauri/src/render3d.rs, crates/mm-render). */
import type { Motion, PreviewSlot } from './preview3d.ts';

type Point = [number, number, number];

/** A hero ready to be drawn. The camera is the one the game gives it, in the game's units and axes. */
export interface OpenHero {
  ok: true;
  id: number;
  /** what its body can do, each with its length in seconds */
  motions: (Motion & { length: number })[];
  /** models the game's files lack */
  missing: string[];
  camera: { position: Point; angles: Point; fov: number };
}

/** One frame: a moment of a clip ('' for the one the hero stands in), the hero's turn in radians, the camera. */
export interface GameShot { clip: string; seconds: number; turn: number; width: number; height: number; position: Point; angles: Point }

export interface Render3dApi {
  /** whether the game's shaders for Vulkan are installed (a free add-on of Dota's on Steam) */
  ready: () => Promise<boolean>;
  /** reads the shaders ahead of the first hero, which then opens a second sooner */
  prepare: () => Promise<null>;
  open: (hero: string, slots: PreviewSlot[]) => Promise<OpenHero | { ok: false; error: string }>;
  /** RGBA rows from the top */
  frame: (id: number, shot: GameShot) => Promise<Uint8Array>;
  close: (id: number) => Promise<null>;
}
