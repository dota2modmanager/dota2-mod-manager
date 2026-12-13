/* Cloth swung as the game swings it (src/render3d-cloth.ts): main's own cloth.rs cases, on a chain
 * of one fixed node and one that hangs a rod of 10 from it. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { clothOf, type Cloth } from '../src/render3d-cloth.ts';
import { resting, type Rows } from '../src/render3d-pose.ts';
import type { Bone } from '../src/render3d-model.ts';

const GROUND = 4;
const NO_PULL = { damping: 0, force: 0, vertex: 0, gravity: 0, spring: false };

function chain(): Partial<Cloth> {
  return {
    bones: [0, 1],
    made: [[0, 0, 50], [10, 0, 50]],
    fixed: 1,
    locked: 1,
    pulls: [NO_PULL, { ...NO_PULL, gravity: 360 }],
    rounds: 4,
    springRounds: 1,
    rods: [[{ nodes: [0, 1], least: 0, most: 10, weight: 0, relax: 1 }]],
    ropes: [[[0, 1], 1]],
  };
}

function skeleton(): Bone[] {
  const bone = (name: string, parent: number | null, position: number[]): Bone => ({ name, parent, position, rotation: [0, 0, 0, 1] });
  return [bone('root', null, [0, 0, 50]), bone('link', 0, [10, 0, 0]), bone('tip', 1, [5, 0, 0])];
}

function hung(cloth: Cloth): Rows[] {
  const bones = skeleton();
  const stands = resting(bones);
  const swing = cloth.still(stands);
  for (let i = 0; i < 300; i++) cloth.step(swing, stands, 0.9);
  cloth.onBones(swing, stands, bones, 1);
  return stands;
}

const place = (r: Rows) => [r[3], r[7], r[11]];
function near(a: number[], b: number[]) {
  assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) < 0.1, `${a} for ${b}`);
}

test('a chain hangs down and takes what is on it along', () => {
  const stands = hung(clothOf(chain()));
  near(place(stands[0]), [0, 0, 50]);
  near(place(stands[1]), [0, 0, 40]);
  near(place(stands[2]), [0, 0, 35]);
});

test('the ground and solid things stop it', () => {
  const lying = clothOf({ ...chain(), rods: [], grounds: [{ nodes: [1], above: 2, slip: 0 }] });
  near(place(hung(lying)[1]), [10, 0, GROUND + 2]);
  const ball = { node: 0, mask: 1, ends: [[0, 0, -10, 6], [0, 0, -10, 6]] as [number[], number[]] };
  const pushed = clothOf({ ...chain(), solids: [ball], radii: [1], masks: [1] });
  const at = place(hung(pushed)[1]);
  assert.ok(Math.hypot(at[0], at[1], at[2] - 40) > 6.9, String(at));
});

test('what nothing holds stays with the animation', () => {
  const loose = clothOf({ ...chain(), rods: [] });
  loose.holdAdrift();
  near(place(hung(loose)[1]), [10, 0, 50]);
});
