// What tools/r2-release.mjs decides about each release asset, apart from the network it runs against.
// The preview-mirror decisions moved to gpui/crates/mm-ci/src/r2/plan.rs with `mm-ci r2-sync`.

/* ---------- the release mirror ---------- */

/** What an updater reads, and the binaries those files point at. */
const BINARIES = [
  ['Dota-2-Mod-Manager-Setup.exe', 'application/octet-stream'],
  ['Dota-2-Mod-Manager-Portable.exe', 'application/octet-stream'],
  ['Dota-2-Mod-Manager.AppImage', 'application/octet-stream'],
];

/**
 * The Linux system packages, under the names the Rust build's packages had (tools/tauri-release.mjs
 * DEB, RPM). A release made before them has none, so the mirror copies them when the release
 * carries them and does not stop when it does not.
 */
const PACKAGES = [
  ['Dota-2-Mod-Manager-amd64.deb', 'application/vnd.debian.binary-package'],
  ['Dota-2-Mod-Manager-x86_64.rpm', 'application/x-rpm'],
];

const UPDATES = 'updates/';
/** Where the bucket's updates/ is served from: the Rust copies' feeds name their files by full address. */
const MIRROR = 'https://cdn.dota2modmanager.com/updates/';
/** A beta's binaries, so they can sit beside a release's without replacing them. */
const BETA_MARK = '-beta';
const betaName = (name) => name.replace(/(\.[^.]+)$/, `${BETA_MARK}$1`);

/**
 * Where a release goes on the mirror and which files go with it.
 *
 * Everything lives in one folder. The manifests have names of their own - latest.yml for the
 * release channel, beta.yml for the testers - but the binaries they point at do not, so a beta
 * uploaded under the ordinary names would replace the installer latest.yml describes and every
 * copy that cannot reach GitHub would fail its checksum. A beta's binaries therefore carry -beta
 * in the name, and its manifests are rewritten to ask for them.
 *
 * The bucket is the reason it is done this way rather than with a folder of its own: it holds the
 * mod mirror as well and was at 8.77 GB of the free 10 GB in September 2026. A second copy of
 * every release would have been another 320 MB for ever, for a beta that is out a few days.
 *
 * A release also writes beta.yml and beta-linux.yml, pointing at its own files, so a tester whose
 * GitHub is unreachable moves on to the release rather than sitting on the beta it replaced.
 *
 * The Rust copies (4.0 to 4.15) read latest.json and beta.json instead (tools/tauri-release.mjs),
 * and try this folder when GitHub does not answer: the mirror carries those feeds too, rewritten
 * to ask for its own copies, until no Rust copy is left to read them.
 *
 * @param {string} version  2.7.0 or 2.7.0-beta.1
 * @returns {{beta: boolean, uploads: Array<{asset: string, name: string, type: string, retarget?: boolean, json?: string, optional?: boolean}>}}
 */
function releasePlan(version) {
  const beta = /-/.test(version);
  if (beta) {
    return {
      beta,
      uploads: [
        // the two feeds a tester reads, rewritten to ask for the -beta binaries
        { asset: 'beta.yml', name: 'beta.yml', type: 'text/yaml', retarget: true },
        { asset: 'beta-linux.yml', name: 'beta-linux.yml', type: 'text/yaml', retarget: true },
        ...BINARIES.map(([asset, type]) => ({ asset, name: betaName(asset), type })),
        ...PACKAGES.map(([asset, type]) => ({ asset, name: betaName(asset), type, optional: true })),
        // the Rust copies' feed for a tester, pointing at the mirror's -beta copies
        { asset: 'beta.json', name: 'beta.json', type: 'application/json', json: 'beta', optional: true },
      ],
    };
  }
  return {
    beta,
    uploads: [
      ['latest.yml', 'text/yaml'], ['latest-linux.yml', 'text/yaml'], ['portable.yml', 'text/yaml'],
      ...BINARIES,
    ].map(([asset, type]) => ({ asset, name: asset, type })).concat(
      PACKAGES.map(([asset, type]) => ({ asset, name: asset, type, optional: true })),
    ).concat([
      // the release, under the names the beta channel reads, pointing at the same binaries
      { asset: 'latest.yml', name: 'beta.yml', type: 'text/yaml' },
      { asset: 'latest-linux.yml', name: 'beta-linux.yml', type: 'text/yaml' },
      // the Rust copies' feeds, pointing at the mirror's own copies rather than at GitHub
      { asset: 'latest.json', name: 'latest.json', type: 'application/json', json: 'release', optional: true },
      { asset: 'latest.json', name: 'beta.json', type: 'application/json', json: 'release', optional: true },
    ]),
  };
}

