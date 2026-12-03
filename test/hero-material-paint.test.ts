// A hero material no recolour reaches keeps its own colour (vendor/dota-loadout/src/material.js).
// The models particles draw (Invoker Kid's loadout orbs) never get a paint call, and their
// zones once started in mode 1 at value 0, which painted them black.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { heroMaterial } from '../vendor/dota-loadout/src/material.js';

const texture = () => new THREE.Texture();
const light = { uLightDir: { value: new THREE.Vector3(0, 1, 0) } };

test('a material without a paint leaves every colour zone off', () => {
  const m = heroMaterial({ color: 'c', workshopMasks: true }, texture, { value: 0 }, light);
  const tones = m.userData.hero.uPaintTone.value as THREE.Vector4[];
  assert.equal(tones.length, 9);
  for (const t of tones) assert.equal(t.w, 0);
});
