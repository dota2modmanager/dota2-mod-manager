/* Finds the built mm-ci (gpui/crates/mm-ci) for the tests that ask it something. */
const fs = require('fs');
const path = require('path');

const EXE = process.platform === 'win32' ? 'mm-ci.exe' : 'mm-ci';
const BUILD_HINT = 'build it with: cargo build --release -p mm-ci --manifest-path gpui/Cargo.toml';

/** Where the program is, or null. MM_CI names it outright and nothing else is tried then. */
function findMmCi(env = process.env) {
  const places = env.MM_CI ? [env.MM_CI] : [
    path.join(__dirname, '..', '..', 'gpui', 'target', 'release', EXE),
    ...(env.CARGO_TARGET_DIR ? [path.resolve(env.CARGO_TARGET_DIR, 'release', EXE)] : []),
  ];
  return places.find((p) => fs.existsSync(p)) || null;
}

function mmCiPath() {
  const found = findMmCi();
  if (!found) throw new Error(`mm-ci is not built; ${BUILD_HINT}`);
  return found;
}

if (require.main === module) {
  const { spawnSync } = require('node:child_process');
  const r = spawnSync(mmCiPath(), process.argv.slice(2), { stdio: 'inherit' });
  if (r.error) throw r.error;
  process.exit(r.status ?? 1);
}

module.exports = { findMmCi, mmCiPath, BUILD_HINT };
