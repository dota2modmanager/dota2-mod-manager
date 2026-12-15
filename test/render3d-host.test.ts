/* The host of the preview drawn by Dota's shaders (src/render3d-host.ts): what it says is missing and
 * what Steam can do about it, a program that will not translate, and pictures decoded for a window
 * without their format. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { decodeScene, glScene, render3dStatus, steamFix, VULKAN_DLC, type GlScene } from '../src/render3d-host.ts';
import type { Scene } from '../src/render3d-assembly.ts';
import { translateProgram } from '../src/render3d-glsl.ts';

function gameWith(files: string[]): string {
  const game = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-render3d-'));
  for (const f of files) {
    fs.mkdirSync(path.dirname(path.join(game, f)), { recursive: true });
    fs.writeFileSync(path.join(game, f), '');
  }
  return game;
}

test('the status names what is missing and the Steam fix for this system', () => {
  assert.deepEqual(render3dStatus(null), { ready: false, missing: 'game', fix: null });
  const bare = gameWith(['bin/win64/materialsystem2.dll']);
  // Windows has the shaders in Dota's Vulkan add-on; Linux's game comes with them
  assert.deepEqual(render3dStatus(bare, 'win32'), { ready: false, missing: 'shaders', fix: 'dlc' });
  assert.deepEqual(render3dStatus(bare, 'linux'), { ready: false, missing: 'shaders', fix: 'verify' });
  assert.deepEqual(render3dStatus(gameWith(['dota/shaders_vulkan_dir.vpk']), 'linux'), { ready: false, missing: 'library', fix: 'verify' });
  assert.deepEqual(render3dStatus(gameWith(['dota/shaders_vulkan_dir.vpk', 'bin/linuxsteamrt64/libmaterialsystem2.so']), 'linux'), { ready: true });
  assert.equal(steamFix('dlc'), `steam://install/${VULKAN_DLC}`);
  assert.equal(steamFix('verify'), 'steam://validate/570');
});

const state = { cullBack: true, depthWrite: true, blend: null, viewport: [0, 0, 1, 1] };
const draw = (vertexShader: number, pixelShader: number, bindings: unknown[] = []) => ({
  vertexShader, pixelShader, streams: [], attributes: [], indexBuffer: 0, indexWidth: 2, indexCount: 3, instances: 1, bindings, state,
});

test('a program that will not translate leaves out only its own draws, and is named', () => {
  const broken = new Uint32Array([0x07230203, 0x00010000, 0, 1, 0]);
  const scene = {
    width: 1, height: 1, buffers: [], images: [], samplers: [],
    shaders: [{ spirv: broken, entry: 'main', name: 'hero vertex' }, { spirv: broken, entry: 'main', name: 'hero pixel' }],
    draws: [draw(0, 1), draw(0, 1)],
  } as unknown as Scene;
  const { scene: gl, failed, names } = glScene(scene);
  assert.equal(gl.draws.length, 0);
  assert.equal(gl.programs.length, 0);
  assert.deepEqual(names, []);
  // two draws of one pair: tried once, named once
  assert.equal(failed.length, 1);
  assert.match(failed[0], /^hero vertex \+ hero pixel: did not translate: /);
});

test('pictures in the formats asked for are decoded, and their bindings say so', () => {
  const scene = {
    width: 1, height: 1, buffers: [], samplers: [], programs: [],
    images: [
      { format: 'BC1_RGBA_SRGB_BLOCK', shape: { kind: 'flat' }, width: 4, height: 4, mips: [Buffer.alloc(8)] },
      { format: 'BC3_UNORM_BLOCK', shape: { kind: 'flat' }, width: 4, height: 4, mips: [Buffer.alloc(16)] },
    ],
    draws: [{ ...draw(0, 0), program: 0, bindings: [{ set: 1, binding: 0, resource: { kind: 'image', image: 0, format: 'BC1_RGBA_SRGB_BLOCK', opaque: false } }] }],
  } as unknown as GlScene;
  assert.equal(decodeScene(scene, []), scene);
  const out = decodeScene(scene, ['BC1_RGBA_SRGB_BLOCK', 'BC7_UNORM_BLOCK', 'not a format']);
  assert.deepEqual(out.images.map((i) => i.format), ['R8G8B8A8_SRGB', 'BC3_UNORM_BLOCK']);
  assert.equal(out.images[0].mips[0].length, 4 * 4 * 4);
  const resource = out.draws[0].bindings[0].resource;
  assert.equal(resource.kind === 'image' && resource.format, 'R8G8B8A8_SRGB');
});

test('a stage with no entry point, or of the other stage, is an error and not an empty shader', () => {
  const head = [0x07230203, 0x00010000, 0, 3, 0];
  // OpEntryPoint Fragment %1 "main", then %1 with one block that returns
  const main = [0x6e69616d, 0];
  const fragment = new Uint32Array([...head, (3 + main.length) << 16 | 15, 4, 1, ...main, 5 << 16 | 54, 2, 1, 0, 2, 2 << 16 | 248, 3, 1 << 16 | 253, 1 << 16 | 56]);
  assert.throws(() => translateProgram(new Uint32Array(head), fragment), /the vertex shader has no entry point/);
  assert.throws(() => translateProgram(fragment, fragment), /the vertex shader is of stage 4/);
  assert.throws(() => translateProgram(new Uint32Array([1, 2, 3]), fragment), /the vertex shader is not SPIR-V/);
});
