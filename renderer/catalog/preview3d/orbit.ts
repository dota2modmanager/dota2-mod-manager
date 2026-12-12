/* The camera of the preview drawn by Dota's shaders. The game says where its camera stands and which
 * way it looks; this turns that into an orbit around the hero and back, in the game's units and axes:
 * x toward the player, y to the right, z up, angles in degrees as pitch and yaw. */
import { cameraAt, clampTilt, keyMove, stepZoom } from './camera.ts';

export type Point = [number, number, number];
export interface GameCamera { position: Point; angles: Point; fov: number }

const RADIANS = Math.PI / 180;

export function orbit(camera: GameCamera) {
  // the game writes a look slightly up as 358 degrees
  const pitch = (((camera.angles[0] + 180) % 360 + 360) % 360 - 180) * RADIANS;
  const yaw = camera.angles[1] * RADIANS;
  const look: Point = [Math.cos(pitch) * Math.cos(yaw), Math.cos(pitch) * Math.sin(yaw), -Math.sin(pitch)];
  const [px, py, pz] = camera.position;
  // the point of the line of sight closest to the hero, who stands on the z axis
  const distance = Math.max(1, -(px * look[0] + py * look[1]) / Math.max(1e-6, look[0] ** 2 + look[1] ** 2));
  const home = { target: [px + look[0] * distance, py + look[1] * distance, pz + look[2] * distance] as Point, tilt: pitch, zoom: 1 };
  // from the hero to the camera, flat; a camera that has been moved keeps to the same side
  const view = { x: -Math.cos(yaw), z: -Math.sin(yaw) };
  let now = { ...home };
  const move = (right: number, up: number, toward: number) => {
    const [x, y, z] = now.target;
    now.target = [x - view.z * right - view.x * toward, y + view.x * right - view.z * toward, z + up];
  };
  return {
    tilt(by: number) { now.tilt = clampTilt(now.tilt + by); },
    zoom(dy: number) { now.zoom = stepZoom(now.zoom, dy); },
    /** The hero follows the hand: `dx`, `dy` in pixels of a stage `height` tall. */
    pan(dx: number, dy: number, height: number) {
      const units = 2 * distance * now.zoom * Math.tan(camera.fov * RADIANS / 2) / Math.max(1, height);
      move(-dx * units, dy * units, 0);
    },
    keys(held: ReadonlySet<string>, dt: number) {
      const by = keyMove(held, dt, distance * now.zoom);
      if (by.right || by.up || by.forward) move(by.right, by.up, by.forward);
    },
    reset() { now = { ...home }; },
    /** The view as it is, and back into it: kept while the hero changes clothes. */
    state: () => ({ ...now }),
    restore(state: typeof home) { now = { ...state }; },
    at(): { position: Point; angles: Point } {
      const [x, y, z] = now.target;
      const p = cameraAt({ x, y: z, z: y }, view, now.tilt, distance * now.zoom);
      return { position: [p.x, p.z, p.y], angles: [now.tilt / RADIANS, camera.angles[1], camera.angles[2]] };
    },
  };
}
