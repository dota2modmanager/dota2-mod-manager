/**
 * What a compiled model draws, by material, and the model without some of it.
 *
 * A model keeps its meshes inside itself, each named by `CTRL.embedded_meshes` with the block its
 * scene objects are in. A scene object is drawn in draw calls, one per material, so an item sewn
 * into a hero's body (src/model-merge.ts) is the draw calls with that item's materials. Cutting
 * those calls out, with the culling row each has when the object keeps one per call, takes the
 * item off and leaves the rest drawn as it was. From main's `crates/mm-core/src/models/model_parts.rs`.
 */
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, resourceBlocks } from './resource.ts';

const member = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const items = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : []);

function index(kv: Kv3Block, n: Kv3Node | undefined): number | null {
  if (n?.kind !== 'number') return null;
  const v = numberOf(kv, n);
  return v >= 0 && Number.isInteger(v) ? v : null;
}

/** The blocks that hold the model's meshes, as (name, which of that name); a model with no CTRL is its DATA. */
function meshBlocks(file: Buffer): [string, number][] {
  const blocks = resourceBlocks(file);
  const nthOf = (at: number) => blocks.slice(0, at).filter((b) => b.name === blocks[at].name).length;
  let ctrl: Kv3Block;
  try { ctrl = readKv3(resourceBlock(file, 'CTRL').data); } catch { return [['DATA', 0]]; }
  const out: [string, number][] = [];
  for (const m of items(member(ctrl.root, 'embedded_meshes'))) {
    const at = index(ctrl, member(m, 'm_nDataBlock') ?? member(m, 'data_block'));
    if (at === null || at >= blocks.length) continue;
    const pair: [string, number] = [blocks[at].name, nthOf(at)];
    if (!out.some(([n, k]) => n === pair[0] && k === pair[1])) out.push(pair);
  }
  return out;
}

const materialOf = (call: Kv3Node) => {
  const m = member(call, 'm_material');
  return m?.kind === 'string' ? m.value.replace(/\\/g, '/').toLowerCase() : '';
};

function* drawCalls(kv: Kv3Block): Generator<Kv3Node> {
  for (const o of items(member(kv.root, 'm_sceneObjects'))) yield* items(member(o, 'm_drawCalls'));
}

/** Every material the model's draw calls use, lowercased, each once, in the order drawn. */
export function materialsDrawn(file: Buffer): string[] {
  const out: string[] = [];
  for (const [name, nth] of meshBlocks(file)) {
    let kv: Kv3Block;
    try { kv = readKv3(resourceBlock(file, name, nth).data); } catch { continue; }
    for (const call of drawCalls(kv)) {
      const m = materialOf(call);
      if (m && !out.includes(m)) out.push(m);
    }
  }
  return out;
}

/** A scene object without the draw calls of these materials; whether it lost any. */
function cutObject(object: Kv3Node, cut: Set<string>): boolean {
  const calls = member(object, 'm_drawCalls');
  if (calls?.kind !== 'array') return false;
  const keep = calls.items.map((c) => !cut.has(materialOf(c)));
  if (keep.every(Boolean)) return false;
  const before = calls.items.length;
  calls.items = calls.items.filter((_, i) => keep[i]);
  const cull = member(object, 'm_drawCullData');
  if (cull?.kind === 'array' && cull.items.length === before) cull.items = cull.items.filter((_, i) => keep[i]);
  return true;
}

/** The model without the draw calls of these materials (lowercased), or null when it draws none of them. */
export function withoutMaterials(file: Buffer, cut: Set<string>): Buffer | null {
  let out = file;
  let did = false;
  for (const [name, nth] of meshBlocks(file)) {
    let block: ReturnType<typeof resourceBlock>;
    let kv: Kv3Block;
    try { block = resourceBlock(out, name, nth); kv = readKv3(block.data); } catch { continue; }
    let changed = false;
    for (const o of items(member(kv.root, 'm_sceneObjects'))) changed = cutObject(o, cut) || changed;
    if (changed) { out = block.replace(writeKv3(kv)); did = true; }
  }
  return did ? out : null;
}
