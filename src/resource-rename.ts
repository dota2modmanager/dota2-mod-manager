/* A compiled file with paths it names given new names (main's formats/resource.rs renamed): in its
 * RERL block, ids with them, and in every KV3 block. A block that does not read as KV3 is left as it
 * is, and so is the whole file when it has no blocks to read. Optimization points the Radiant bushes'
 * model at the transparent material this way (src/map-optimize-files.ts). */
import { readKv3, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { references, resourceBlock, resourceBlocks, setReferences, type Block } from './resource.ts';

type Rename = (s: string) => string | undefined;

/** Every string of a KV3 tree `rename` gives a new name, renamed; whether any was. */
function renameStrings(node: Kv3Node, rename: Rename): boolean {
  if (node.kind === 'string') {
    const next = rename(node.value);
    if (next === undefined || next === node.value) return false;
    node.value = next;
    return true;
  }
  let any = false;
  if (node.kind === 'object') for (const n of node.members.values()) any = renameStrings(n, rename) || any;
  if (node.kind === 'array') for (const n of node.items) any = renameStrings(n, rename) || any;
  return any;
}

/** The file with every path `rename` gives a new name renamed, in RERL and in every KV3 block. */
export function renamed(file: Buffer, rename: Rename): Buffer {
  let blocks: Block[];
  try { blocks = resourceBlocks(file); } catch { return file; }
  let out = file;
  try {
    const names = references(out);
    const next = names.map((n) => rename(n) ?? n);
    if (next.some((n, k) => n !== names[k])) out = setReferences(out, next);
  } catch { /* the references as they were */ }
  const seen = new Map<string, number>();
  for (const b of blocks) {
    const nth = seen.get(b.name) ?? 0;
    seen.set(b.name, nth + 1);
    if (b.name === 'RERL') continue;
    try {
      const block = resourceBlock(out, b.name, nth);
      const kv = readKv3(block.data);
      if (!renameStrings(kv.root, rename)) continue;
      out = block.replace(writeKv3(kv));
    } catch { /* not KV3, or not written back: left as it was */ }
  }
  return out;
}
