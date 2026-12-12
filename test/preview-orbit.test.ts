// The camera of the preview drawn by Dota's shaders (renderer/catalog/preview3d/orbit.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import { orbit, type GameCamera, type Point } from '../renderer/catalog/preview3d/orbit.ts';

const game: GameCamera = { position: [300, 20, 130], angles: [8, 184, 0], fov: 30 };
const near = (a: Point, b: Point, eps = 1e-4) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < eps, `${a} != ${b}`));

test("an untouched view is the game's camera", () => {
  const { position, angles } = orbit(game).at();
  near(position, game.position);
  near(angles, game.angles);
});

test('the hero follows the hand to the right, so the camera goes left, and reset brings it back', () => {
  const view = orbit({ position: [300, 0, 100], angles: [0, 180, 0], fov: 30 });
  view.pan(50, 0, 500);
  const moved = view.at().position;
  // the camera looks down -x with z up: its right is +y
  assert.ok(moved[1] < -1, `${moved}`);
  view.reset();
  near(view.at().position, [300, 0, 100]);
});

test('tilting up raises the camera and points it down', () => {
  const view = orbit(game);
  view.tilt(0.5);
  const { position, angles } = view.at();
  assert.ok(position[2] > game.position[2] && angles[0] > game.angles[0]);
});

test("a camera below the hero's eyes, its pitch written as 358 degrees, tilts from where it is", () => {
  const view = orbit({ position: [776.9, -286.6, 57], angles: [358.75, 159.65, 0], fov: 14 });
  near(view.at().angles, [-1.25, 159.65, 0]);
  view.tilt(0.1);
  assert.ok(Math.abs(view.at().angles[0] - 4.48) < 0.01);
});
