/* The game's camera over the 3D map, as client.dll's CDOTA_Camera runs it (code map, 2026-11-28):
 * it looks north at a point on the ground, tilted 60° down (dota_camera_pitch_max), and the wheel
 * moves one number, the zoom, between 0 and 1, which the camera follows at 1.5 × the frame's time a
 * frame (dota_camera_mousewheel_frametime_multiplier). A player's zoom runs 0 to 0.5 and starts at
 * 0.5; a spectator's goes on to 1. By the zoom:
 *   distance  lerp(1134, 1200, 2z) for a player, lerp(1200, 2600, 2z - 1) beyond
 *             (dota_camera_distance_min, dota_camera_distance, dota_camera_distance_teamspec)
 *   fov       remap(smoothstep(z), 0, 0.5, 45, 70), remap(smoothstep(z), 0.5, 1, 70, 55) beyond
 *             (dota_camera_fov_min, _max, _min_teamspec); 70 draws 66° high (a RenderDoc frame)
 *   fog       start remap(smoothstep(z), 0, 0.5, 2000, the zone's), on to 4500; end 2500, the
 *             zone's, 6000 (dota_camera_fog_*_zoomed_in / _out, CDOTA_Camera::v20/v21)
 *   far       3300 zoomed in, 4800 out (dota_camera_zfar_zoomed_in / _out)
 * The view does not turn: dota_camera_disable_yaw holds the game's at 90°. Dragging moves it over
 * the ground, and the keys pan it at dota_camera_speed, 3000 a second. */
import * as THREE from 'three';

/** One of the game's units (an inch) in the scene's metres. */
export const INCH = 0.0254;
const PITCH = THREE.MathUtils.degToRad(60);
/** The game's vertical view at its widest player zoom (fov 70), from a RenderDoc frame. */
const VFOV_AT_70 = 66;
/** How far the wheel moves the zoom a notch. */
const NOTCH = 0.05;
/** The zoom the view starts at: a player's, as the game opens. */
export const START_ZOOM = 0.5;

const lerp = THREE.MathUtils.lerp;
const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
const smooth = (x: number) => (3 - 2 * x) * x * x;
/** RemapValClamped: x from [a, b] onto [c, d]. */
const remap = (x: number, a: number, b: number, c: number, d: number) => c + (d - c) * clamp01((x - a) / (b - a));

/** The camera's distance to what it looks at, in inches. */
export const distanceAt = (z: number): number => (z <= 0.5 ? lerp(1134, 1200, clamp01(2 * z)) : lerp(1200, 2600, clamp01(2 * z - 1)));

/** The game's fov setting at a zoom. */
export const fovAt = (z: number): number => {
  const s = smooth(clamp01(z));
  return z <= 0.5 ? remap(s, 0, 0.5, 45, 70) : remap(s, 0.5, 1, 70, 55);
};

/** How high the view is, in degrees, for the game's fov setting: the same width in tangent as 70 to 66°. */
export const verticalFov = (fov: number): number =>
  THREE.MathUtils.radToDeg(2 * Math.atan(Math.tan(THREE.MathUtils.degToRad(VFOV_AT_70 / 2)) * Math.tan(THREE.MathUtils.degToRad(fov / 2)) / Math.tan(THREE.MathUtils.degToRad(35))));

/** The camera's fog, start and end in inches, at a zoom over a zone whose own fog is `start`, `end`. */
export const fogAt = (z: number, start: number, end: number): [number, number] => {
  const s = smooth(clamp01(z));
  return z <= 0.5
    ? [remap(s, 0, 0.5, 2000, start), remap(s, 0, 0.5, 2500, end)]
    : [remap(s, 0.5, 1, start, 4500), remap(s, 0.5, 1, end, 6000)];
};

/** The far plane, in inches. */
export const farAt = (z: number): number => remap(z, 0, 0.5, 3300, 4800);

export interface DotaCamera {
  /** the zoom now, 0 to 1 */
  readonly zoom: number;
  /** a turn of the wheel: positive out, negative in, in notches */
  wheel(notches: number): void;
  /** the zoom a step on, the camera stood where the game's stands over `target`; whether it moved */
  step(dt: number): boolean;
}

