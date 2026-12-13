/* A hero as its loadout page shows it: on the pedestal, dressed, at a moment of an animation, under
 * the page's camera and light (main's mm-render loadout.rs). Everything is read from the game's files. */
import { portraits, showcaseEntry } from './hero-showcase.ts';
import { Animations, includedModels, type Clip } from './render3d-animation.ts';
import type { Figure, Files } from './render3d-assembly.ts';
import { Cloth, STEP, type Swing } from './render3d-cloth.ts';
import { readModel, near, type Mesh, type Model } from './render3d-model.ts';
import { joined, playingPose, resting, skin, STILL, worn as wornPose, type Playing, type Rows } from './render3d-pose.ts';
import { readStage, type Stage } from './render3d-stage.ts';
import { readTexture, type Image } from './render3d-texture.ts';

/** A model as it is worn. */
export interface Worn {
  /** `models/....vmdl`. */
  model: string;
  /** Which of the model's material groups. */
  look: number;
  /** The meshes turned off, in lower case; null leaves it to the model. */
  hidden: string[] | null;
  /** What it plays while nothing else is asked for. */
  clip: string | null;
}

/** What stands on the page, by name. */
export interface Dress {
  hero: Worn;
  items: Worn[];
  pedestal: string | null;
  /** How much larger than its model the hero is. */
  scale: number;
  stage: Stage;
}

/** What the item builder plans for the preview (src/hero-preview.ts plan), as far as the stage needs it. */
export interface PlanLike {
  body: string;
  bodySkin: number;
  clip: string | null;
  idle: string;
  stage: { pedestal: string | null; scale: number };
  parts: { model: string; skin: number; clip: string | null; hidden: string[] }[];
  hidden: string[];
  /** the names the hero's entry in the game's portrait files goes by, the closest first */
  portraitKeys: string[];
}

/** The hero as the item builder dresses it. */
export function dress(plan: PlanLike, files: Files): Dress {
  const text = portraits(files.game, plan.portraitKeys);
  const entry = (text && showcaseEntry(text, plan.portraitKeys)) || new Map<string, string>();
  const worn = (model: string, look: number, hidden: string[], clip: string | null): Worn => ({ model, look: Math.max(0, Math.trunc(look)), hidden: [...hidden], clip });
  return {
    hero: worn(plan.body, plan.bodySkin, plan.hidden, plan.clip ?? plan.idle),
    items: plan.parts.map((p) => worn(p.model, p.skin, p.hidden, p.clip)),
    pedestal: plan.stage.pedestal || null,
    scale: Math.fround(plan.stage.scale || 1),
    stage: readStage(entry),
  };
}

class Body {
  readonly model: Model;
  /** Its own clips, then those of the models it names for more. */
  readonly motions: Animations[];
  /** What the shapes of each mesh's face lie in. */
  readonly pictures: (Image | null)[];
  readonly worn: Worn;
  /** what hangs from the model and swings, null for one without */
  readonly cloth: Cloth | null;

  constructor(files: Files, worn: Worn) {
    const path = worn.model;
    const file = files.game(`${path}_c`);
    if (!file) throw new Error(`no ${path}`);
    try {
      this.model = readModel(file);
      const others = includedModels(file).flatMap((m) => {
        const f = files.game(`${m}_c`);
        try { return f ? [Animations.read(f)] : []; } catch { return []; }
      });
      this.motions = [Animations.read(file), ...others];
      this.cloth = Cloth.read(file, this.model.bones);
    } catch (e) {
      throw new Error(`${path}: ${(e as Error).message}`);
    }
    const picture = (mesh: Mesh): Image | null => {
      if (!mesh.face || !near(mesh)) return null;
      const f = files.game(`${mesh.face.picture}_c`);
      if (!f) return null;
      try {
        const p = readTexture(f, false);
        return p.format === 'R8G8B8A8_UNORM' ? p : null;
      } catch { return null; }
    };
    this.pictures = this.model.meshes.map(picture);
    this.worn = worn;
  }

  /** A clip by its name or by the name of a sequence it belongs to. */
  clip(name: string, seconds: number): Playing | null {
    for (const motions of this.motions) {
      let clip: Clip | undefined = motions.clip(name);
      if (!clip) {
        const sequence = motions.sequences.find((s) => s.name.toLowerCase() === name.toLowerCase());
        const first = sequence?.clips[0];
        clip = first === undefined ? undefined : motions.clips[first];
      }
      if (clip) return { motions, clip, seconds };
    }
    return null;
  }

  /** The clip asked for if the model has it, else the one it stands in. */
  playing(clip: string | null, seconds: number): Playing | null {
    return (clip ? this.clip(clip, seconds) : null) ?? (this.worn.clip ? this.clip(this.worn.clip, seconds) : null);
  }

  /** `plays` is what moves its face, the first that names a controller for that one. */
  figure(stands: Rows[], root: Rows, plays: (Playing | null)[]): Figure {
    const hasFaces = this.pictures.some(Boolean);
    const values = hasFaces ? plays.filter((p): p is Playing => !!p).map((p) => [p.motions.shapes, p.motions.shape(p.clip, p.seconds)] as const) : [];
    const value = (name: string) => {
      for (const [names, vals] of values) { const i = names.indexOf(name); if (i >= 0) return vals[i]; }
      return 0;
    };
    const faces = this.model.meshes.map((mesh, i) => {
      const face = mesh.face, picture = this.pictures[i];
      if (!face || !picture) return null;
      const weights = face.weights(face.controllers.map(value));
      return weights.some((w) => w !== 0) ? face.moved(weights, picture) : null;
    });
    return {
      model: this.model,
      faces,
      skins: this.model.meshes.map((m) => skin(m, stands, root)),
      look: this.worn.look,
      hidden: this.worn.hidden,
    };
  }
}

