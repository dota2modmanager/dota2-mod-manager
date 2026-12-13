/* The loadout's camera and light, as the two constant buffers every draw of a frame shares (main's
 * mm-render stage.rs). The numbers come from the hero's entry in `portraits_full_body_loadout.txt`
 * (src/hero-showcase.ts showcaseEntry); a place the hero shaders do not read stays zero. */

/** `r_dota_shadow_ambient_light`: the game multiplies two of the light's numbers by it. */
const AMBIENT_LIGHT = 1.5;
/** The portrait camera's near plane, which no entry changes. */
const NEAR = 4;

/** Bytes of the view buffer, set 3 binding 1. */
export const VIEW_SIZE = 640;
/** Bytes of the light buffer, set 3 binding 0. */
export const LIGHT_SIZE = 320;

type Vec3 = [number, number, number];
type Matrix = number[][];

/** The camera: angles are pitch, yaw, roll in degrees, fov up and down in degrees. */
export interface Camera { position: Vec3; angles: Vec3; fov: number; far: number }

/** A hero's stage; colours are the bytes the file gives, 0 to 255. */
export interface Stage {
  camera: Camera;
  lightAngles: Vec3;
  lightColor: Vec3;
  lightScale: number;
  /** Toward the light, of any length. */
  ambientDirection: Vec3;
  ambientColor: Vec3;
  ambientScale: number;
  shadowColor: Vec3;
  shadowScale: number;
  groundShadowScale: number;
  specularColor: Vec3;
  specularDirection: Vec3;
  specularPower: number;
}

const f = Math.fround;
const unit = (v: Vec3): Vec3 => {
  const length = f(Math.sqrt(f(f(f(v[0] * v[0]) + f(v[1] * v[1])) + f(v[2] * v[2]))));
  return length > 0 ? [f(v[0] / length), f(v[1] / length), f(v[2] / length)] : v;
};
const cross = (a: Vec3, b: Vec3): Vec3 => [f(f(a[1] * b[2]) - f(a[2] * b[1])), f(f(a[2] * b[0]) - f(a[0] * b[2])), f(f(a[0] * b[1]) - f(a[1] * b[0]))];
const dot = (a: Vec3, b: Vec3) => f(f(f(a[0] * b[0]) + f(a[1] * b[1])) + f(a[2] * b[2]));

/** Where Source's angles look: x ahead, y to the left, z up, and a positive pitch looks down. */
function ahead(angles: Vec3): Vec3 {
  const pitch = (angles[0] * Math.PI) / 180, yaw = (angles[1] * Math.PI) / 180;
  return [f(Math.cos(pitch) * Math.cos(yaw)), f(Math.cos(pitch) * Math.sin(yaw)), f(-Math.sin(pitch))];
}

