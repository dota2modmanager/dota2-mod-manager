// Turns a crash report's stack (crates/mm-core/src/app/crash_log.rs: "module.exe+0x1a2b ..." as
// kept in the `frames` field of crashes.json / CRASH.json) back into function names and lines,
// using the PDB the release build leaves in CI (artifact symbols-windows-<tag> in release.yml).
//
//   node tools/dev/symbolize-crash.mjs <pdb> "<frames string>"
//   node tools/dev/symbolize-crash.mjs <pdb> <path/to/CRASH.json>
//   ... | node tools/dev/symbolize-crash.mjs <pdb>          (frames on stdin)
//
// Only frames of an .exe are named: in the app's process the only exe is the app itself, and its
// offsets are relative to its module base, which is what the PDB answers (--relative-address).
// DLL frames (ntdll, WebView2...) print as they are. The exe's name carries spaces ("Dota 2 Mod
// Manager.exe"), so a frame is read as the words up to one ending in ".exe+0x..." / ".dll+0x...".
// Needs llvm-symbolizer on PATH (ships with llvm-mingw). No dependencies.
//
// llvm-symbolizer cannot open a bare PDB as --obj ("not a valid object file"), but --pdb=<file>
// overrides whatever module --obj names. So the tool writes a few hundred bytes of empty PE as
// the module and hands it the PDB; no exe from the release is needed.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const USAGE =
  'usage: node tools/dev/symbolize-crash.mjs <pdb> "<frames string>" | <CRASH.json> | (frames on stdin)';

const [pdb, input] = process.argv.slice(2);
if (!pdb) {
  console.error(USAGE);
  process.exit(1);
}
if (!fs.existsSync(pdb)) {
  console.error(`no such file: ${pdb}`);
  process.exit(1);
}

let raw = input;
if (raw === undefined) {
  raw = fs.readFileSync(0, "utf8");
} else if (/\.json$/i.test(raw) && fs.existsSync(raw)) {
  // A CRASH.json: an array of crash entries (or one entry), each with its own frames.
  const doc = JSON.parse(fs.readFileSync(raw, "utf8"));
  const entries = Array.isArray(doc) ? doc : [doc];
  for (const e of entries) {
    console.log(`# ${e.at ?? "?"} (${e.version ?? "?"}, ${e.thread ?? "?"})`);
    if (typeof e.frames === "string" && e.frames.trim()) symbolize(e.frames);
    else console.log("# no frames");
  }
  process.exit(0);
}
if (!raw || !raw.trim()) {
  console.error(USAGE);
  process.exit(1);
}
symbolize(raw);

// "Dota 2 Mod Manager.exe+0x1a2b ntdll.dll+0x20" -> [{ module, rva }]
function parseFrames(text) {
  const frames = [];
  let words = [];
  for (const tok of text.trim().split(/\s+/)) {
    const m = /^(.*)\.(exe|dll)\+(0x[0-9a-fA-F]+)$/i.exec(tok);
    if (m) {
      const module = [...words, tok.slice(0, tok.length - m[3].length - 1)].join(" ");
      frames.push({ module, rva: m[3], exe: m[2].toLowerCase() === "exe" });
      words = [];
    } else if (/^\?\+0x[0-9a-fA-F]+$/i.test(tok)) {
      frames.push({ module: "?", rva: tok.slice(2), exe: false });
    } else {
      words.push(tok);
    }
  }
  return frames;
}

function symbolize(text) {
  const frames = parseFrames(text);
  const app = frames.filter((f) => f.exe);
  const named = new Map();
  if (app.length) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "mm-symbolize-"));
    try {
      const stub = path.join(dir, "stub.exe");
      fs.writeFileSync(stub, emptyPe());
      const r = spawnSync(
        "llvm-symbolizer",
        [`--obj=${stub}`, `--pdb=${pdb}`, "--relative-address", ...app.map((f) => f.rva)],
        { encoding: "utf8" },
      );
      if (r.error || r.status !== 0) {
        console.error(`llvm-symbolizer failed: ${r.error?.message ?? r.stderr?.trim() ?? `exit ${r.status}`}`);
        console.error("it ships with llvm-mingw; put its bin folder on PATH");
        process.exit(1);
      }
      // Default style: a function line, a file:line:col line, a blank line, per address.
      const blocks = r.stdout.split(/\r?\n\r?\n/).filter((b) => b.trim());
      app.forEach((f, i) => {
        const [fn, loc] = (blocks[i] ?? "").split(/\r?\n/);
        named.set(f, { fn: fn || "??", loc: (loc || "??:0").replace(/:\d+$/, "") });
      });
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
  for (const f of frames) {
    const hit = named.get(f);
    if (hit) console.log(`${f.module}+${f.rva}  ${hit.fn}  ${hit.loc}`);
    else console.log(`${f.module}+${f.rva}`);
  }
}

// A PE32+ with no sections and no code: a valid COFF object for --obj, nothing more.
function emptyPe() {
  const b = Buffer.alloc(0x200);
  b.write("MZ", 0);
  b.writeUInt32LE(0x40, 0x3c); // e_lfanew
  b.write("PE\0\0", 0x40);
  b.writeUInt16LE(0x8664, 0x44); // machine: amd64
  b.writeUInt16LE(0, 0x46); // number of sections
  b.writeUInt16LE(0xf0, 0x54); // size of optional header
  b.writeUInt16LE(0x22, 0x56); // characteristics: executable, large address aware
  b.writeUInt16LE(0x20b, 0x58); // optional header magic: PE32+
  b.writeUInt32LE(0x1000, 0x78); // section alignment
  b.writeUInt32LE(0x200, 0x7c); // file alignment
  b.writeUInt32LE(0x1000, 0x90); // size of image
  b.writeUInt32LE(0x200, 0x94); // size of headers
  b.writeUInt16LE(3, 0x9c); // subsystem: console
  b.writeUInt32LE(16, 0xc4); // number of data directories
  return b;
}
