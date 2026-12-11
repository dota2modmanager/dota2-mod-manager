#!/usr/bin/env node
/**
 * Grid Blocks Trees v2: every tree on the map as a low square block over the cells it blocks.
 *
 *   node tools/mods/grid-trees-v2.mjs --textures <dir> [--out out/grid-trees-v2] [--height 24] [--game "<...>\dota 2 beta\game"]
 *
 * <dir> holds <style>_top.png and <style>_side.png (tools/mods/grid_trees_v2_textures.py draws them).
 * A tree blocks 2x2 cells of 64 units around its origin whatever its look, so the block is 127 units
 * square, flat on the ground, and as low as reads from the game camera: a tall box hides the ground a
 * teleport is aimed at. The "Radiant & Dire" style gives the Dire trees (the dire_tree models the map
 * puts on that side, crates/mm-core/src/looks/tree_sets.rs) the Dire block and every other tree the
 * Radiant one. 24 units tall at the middle: river trees stand on z 0 under water whose surface is z 16, so a
 * 16-unit block sat level with the water and flickered through it. The top leans by about 3 units
 * corner to corner (SLOPE) so neighbouring blocks, which overlap, never share a plane.
 *
 * The sources go into a throwaway addon under content/ and game/dota_addons/ (the Workshop Tools'
 * resourcecompiler compiles only there), which is removed afterwards. One zip per style, each with a
 * single pak92_dir.vpk inside, as the catalog's tree mods ship.
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

const { mm, appGame } = createRequire(import.meta.url)('../dev/mm-cli.js');

const DIRE = ['dire_tree004', 'dire_tree004b', 'dire_tree007', 'dire_tree008'];
const OTHERS = ['tree_bamboo_01', 'tree_bamboo_02', 'tree_cine_00_low', 'tree_cine_02_low', 'tree_oak_01', 'tree_oak_01b',
  'tree_oak_02', 'tree_oak_autumn_01', 'tree_oak_autumn_01b', 'tree_oak_autumn_02', 'tree_oak_snow_01', 'tree_oak_snow_01b',
  'tree_oak_snow_02', 'tree_oak_spring_01', 'tree_oak_spring_01b', 'tree_oak_spring_02', 'tree_pine_00', 'tree_pine_01',
  'tree_pine_01_heavysnow', 'tree_pine_01_heavysnow_inspector', 'tree_pine_01_inspector', 'tree_pine_01_inspector_test',
  'tree_pine_01_sfm', 'tree_pine_02', 'tree_pine_02_heavysnow', 'tree_pine_02_heavysnow_inspector', 'tree_pine_02_inspector',
  'tree_pine_02_sfm', 'tree_pine_03', 'tree_pine_03b', 'tree_pine_03b_inspector', 'tree_pine_03b_sfm', 'tree_pine_04',
  'tree_pine_05', 'tree_pine_snow_01', 'tree_pine_snow_02', 'tree_pine_snow_03b', 'tree_pinestatic_02', 'tree_pinestatic_03b'];

/** Zip name -> which look each side's trees get. */
const STYLES = [
  { zip: 'Grid Blocks Trees v2', radiant: 'radiant', dire: 'dire' },
  { zip: 'Grid Blocks Trees v2 Frame', radiant: 'radiant_frame', dire: 'dire_frame' },
  { zip: 'Grid Blocks Trees v2 Wood', radiant: 'wood', dire: 'wood' },
  { zip: 'Grid Blocks Trees v2 Green', radiant: 'green', dire: 'green' },
  { zip: 'Grid Blocks Trees v2 Blue', radiant: 'blue', dire: 'blue' },
];

const HALF = 63.5;
/** Height gained per unit along x and along y: unequal, so no offset of the 64-unit grid leaves two tops level. */
const SLOPE = [0.03, 0.017];
const DIR = 'd2mm_grid2';
/** The block's one bone, which its click box sits on. */
const BONE = 'block_root';

