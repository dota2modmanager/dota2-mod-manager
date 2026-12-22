// What a built Linux or macOS program asks its system for, read out of the program itself.

/**
 * The libraries a 64-bit Linux program names (DT_NEEDED), and for each the versions of its symbols
 * the program will not start without: { 'libc.so.6': ['GLIBC_2.34'], 'libxcb.so.1': [] }.
 */
export function elfNeeds(buf) {
  const bad = (why) => new Error(`not a 64-bit Linux program: ${why}`);
  if (buf.length < 64 || buf.toString('latin1', 0, 4) !== '\x7fELF') throw bad('no ELF header');
  if (buf[4] !== 2 || buf[5] !== 1 || buf.readUInt16LE(18) !== 62) throw bad('built for another processor');
  const u64 = (at) => Number(buf.readBigUInt64LE(at));
  const segments = Array.from({ length: buf.readUInt16LE(56) }, (_, i) => u64(32) + i * buf.readUInt16LE(54))
    .map((at) => ({ type: buf.readUInt32LE(at), offset: u64(at + 8), address: u64(at + 16), size: u64(at + 32) }));
  const offset = (address) => {
    const s = segments.find((x) => x.type === 1 && address >= x.address && address < x.address + x.size);
    if (!s) throw bad('an address outside every segment');
    return address - s.address + s.offset;
  };
  const dynamic = segments.find((s) => s.type === 2);
  if (!dynamic) return {};
  const tags = [];
  for (let at = dynamic.offset; at < dynamic.offset + dynamic.size && u64(at) !== 0; at += 16) tags.push([u64(at), u64(at + 8)]);
  const tag = (n) => tags.find(([k]) => k === n)?.[1];
  if (tag(5) === undefined) throw bad('no table of names');
  const strings = offset(tag(5));
  const text = (n) => buf.toString('latin1', strings + n, buf.indexOf(0, strings + n));
  const needs = {};
  for (const [k, v] of tags) if (k === 1) needs[text(v)] = [];
  const verneed = tag(0x6ffffffe);
  if (verneed === undefined) return needs;
  for (let at = offset(verneed), left = tag(0x6fffffff); left > 0; left--) {
    const versions = needs[text(buf.readUInt32LE(at + 4))] ??= [];
    for (let aux = at + buf.readUInt32LE(at + 8), n = buf.readUInt16LE(at + 2); n > 0; n--) {
      // a weak one is tried for and done without
      if (!(buf.readUInt16LE(aux + 4) & 2)) versions.push(text(buf.readUInt32LE(aux + 8)));
      aux += buf.readUInt32LE(aux + 12);
    }
    at += buf.readUInt32LE(at + 12);
  }
  return needs;
}

const PROCESSORS = { 0x01000007: 'x64', 0x0100000c: 'arm64' };

/** Each program inside a Mac file: its processor, the oldest macOS it starts on, the libraries it names. */
export function machoSlices(buf) {
  const bad = (why) => new Error(`not a 64-bit Mac program: ${why}`);
  if (buf.length < 32) throw bad('too short');
  if (buf.readUInt32BE(0) === 0xcafebabe) {
    return Array.from({ length: buf.readUInt32BE(4) }, (_, i) => 8 + i * 20)
      .flatMap((at) => machoSlices(buf.subarray(buf.readUInt32BE(at + 8), buf.readUInt32BE(at + 8) + buf.readUInt32BE(at + 12))));
  }
  if (buf.readUInt32LE(0) !== 0xfeedfacf) throw bad('no Mach-O header');
  const slice = { arch: PROCESSORS[buf.readUInt32LE(4)] || 'unknown', minimum: null, libraries: [] };
  for (let i = 0, at = 32; i < buf.readUInt32LE(16); i++, at += buf.readUInt32LE(at + 4)) {
    const command = buf.readUInt32LE(at);
    // LC_BUILD_VERSION, or LC_VERSION_MIN_MACOSX of an older linker
    const version = { 0x32: 12, 0x24: 8 }[command];
    if (version) {
      const v = buf.readUInt32LE(at + version);
      slice.minimum = `${v >>> 16}.${(v >>> 8) & 0xff}`;
    }
    // LC_LOAD_DYLIB, and its weak, re-exported and lazy kinds
    if ([0xc, 0x80000018, 0x8000001f, 0x20].includes(command)) {
      const from = at + buf.readUInt32LE(at + 8);
      slice.libraries.push(buf.toString('utf8', from, buf.indexOf(0, from)));
    }
  }
  return [slice];
}

/** 11.0 before 12.3 before 12.10: negative when `a` is the older. */
export function compareNumbers(a, b) {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number));
  for (let i = 0; i < Math.max(x.length, y.length); i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) - (y[i] || 0);
  return 0;
}
