/**
 * Two models as one file: the mesh of a second model carried inside the first.
 *
 * An item can wear a second model (`additional_wearable`): Death Prophet's skirts bring their
 * spirits, Phoenix's wings their fire. The game makes that second wearable from its table, and a
 * pick that goes as files has only its slot's one stock path to sit under. A compiled model keeps
 * its meshes inside itself, each mesh a pair of blocks that `CTRL.embedded_meshes` names, so the
 * second model's blocks can come along:
 *  - its blocks are added to the file and named in CTRL, under the next mesh index;
 *  - DATA gets a line for the mesh in its group and LOD masks, the same as the first mesh's;
 *  - a bone the first model lacks joins its skeleton, under the parent it had. A vertex names its
 *    bones through `m_remappingTable`, so the mesh keeps its own numbering and only its table is
 *    rewritten to the joined skeleton;
 *  - its materials join the resources the file names, and every material set, which keep the same
 *    length and order (src/model-skin.ts).
 *
 * A wearable follows the hero by bone name, so what is merged follows as it did by itself. Its own
 * clips stay behind. Rows of both mesh layouts go together (a hero's body names its fields `m_n...`
 * and keeps its buffers in MVTX/MIDX blocks, most items the older way), every block a row names
 * comes along, and a morph is fitted to the first model's face controllers, as Effect Studio
 * merges models (patcher/ModelMerge.cs; main's #872). That is what lets a pick with no stock path
 * go into its hero's body (src/item-files.ts).
 */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { array, detached, items, member, nameOf, numberLike, val as int } from './kv3-nodes.ts';
import { fittedMorph } from './model-morph.ts';
import { writeKv3 } from './kv3-write.ts';
import { references, resourceBlock, resourceBlocks, withReferences } from './resource.ts';

const align16 = (n: number) => Math.ceil(n / 16) * 16;

/** The file with these blocks after its own, each on a 16-byte line, as the compiler lays them. */
export function withBlocks(file: Buffer, blocks: { name: string; data: Buffer }[]): Buffer {
  const table = 8 + file.readUInt32LE(8);
  const count = file.readUInt32LE(12);
  const end = table + count * 12;
  const shift = align16(blocks.length * 12);
  const parts: Buffer[] = [];
  let at = align16(file.length + shift);
  const entries = Buffer.alloc(shift);
  const tail: Buffer[] = [Buffer.alloc(at - (file.length + shift))];
  blocks.forEach((b, i) => {
    const e = i * 12;
    entries.write(b.name, e, 'ascii');
    entries.writeUInt32LE(at - (end + e + 4), e + 4);
    entries.writeUInt32LE(b.data.length, e + 8);
    const room = i === blocks.length - 1 ? b.data.length : align16(b.data.length);
    tail.push(b.data, Buffer.alloc(room - b.data.length));
    at += room;
  });
  parts.push(file.subarray(0, end), entries, file.subarray(end), ...tail);
  const out = Buffer.concat(parts);
  for (let k = 0; k < count; k++) out.writeUInt32LE(out.readUInt32LE(table + k * 12 + 4) + shift, table + k * 12 + 4);
  out.writeUInt32LE(count + blocks.length, 12);
  out.writeUInt32LE(out.length, 0);
  return out;
}

/** The skeleton's arrays joined: bones of `from` that `to` lacks go on the end. A bone's new number, by its number in `from`. */
function joinSkeleton(to: Kv3Block, from: Kv3Block): number[] | null {
  const a = member(to.root, 'm_modelSkeleton');
  const b = member(from.root, 'm_modelSkeleton');
  const names = array(member(a, 'm_boneName'));
  const added = items(member(b, 'm_boneName'));
  const parents = array(member(a, 'm_nParent'));
  const first = parents?.items[0];
  if (a?.kind !== 'object' || !names || !parents || first?.kind !== 'number') return null;
  const known = new Map(names.items.map((n, i) => [n.kind === 'string' ? n.value.toLowerCase() : '', i]));
  const out: number[] = [];
  for (const [i, n] of added.entries()) {
    const key = n.kind === 'string' ? n.value.toLowerCase() : '';
    const had = known.get(key);
    if (had !== undefined) { out.push(had); continue; }
    const at = names.items.length;
    for (const [field, list] of a.members) {
      if (list.kind !== 'array') continue;
      // scale and radius are optional in a compiled skeleton: none means 1 and 0
      const optional = field === 'm_boneScaleParent' || field === 'm_boneSphere';
      if (optional && !list.items.length) continue;
      const own = items(member(b, field))[i];
      if (!own) {
        const like = list.items[0];
        if (!optional || like?.kind !== 'number') return null;
        list.items.push(numberLike(like, field === 'm_boneScaleParent' ? 1 : 0));
        continue;
      }
      const parent = int(from, own);
      list.items.push(field === 'm_nParent' ? numberLike(first, parent < 0 || !Number.isInteger(parent) ? -1 : out[parent] ?? -1) : detached(from, own));
    }
    known.set(key, at);
    out.push(at);
  }
  return out;
}

