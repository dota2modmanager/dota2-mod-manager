// A .deb without dpkg-deb: an ar archive of two gzipped tars. Written here so that the package comes
// out the same on every machine and its test runs on Windows too.
import zlib from 'node:zlib';

const BLOCK = 512;

function tarHeader({ name, mode, size, type, mtime }) {
  if (Buffer.byteLength(name) > 100) throw new Error(`a name too long for a plain tar: ${name}`);
  const h = Buffer.alloc(BLOCK);
  const octal = (value, at, length) => h.write(value.toString(8).padStart(length - 1, '0'), at, 'latin1');
  h.write(name, 0, 'utf8');
  octal(mode, 100, 8);
  octal(0, 108, 8); // root, whoever packs it
  octal(0, 116, 8);
  octal(size, 124, 12);
  octal(mtime, 136, 12);
  h.write('        ', 148, 'latin1'); // the checksum counts itself as spaces
  h.write(type, 156, 'latin1');
  h.write('ustar\u000000', 257, 'latin1');
  h.write('root', 265, 'latin1');
  h.write('root', 297, 'latin1');
  const sum = h.reduce((a, b) => a + b, 0);
  h.write(`${sum.toString(8).padStart(6, '0')}\0 `, 148, 'latin1');
  return h;
}

/** Every folder above these paths, the outer ones first. */
export function foldersOf(paths) {
  const found = new Set();
  for (const p of paths) {
    const parts = p.split('/').filter(Boolean);
    for (let i = 1; i < parts.length; i++) found.add(`/${parts.slice(0, i).join('/')}`);
  }
  return [...found].sort();
}

/** A tar of `files` ({ path, mode, bytes }, the paths from /), with the folders they lie in. */
export function tar(files, mtime) {
  const out = [tarHeader({ name: './', mode: 0o755, size: 0, type: '5', mtime })];
  for (const dir of foldersOf(files.map((f) => f.path))) out.push(tarHeader({ name: `.${dir}/`, mode: 0o755, size: 0, type: '5', mtime }));
  for (const { path, mode, bytes } of files) {
    out.push(tarHeader({ name: `.${path}`, mode, size: bytes.length, type: '0', mtime }), bytes, Buffer.alloc((BLOCK - (bytes.length % BLOCK)) % BLOCK));
  }
  out.push(Buffer.alloc(BLOCK * 2));
  return Buffer.concat(out);
}

/** An ar archive of `members` ({ name, bytes }), in the plain form dpkg reads. */
export function ar(members, mtime) {
  const out = [Buffer.from('!<arch>\n', 'latin1')];
  for (const { name, bytes } of members) {
    const head = [name.padEnd(16), String(mtime).padEnd(12), '0'.padEnd(6), '0'.padEnd(6), '100644'.padEnd(8), String(bytes.length).padEnd(10), '`\n'].join('');
    if (head.length !== 60) throw new Error(`a name too long for ar: ${name}`);
    out.push(Buffer.from(head, 'latin1'), bytes);
    if (bytes.length % 2) out.push(Buffer.from('\n', 'latin1'));
  }
  return Buffer.concat(out);
}

/** A .deb: dpkg wants these three members in this order. */
export function deb({ control, data, mtime }) {
  const packed = (files) => zlib.gzipSync(tar(files, mtime), { level: 9 });
  return ar([
    { name: 'debian-binary', bytes: Buffer.from('2.0\n', 'latin1') },
    { name: 'control.tar.gz', bytes: packed(control) },
    { name: 'data.tar.gz', bytes: packed(data) },
  ], mtime);
}
