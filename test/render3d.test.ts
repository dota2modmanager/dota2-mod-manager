/* The 3D preview's pieces on small made-up inputs: main's own mm-render cases for its expression,
 * tables, face, pose, stage and vcs modules, ported as they are. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { evaluate, type Inputs, type Value } from '../src/render3d-expression.ts';
import { settle, unpackPlace, type Rule } from '../src/render3d-tables.ts';
import { Face, runFlex, type FlexOp } from '../src/render3d-face.ts';
import { STILL, resting, rows, worn } from '../src/render3d-pose.ts';
import { readStage } from '../src/render3d-stage.ts';
import { findDictionary, frameDictionary } from '../src/render3d-vcs.ts';
import type { Bone } from '../src/render3d-model.ts';
import type { Image } from '../src/render3d-texture.ts';

function given(parameters: [number, Value][], attribute?: Value): Inputs {
  return {
    parameter: (token) => parameters.find((p) => p[0] === token)?.[1],
    attribute: () => attribute,
    feature: (index) => (index === 1 ? 1 : 0),
  };
}

const float = (v: number) => { const b = Buffer.alloc(5); b[0] = 0x07; b.writeFloatLE(v, 1); return [...b]; };

test('the game’s code wins over the material', () => {
  // exists(attribute) ? attribute : srgb(parameter), the shape of the game's colour parameters
  const code = Buffer.from([0x1f, 9, 0, 0, 0, 0x04, 10, 0, 18, 0, 0x19, 9, 0, 0, 0, 0x02, 26, 0, 0x1d, 5, 0, 0, 0, 0x06, 0x1f, 0, 0x00]);
  const v = evaluate(code, given([[5, [0.735357, 1, 0, 0]]]));
  assert.ok(Math.abs(v[0] - 0.5) < 1e-4 && v[1] === 1, String(v));
  assert.deepEqual(evaluate(code, given([[5, [0.735357, 1, 0, 0]]], [0.25, 0.25, 0.25, 0.25])), [0.25, 0.25, 0.25, 0.25]);
});

test('a turn becomes a matrix', () => {
  // xxyy of the scale times float4(cos, -sin, sin, cos) with no turn
  const code = Buffer.from([0x1d, 1, 0, 0, 0, 0x1e, 0x50, ...float(1), ...float(-0), ...float(0), ...float(1), 0x06, 0x18, 0, 0x15, 0x00]);
  assert.deepEqual(evaluate(code, given([[1, [2, 3, 0, 0]]])).map((v) => v + 0), [2, 0, 0, 3]); // -0 is 0, as Rust compares
});

test('a broken program is an error', () => {
  for (const code of [[0x02, 0, 0], [0x13, 0], [0x07, 1], [0xee], [0x1d, 1, 0, 0, 0, 0], []]) {
    assert.throws(() => evaluate(Buffer.from(code), given([])), Error, String(code));
  }
});

test('a place is a variable, a set and a slot', () => {
  assert.deepEqual(unpackPlace(0x1063_0004), { variable: 99, set: 1, at: 4 });
  assert.deepEqual(unpackPlace(0x006b_ffff), { variable: 107, set: 0, at: null });
});

test('a switch off takes those that need it', () => {
  const needs = (a: string, b: string): Rule => ({ kind: 'requires', switch: a, needs: [[b, null]] });
  const rules: Rule[] = [needs('MASK', 'CUBE'), needs('CUBE', 'QUALITY'), { kind: 'atMost', count: 1, of: ['BLEND', 'TEST'] }];
  const on: [string, number][] = [['MASK', 1], ['CUBE', 2], ['QUALITY', 0], ['TEST', 1], ['BLEND', 1]];
  settle(on, rules);
  assert.deepEqual(on.map((s) => s[1]), [0, 0, 0, 0, 1]);
});

test('a rule turns controllers into a weight', () => {
  const c = (value: number): FlexOp => ({ op: 'const', value });
  const fetch = (index: number): FlexOp => ({ op: 'fetch', index });
  // as a model's corrective shape: what one controller leaves of another, never below zero
  const rule: FlexOp[] = [fetch(0), fetch(0), c(1), { op: 'mul' }, fetch(1), { op: 'mul' }, { op: 'sub' }, c(0), { op: 'max' }];
  assert.equal(runFlex(rule, [0.5, 0.5]), 0.25);
  assert.equal(runFlex(rule, [0.5, 2]), 0);
  const part: FlexOp[] = [c(0), c(0.5), c(0.6), c(1), c(1), { op: 'part', index: 0 }];
  assert.equal(runFlex(part, [0.8, 0.25]), Math.fround(0.4));
  assert.equal(runFlex(part, [0.8, 0.55]), Math.fround(0.8));
  assert.equal(runFlex(part, [0.8, 1]), 0);
  assert.equal(runFlex([{ op: 'add' }], []), null);
});

test('shapes add up where they belong', () => {
  const picture: Image = { format: 'R8G8B8A8_UNORM', shape: { kind: 'flat' }, width: 2, height: 1, mips: [Buffer.from([255, 0, 51, 0, 0, 255, 0, 0])] };
  const source = (x: number) => ({ at: [x, 0], offset: [1, 0, 0, 0], range: [2, 4, 5, 0] });
  const shape = { parts: [{ to: [1, 1], size: [0.5, 1], from: [source(0), source(0.5)] }], weight: [{ op: 'fetch', index: 0 }] };
  const face = new Face();
  Object.assign(face, { width: 3, height: 2, shapes: [shape, shape] }); // shapes is private: as Face.read leaves it
  const [places, normals] = face.moved([0.5, 1], picture);
  const full = (v: Float32Array) => {
    for (let i = 0; i < v.length; i += 4) if (v.subarray(i, i + 4).some((x) => x !== 0)) return i / 4;
    return null;
  };
  assert.deepEqual([full(places), [...places.subarray(16, 20)]], [4, [4.5, 0, 1.5, 0]]);
  assert.deepEqual([full(normals), [...normals.subarray(16, 20)]], [4, [1.5, 6, 0, 0]]);
});

test('an item follows the bones it shares', () => {
  const bone = (name: string, parent: number | null, position: number[]): Bone => ({ name, parent, position, rotation: [0, 0, 0, 1] });
  const hero = [bone('root', null, [0, 0, 0]), bone('Hand_R', 0, [1, 0, 0])];
  const item = [bone('hand_r', null, [9, 9, 9]), bone('chain', 0, [0, 2, 0])];
  // the hand is raised by 5 and turned a quarter about z
  const turn = { position: [0, 0, 5], rotation: [0, 0, Math.fround(Math.sqrt(0.5)), Math.fround(Math.sqrt(0.5))], scale: 1 };
  const stands = worn(item, hero, [STILL, rows(turn)], null);
  assert.deepEqual(stands[0], rows(turn));
  const place = [stands[1][3], stands[1][7], stands[1][11]];
  assert.ok(place.every((a, i) => Math.abs(a - [-2, 0, 5][i]) < 1e-5), String(place));
  assert.equal(resting(item)[1][3], 9);
});

test('an entry fills what it names and the rest is the game’s', () => {
  const stage = readStage(new Map([
    ['PortraitLightColor', '10 20 30'],
    ['PortraitLightScale', '1.45'],
    ['PortraitAmbientScale', 'none'],
    ['cameras/default/PortraitPosition', '1 2 3'],
    ['cameras/default/PortraitFOV', '22.5'],
    ['cameras/econ_set_preview/PortraitFOV', '15.000000'],
  ]));
  assert.deepEqual([stage.lightColor, stage.lightScale, stage.ambientScale], [[10, 20, 30], Math.fround(1.45), 2.5]);
  assert.deepEqual([stage.camera.position, stage.camera.fov, stage.camera.far], [[1, 2, 3], 15, 2000]);
});

test('a dictionary is found by its id', () => {
  const size = 65536;
  const parts = [Buffer.alloc(100, 7)];
  for (const id of [5, 626_914_146]) {
    const head = Buffer.alloc(8);
    head.writeUInt32LE(0xec30a437, 0);
    head.writeUInt32LE(id, 4);
    parts.push(head, Buffer.alloc(size, id & 0xff));
  }
  const dll = Buffer.concat(parts);
  const d = findDictionary(dll, 626_914_146)!;
  assert.deepEqual([d.length, d[8]], [size, 626_914_146 & 0xff]);
  assert.equal(findDictionary(dll, 6), null);
});

test('a frame header names its dictionary', () => {
  assert.equal(frameDictionary(Uint8Array.from([0x28, 0xb5, 0x2f, 0xfd, 0x23, 0xe2, 0xe7, 0x5d, 0x25])), 0x255d_e7e2);
  assert.equal(frameDictionary(Uint8Array.from([0x28, 0xb5, 0x2f, 0xfd, 0x03, 0x58, 1, 2, 0, 0])), 0x201);
  assert.equal(frameDictionary(Uint8Array.from([0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x58])), 0);
});