/** The block as a keyvalues2 DMX: a top and four sides, each its own 0..1 UV square, faces counter-clockwise seen from outside. */
export function blockDmx(look, height) {
  // the top leans a little (SLOPE units of height per unit across): trees stand 64 units apart and
  // their 127-unit blocks overlap, so two level tops at one height fought over the same pixels and
  // flickered; leaning, one of any two overlapping tops is always the higher there
  const z = (x, y) => height + SLOPE[0] * x + SLOPE[1] * y;
  const c = [[-HALF, -HALF], [HALF, -HALF], [HALF, HALF], [-HALF, HALF]];
  const top = c.map(([x, y]) => [x, y, z(x, y)]);
  const wall = (i, j, n) => ({ mat: 'side', n, p: [[...c[i], 0], [...c[j], 0], top[j], top[i]] });
  const lean = Math.hypot(SLOPE[0], SLOPE[1], 1);
  const quads = [
    { mat: 'top', n: [-SLOPE[0] / lean, -SLOPE[1] / lean, 1 / lean], p: top },
    wall(0, 1, [0, -1, 0]),
    wall(1, 2, [1, 0, 0]),
    wall(2, 3, [0, 1, 0]),
    wall(3, 0, [-1, 0, 0]),
  ];
  const uv = [[0, 0], [1, 0], [1, 1], [0, 1]];
  const pos = []; const tex = []; const nrm = []; const faces = { top: [], side: [] };
  for (const q of quads) {
    const base = pos.length;
    q.p.forEach((p, i) => { pos.push(p); tex.push(uv[i]); nrm.push(q.n); });
    faces[q.mat].push(base, base + 1, base + 2, base + 3, -1);
  }
  const idx = pos.map((_, i) => i);
  let id = 0;
  const uid = () => `00000000-0000-0000-0000-${String(++id).padStart(12, '0')}`;
  const v3 = (a) => a.map((v) => `"${v.join(' ')}"`).join(', ');
  const ints = (a) => a.map((v) => `"${v}"`).join(', ');
  const transform = (name) => `"DmeTransform" { "id" "elementid" "${uid()}" "name" "string" "${name}" "position" "vector3" "0 0 0" "orientation" "quaternion" "0 0 0 1" }`;
  const faceSet = (m) => `"DmeFaceSet" { "id" "elementid" "${uid()}" "name" "string" "${m}" "faces" "int_array" [ ${ints(faces[m])} ] "material" "DmeMaterial" { "id" "elementid" "${uid()}" "name" "string" "${m}" "mtlName" "string" "materials/${DIR}/${look}_${m}.vmat" } }`;
  const vdId = uid();
  // one bone the block hangs from: a hitbox needs a bone to sit on, and a mesh without one compiles with none
  const jointId = uid();
  return `<!-- dmx encoding keyvalues2 1 format model 22 -->
"DmElement"
{
  "id" "elementid" "${uid()}"
  "name" "string" "root"
  "skeleton" "DmeModel"
  {
    "id" "elementid" "${uid()}"
    "name" "string" "block"
    "transform" ${transform('block')}
    "shape" "element" ""
    "visible" "bool" "1"
    "children" "element_array"
    [
      "DmeJoint"
      {
        "id" "elementid" "${jointId}"
        "name" "string" "${BONE}"
        "transform" ${transform(BONE)}
        "shape" "element" ""
        "visible" "bool" "1"
        "children" "element_array"
        [
      "DmeDag"
      {
        "id" "elementid" "${uid()}"
        "name" "string" "block"
        "transform" ${transform('block')}
        "visible" "bool" "1"
        "children" "element_array" [ ]
        "shape" "DmeMesh"
        {
          "id" "elementid" "${uid()}"
          "name" "string" "block"
          "visible" "bool" "1"
          "currentState" "element" "${vdId}"
          "baseStates" "element_array"
          [
            "DmeVertexData"
            {
              "id" "elementid" "${vdId}"
              "name" "string" "bind"
              "vertexFormat" "string_array" [ "position$0", "texcoord$0", "normal$0" ]
              "jointCount" "int" "0"
              "flipVCoordinates" "bool" "0"
              "position$0" "vector3_array" [ ${v3(pos)} ]
              "position$0Indices" "int_array" [ ${ints(idx)} ]
              "texcoord$0" "vector2_array" [ ${v3(tex)} ]
              "texcoord$0Indices" "int_array" [ ${ints(idx)} ]
              "normal$0" "vector3_array" [ ${v3(nrm)} ]
              "normal$0Indices" "int_array" [ ${ints(idx)} ]
            }
          ]
          "deltaStates" "element_array" [ ]
          "faceSets" "element_array" [ ${faceSet('top')}, ${faceSet('side')} ]
        }
      }
        ]
      }
    ]
    "jointList" "element_array" [ "element" "${jointId}" ]
    "axisSystem" "DmeAxisSystem" { "id" "elementid" "${uid()}" "name" "string" "axisSystem" "upAxis" "int" "3" "forwardParity" "int" "1" "coordSys" "int" "0" }
  }
  "model" "element" ""
}
`;
}

const vmat = (look, part) => `"Layer0"
{
\t"shader"\t"global_lit_simple.vfx"
\t"TextureColor"\t"materials/${DIR}/${look}_${part}.png"
}
`;

/**
 * The block's click box, as the game's own trees carry one (a `select_low` hitbox set, the box the
 * game picks a tree by): the size of the block, so a click lands on the tree only where the block is
 * drawn. A stock tree's box is about 160 across and 266 tall, far past a 127-unit block.
 */
export const hitbox = (height) => ({ mins: [-HALF, -HALF, 0], maxs: [HALF, HALF, Math.ceil(height + (SLOPE[0] + SLOPE[1]) * HALF)] });