/** The hints of how much a model takes in memory, grown by the other's. */
function grow(to: Kv3Block, from: Kv3Block): void {
  if (to.root.kind !== 'object') return;
  for (const key of ['pool_size_hint_mesh', 'pool_size_hint']) {
    const held = to.root.members.get(key);
    if (held?.kind === 'number') to.root.members.set(key, numberLike(held, int(to, held) + int(from, member(from.root, key))));
  }
}

/** A mesh row's field by the name the newer layout gives it (`m_nMeshIndex`, a hero's body) or the
 *  older one (`mesh_index`, most items): one file can hold rows of both once a mesh joins it. */
const field = (row: Kv3Node | undefined, modern: string, legacy: string) => member(row, modern) ?? member(row, legacy);

/** The keys of a mesh row, at any depth, that hold a block's number: the newer layout lists its
 *  vertex and index buffers (MVTX, MIDX) under `m_nBlockIndex`, the older one a VBIB. */
const BLOCK_FIELDS = new Set(['m_nDataBlock', 'm_nMorphBlock', 'm_nVBIBBlock', 'm_nToolsVBBlock', 'm_nBlockIndex', 'tools_vb_block', 'data_block', 'vbib_block', 'morph_block']);

/** Each block number a (detached) row names, renumbered by `carry`; a number below 0 names no block. */
function carryBlocks(kv: Kv3Block, n: Kv3Node, carry: (i: number) => number): void {
  if (n.kind === 'object') {
    for (const [k, v] of n.members) {
      if (BLOCK_FIELDS.has(k) && v.kind === 'number') {
        const old = int(kv, v);
        if (old >= 0) n.members.set(k, numberLike(v, carry(old)));
      } else carryBlocks(kv, v, carry);
    }
  } else if (n.kind === 'array') for (const x of n.items) carryBlocks(kv, x, carry);
}

/**
 * The first model with the second's meshes in it, or null where the two cannot go together.
 * @param first   the model that takes it in: a wearable, or a hero's body
 * @param second  the model it brings along
 */