export function dotaCamera(camera: THREE.PerspectiveCamera, target: THREE.Vector3, onZoom: (z: number) => void): DotaCamera {
  let zoom = START_ZOOM, goal = START_ZOOM, placed = new THREE.Vector3(NaN, 0, 0), placedZoom = NaN;
  const stand = () => {
    const d = distanceAt(zoom) * INCH;
    // north is the scene's +x (the game's y), up its +y
    camera.position.set(target.x - d * Math.cos(PITCH), target.y + d * Math.sin(PITCH), target.z);
    camera.up.set(0, 1, 0);
    camera.lookAt(target);
    const fov = verticalFov(fovAt(zoom)), far = farAt(zoom) * INCH;
    if (Math.abs(camera.fov - fov) > 1e-4 || Math.abs(camera.far - far) > 1e-4) {
      camera.fov = fov;
      camera.far = far;
      camera.updateProjectionMatrix();
    }
    placed.copy(target);
    placedZoom = zoom;
    onZoom(zoom);
  };
  return {
    get zoom() { return zoom; },
    wheel(notches) { goal = clamp01(goal + notches * NOTCH); },
    step(dt) {
      if (zoom !== goal) {
        const k = Math.min(1, 1.5 * Math.min(dt, 0.1));
        zoom = Math.abs(goal - zoom) < 1e-4 ? goal : zoom + (goal - zoom) * k;
      }
      if (zoom === placedZoom && placed.equals(target)) return false;
      stand();
      return true;
    },
  };
}

/** The map's world_bounds (default_ents.vents), in the game's units: x west to east, y south to
 * north. Every terrain of the game shares the map's entities. */
const WORLD_MIN = [-8448, -9472], WORLD_MAX = [8448, 8448];
/** How much of the view the bounds give up at the widest zoom (dota_camera_map_bounds_shrink_at_max_zoom). */
const SHRINK = 0.6;

const corner = new THREE.Vector3(), ray = new THREE.Vector3();
/**
 * Where the point the camera looks at may go, as the game's camera keeps it (client.dll, code map
 * 2026-12-02): within the map's world_bounds, and past a player's zoom the bounds drawn in on the
 * west, the east and the north by a share of how far the view reaches that way, up to
 * SHRINK at the widest zoom; the south keeps its edge, where the view's short side is. Scene axes:
 * x is the game's y, z its x.
 */
export function cameraBounds(camera: THREE.PerspectiveCamera, target: THREE.Vector3, zoom: number, out = new THREE.Box3()): THREE.Box3 {
  out.min.set(WORLD_MIN[1] * INCH, -Infinity, WORLD_MIN[0] * INCH);
  out.max.set(WORLD_MAX[1] * INCH, Infinity, WORLD_MAX[0] * INCH);
  const s = SHRINK * clamp01((zoom - 0.5) * 2);
  if (s <= 0) return out;
  // the view's corners on the ground under the target
  let minZ = Infinity, maxZ = -Infinity, maxX = -Infinity;
  camera.updateMatrixWorld();
  for (const [u, v] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
    corner.set(u, v, 0.5).unproject(camera);
    ray.copy(corner).sub(camera.position);
    if (ray.y >= -1e-6) continue;
    const k = (target.y - camera.position.y) / ray.y;
    const x = camera.position.x + ray.x * k, z = camera.position.z + ray.z * k;
    minZ = Math.min(minZ, z); maxZ = Math.max(maxZ, z); maxX = Math.max(maxX, x);
  }
  if (Number.isFinite(minZ)) { out.min.z += Math.abs(target.z - minZ) * s; out.max.z -= Math.abs(maxZ - target.z) * s; }
  if (Number.isFinite(maxX)) out.max.x -= Math.abs(maxX - target.x) * s;
  // a zoom so wide the bounds cross keeps the middle of them
  for (const a of ['x', 'z'] as const) if (out.min[a] > out.max[a]) out.min[a] = out.max[a] = (out.min[a] + out.max[a]) / 2;
  return out;
}