const vmdl = (look, height) => {
  const box = hitbox(height);
  return `<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:modeldoc28:version{fb63b6ca-f435-4aa0-a2c7-c66ddc651dca} -->
{
\trootNode =
\t{
\t\t_class = "RootNode"
\t\tchildren =
\t\t[
\t\t\t{
\t\t\t\t_class = "RenderMeshList"
\t\t\t\tchildren =
\t\t\t\t[
\t\t\t\t\t{
\t\t\t\t\t\t_class = "RenderMeshFile"
\t\t\t\t\t\tname = "block"
\t\t\t\t\t\tfilename = "models/${DIR}/${look}_block.dmx"
\t\t\t\t\t},
\t\t\t\t]
\t\t\t},
\t\t\t{
\t\t\t\t_class = "HitboxSetList"
\t\t\t\tchildren =
\t\t\t\t[
\t\t\t\t\t{
\t\t\t\t\t\t_class = "HitboxSet"
\t\t\t\t\t\tname = "select_low"
\t\t\t\t\t\tchildren =
\t\t\t\t\t\t[
\t\t\t\t\t\t\t{
\t\t\t\t\t\t\t\t_class = "Hitbox"
\t\t\t\t\t\t\t\tparent_bone = "${BONE}"
\t\t\t\t\t\t\t\tsurface_property = "default"
\t\t\t\t\t\t\t\ttranslation_only = false
\t\t\t\t\t\t\t\tgroup_id = 0
\t\t\t\t\t\t\t\thitbox_mins = [ ${box.mins.join(', ')} ]
\t\t\t\t\t\t\t\thitbox_maxs = [ ${box.maxs.join(', ')} ]
\t\t\t\t\t\t\t},
\t\t\t\t\t\t]
\t\t\t\t\t},
\t\t\t\t]
\t\t\t},
\t\t]
\t}
}
`;
};

function write(file, text) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
}

async function main(argv) {
  const opt = (name) => { const i = argv.indexOf(name); return i === -1 ? null : argv[i + 1]; };
  const textures = opt('--textures');
  if (!textures) throw new Error('--textures <dir with <style>_top.png and <style>_side.png>');
  const out = path.resolve(opt('--out') || 'out/grid-trees-v2');
  const height = Number(opt('--height') || 24);
  const game = opt('--game') || appGame();
  if (!game) throw new Error('no game folder: pass --game "<...>\\dota 2 beta\\game"');
  const compiler = path.join(game, 'bin', 'win64', 'resourcecompiler.exe');
  if (!fs.existsSync(compiler)) throw new Error(`no resourcecompiler at ${compiler} (Dota 2 Workshop Tools)`);

  const addon = `d2mm_grid2_${process.pid}`;
  const content = path.join(game, '..', 'content', 'dota_addons', addon);
  const compiled = path.join(game, 'dota_addons', addon);
  try {
    for (const style of STYLES) {
      // each style compiles alone, so the tree vmdl names can point at its looks
      fs.rmSync(content, { recursive: true, force: true });
      fs.rmSync(compiled, { recursive: true, force: true });
      const looks = [...new Set([style.radiant, style.dire])];
      const sources = [];
      for (const look of looks) {
        for (const part of ['top', 'side']) {
          const png = path.join(textures, `${look}_${part}.png`);
          if (!fs.existsSync(png)) throw new Error(`missing ${png}`);
          fs.mkdirSync(path.join(content, 'materials', DIR), { recursive: true });
          fs.copyFileSync(png, path.join(content, 'materials', DIR, `${look}_${part}.png`));
          write(path.join(content, 'materials', DIR, `${look}_${part}.vmat`), vmat(look, part));
        }
        write(path.join(content, 'models', DIR, `${look}_block.dmx`), blockDmx(look, height));
      }
      for (const [names, look] of [[DIRE, style.dire], [OTHERS, style.radiant]]) {
        for (const name of names) {
          const f = path.join(content, 'models', 'props_tree', `${name}.vmdl`);
          write(f, vmdl(look, height));
          sources.push(f);
        }
      }
      execFileSync(compiler, ['-nop4', '-f', '-game', path.join(game, 'dota'), '-i', ...sources], { stdio: ['ignore', 'pipe', 'inherit'] });
      const pak = path.join(out, style.zip, 'pak92_dir.vpk');
      fs.rmSync(path.dirname(pak), { recursive: true, force: true });
      const r = mm('vpk-build', pak, compiled);
      const want = DIRE.length + OTHERS.length;
      const got = mm('vpk-entries', pak).filter(([p]) => p.startsWith('models/props_tree/') && p.endsWith('.vmdl_c')).length;
      if (got !== want) throw new Error(`${style.zip}: ${got} of ${want} tree models compiled`);
      const zip = path.join(out, `${style.zip}.zip`);
      fs.rmSync(zip, { force: true });
      // Windows' own bsdtar writes zips; Git's GNU tar on PATH reads C: as a remote host
      const tar = process.platform === 'win32' ? path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
      execFileSync(tar, ['-a','-c', '-f', zip, '-C', path.dirname(pak), 'pak92_dir.vpk']);
      console.log(`${style.zip}: ${r.entries} files, ${r.size} bytes -> ${zip}`);
    }
  } finally {
    fs.rmSync(content, { recursive: true, force: true });
    fs.rmSync(compiled, { recursive: true, force: true });
  }
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  main(process.argv.slice(2)).catch((e) => { console.error(e.message); process.exitCode = 1; });
}