/**
 * A feed that asks for the -beta copies of the files it names. electron-updater reads `path` and
 * the `url` of each entry; the checksums inside describe the bytes, which do not change with the
 * name, so only the names are rewritten.
 * @param {string} text  the .yml as the release published it
 */
function retargetFeed(text) {
  return String(text).replace(/(Dota-2-Mod-Manager[A-Za-z-]*)(\.(?:exe|AppImage))/g, (all, stem, ext) => (
    stem.endsWith(BETA_MARK) ? all : `${stem}${BETA_MARK}${ext}`
  ));
}

/**
 * A Rust copy's feed (tools/tauri-release.mjs) that asks the mirror for its files. tauri-plugin-updater
 * fetches each platform's `url` as written, and the release's feed names GitHub, so the mirror's
 * copy has to name the mirror, and a beta's the -beta copies. The signatures describe the bytes,
 * which do not change with the address.
 * @param {string} text  the .json as the release published it
 * @param {'release'|'beta'} kind
 */
function retargetJson(text, kind) {
  const feed = JSON.parse(String(text));
  for (const p of Object.values(feed.platforms || {})) {
    const file = String(p.url).split('/').pop();
    p.url = `${MIRROR}${kind === 'beta' ? betaName(file) : file}`;
  }
  return `${JSON.stringify(feed, null, 2)}\n`;
}

/**
 * Which of the objects already there this run should clear out. A beta only ever clears the beta
 * copies, so it can never delete the release everybody updates from; a release clears both, which
 * is what frees the beta's binaries once the version that replaced it is out.
 * @param {string[]} keys      everything under updates/
 * @param {Set<string>} kept   keys this run uploaded
 * @param {boolean} beta
 */
function staleReleaseFiles(keys, kept, beta) {
  return keys.filter((key) => {
    if (kept.has(key)) return false;
    return beta ? key.includes(BETA_MARK) : true;
  });
}

/**
 * The whole folder as it has to stand now: the release everybody is on, and the beta a tester is
 * on when one newer than it is out. One run of this puts the mirror right from any state, a version
 * or two behind included, which a run per version could not: a release run clears the beta's
 * binaries, so a beta that came before it had to be uploaded again, and nobody did.
 * @param {string} stable        2.7.1
 * @param {string|null} beta     2.8.0-beta.1, or null when no beta is newer than the release
 * @returns {{uploads: Array<{version: string, asset: string, name: string, type: string, retarget?: boolean}>, keep: Set<string>}}
 */
function currentPlan(stable, beta) {
  const uploads = releasePlan(stable).uploads.map((u) => ({ ...u, version: stable }));
  if (beta) {
    const theirs = releasePlan(beta).uploads.map((u) => ({ ...u, version: beta }));
    const names = new Set(theirs.map((u) => u.name));
    return { uploads: [...uploads.filter((u) => !names.has(u.name)), ...theirs], keep: new Set([...uploads, ...theirs].map((u) => `${UPDATES}${u.name}`)) };
  }
  return { uploads, keep: new Set(uploads.map((u) => `${UPDATES}${u.name}`)) };
}

module.exports = {
  releasePlan, retargetFeed, retargetJson, staleReleaseFiles, currentPlan,
  UPDATES, BETA_MARK, betaName,
};
