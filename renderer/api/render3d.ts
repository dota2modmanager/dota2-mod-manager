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

/** Whether the hero can be drawn with Dota's shaders; when not, what is missing (the game's folder,
 *  its Vulkan shaders, the library they are packed with, or WebGL 2 here) and what Steam can do:
 *  install Dota's Vulkan add-on (Windows) or check the game's files. */
export type Render3dStatus = { ready: true } | { ready: false; missing: 'game' | 'shaders' | 'library' | 'webgl'; fix: 'dlc' | 'verify' | null };

export interface Render3dApi {
  status: () => Promise<Render3dStatus>;
  /** opens Steam on the fix `status` names */
  install: () => Promise<{ ok: boolean; fix?: 'dlc' | 'verify' }>;
  /** reads the shaders ahead of the first hero, which then opens a second sooner */
  prepare: () => Promise<null>;
  open: (hero: string, slots: PreviewSlot[]) => Promise<OpenHero | { ok: false; error: string }>;
  /** RGBA rows from the top */
  frame: (id: number, shot: GameShot) => Promise<Uint8Array>;
  close: (id: number) => Promise<null>;
}
