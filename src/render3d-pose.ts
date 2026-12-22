/* A pose as the vertex shader takes it: for every bone of a mesh, the way from where the mesh was
 * made to where the bone stands now (main's mm-render pose.rs). Matrices are the three rows of a
 * 3x4, for a column on the right. */
import type { Animations, Clip, Stand } from './render3d-animation.ts';
import type { Bone, Mesh } from './render3d-model.ts';

/** Three rows of a 3x4 matrix. */
export type Rows = number[];

/** The matrix that changes nothing. */
export const STILL: Rows = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];

const f = Math.fround;

/** First b, then a. */
export function joined(a: Rows, b: Rows): Rows {
  const out = new Array<number>(12);
  for (let i = 0; i < 12; i++) {
    const row = Math.floor(i / 4) * 4, column = i % 4;
    let turned = 0;
    for (let k = 0; k < 3; k++) turned = f(turned + f(a[row + k] * b[k * 4 + column]));
    out[i] = column === 3 ? f(turned + a[row + 3]) : turned;
  }
  return out;
}

/** The way back, for a matrix that turns, moves and scales evenly. */
export function undone(a: Rows): Rows {
  const size = f(f(f(a[0] * a[0]) + f(a[4] * a[4])) + f(a[8] * a[8]));
  const by = size > 1e-12 ? f(1 / size) : 0;
  const out = new Array<number>(12);
  for (let i = 0; i < 12; i++) {
    const row = Math.floor(i / 4), column = i % 4;
    if (column === 3) {
      let s = 0;
      for (let k = 0; k < 3; k++) s = f(s + f(a[k * 4 + row] * a[k * 4 + 3]));
      out[i] = f(-s * by);
    } else out[i] = f(a[column * 4 + row] * by);
  }
  return out;
}

/** A stand as a matrix. */
export function rows(stand: Stand): Rows {
  const [x, y, z, w] = stand.rotation, s = stand.scale, p = stand.position;
  const m = (a: number, b: number) => f(a * b);
  const two = (v: number) => f(f(s * 2) * v);
  return [
    f(s * f(1 - f(2 * f(m(y, y) + m(z, z))))), two(f(m(x, y) - m(z, w))), two(f(m(x, z) + m(y, w))), p[0],
    two(f(m(x, y) + m(z, w))), f(s * f(1 - f(2 * f(m(x, x) + m(z, z))))), two(f(m(y, z) - m(x, w))), p[1],
    two(f(m(x, z) - m(y, w))), two(f(m(y, z) + m(x, w))), f(s * f(1 - f(2 * f(m(x, x) + m(y, y))))), p[2],
  ];
}

/** Bones hung one from another: `place` gives a bone its place in the model at once, `stand` within
 *  its parent. A file lists a parent before its children. */
function hung(bones: Bone[], place: (b: Bone) => Rows | undefined, stand: (b: Bone) => Stand | undefined): Rows[] {
  const out: Rows[] = [];
  for (const bone of bones) {
    let at = place(bone);
    if (!at) {
      const own = stand(bone) ?? { position: bone.position, rotation: bone.rotation, scale: 1 };
      const parent = bone.parent === null ? undefined : out[bone.parent];
      at = parent ? joined(parent, rows(own)) : rows(own);
    }
    out.push(at);
  }
  return out;
}

/** A clip of some animations at a moment, in seconds from its start. */
export interface Playing { motions: Animations; clip: Clip; seconds: number }

/** Each bone's stand in what plays, undefined for a bone it does not move. */
function moved(playing: Playing | null): (b: Bone) => Stand | undefined {
  if (!playing) return () => undefined;
  const bones = playing.motions.bones;
  const stands = playing.motions.stand(playing.clip, playing.seconds);
  return (bone) => {
    const name = bone.name.toLowerCase();
    const at = bones.findIndex((b) => b.name.toLowerCase() === name);
    return at < 0 ? undefined : stands[at];
  };
}

/** Where the bones stand in the model at a moment of a clip. */
export const playingPose = (bones: Bone[], now: Playing): Rows[] => hung(bones, () => undefined, moved(now));

/** As the mesh was made. */
export const resting = (bones: Bone[]): Rows[] => hung(bones, () => undefined, () => undefined);

/** The bones of a worn item: those the hero has too stand where the hero's do, the rest as the
 *  item's own clip moves them. */
export function worn(bones: Bone[], hero: Bone[], stands: Rows[], own: Playing | null): Rows[] {
  const place = (bone: Bone) => {
    const name = bone.name.toLowerCase();
    const at = hero.findIndex((b) => b.name.toLowerCase() === name);
    return at < 0 ? undefined : stands[at];
  };
  return hung(bones, place, moved(own));
}

/** The matrices the vertices of the mesh name by number, with the whole model placed by `root`. */
export function skin(mesh: Mesh, stands: Rows[], root: Rows): Rows[] {
  return mesh.bones.map((b) => {
    const inv = b === null ? null : mesh.inverseBind[b];
    const own = b !== null && stands[b] && inv ? joined(stands[b], inv) : STILL;
    return joined(root, own);
  });
}
