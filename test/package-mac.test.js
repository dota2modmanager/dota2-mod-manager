// What the macOS image is made with (gpui/tools/package-mac.mjs): what goes into Info.plist, and the
// programs that are refused before an image is made around them.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const ROOT = path.join(__dirname, '..');
const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
const template = fs.readFileSync(path.join(ROOT, 'gpui', 'tools', 'macos', 'Info.plist'), 'utf8');
const load = () => import('../gpui/tools/package-mac.mjs');
const ARM = 0x0100000c;
const INTEL = 0x01000007;

/** The least of a Mac program: the macOS it was built for and the libraries it names. */
function program({ cpu = ARM, minimum = [11, 0], libraries = [] }) {
  const version = Buffer.alloc(24);
  version.writeUInt32LE(0x32, 0);
  version.writeUInt32LE(24, 4);
  version.writeUInt32LE(1, 8);
  version.writeUInt32LE((minimum[0] << 16) | (minimum[1] << 8), 12);
  const loads = libraries.map((name) => {
    const b = Buffer.alloc(24 + Math.ceil((name.length + 1) / 8) * 8);
    b.writeUInt32LE(0xc, 0);
    b.writeUInt32LE(b.length, 4);
    b.writeUInt32LE(24, 8);
    b.write(name, 24, 'latin1');
    return b;
  });
  const head = Buffer.alloc(32);
  head.writeUInt32LE(0xfeedfacf, 0);
  head.writeUInt32LE(cpu, 4);
  head.writeUInt32LE(1 + loads.length, 16);
  return Buffer.concat([head, version, ...loads]);
}

/** Several of them in one file, as MoltenVK comes. */
function universal(slices) {
  const head = Buffer.alloc(8 + slices.length * 20);
  head.writeUInt32BE(0xcafebabe, 0);
  head.writeUInt32BE(slices.length, 4);
  let at = head.length;
  slices.forEach((s, i) => {
    head.writeUInt32BE(at, 8 + i * 20 + 8);
    head.writeUInt32BE(s.length, 8 + i * 20 + 12);
    at += s.length;
  });
  return Buffer.concat([head, ...slices]);
}

test("the bundle is the Electron build's app, with this version", async () => {
  const { fillPlist, minimumSystem } = await load();
  const plist = fillPlist(template, '6.0.0-beta.1');
  const value = (key) => new RegExp(`<key>${key}</key>\\s*<string>([^<]*)</string>`).exec(plist)?.[1];
  assert.equal(value('CFBundleIdentifier'), pkg.build.appId);
  assert.equal(value('CFBundleName'), pkg.build.productName);
  // release.yml and e2e start the program by this name
  assert.equal(value('CFBundleExecutable'), pkg.build.productName);
  assert.equal(value('CFBundleShortVersionString'), '6.0.0-beta.1');
  assert.equal(value('CFBundleVersion'), '6.0.0');
  assert.equal(value('LSApplicationCategoryType'), pkg.build.mac.category);
  assert.equal(minimumSystem(plist), '11.0');
  assert.match(plist, new RegExp(`<key>CFBundleURLSchemes</key>\\s*<array><string>${pkg.build.protocols[0].schemes[0]}</string>`));
  assert.match(plist, new RegExp(`<key>CFBundleTypeExtensions</key>\\s*<array><string>${pkg.build.fileAssociations[0].ext}</string>`));
  assert.ok(!plist.includes('@'), 'nothing left to fill in');
});

test('a program for another processor or a newer macOS is refused', async () => {
  const { checkMac } = await load();
  assert.equal(checkMac('app', program({ libraries: ['/usr/lib/libSystem.B.dylib', '/System/Library/Frameworks/Metal.framework/Metal'] }), 'arm64', '11.0'), 1);
  assert.throws(() => checkMac('app', program({ cpu: INTEL }), 'arm64', '11.0'), /app is for x64, not arm64/);
  assert.throws(() => checkMac('app', program({ minimum: [12, 3] }), 'arm64', '11.0'), /macOS 12\.3 and newer/);
  assert.throws(() => checkMac('app', Buffer.alloc(64), 'arm64', '11.0'), /not a 64-bit Mac program/);
});

test("a library only the runner has is named", async () => {
  const { checkMac } = await load();
  assert.throws(() => checkMac('app', program({ libraries: ['/opt/homebrew/lib/libssl.3.dylib'] }), 'arm64', '11.0'), /needs \/opt\/homebrew\/lib\/libssl\.3\.dylib/);
});

test('MoltenVK holds both processors, and the one asked for is the one checked', async () => {
  const { checkMac } = await load();
  const both = universal([program({ cpu: INTEL, minimum: [10, 15] }), program({ cpu: ARM, minimum: [12, 0] })]);
  assert.equal(checkMac('libMoltenVK.dylib', both, 'x64', '11.0'), 2);
  assert.throws(() => checkMac('libMoltenVK.dylib', both, 'arm64', '11.0'), /macOS 12\.0/);
});

test("MoltenVK's own licence is found, not somebody else's", async (t) => {
  const { moltenvkLicence } = await load();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mvk-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const lib = path.join(dir, 'MoltenVK', 'dylib', 'macOS', 'libMoltenVK.dylib');
  fs.mkdirSync(path.dirname(lib), { recursive: true });
  fs.writeFileSync(path.join(dir, 'MoltenVK', 'LICENSE'), 'GNU GENERAL PUBLIC LICENSE');
  assert.throws(() => moltenvkLicence(lib), /no LICENSE of MoltenVK/);
  fs.writeFileSync(path.join(dir, 'LICENSE'), 'Apache License\nVersion 2.0');
  assert.equal(moltenvkLicence(lib), path.join(dir, 'LICENSE'));
});

test('the image keeps the name the site and the release link to', async () => {
  const { dmgName } = await load();
  for (const arch of ['arm64', 'x64']) assert.equal(dmgName(arch), pkg.build.dmg.artifactName.replace('${arch}', arch).replace('${ext}', 'dmg'));
});