/** How long the cloth falls before the first frame, in steps, and how much of its speed it keeps at
 *  each: a hook on a chain would swing for half a minute otherwise. */
const SETTLED = 120;
const CALM = Math.fround(0.9);
/** A gap between two frames longer than this is not swung through, the cloth settles anew. */
const GAP = 30;

/** The cloth of everyone in a dress between two frames. */
export class Air {
  clip: string | null = null;
  /** the last step taken, counted from the start of the clip */
  step = 0;
  /** the hero's, then the items'; null for one without cloth */
  swings: (Swing | null)[] = [];
}

/** The models of a dress, read and ready to be posed. */
export class Dressed {
  private readonly hero: Body;
  private readonly items: Body[] = [];
  private readonly pedestal: Body | null;
  private readonly scale: number;
  stage: Stage;
  /** Items left out, because their models could not be read. */
  readonly missing: string[] = [];

  constructor(files: Files, d: Dress) {
    for (const item of d.items) {
      try { this.items.push(new Body(files, item)); } catch { this.missing.push(item.model); }
    }
    this.hero = new Body(files, d.hero);
    this.pedestal = d.pedestal ? new Body(files, { model: d.pedestal, look: 0, hidden: null, clip: null }) : null;
    this.scale = d.scale;
    this.stage = d.stage;
  }

  /** How long a clip of the hero's lasts, in seconds; null when the model has no such clip. */
  length(clip: string): number | null {
    const p = this.hero.clip(clip, 0);
    return p ? Math.fround(Math.max(0, p.clip.frames - 1) / Math.max(1, p.clip.fps)) : null;
  }

  /** Where the hero's bones are on the stage at a moment, then each item's. `swung` puts a model's
   *  cloth on its bones, given its place among them all. */
  private stands(clip: string | null, seconds: number, swung: (i: number, body: Body, stands: Rows[]) => void): Rows[][] {
    const hero = this.hero;
    const size = STILL.map((v) => Math.fround(v * this.scale));
    const now = hero.playing(clip, seconds);
    const own = (now ? playingPose(hero.model.bones, now) : resting(hero.model.bones)).map((bone) => joined(size, bone));
    swung(0, hero, own);
    const out = [own];
    this.items.forEach((item, i) => {
      const mine = wornPose(item.model.bones, hero.model.bones, out[0], item.playing(null, seconds));
      swung(i + 1, item, mine);
      out.push(mine);
    });
    return out;
  }

  /** One step of everyone's cloth; without a swing to go on it starts where the animation is. */
  private swing(swings: (Swing | null)[], clip: string | null, seconds: number, keep: number): void {
    this.stands(clip, seconds, (i, body, stands) => {
      const cloth = body.cloth;
      if (!cloth) return;
      const was = swings[i];
      if (was) cloth.step(was, stands, keep);
      else swings[i] = cloth.still(stands);
      cloth.onBones(swings[i]!, stands, body.model.bones, 1);
    });
  }

  /** Takes the cloth to a moment. Going on from the frame before, it swings on; anywhere else it
   *  settles first, so a frame out of the blue does not depend on the ones before it. */
  private blow(air: Air, clip: string | null, seconds: number): void {
    if (!this.hero.cloth && this.items.every((i) => !i.cloth)) return;
    const to = Math.ceil(seconds / STEP);
    const known = air.swings.length === this.items.length + 1;
    let keep = 1, from: number;
    if (known && air.clip !== clip) from = to - 1; // another motion catches the cloth where it is
    else if (known && to >= air.step && to <= air.step + GAP) from = air.step;
    else {
      air.swings = Array.from({ length: this.items.length + 1 }, () => null);
      keep = CALM;
      from = to - SETTLED;
    }
    for (let step = from + 1; step <= to; step++) this.swing(air.swings, clip, Math.fround(Math.max(step, 0) * STEP), keep);
    air.clip = clip;
    air.step = to;
  }

  /** Everyone's bones at a moment of one of the hero's clips, null for the one it stands in, with
   *  the whole stage turned by `turn` radians. `air` is the cloth as the frame before left it. */
  figures(air: Air, clip: string | null, seconds: number, turn: number): Figure[] {
    const sin = Math.fround(Math.sin(turn)), cos = Math.fround(Math.cos(turn));
    const turned = [cos, -sin, 0, 0, sin, cos, 0, 0, 0, 0, 1, 0];
    this.blow(air, clip, seconds);
    const part = 1 - Math.min(Math.max(air.step - seconds / STEP, 0), 1);
    const stands = this.stands(clip, seconds, (i, body, own) => {
      const sw = air.swings[i];
      if (body.cloth && sw) body.cloth.onBones(sw, own, body.model.bones, part);
    });
    const out: Figure[] = [];
    if (this.pedestal) out.push(this.pedestal.figure(resting(this.pedestal.model.bones), turned, []));
    const lead = this.hero.playing(clip, seconds);
    [this.hero, ...this.items].forEach((body, i) => {
      const own = i === 0 ? null : body.playing(null, seconds);
      out.push(body.figure(stands[i], turned, [own, lead]));
    });
    return out;
  }
}
