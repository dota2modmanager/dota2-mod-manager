/* The smooth wheel's arithmetic (renderer/ui/smooth-scroll-math.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';

import { glide, isWheelNotch, retarget, TAU_MS, wheelPixels } from '../renderer/ui/smooth-scroll-math.ts';

test('a glide closes the same share of the way in the same time, whatever the frame rate', () => {
  const at60 = Array.from({ length: 6 }).reduce<number>((x) => glide(x, 100, 1000 / 60), 0);
  const at144 = Array.from({ length: 14.4 | 0 }).reduce<number>((x) => glide(x, 100, 1000 / 144), 0);
  // a tenth of a second either way: 1 - e^(-100/TAU_MS) of the way, about 46
  const want = 100 * (1 - Math.exp(-100 / TAU_MS));
  assert.ok(Math.abs(at60 - want) < 0.5, `${at60} at 60 Hz`);
  assert.ok(Math.abs(at144 - want) < 1.5, `${at144} at 144 Hz`);
});

test('a glide lands exactly and never passes its target', () => {
  let x = 0;
  for (let i = 0; i < 200 && x !== 100; i++) { const n = glide(x, 100, 16); assert.ok(n >= x && n <= 100); x = n; }
  assert.equal(x, 100);
  assert.equal(glide(50, 50, 16), 50);
  assert.equal(glide(10, 0, 0), 10, 'no time, no move');
});

test('lines and pages become pixels', () => {
  assert.equal(wheelPixels(3, 1, 500), 48);
  assert.equal(wheelPixels(1, 2, 500), 500);
  assert.equal(wheelPixels(-100, 0, 500), -100);
});

test('a mouse notch glides, a touchpad step is left to the browser', () => {
  assert.equal(isWheelNotch(100, 0, -120), true);
  assert.equal(isWheelNotch(90.909, 0, -120), true, 'a notch at 110% zoom');
  assert.equal(isWheelNotch(200, 0, -240), true, 'two notches at once');
  assert.equal(isWheelNotch(12.5, 0, -15), false, 'a touchpad step');
  assert.equal(isWheelNotch(3, 1, 0), true, 'lines are always a wheel');
});

test('notches add up and stay inside the pane', () => {
  assert.equal(retarget(100, 100, 1000), 200);
  assert.equal(retarget(950, 100, 1000), 1000);
  assert.equal(retarget(30, -100, 1000), 0);
  assert.equal(retarget(0, 100, -5), 0, 'a pane with no room');
});
