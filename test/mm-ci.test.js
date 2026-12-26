/* mm-ci, which answers for the app whatever the tools under tools/ still ask over JSON:
 * currently the pinned toolchain list (tools/r2-toolchain.mjs) and the sandbox commands.
 * Fingerprinting, hero names and remote config checks live in Rust tests in gpui/crates/mm-ci. */
const test = require('node:test');
const assert = require('node:assert/strict');

const { findMmCi, mmCi, BUILD_HINT } = require('../tools/lib/mm-ci.mjs');

const skip = findMmCi() ? false : `mm-ci is not built, ${BUILD_HINT}`;

test('CI built it, so nothing below is skipped there', { skip: !process.env.CI }, () => assert.ok(findMmCi(), BUILD_HINT));

test('every pinned toolchain is a fixed file with its hash and size', { skip }, () => {
  const pins = mmCi(['toolchain-pins']);
  assert.ok(pins.some((p) => p.name === 'vrf' && p.build === 'win32-x64'));
  for (const { name, build, pin, fallback } of pins) {
    const what = `${name} for ${build}`;
    assert.match(pin.sha256, /^[0-9a-f]{64}$/, what);
    assert.ok(Number.isInteger(pin.bytes) && pin.bytes > 0, what);
    assert.match(pin.url, /^https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/download\//, what);
    assert.ok(pin.url.includes(`/${pin.version}/`) && fallback.startsWith(`${name}-${pin.version}`), what);
  }
});
