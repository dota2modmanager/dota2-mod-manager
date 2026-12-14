/* The shader files read so far, kept between heroes (main's mm-render library.rs): a material's
 * shader is its `_features.vcs`, `_vs.vcs` and `_ps.vcs` out of the Vulkan add-on's pak. */
import { features, ShaderFile } from './render3d-vcs.ts';

/** One shader's three files, read. */
export interface Shaders { features: string[]; vertex: ShaderFile; pixel: ShaderFile }

/** What nearly every hero is drawn with, read ahead of the first. */
const USUAL = ['global_lit_simple', 'hero'];

/** The shaders of the game's Vulkan add-on, each read once. */
export class Library {
  private readonly read = new Map<string, Shaders>();
  private readonly shaderFile: (path: string) => Buffer | null;
  private readonly materialSystem: Buffer;

  /** `shaderFile` reads `shaders/vfx/...` out of `shaders_vulkan_dir.vpk`; `materialSystem` is the player's own library. */
  constructor(shaderFile: (path: string) => Buffer | null, materialSystem: Buffer) {
    this.shaderFile = shaderFile;
    this.materialSystem = materialSystem;
  }

  /** Reads the shaders most heroes need; one that fails is read again when asked for. */
  prepare(): void {
    for (const name of USUAL) {
      try { this.shaders(name); } catch { /* asked for again by the draw that needs it */ }
    }
  }

  /** A shader by name, `hero`. */
  shaders(name: string): Shaders {
    const known = this.read.get(name);
    if (known) return known;
    const packed = (stage: string) => {
      const path = `shaders/vfx/${name}_vulkan_50_${stage}.vcs`;
      const b = this.shaderFile(path);
      if (!b) throw new Error(`no ${path}`);
      return b;
    };
    const all: Shaders = {
      features: features(packed('features')),
      vertex: new ShaderFile(packed('vs'), this.materialSystem),
      pixel: new ShaderFile(packed('ps'), this.materialSystem),
    };
    this.read.set(name, all);
    return all;
  }
}