export function mergedModel(first: Buffer, second: Buffer): Buffer | null {
  const ctrlA = readKv3(resourceBlock(first, 'CTRL').data);
  const ctrlB = readKv3(resourceBlock(second, 'CTRL').data);
  const dataA = readKv3(resourceBlock(first, 'DATA').data);
  const dataB = readKv3(resourceBlock(second, 'DATA').data);
  const meshesA = array(member(ctrlA.root, 'embedded_meshes'));
  const meshesB = items(member(ctrlB.root, 'embedded_meshes'));
  const sample = meshesA?.items[0];
  const like = field(sample, 'm_nMeshIndex', 'mesh_index');
  if (!meshesA || like?.kind !== 'number' || !meshesB.length || !meshesB.every((m) => field(m, 'm_nMeshIndex', 'mesh_index'))) return null;
  let index = Math.max(...meshesA.items.map((m) => int(ctrlA, field(m, 'm_nMeshIndex', 'mesh_index')))) + 1;

  const groups = array(member(dataA.root, 'm_refMeshGroupMasks'));
  const lods = array(member(dataA.root, 'm_refLODGroupMasks'));
  const table = array(member(dataA.root, 'm_remappingTable'));
  const starts = array(member(dataA.root, 'm_remappingTableStarts'));
  const group0 = groups?.items[0];
  const lod0 = lods?.items[0];
  const row = table?.items[0];
  const startAt = starts?.items[0];
  if (!groups || !lods || !table || !starts || !group0 || lod0?.kind !== 'number' || row?.kind !== 'number' || startAt?.kind !== 'number') return null;

  const blocksA = resourceBlocks(first).length;
  const blocksB = resourceBlocks(second);
  // the second's morph, fitted to the first's face controllers where their lists differ: a hat
  // with a beard (Brewmaster's) moves its beard with the face it sits on
  const morphsB = new Map<number, Buffer>();
  let hostMorph: Buffer | null = null;
  let morphA: Kv3Block | null = resourceBlocks(first).some((b) => b.name === 'MRPH') ? readKv3(resourceBlock(first, 'MRPH').data) : null;
  for (const m of meshesB) {
    const at = int(ctrlB, field(m, 'm_nMorphBlock', 'morph_block'));
    if (at < 0 || !Number.isInteger(at) || morphsB.has(at)) continue;
    const b = blocksB[at];
    if (b?.name !== 'MRPH') return null;
    const morph = readKv3(second.subarray(b.at, b.at + b.size));
    const own = items(member(morph.root, 'm_FlexControllers')).map((c) => nameOf(c, 'm_szName'));
    // the first has no face of its own: the second's list is the one its rules read
    if (!morphA) { morphA = morph; continue; }
    const theirs = items(member(morphA.root, 'm_FlexControllers')).map((c) => nameOf(c, 'm_szName'));
    if (theirs.length >= own.length && own.every((n, i) => theirs[i] === n)) continue;
    const before = theirs.length;
    if (!fittedMorph(morphA, morph)) return null;
    morphsB.set(at, writeKv3(morph));
    if (items(member(morphA.root, 'm_FlexControllers')).length !== before) hostMorph = writeKv3(morphA);
  }

  const bones = joinSkeleton(dataA, dataB);
  if (!bones) return null;

  const moved: { name: string; data: Buffer }[] = [];
  const carried = new Map<number, number>();
  const carry = (i: number) => {
    if (i < 0 || !Number.isInteger(i)) return -1;
    const had = carried.get(i);
    if (had !== undefined) return had;
    const b = blocksB[i];
    if (!b) return -1;
    moved.push({ name: b.name, data: morphsB.get(i) ?? second.subarray(b.at, b.at + b.size) });
    const n = blocksA + moved.length - 1;
    carried.set(i, n);
    return n;
  };
  const oldTable = items(member(dataB.root, 'm_remappingTable'));
  const oldStarts = items(member(dataB.root, 'm_remappingTableStarts'));
  const oldLods = items(member(dataB.root, 'm_refLODGroupMasks'));
  const at = (list: Kv3Node[], k: number) => (k >= 0 && Number.isInteger(k) ? list[k] : undefined);
  let made = 0;
  for (const m of meshesB) {
    const own = int(ctrlB, field(m, 'm_nMeshIndex', 'mesh_index'));
    // an older model keeps a stale tail of its palette between two meshes' starts: only as many as
    // its mesh's own skeleton has are the mesh's (Effect Studio, RemapMeshBones)
    const dataAt = int(ctrlB, field(m, 'm_nDataBlock', 'data_block'));
    const db = dataAt >= 0 && Number.isInteger(dataAt) ? blocksB[dataAt] : undefined;
    let palette: number | null = null;
    if (db) { try { palette = items(member(member(readKv3(second.subarray(db.at, db.at + db.size)).root, 'm_skeleton'), 'm_bones')).length || null; } catch { palette = null; } }
    const row2 = detached(ctrlB, m);
    carryBlocks(ctrlB, row2, carry);
    if (row2.kind !== 'object') return null;
    row2.members.set(row2.members.has('m_nMeshIndex') ? 'm_nMeshIndex' : 'mesh_index', numberLike(like, index));
    meshesA.items.push(row2);
    groups.items.push(group0);
    // its own level of detail: a second model's lower one drawn beside its first doubled it
    const lod = at(oldLods, own);
    lods.items.push(lod ? numberLike(lod0, int(dataB, lod)) : lod0);
    starts.items.push(numberLike(startAt, table.items.length));
    const from = int(dataB, at(oldStarts, own));
    let to = own + 1 < oldStarts.length ? int(dataB, at(oldStarts, own + 1)) : oldTable.length;
    if (palette) to = Math.min(to, from + palette);
    for (const n of oldTable.slice(Math.trunc(from), Math.max(Math.trunc(from), Math.trunc(to)))) {
      const k = int(dataB, n);
      table.items.push(numberLike(row, (Number.isInteger(k) && k >= 0 ? bones[k] : undefined) ?? 0));
    }
    index += 1;
    made += 1;
  }
  // an older model names an empty external mesh per embedded one: the new ones get theirs
  const refMeshes = array(member(dataA.root, 'm_refMeshes'));
  if (refMeshes?.items[0]) for (let i = 0; i < made; i++) refMeshes.items.push(refMeshes.items[0]);
  grow(ctrlA, ctrlB);

  const materials = references(second).filter((p) => /\.vmat$/i.test(p));
  for (const set of items(member(dataA.root, 'm_materialGroups'))) {
    const list = array(member(set, 'm_materials'));
    const one = list?.items[0];
    if (list && one?.kind === 'string') for (const p of materials) list.items.push({ ...one, value: p });
  }

  let out = withBlocks(first, moved);
  out = resourceBlock(out, 'CTRL').replace(writeKv3(ctrlA));
  out = resourceBlock(out, 'DATA').replace(writeKv3(dataA));
  if (hostMorph) out = resourceBlock(out, 'MRPH').replace(hostMorph);
  return withReferences(out, materials);
}