/** The colour of an sRGB byte as light. */
const linear = (color: Vec3): Vec3 => color.map((c0) => {
  const c = f(c0 / 255);
  return f(c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
}) as Vec3;

/** For row vectors: first a, then b. */
const times = (a: Matrix, b: Matrix): Matrix => a.map((_, i) => [0, 1, 2, 3].map((j) => [0, 1, 2, 3].reduce((s, k) => f(s + f(a[i][k] * b[k][j])), 0)));

/** A hero's stage from its entry; a key it lacks takes the default client.dll has for it. */
export function readStage(entry: Map<string, string>): Stage {
  const numbers = (key: string): number[] | undefined => {
    const v = entry.get(key);
    if (v === undefined) return undefined;
    const n = v.split(/\s+/).filter(Boolean).map(Number);
    return n.every(Number.isFinite) ? n.map(f) : undefined;
  };
  const three = (key: string) => { const n = numbers(key); return n && n.length >= 3 ? [n[0], n[1], n[2]] as Vec3 : undefined; };
  const one = (key: string) => numbers(key)?.[0];
  // the hero's window on the loadout page has a camera of its own
  const cameras = (key: string) => ['econ_set_preview', 'default'].map((c) => `cameras/${c}/${key}`);
  const seen = (key: string) => cameras(key).map(three).find(Boolean);
  const view = (key: string) => { const v = cameras(key).map(one).find((x) => x !== undefined); return v !== undefined && v > 0 ? v : undefined; };
  return {
    camera: {
      position: seen('PortraitPosition') ?? [f(668.1753), 0, f(79.86814)],
      angles: seen('PortraitAngles') ?? [0, 180, 0],
      fov: view('PortraitFOV') ?? 15,
      far: view('PortraitFar') ?? 2000,
    },
    lightAngles: three('PortraitLightAngles') ?? [0, 0, 0],
    lightColor: three('PortraitLightColor') ?? [255, 255, 255],
    lightScale: one('PortraitLightScale') ?? 1,
    ambientDirection: three('PortraitAmbientDirection') ?? [f(-27.23), f(-113.79), f(24.22)],
    ambientColor: three('PortraitAmbientColor') ?? [79, 93, 93],
    ambientScale: one('PortraitAmbientScale') ?? 2.5,
    shadowColor: three('PortraitShadowColor') ?? [56, 56, 56],
    shadowScale: one('PortraitShadowScale') ?? 1.5,
    groundShadowScale: one('PortraitGroundShadowScale') ?? 1.5,
    specularColor: three('PortraitSpecularColor') ?? [255, 255, 255],
    specularDirection: three('PortraitSpecularDirection') ?? [0, 0, -1],
    specularPower: one('PortraitSpecularPower') ?? 16,
  };
}

const put = (out: Buffer, at: number, values: number[]) => values.forEach((v, i) => out.writeFloatLE(v, at + i * 4));

/** Set 3, binding 0. */
export function lightBuffer(s: Stage): Buffer {
  const out = Buffer.alloc(LIGHT_SIZE);
  const four = (at: number, v: Vec3, w: number) => put(out, at, [v[0], v[1], v[2], w]);
  four(0, ahead(s.lightAngles), 0);
  four(16, linear(s.lightColor).map((c) => f(c * s.lightScale)) as Vec3, s.lightScale);
  four(32, s.specularDirection, s.specularPower);
  four(48, linear(s.specularColor), 0);
  four(64, unit(s.ambientDirection), f(s.ambientScale * AMBIENT_LIGHT));
  four(80, linear(s.ambientColor), f(s.groundShadowScale * AMBIENT_LIGHT));
  four(96, linear(s.shadowColor), s.shadowScale);
  four(272, linear(s.shadowColor), 0);
  four(288, [0, 0, 0], 1);
  return out;
}

/** Set 3, binding 1, for a picture of `size` drawn in its part `viewport` (x, y, width, height). */
export function viewBuffer(s: Stage, size: [number, number], viewport: [number, number, number, number], faces: [number, number], seconds: number): Buffer {
  const { position: eye, angles, fov, far } = s.camera;
  const front = ahead(angles);
  const right = unit(cross(front, [0, 0, 1]));
  const up = cross(right, front);
  const back = front.map((v) => -v) as Vec3;
  const turn = (i: number) => [right[i], up[i], back[i], 0];
  const turned: Matrix = [turn(0), turn(1), turn(2), [0, 0, 0, 1]];
  const place: Matrix = [turn(0), turn(1), turn(2), [-dot(eye, right), -dot(eye, up), -dot(eye, back), 1]];

  const zoom = f(1 / f(Math.tan((fov * Math.PI) / 180 / 2)));
  const depth = f(far / f(NEAR - far));
  const lens: Matrix = [
    [f(f(zoom * viewport[3]) / viewport[2]), 0, 0, 0],
    [0, zoom, 0, 0],
    [0, 0, depth, -1],
    [0, 0, f(depth * NEAR), 0],
  ];
  // the shader takes the camera's place away from a point before this matrix, so it only turns
  const onto = times(turned, lens);
  const away = eye.map((v) => -v);

  const out = Buffer.alloc(VIEW_SIZE);
  put(out, 0, onto.flat());
  put(out, 128, place.flat());
  // this one alone lies by columns
  put(out, 192, [0, 1, 2, 3].flatMap((i) => [0, 1, 2, 3].map((j) => lens[j][i])));
  put(out, 320, viewport);
  put(out, 336, [f(1 / viewport[2]), f(1 / viewport[3]), size[0], size[1]]);
  put(out, 352, [f(1 / size[0]), f(1 / size[1])]);
  put(out, 368, [0, 1, NEAR, far]);
  put(out, 384, away);
  put(out, 400, [seconds]);
  put(out, 416, eye);
  put(out, 432, up);
  put(out, 448, [front[0], front[1], front[2], 1]);
  put(out, 464, [f(far * NEAR), f(far - NEAR), -far]);
  put(out, 480, faces);
  put(out, 528, [f(1 / size[0]), f(1 / size[1]), f(viewport[2] / size[0]), f(viewport[3] / size[1])]);
  put(out, 544, away);
  put(out, 560, onto.flat());
  put(out, 624, [1, 1, 1, 1]);
  return out;
}
