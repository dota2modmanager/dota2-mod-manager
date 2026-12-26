/* The workflows, held to the rules nobody should have to remember.
 *
 * Each of these was a real gap on 2026-09-15, found by reading the repository the way an outside
 * reviewer does: 33 of 33 actions referenced by a movable tag, 4 of 9 workflows with no statement of
 * what their token may do, a release workflow that built any tag whether or not its commit had
 * passed, a list of required checks written in a comment, and a personal token the catalog bot
 * pushed with that expired the same day. None of them needs a person to notice, so none of them is
 * left to one.
 *
 * The files are read as text rather than parsed: the tests and tools of this project use no
 * dependencies, and every rule below is about a line that is either there or not.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('node:child_process');
const { mmCiPath } = require('./helpers/mm-ci.js');

const ROOT = path.resolve(__dirname, '..');
const DIR = path.join(ROOT, '.github', 'workflows');
const workflows = fs.readdirSync(DIR).filter((f) => /\.ya?ml$/.test(f)).sort();
/* A Windows checkout turns every newline into CRLF, and the rules below are written against a bare
   newline. Without this the Windows job failed on files that were fine, which is how the pull request
   adding these tests merged with that job red. */
const read = (f) => fs.readFileSync(path.join(DIR, f), 'utf8').replace(/\r\n/g, '\n');
const json = (rel) => JSON.parse(fs.readFileSync(path.join(ROOT, rel), 'utf8'));

test('there are workflows to check', () => {
  assert.ok(workflows.length >= 9, `found ${workflows.length} workflow files`);
});

const releaseState = (what) => execFileSync(mmCiPath(), ['release-state', what], { encoding: 'utf8' }).replace(/\r/g, '').trim();
const watchSource = () => fs.readFileSync(path.join(ROOT, 'gpui', 'crates', 'mm-ci', 'src', 'release', 'watch.rs'), 'utf8');

test('every release page ends with the code signing policy, on both roads the notes take', () => {
  // the draft gets it when it opens, and notify when it finds the page empty; the post drops it
  const line = `echo '${releaseState('signing-policy')}'; } >> notes.md`; // asked once: a run of mm-ci a line took minutes
  const lines = read('release.yml').split('\n').filter((l) => l.includes(line));
  assert.equal(lines.length, 2, 'release.yml appends the policy line in both notes steps');
});

test('every action is pinned to a full commit SHA, with its version beside it', () => {
  /* A tag like v7 can be moved to other code by whoever controls the action, and the next run
     executes it with this repository's secrets. A SHA cannot move. The comment keeps it readable
     and is what Dependabot updates the pin by. */
  const bad = [];
  for (const f of workflows) {
    read(f).split('\n').forEach((line, i) => {
      const m = /^\s*(?:-\s*)?uses:\s*([^\s#]+)\s*(#\s*(\S+))?/.exec(line);
      if (!m || m[1].startsWith('./') || m[1].startsWith('docker://')) return;
      if (!/@[0-9a-f]{40}$/.test(m[1])) bad.push(`${f}:${i + 1} ${m[1]} is not pinned to a commit`);
      else if (!m[3]) bad.push(`${f}:${i + 1} ${m[1]} has no "# vX" comment naming the version`);
    });
  }
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('every workflow says what its token may do', () => {
  /* Without a top-level permissions block the token gets whatever the repository default is, and
     the next step somebody adds inherits it. A job that needs more asks for it by itself. */
  const bad = workflows.filter((f) => !/^permissions:/m.test(read(f)));
  assert.deepEqual(bad, [], `no top-level permissions: ${bad.join(', ')}`);
});

test('no workflow lets every job write: a job that needs to write asks for it itself', () => {
  /* OpenSSF Scorecard's first run on 2026-09-15 found two: codeql.yml gave security-events: write
     and fingerprints.yml gave contents: write to the whole workflow. Every job added to either file
     would have inherited it without anybody deciding so. */
  const bad = [];
  for (const f of workflows) {
    const m = /^permissions:([^\n]*)\n((?:[ \t]+[^\n]*\n|[ \t]*#[^\n]*\n)*)/m.exec(read(f));
    if (!m) continue;
    const inline = m[1].trim();
    if (inline && !/^(read-all|\{\s*\})$/.test(inline)) bad.push(`${f}: permissions: ${inline}`);
    for (const line of m[2].split('\n')) {
      if (/^\s+[\w-]+:\s*write\b/.test(line)) bad.push(`${f}: top-level ${line.trim()}`);
    }
  }
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('every secret a workflow reads is in the registry, and the registry lists nothing unused', () => {
  const registry = json('.github/credentials.json').secrets;
  const used = new Map();
  for (const f of workflows) {
    for (const m of read(f).matchAll(/secrets\.([A-Z0-9_]+)/g)) {
      if (m[1] === 'GITHUB_TOKEN') continue;
      used.set(m[1], [...(used.get(m[1]) || []), f]);
    }
  }
  const unlisted = [...used.keys()].filter((name) => !registry[name]).map((name) => `${name} (${[...new Set(used.get(name))].join(', ')})`);
  const unused = Object.keys(registry).filter((name) => !used.has(name));
  assert.deepEqual(unlisted, [], `read by a workflow but missing from .github/credentials.json: ${unlisted.join(', ')}`);
  assert.deepEqual(unused, [], `listed in .github/credentials.json but no workflow reads it: ${unused.join(', ')}`);
});

test('every secret in the registry reaches the daily check, so none is reported missing while it is set', () => {
  /* VIRUSTOTAL_API_KEY was added to the registry and to check-credentials, the secret was
     created, and the morning check still called it missing: radar.yml passes each secret into that
     step by hand, and this one had not been added to the list. A secret nobody hands over cannot
     be checked, and the radar says "not set" about a key that is set. */
  const step = read('radar.yml').split('run: gpui/target/release/mm-ci check-credentials')[0];
  const env = step.slice(step.lastIndexOf('env:'));
  const registry = Object.keys(json('.github/credentials.json').secrets);
  const absent = registry.filter((name) => !env.includes(`${name}: \${{ secrets.${name} }}`));
  assert.deepEqual(absent, [], `listed in .github/credentials.json but not handed to check-credentials in radar.yml: ${absent.join(', ')}`);
});

test('the registry says what each secret is, when it expires and how to replace it', () => {
  const registry = json('.github/credentials.json').secrets;
  const bad = [];
  for (const [name, s] of Object.entries(registry)) {
    for (const field of ['what', 'kind', 'expires', 'rotate']) {
      if (typeof s[field] !== 'string' || !s[field].trim()) bad.push(`${name}: no ${field}`);
    }
    if (s.expires && !/^(never|unknown|\d{4}-\d{2}-\d{2})$/.test(s.expires)) bad.push(`${name}: expires "${s.expires}" is not a date, never or unknown`);
    /* The one kind that is refused. A personal token expires on a schedule nobody watches and can
       do anything the account can; the catalog bot's ran out on 2026-09-15. */
    if (/personal/i.test(s.kind) || /(^|_)PAT$|PERSONAL/.test(name)) bad.push(`${name}: personal access tokens are not used here, use a deploy key or the workflow token`);
  }
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('release.yml signs and releases nothing before the gate says the commit passed', () => {
  /* The builds run beside the gate, to save their time. So what they may do is held instead: read the
     repository and leave artifacts. Whatever writes, signs or names the project's key comes after it. */
  const text = read('release.yml');
  const { jobs } = releaseJobs();
  const before = (name, seen = new Set()) => {
    for (const n of jobs.get(name).needs) if (!seen.has(n)) { seen.add(n); before(n, seen); }
    return seen;
  };
  assert.doesNotMatch(text.split(/\njobs:\n/)[0], /: write/);
  const early = [...jobs.keys()].filter((n) => n !== 'gate' && !before(n).has('gate'));
  assert.deepEqual(early, ['windows', 'linux', 'macos', 'rust', 'program'], 'only the builds and the checks may start without the gate');
  for (const name of [...early, 'gate']) {
    const body = jobs.get(name).text;
    assert.doesNotMatch(body, /: write\b|write-all/, `${name} can write before the commit passed`);
    assert.doesNotMatch(body, /TAURI_SIGNING|signer sign|attest|gh release (create|upload|edit)|--method (PATCH|POST|PUT|DELETE)/, `${name} signs or releases before the commit passed`);
  }
  // a needs of a job that failed skips it, unless its own condition says otherwise
  for (const [name, { text: body }] of jobs) {
    if (name !== 'notify') assert.doesNotMatch((/\n {4}if: ([^\n]*)/.exec(body) || [])[1] || '', /always\(\)|cancelled\(\)|failure\(\)/, `${name} would run after a gate that refused`);
  }
  const gate = /\n {2}gate:\n([\s\S]*?)(?=\n {2}[a-z][\w-]*:\n)/.exec(text);
  assert.ok(gate, 'release.yml has no gate job');
  assert.match(gate[1], /mm-ci release-gate "\$GITHUB_SHA"/, 'the gate job does not run mm-ci release-gate');
  assert.match(gate[1], /checks:\s*read/, 'the gate cannot read check runs without checks: read');
});

test('no job of the release passes for a check the release waits for', () => {
  /* The gate reads the checks of the tagged commit by name and takes the newest, and this workflow's own
     jobs are checks of that commit too. One named "windows" would stand in for the tests on Windows. */
  const { jobs } = releaseJobs();
  const { branch, release } = json('.github/required-checks.json');
  const taken = [...jobs].map(([id, { text }]) => (/\n {4}name: ([^\n]+)/.exec(text) || [])[1] || id).filter((n) => [...branch, ...release].includes(n));
  assert.deepEqual(taken, []);
});

test('one job signs and opens the draft, once every build is there', () => {
  const { jobs } = releaseJobs();
  const draft = jobs.get('draft').text;
  assert.deepEqual([...jobs.get('draft').needs].sort(), ['gate', 'linux', 'program', 'rust', 'windows']);
  assert.deepEqual([...jobs].filter(([, j]) => /secrets\.TAURI_SIGNING_PRIVATE_KEY/.test(j.text)).map(([n]) => n), ['draft'], 'the key is handed to one job');
  const steps = stepsOf(draft);
  const order = [/actions\/download-artifact@/, /no build brought/, /signer sign[\s\S]*mm-ci tauri-release verify \$SIGNED/, /gh release create/, /gh release upload "\$TAG" \$FILES/, /releases carry the tag/]
    .map((what) => steps.findIndex((s) => what.test(s)));
  assert.ok(order.every((at, i) => at >= 0 && (!i || at > order[i - 1])), `out of order, or gone: ${order}`);
  // the key is in the step that signs, not in the job
  assert.equal(steps.filter((s) => /TAURI_SIGNING_PRIVATE_KEY:/.test(s)).length, 1);
  assert.doesNotMatch(draft.split(/\n {4}steps:\n/)[0], /TAURI/);
  assert.match(steps[order[3]], /elif \[ -n "\$have" \]; then\n[^\n]*already public[^\n]*\n\s+exit 1/, 'a run started again could add to a public release');
  assert.match(steps[order[5]], /for want in \$FILES \$\(printf '%s\.sig ' \$SIGNED\)/);
});

test('release.yml shows a release to nobody until both builds on it installed a mod', () => {
  /* Until 2026-09-15 the release was public the moment it was created, and the update file, the
     mirror and the Discord post followed before anything had started the build that was going
     out. A draft is invisible to /releases/latest, so no installed copy can update to it. */
  const text = read('release.yml');
  const job = (name) => (new RegExp(`\\n {2}${name}:\\n([\\s\\S]*?)(?=\\n {2}[a-z][\\w-]*:\\n|$)`).exec(text) || [])[1] || '';
  const needs = (body) => {
    const m = /(?:^|\n) {4}needs:\s*(\[[^\]]*\]|[\w-]+)/.exec(body);
    return m ? m[1].replace(/[[\]\s]/g, '').split(',') : [];
  };
  assert.match(job('draft'), /gh release create[^\n]*--draft/, 'the draft job opens the release in public instead of as a draft');
  // one job makes the release and every other only uploads into it: two made one each on 2.2.0
  // and the Mac images are a release of their own, after it and never the latest
  assert.equal((text.replace(job('macos-release'), '').match(/gh release create/g) || []).length, 1, 'a second place creates a release');
  assert.match(job('macos-release'), /gh release create "mac-\$TAG"[\s\S]*--verify-tag[\s\S]*--latest=false/);
  for (const n of ['publish', 'macos']) assert.ok(needs(job('macos-release')).includes(n), `the Mac images do not wait for ${n}`);
  assert.match(job('macos-release'), /subject-checksums: dist\/SHA256SUMS/);
  assert.doesNotMatch(text, /electron-builder|--publish/, 'something builds or publishes outside the steps checked here');
  // Every file is fingerprinted and signed for before anything tries it (2026-09-16).
  const checksums = job('checksums');
  assert.ok(checksums, 'release.yml has no checksums job');
  assert.ok(needs(checksums).includes('draft'), 'checksums does not wait for the draft and its files');
  assert.match(checksums, /id-token: write/, 'checksums cannot sign without id-token: write');
  assert.match(checksums, /attestations: write/, 'checksums cannot store an attestation without attestations: write');
  assert.match(checksums, /actions\/attest-build-provenance@[0-9a-f]{40}[^\n]*\n\s+with:\n\s+subject-checksums: SHA256SUMS/, 'the provenance attestation does not cover every file in SHA256SUMS');
  assert.match(checksums, /gh release upload[^\n]*SHA256SUMS[^\n]*SHA256SUMS\.intoto\.jsonl/, 'SHA256SUMS and its signed bundle do not go on the release');
  for (const name of ['try-windows', 'try-linux', 'try-update']) {
    const body = job(name);
    assert.ok(body, `release.yml has no ${name} job`);
    assert.match(body, /mm-ci(?:\.exe)? e2e --app /, `${name} does not click through the build it downloaded`);
    assert.ok(needs(body).includes('checksums'), `${name} can try a file before it was fingerprinted`);
    assert.match(body, /not the one SHA256SUMS lists/, `${name} does not check its download against SHA256SUMS`);
  }
  const publish = job('publish');
  assert.ok(publish, 'release.yml has no publish job');
  for (const n of ['gate', 'draft', 'checksums', 'try-windows', 'try-linux', 'try-update']) assert.ok(needs(publish).includes(n), `publish does not wait for ${n}`);
  // the update is tried from the last release a person could have, and with the draft's own installer
  assert.match(job('try-update'), /--exclude-drafts --exclude-pre-releases/, 'try-update could update from a draft or a beta');
  assert.match(job('try-update'), /mm-ci\.exe e2e --app "\$env:APP" --upgrade setup\.exe/, 'try-update does not run the upgrade');
  assert.match(publish, /-F draft=false/, 'the publish job does not take the release out of draft');
  for (const n of ['mirror-update', 'notify']) assert.ok(needs(job(n)).includes('publish'), `${n} can run before the release is public`);
  // the API call, not the words: comments and error messages above publish name the endpoint on purpose
  assert.ok(!/repos\/\$REPO\/releases\/latest/.test(text.split(/\n {2}publish:\n/)[0]), 'a job before publish asks /releases/latest, which cannot show a draft');
});

/** One job of a workflow, by its key. */
const jobOf = (file, name) => (new RegExp(`\\n {2}${name}:\\n([\\s\\S]*?)(?=\\n {2}[a-z][\\w-]*:\\n|$)`).exec(read(file)) || [])[1] || '';
/** Its steps, each from "- name:", "- uses:" or "- run:" to the next. */
const stepsOf = (body) => (body.split(/\n {4}steps:\n/)[1] || '').split(/\n?^ {6}- (?=name:|uses:|run:)/m).slice(1);

const BUILDERS = [['windows', 'package-win'], ['linux', 'package-linux'], ['macos', 'package-mac']];

test('a release runs by itself every check a pull request leaves to the night', () => {
  /* The night's checks say nothing of a commit tagged in the afternoon. The release calls the same files,
     and the draft waits for them (above). */
  const { jobs } = releaseJobs();
  for (const [job, file] of [['rust', 'rust.yml'], ['program', 'gpui.yml']]) {
    const body = jobs.get(job).text;
    assert.match(body, new RegExp(`\\n {4}uses: \\./\\.github/workflows/${file.replace('.', '\\.')}\\n`));
    assert.doesNotMatch(body, /secrets|permissions|continue-on-error/, `${job} is handed more than it needs, or may fail`);
    assert.match(read(file), /\n {2}workflow_call:\n/, `${file} cannot be called`);
    // the draft takes every artifact of the run whose name starts with release-
    assert.doesNotMatch(read(file), /name: release-/, `${file} would put its own build on the draft`);
  }
  assert.match(jobOf('rust.yml', 'macos-tests'), /\n {4}if: github\.event_name != 'pull_request' && !startsWith\(github\.ref, 'refs\/tags\/'\)\n/);
  // the Macs' .dmg is built and tried by the release itself
  assert.match(jobs.get('macos').text, /mm-ci e2e --app/);
});

test('each release job gives the program its tokens before it builds it, and packs what it built as the tag says', () => {
  /* gpui/app/build.rs builds both tokens in. A token written after cargo ran is in no copy of the
     release, and nothing fails: the build only warns, and that build counts and sends nothing. */
  for (const [name, tool] of BUILDERS) {
    const steps = stepsOf(jobOf('release.yml', name));
    const at = (what) => steps.findIndex((s) => what.test(s));
    const build = at(/run: cargo build --release --locked -p mm-gpui\n/);
    assert.ok(build > 0, `${name} does not build the program with the locked versions`);
    const tools = at(/cargo build --release --locked -p mm-ci\n/);
    for (const token of ['stats-token', 'uploader-token']) {
      const given = at(new RegExp(`run: gpui/target/release/mm-ci(?:\\.exe)? ${token}\\n`));
      assert.ok(tools >= 0 && tools < given && given < build, `${name} runs ${token} after the build, or before mm-ci is built, or not at all`);
    }
    // the stamp by which a new version builds the item builder's picks again
    assert.match(steps[build], /MM_BUILD_SHA: \$\{\{ github\.sha \}\}/, `${name}: a new version would keep what the old one built`);
    const pack = at(new RegExp(`gpui/target/release/mm-ci(?:\\.exe)? ${tool} --exe gpui/target/release/mm-gpui`));
    assert.ok(pack > build, `${name} does not pack what it built with ${tool}`);
    assert.match(steps[pack], /--version "\$TAG"/, `${name} packs another version than the tag`);
    assert.match(steps[pack], /TAG: \$\{\{ github\.ref_name \}\}/);
  }
});

test('the release is built clean: no job of it takes anything from a cache', () => {
  /* A pull request can write a cache entry, and a program or a crate out of one would be signed and
     attested as if this commit had made it. setup-node's npm cache is one as well. */
  const text = read('release.yml');
  assert.doesNotMatch(text, /actions\/cache|rust-cache|^\s+cache:|restore-keys/m);
  // a file from another run is no better: only the publishing jobs and the try jobs take artifacts, and only this run's
  const { jobs } = releaseJobs();
  assert.deepEqual([...jobs].filter(([, j]) => /actions\/download-artifact/.test(j.text)).map(([n]) => n), ['draft', 'checksums', 'try-windows', 'try-linux', 'try-update', 'publish', 'macos-release', 'mirror-update', 'notify']);
  // each job takes these and nothing else
  const linux = 'name: mm-ci-linux';
  const windows = 'name: mm-ci-windows';
  for (const [name, wanted] of [['draft', [linux, 'pattern: release-*']], ['macos-release', ['pattern: macos-image-*']],
    ['checksums', [linux]], ['try-windows', [windows]], ['try-linux', [linux]], ['try-update', [windows]],
    ['publish', [linux]], ['mirror-update', [linux]], ['notify', [linux]]]) {
    const takes = stepsOf(jobs.get(name).text).filter((s) => /download-artifact/.test(s));
    assert.equal(takes.length, wanted.length, `${name} takes more or fewer artifacts than it should`);
    for (const [i, step] of takes.entries()) {
      assert.ok(step.includes(`${wanted[i]}\n`), `${name} takes other files than ${wanted[i]}`);
      assert.doesNotMatch(step, /run-id|github-token|repository:/);
    }
  }
  assert.doesNotMatch(text, /gh run download/);
});

test('a tag that is not the version in package.json stops every build before it starts', () => {
  /* The program says package.json's version and the feeds say the tag's: a copy would be offered the
     version it has already installed, again and again. */
  for (const [name] of BUILDERS) {
    const steps = stepsOf(jobOf('release.yml', name));
    const check = steps.findIndex((s) => /\[ "\$TAG" = "v\$have" \]/.test(s) && /jq -r \.version package\.json/.test(s) && /exit 1/.test(s));
    assert.equal(check, 1, `${name} does not compare them right after the checkout`);
  }
});

test('the jobs that build the release and the ones that check a pull request build it the same way', () => {
  /* What the checks tried has to be what goes out: the C runtime inside the Windows exe, the oldest
     glibc, the oldest macOS, and the same tools by the same hashes. */
  const release = read('release.yml');
  const checks = read('gpui.yml') + read('macos.yml');
  for (const line of [/RUSTFLAGS: (.+)/, /APPIMAGETOOL_SHA256: (.+)/, /APPIMAGE_RUNTIME_SHA256: (.+)/, /MOLTENVK: (.+)/, /MOLTENVK_SHA256: (.+)/, /MACOSX_DEPLOYMENT_TARGET: (.+)/]) {
    const [a, b] = [release, checks].map((t) => (line.exec(t) || [])[1]);
    assert.ok(a, `release.yml has no ${line}`);
    assert.equal(a, b, `${line} differs between release.yml and the checks`);
  }
  // MoltenVK starts on macOS 12, so nothing is built for an older one
  assert.deepEqual([...new Set([...(release + checks).matchAll(/MACOSX_DEPLOYMENT_TARGET: (.+)/g)].map((m) => m[1]))], ["'12.0'"]);
  assert.match(jobOf('release.yml', 'linux'), /runs-on: ubuntu-22\.04\n/);
  assert.match(jobOf('gpui.yml', 'linux'), /runs-on: ubuntu-22\.04\n/);
});

test('the checks leave the whole-program pass out, and only the release has it', () => {
  /* It was most of every build. The same two settings everywhere, or mm-ci under one key in the cache
     would be two different programs. */
  const bad = [];
  let seen = 0;
  for (const f of workflows) {
    const text = read(f);
    const builds = /cargo (build|test|clippy)\b/.test(text);
    const off = (/CARGO_PROFILE_RELEASE_LTO: (.+)/.exec(text) || [])[1] === "'off'" && (/CARGO_PROFILE_RELEASE_CODEGEN_UNITS: (.+)/.exec(text) || [])[1] === "'16'";
    if (!builds) continue;
    seen += 1;
    if (off !== (f !== 'release.yml')) bad.push(f);
  }
  assert.ok(seen >= 7, `only ${seen} workflows build Rust`);
  assert.deepEqual(bad, []);
  assert.doesNotMatch(read('release.yml'), /CARGO_PROFILE/);
  assert.match(fs.readFileSync(path.join(ROOT, 'gpui', 'Cargo.toml'), 'utf8'), /\[profile\.release\]\r?\ncodegen-units = 16\r?\nlto = "thin"\r?\n/);
  const keys = workflows.flatMap((f) => [...read(f).matchAll(/key: (mm-ci-[^\n]+)/g)].map((m) => ({ f, key: m[1] })));
  assert.ok(keys.length >= 5, `mm-ci is kept in ${keys.length} places`);
  // every workflow hashes the exact same inputs for mm-ci; gpui.yml and macos.yml include the image/arch,
  // and the judges of a pull request check out the default branch into judge/
  const hashes = keys.map(({ key }) => key.slice(key.indexOf('${{ hashFiles(')).replace(/'judge\//g, "'"));
  assert.equal(new Set(hashes).size, 1, 'mm-ci is hashed over different inputs across workflows');
  const generic = keys.filter(({ f, key }) => !['gpui.yml', 'macos.yml'].includes(f) && !key.startsWith('mm-ci-judge-')).map(({ key }) => key);
  assert.equal(new Set(generic).size, 1, 'mm-ci is kept under two keys, and built once for each');
});

test('no workflow keeps a whole target folder: the cache has 10 GB for everything', () => {
  const bad = [];
  for (const f of workflows) {
    for (const step of read(f).split(/\n\s*- (?=name:|uses:|run:)/).filter((s) => /uses: actions\/cache/.test(s))) {
      for (const m of step.matchAll(/^\s+(?:path: )?(\S*target\S*)$/gm)) {
        if (!/^(?:judge\/)?gpui\/target\/(release\/mm-(gpui|ci)(\.exe)?|(tests|clippy)-passed)$/.test(m[1])) bad.push(`${f}: ${m[1]}`);
      }
    }
  }
  assert.deepEqual(bad, []);
});

test('only main writes the cache of built crates, and every check reads the one of its system', () => {
  /* What a pull request built must not reach another one, and ten copies of the crates would push
     everything else out of the 10 GB. A key nobody writes would build them all again, in silence. */
  const uses = workflows.flatMap((f) => read(f).split(/\n\s*- (?=name:|uses:|run:)/).filter((s) => /uses: Swatinem\/rust-cache@/.test(s))
    .map((s) => ({ f, key: /shared-key: (\S+)/.exec(s)[1], save: /save-if: '(\w+)'/.exec(s)[1] })));
  const written = uses.filter((u) => u.save === 'true');
  assert.deepEqual(written.map((u) => u.f), ['main-cache.yml', 'main-cache.yml']);
  const readers = uses.filter((u) => u.save === 'false');
  assert.ok(readers.length >= 5, `${readers.length} jobs read it`);
  assert.deepEqual(readers.filter((u) => !written.some((w) => w.key === u.key)), []);
  // the flags are part of the cache's key, so each Windows job has to have the same ones
  for (const [file, job] of [['main-cache.yml', 'windows'], ['gpui.yml', 'windows'], ['rust.yml', 'windows-tests']]) {
    assert.match(jobOf(file, job), /\n {4}env:\n(?: {6}#[^\n]*\n)* {6}RUSTFLAGS: -C target-feature=\+crt-static\n/, `${file} ${job}`);
  }
});

test('every file a release must carry is put on the draft by some job', () => {
  const REQUIRED_ASSETS = releaseState('required-assets').split('\n');
  const MAC = releaseState('mac-assets').split('\n');
  assert.ok(REQUIRED_ASSETS.length >= 19 && MAC.length === 2, 'mm-ci gave no list');
  const text = read('release.yml');
  const list = (name) => new RegExp(`\\n {6}${name}: >-\\n((?: {8}[^\\n]*\\n)+)`).exec(text)[1].trim().split(/\s+/);
  const uploads = [...text.matchAll(/gh release upload(?:[^\n]*\\\n)*[^\n]*/g)].map((m) => m[0]).join('\n')
    // the draft job uploads $FILES, and a .sig for each of $SIGNED
    + `\n${list('FILES').join(' ')} ${list('SIGNED').map((n) => `${n}.sig`).join(' ')}`;
  // each of them is made by a build, and kept for the draft
  const kept = [...text.matchAll(/^ {12}dist\/(\S.*)$/gm)].flatMap((m) => (m[1].includes('matrix.arch') ? ['arm64', 'x64'] : ['']).map((a) => m[1].replace('${{ matrix.arch }}', a)));
  // the Mac images go on a release of their own
  assert.deepEqual([...kept].sort(), [...list('FILES'), ...MAC].sort());
  for (const n of MAC) assert.ok(jobOf('release.yml', 'macos-release').includes(n), n);
  assert.deepEqual(list('SIGNED').filter((n) => !kept.includes(n)), []);
  const words = new Set(uploads.split(/[\s/]+/));
  const missing = REQUIRED_ASSETS.filter((n) => !words.has(n));
  assert.deepEqual(missing, [], `no step uploads: ${missing.join(', ')}`);
});

test('a beta tag is published as a prerelease, and never as the latest release', () => {
  /* Everybody on the stable channel follows /releases/latest. A beta that took that endpoint would
     be handed to every installed copy, which is the opposite of a beta. */
  const yml = read('release.yml');
  assert.match(yml, /\*-beta\.\*\) echo 'beta=true'/, 'nothing decides what a beta tag looks like');
  assert.match(yml, /-F prerelease=true -f make_latest=false/, 'a beta is published like a release');
  assert.match(yml, /mm-ci release-state missing/, 'the files are not checked against the one list mm-ci release-state keeps');
  assert.match(yml, /is a beta - installed copies follow that endpoint/, 'nothing checks that the stable endpoint was left alone');
});

test('the beta feed goes on the draft, fingerprinted with everything else, for a beta and a release alike', () => {
  /* The packing scripts write latest.yml and latest-linux.yml whatever the version says, and a tester
     reads beta.yml. Until 2026-09-26 the copy was made after publishing: v2.8.0-beta.1 came out
     without it, and on 2.7.1 the job making it was skipped. A published release is immutable and
     cannot gain a file, so the copy is made on the draft, before SHA256SUMS, and uploaded with it. */
  const jobs = read('release.yml').split(/\n {2}(?=[a-z][\w-]*:\n)/);
  const checksums = jobs.find((j) => j.startsWith('checksums:')) || '';
  const at = (s) => checksums.indexOf(s);
  const copy = at('- name: Give the beta channel its feed');
  assert.ok(copy > 0, 'nothing gives the beta channel its feed');
  assert.ok(at('- name: Download every file on the draft') < copy && copy < at('- name: Write SHA256SUMS'),
    'the feed is copied before the files are on the runner, or after they were fingerprinted');
  const step = checksums.slice(copy, at('- name: Write the SBOM'));
  assert.doesNotMatch(step, /if: /, 'only one kind of release gets the beta feed');
  assert.match(step, /cp release\/latest\.yml release\/beta\.yml/);
  assert.match(step, /cp release\/latest-linux\.yml release\/beta-linux\.yml/, 'Linux testers would be offered nothing');
  assert.match(checksums, /gh release upload[^\n]*SHA256SUMS[\s\S]{0,200}release\/beta\.yml release\/beta-linux\.yml/, 'the beta feed is made and never uploaded');
  assert.ok(!jobs.some((j) => j.startsWith('beta-feed:')), 'a job still adds the beta feed after publishing');
});

test('the update mirror is brought to what GitHub serves, a beta included, and a beta is not announced', () => {
  /* A tester whose GitHub is down needs the second route as much as anybody. --current puts the
     whole folder in the state GitHub is in rather than uploading one version, so a run that was
     skipped once is made good by the next one, and checks what it serves by version and size. */
  const jobs = read('release.yml').split(/\n {2}(?=[a-z][\w-]*:\n)/);
  const mirror = jobs.find((j) => j.startsWith('mirror-update:')) || '';
  assert.ok(mirror, 'no mirror-update job');
  assert.equal(/needs\.gate\.outputs\.beta != 'true'/.test(mirror), false, 'a beta has no second route');
  assert.match(mirror, /mm-ci r2-release --current/, 'the mirror is given one version rather than the state GitHub is in');
  assert.doesNotMatch(mirror, /continue-on-error/, 'a mirror that failed would look like one that worked');

  const notify = jobs.find((j) => j.startsWith('notify:')) || '';
  assert.match(notify, /needs\.gate\.outputs\.beta != 'true'/, 'a beta would be announced to everybody');
});

test('RELEASING.md names every job release.yml runs', () => {
  /* The runbook gets read on the day a release went wrong, which is the worst day to find it
     describing a workflow that has changed since. */
  const jobs = [...(read('release.yml').split(/\njobs:\n/)[1] || '').matchAll(/^ {2}([a-z][\w-]*):\s*$/gm)].map((m) => m[1]);
  assert.ok(jobs.length >= 8, `found only ${jobs.length} jobs in release.yml`);
  const doc = fs.readFileSync(path.join(ROOT, 'RELEASING.md'), 'utf8');
  const missing = jobs.filter((j) => !doc.includes(`\`${j}\``));
  assert.deepEqual(missing, [], `RELEASING.md does not mention: ${missing.join(', ')}`);
});

test('every required check also runs in the merge queue', () => {
  /* main has a merge queue since 2026-09-23. It tests a pull request again on top of the newest
     main and waits for every required check there; a workflow that does not listen to
     merge_group never reports, and the whole queue stalls behind it. Checked on a probe
     repository before it was switched on: CodeQL, a skipped pull-request-only job and the code
     scanning rule all let a queued change through. */
  const required = json('.github/required-checks.json');
  const prOnly = new Set(required.pullRequestOnly);
  const found = new Map();
  for (const file of workflows) {
    const text = read(file);
    for (const m of text.matchAll(/\n {2}([\w-]+):\n {4}name: ([^\n]+)\n((?: {4}[^\n]*\n)*)/g)) {
      const name = m[2].trim().replace(/^['"]|['"]$/g, '');
      if (required.branch.includes(name)) found.set(name, { file, text, body: m[3] });
    }
    for (const m of text.matchAll(/\n {2}([\w-]+):\n((?: {4}[^\n]*\n)*)/g)) {
      if (required.branch.includes(m[1]) && !/^ {4}name:/m.test(m[2])) found.set(m[1], { file, text, body: m[2] });
    }
  }
  for (const name of required.branch) {
    const job = found.get(name);
    assert.ok(job, `no workflow has a job that reports "${name}"`);
    assert.match(job.text, /\n {2}merge_group:/, `${job.file} reports "${name}" but does not run in the merge queue`);
    if (prOnly.has(name)) {
      assert.match(job.body, /if: github\.event_name == 'pull_request'/,
        `"${name}" reads the pull request, so it has to skip itself in the merge queue`);
    }
  }
});

test('the required checks of the program start on every change, whatever it touches', () => {
  /* A paths filter on a required check holds every pull request it does not match in "Expected" for
     ever. What a change costs is kept down by the cache instead (mm-ci repo-check). */
  const text = read('gpui.yml');
  const on = text.slice(text.indexOf('\non:\n'), text.indexOf('\npermissions:\n'));
  assert.doesNotMatch(on, /paths(-ignore)?:/);
  // and every night, with the installs a pull request mostly leaves out
  for (const event of [/pull_request:/, /merge_group:/, /schedule:/]) assert.match(on, event);
  // the release gate reads them on the tagged commit: a merge after it must not cancel them
  assert.match(text, /group: gpui-[^\n]*github\.sha/);
  assert.match(text, /cancel-in-progress: \$\{\{ github\.event_name == 'pull_request' \}\}/);
  const names = new Map([['linux', 'Build the AppImage'], ['linux-start', 'Start it against the sandbox'],
    ['linux-window', 'Install a mod through the window'], ['windows-window', 'Install a mod through the window on Windows']]);
  const required = json('.github/required-checks.json').branch;
  for (const [job, name] of names) {
    assert.match(`\n${jobOf('gpui.yml', job)}`, new RegExp(`\\n {4}name: ${name}\\n`));
    assert.ok(required.includes(name), name);
  }
});

test('nothing that the merge queue checked is run again on main', () => {
  /* The queue checks the very commit that lands, and its answers stay on it. Running all of it again
     on the push was a third of every change's jobs. */
  const required = json('.github/required-checks.json').release;
  const again = workflows.filter((f) => f !== 'codeql.yml' && /\n {2}merge_group:/.test(read(f)) && /\n {2}push:/.test(read(f)));
  assert.deepEqual(again, [], 'codeql.yml alone reads main as well, for the list of findings');
  // and so the queue has to give the release gate every check it asks for
  const queued = workflows.filter((f) => /\n {2}merge_group:/.test(read(f))).map(read).join('\n');
  for (const name of required) assert.ok(queued.includes(`name: ${name}\n`) || queued.includes(`\n  ${name}:\n`), name);
});

test('a required check that waits for a build fails when the build does, and is not skipped', () => {
  /* GitHub skips a job whose needs failed, and the ruleset takes a skipped check for a passed one: a
     program that does not compile on Windows would have merged. */
  const required = new Set(json('.github/required-checks.json').branch);
  const bad = [];
  let seen = 0;
  for (const f of workflows.filter((w) => w !== 'release.yml')) {
    for (const [, id] of read(f).split(/\njobs:\n/)[1].matchAll(/^ {2}([A-Za-z0-9_-]+):\s*$/gm)) {
      const body = `\n${jobOf(f, id)}`;
      const name = (/\n {4}name: ([^\n]+)/.exec(body) || [])[1] || id;
      const needs = ((/\n {4}needs: \[?([\w, -]+)\]?\n/.exec(body) || [])[1] || '').split(', ').filter(Boolean);
      const need = needs.find((n) => n !== 'scope');
      if (!required.has(name) || !needs.length) continue;
      // the build itself waits only for the word on what to run; the jobs after it fail when that word did
      if (!need) {
        assert.match(body, /\n {4}if: needs\.scope\.outputs\.here == 'true'\n/, `${f}: ${name}`);
        continue;
      }
      seen += 1;
      const first = stepsOf(body)[0] || '';
      if (!/\n {4}if: always\(\) && needs\.scope\.outputs\.here != 'false'\n/.test(body) || !first.includes(`BUILT: \${{ needs.${need}.result }}`) || !/\[ "\$BUILT" = success \] \|\| \{[^\n]*exit 1; \}/.test(first)) bad.push(`${f}: ${name}`);
    }
  }
  assert.equal(seen, 3, 'the two windows and the start against the sandbox');
  assert.deepEqual(bad, [], `skipped, and so passed, when what they need failed: ${bad.join(', ')}`);
});

test('the merge queue, the night and a release run every program check, and a fork runs them on its pull request', () => {
  /* A branch of this repository leaves them to the queue, and "skipped" counts as passed there. */
  const scope = stepsOf(`\n${jobOf('gpui.yml', 'scope')}`).find((s) => /id: scope/.test(s));
  assert.match(scope, /installs=true here=true\n/);
  const off = scope.split('\n').filter((l) => /here=/.test(l) && !/here=true|printf/.test(l));
  assert.deepEqual(off.map((l) => l.trim()), ['if [ "$GITHUB_EVENT_NAME" = pull_request ] && [ "$FROM" = "$GITHUB_REPOSITORY" ]; then here=$installs; fi']);
  assert.match(scope, /FROM: \$\{\{ github\.event\.pull_request\.head\.repo\.full_name \}\}/);
});

test('the checks click through what they packed, and look at the start for a crash', () => {
  assert.match(jobOf('gpui.yml', 'windows-window'), /Dota-2-Mod-Manager-Setup\.exe -ArgumentList '\/S'[\s\S]*mm-ci\.exe e2e --app "\$env:APP"/);
  assert.match(jobOf('gpui.yml', 'linux-window'), /openbox & sleep 1; gpui\/target\/release\/mm-ci e2e --app squashfs-root\/AppRun/);
  assert.match(jobOf('gpui.yml', 'update'), /mm-ci\.exe e2e --app "\$env:APP" --upgrade setup\.exe/);
  const start = jobOf('gpui.yml', 'linux-start');
  assert.match(start, /panicked at/, 'a panic behind a standing window would pass');
  assert.match(start, /crashes\.json/);
  assert.match(start, /--write-jail=\$JAIL/, 'the start could write outside the sandbox');
  // #229: the claim in the entry, and the desktop naming the app for it after one start
  assert.match(jobOf('gpui.yml', 'linux'), /x-scheme-handler\/d2mm/);
  assert.match(start, /xdg-mime query default/);
});

test('the crates are tested on every system and read with clippy, beside each other', () => {
  // the word that they passed is written by the step that ran them, after they passed
  for (const [file, job] of [['rust.yml', 'rust-tests'], ['rust.yml', 'windows-tests'], ['rust.yml', 'macos-tests']]) {
    assert.match(jobOf(file, job), /cargo test [^\n]*--workspace[^\n]*\n\s+echo "\$GITHUB_SHA" > target\/tests-passed/, `${file} ${job}`);
    assert.doesNotMatch(jobOf(file, job), /\n {4}needs:/);
    // whatever a pull request leaves out, the night does not
    assert.match(read(file), /\n {2}schedule:\n(?: {4}#[^\n]*\n)* {4}- cron: '\d+ \d+ \* \* \*'/, file);
  }
  const clippy = jobOf('rust.yml', 'rust-clippy');
  assert.match(clippy, /cargo clippy [^\n]*--workspace --all-targets -- -D warnings\n\s+echo "\$GITHUB_SHA" > target\/clippy-passed/);
  assert.doesNotMatch(clippy, /\n {4}needs:/);
});

test('a dependency update queues itself to merge only when it is minor or patch, and only through the checks', () => {
  /* Majors changed the runtime and the site generator under the project twice in a month
     (Electron 43 to 44, Astro 5 to 7), and the Astro one built green while the site came out
     broken. A merge that is not limited to minor and patch, or that skips the required checks,
     would put the next one straight into main. */
  const text = read('dependency-updates.yml');
  assert.match(text, /user\.login == 'dependabot\[bot\]'/, 'the policy does not check that Dependabot opened the pull request');
  assert.match(text, /github\.actor == 'dependabot\[bot\]'/, 'a person pushing to a Dependabot branch could set off the merge');
  const step = /\n {6}- name:[^\n]*\n((?: {8}[^\n]*\n)*? {8}run: gh pr merge[^\n]*)/.exec(text);
  assert.ok(step, 'no step merges the update');
  assert.match(step[1], /--auto\b/, 'the merge does not wait for the required checks');
  assert.ok(!/--admin/.test(step[1]), 'the merge goes around the required checks');
  const cond = /if: ([^\n]*)/.exec(step[1]);
  assert.ok(cond, 'the merge step runs for every update');
  assert.ok(/semver-minor/.test(cond[1]) && /semver-patch/.test(cond[1]) && !/semver-major|!=/.test(cond[1]),
    `the merge step is not limited to minor and patch updates: ${cond[1]}`);
});

test('every required check is a job that exists, under the name GitHub will show', () => {
  /* The ruleset waits for a check by name. Rename the job, or turn it into a matrix, and a merge
     waits for ever for a check that no longer exists; the comment in test.yml was the only thing
     that remembered this. */
  const names = new Set();
  for (const f of workflows) {
    const text = read(f);
    const jobs = text.split(/\njobs:\n/)[1] || '';
    for (const m of jobs.matchAll(/^ {2}([A-Za-z0-9_-]+):\s*$/gm)) names.add(m[1]);
    for (const m of jobs.matchAll(/^ {4}name:\s*['"]?(.+?)['"]?\s*$/gm)) names.add(m[1]);
  }
  const checks = json('.github/required-checks.json');
  const missing = [...new Set([...checks.branch, ...checks.release])].filter((n) => !names.has(n));
  assert.deepEqual(missing, [], `required but no job is called that: ${missing.join(', ')}`);
});

test('a WebKit install tried again waits for the dpkg lock the last try left held', () => {
  const step = read('site.yml').split('- name: Install WebKit')[1].split('- name:')[0];
  const wait = step.indexOf('fuser /var/lib/dpkg/lock-frontend');
  assert.ok(wait >= 0, 'the retry loop does not wait for the dpkg lock');
  assert.ok(wait < step.indexOf('playwright-core install'), 'the lock is waited for after the install, not before it');
});

test('CI runs the same gate as a person and the commit hook', () => {
  const pkg = json('package.json');
  assert.ok(pkg.scripts.verify, 'package.json has no verify script');
  assert.match(pkg.scripts.verify, /lint/, 'npm run verify does not lint');
  assert.match(pkg.scripts.verify, /npm test/, 'npm run verify does not run the suite');
  // in two steps, so that mm-ci is compiled beside what does not need it: every part of the script is there
  const job = jobOf('test.yml', 'test');
  const parts = pkg.scripts.verify.split(' && ');
  assert.ok(parts.length >= 3);
  assert.deepEqual(parts.filter((p) => !new RegExp(`(^|\\n) *(run: )?${p}\\n`).test(job)), [], 'the test job leaves out a part of npm run verify');
  assert.doesNotMatch(job, /continue-on-error/);
  for (const name of ['test', 'windows']) {
    assert.match(jobOf('test.yml', name), /build=\$!\n[\s\S]*wait "\$build" \|\| \{[^\n]*exit 1; \}/, `${name}: an mm-ci that did not build would pass`);
  }
});

test('a job with no checkout tells gh which repository it means', () => {
  /* gh finds the repository in the .git of the working directory, and a job that never checked
     the code out has none: "fatal: not a git repository". That failed the publish job of 2.7.1
     and of 2.8.0-beta.1 on its last step, after the release was public, and everything after it
     was skipped. gh pr takes the pull request's own address, which carries the repository. */
  const bad = [];
  for (const f of fs.readdirSync(path.join(ROOT, '.github', 'workflows')).filter((n) => /\.ya?ml$/.test(n))) {
    const body = read(f).replace(/\r\n/g, '\n').split(/\njobs:\n/)[1] || '';
    for (const job of body.split(/\n(?= {2}[\w-]+:\n)/)) {
      if (/uses: actions\/checkout@/.test(job)) continue;
      const name = (/^\s*([\w-]+):/.exec(job) || [])[1];
      for (const line of job.split('\n')) {
        if (/^\s*#/.test(line) || !/\bgh (workflow|release|run|issue|label|secret|variable|cache)\b/.test(line)) continue;
        if (!/--repo\b|\s-R\s/.test(line)) bad.push(`${f} ${name}: ${line.trim()}`);
      }
    }
  }
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('the release asks for the antivirus check by name, because the event never comes', () => {
  /* virustotal.yml listens for `release: published`, and that event is never raised: the release
     is published by a workflow using GITHUB_TOKEN, and GitHub refuses to start workflows from
     events its own token created. On its first chance, 2.7.0, it did not run, and the changelog
     of that release said every release is scanned. */
  const jobs = read('release.yml').split(/\n {2}(?=[a-z][\w-]*:\n)/);
  const job = jobs.find((j) => j.startsWith('antivirus:')) || '';
  assert.match(job, /gh workflow run virustotal\.yml --repo "\$REPO" -f tag="\$TAG"/,
    'nothing starts the antivirus check, or it starts it without saying which repository');
  assert.match(job, /needs: \[gate, publish\]/, 'the check is asked for before there is a release to check');
  assert.match(job, /permissions:\s*\n\s*actions: write/, 'starting another workflow needs actions: write');
  // not a step of publish: a failed request there skipped mirror-update and notify on 2.7.1
  const publish = jobs.find((j) => j.startsWith('publish:')) || '';
  assert.doesNotMatch(publish, /gh workflow run/, 'a failed request would fail publish and skip the mirror');
  assert.match(read('virustotal.yml'), /workflow_dispatch:[\s\S]{0,200}tag:/,
    'virustotal.yml no longer takes the tag it is asked about');
});

/** The jobs of release.yml by name, and the jobs each one waits for. */
function releaseJobs() {
  const text = read('release.yml');
  const body = text.split(/\njobs:\n/)[1] || '';
  const jobs = new Map();
  for (const part of body.split(/\n(?= {2}[a-z][\w-]*:\n)/)) {
    const name = (/^ {2}([a-z][\w-]*):\n/.exec(`\n${part}`.slice(1)) || /^\s*([a-z][\w-]*):/.exec(part) || [])[1];
    if (!name) continue;
    const m = /(?:^|\n) {4}needs:\s*(\[[^\]]*\]|[\w-]+)/.exec(part);
    jobs.set(name, { text: part, needs: m ? m[1].replace(/[[\]\s]/g, '').split(',') : [] });
  }
  // every job that runs once the release is public: publish's own later steps are dealt with apart
  const after = new Set();
  let grew = true;
  while (grew) {
    grew = false;
    for (const [name, j] of jobs) {
      if (after.has(name) || name === 'publish') continue;
      if (j.needs.some((n) => n === 'publish' || after.has(n))) { after.add(name); grew = true; }
    }
  }
  return { jobs, after };
}

test('nothing after publishing adds, replaces or removes a file of the release', () => {
  /* Releases are immutable: once one is out its files and its tag are fixed, and an upload after
     publishing fails. Two did exactly that until 2026-09-26 (the beta feed, twice). Every file goes
     on the draft, and the draft is checked for every file before it is published. */
  const { jobs, after } = releaseJobs();
  const publish = jobs.get('publish').text;
  const out = publish.indexOf('- name: Publish the draft');
  assert.ok(out > 0, 'publish has no step that publishes');
  const check = publish.indexOf('- name: Check the draft carries every file');
  assert.ok(check > 0 && check < out, 'the draft is published without being checked for every file first');
  assert.match(publish.slice(check, out), /mm-ci release-state missing/);
  const bad = [];
  const writes = /gh release (upload|delete-asset|delete)\b|--clobber|releases\/assets\/[^\n]*(DELETE|PATCH)|uploads\.github\.com/;
  for (const line of publish.slice(out).split('\n')) if (writes.test(line)) bad.push(`publish: ${line.trim()}`);
  for (const name of after) {
    for (const line of jobs.get(name).text.split('\n')) if (writes.test(line)) bad.push(`${name}: ${line.trim()}`);
  }
  if (/uploads\.github\.com|releases\/assets/.test(watchSource())) bad.push('mm-ci release-watch touches release files');
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('a job after publishing runs whatever another one did', () => {
  /* On 2.7.1 one failed step after publishing skipped every job after it: the mirror and the
     Discord post never happened. A job may wait for another to finish, never for it to succeed. */
  const { jobs, after } = releaseJobs();
  const bad = [];
  for (const name of after) {
    const j = jobs.get(name);
    const waits = j.needs.filter((n) => after.has(n));
    if (!waits.length) continue;
    const cond = (/\n {4}if: ([^\n]*)/.exec(j.text) || [])[1] || '';
    if (!/always\(\)/.test(cond) || !/needs\.publish\.result == 'success'/.test(cond)) {
      bad.push(`${name} waits for ${waits.join(', ')} and is skipped when that fails: its if needs always() and needs.publish.result == 'success'`);
    }
  }
  assert.ok(after.has('notify') && after.has('mirror-update') && after.has('antivirus'), 'the jobs after publishing are not where this test looks');
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('a post to Discord fails on a refusal, and asks again before it does', () => {
  /* curl without --fail exits 0 on any answer, so a deleted webhook answering 404 would have left
     the job green and the release unannounced, with nothing to say so. */
  const bad = [];
  for (const f of workflows) {
    read(f).split('\n').forEach((line, i) => {
      if (!/\bcurl\b/.test(line) || !/WEBHOOK/.test(line + (read(f).split('\n')[i + 1] || ''))) return;
      const call = `${line} ${read(f).split('\n')[i + 1] || ''}`;
      if (!/--fail/.test(call) || !/--retry\b/.test(call)) bad.push(`${f}:${i + 1} ${line.trim()}`);
    });
  }
  assert.deepEqual(bad, [], bad.join('\n'));
});

test('the gate checks what publishing will need, before anything is signed', () => {
  /* Every secret a job after publishing reads is handed to the preflight in the gate, so a missing
     or refused one stops the release while it is still a tag. */
  const { jobs, after } = releaseJobs();
  const gate = jobs.get('gate').text;
  const step = gate.slice(gate.indexOf('- name: Check that everything after publishing will work'));
  assert.match(step, /run: gpui\/target\/release\/mm-ci release-preflight\n/, 'the gate does not run the preflight');
  assert.match(gate, /actions: read/, 'the preflight cannot see whether the workflows it relies on are switched on');
  const needed = new Set();
  for (const name of after) for (const m of jobs.get(name).text.matchAll(/secrets\.([A-Z0-9_]+)/g)) needed.add(m[1]);
  const missing = [...needed].filter((n) => !step.includes(`secrets.${n}`));
  assert.deepEqual(missing, [], `read after publishing but not checked by the gate: ${missing.join(', ')}`);
});

test('what a release left undone is put right without anybody starting it', () => {
  /* 2.7.1 left the mirror on 2.7.0 for days: the run was red and nobody re-ran the job. */
  const text = read('release-watch.yml');
  assert.match(text, /workflow_run:\n\s+workflows: \[Release\]\n\s+types: \[completed\]/, 'the watch does not run when a release run ends');
  assert.match(text, /schedule:\n\s+- cron:/, 'the watch does not run on its own either');
  assert.match(text, /concurrency:\n\s+group: release-watch\n\s+cancel-in-progress: false/, 'two watches could repair the mirror at once');
  assert.match(text, /mm-ci release-watch --repair/, 'the watch looks and repairs nothing');
  const watch = watchSource();
  assert.match(watch, /behind\("--current"/, 'the watch does not bring the mirror up to date');
  assert.match(watch, /post_to_discord\(w, stable\)/, 'the watch does not send a post the release run did not');
  assert.match(watch, /virustotal\.yml\/dispatches/, 'the watch does not ask for an antivirus check nothing ran');
  assert.match(read('virustotal.yml'), /run-name: VirusTotal \$\{\{ inputs\.tag/, 'the watch cannot tell which release an antivirus run was for');
});

/**
 * Lines GitHub's YAML parser would refuse, found without a YAML library. A `run: |` block holds
 * every line indented deeper than its first one; a line less indented ends it, and has to be a key,
 * a list item or a comment of the level it falls back to. Text that is none of those makes the whole
 * file unreadable, and the workflow does not start at all.
 * @returns {string[]} "line: text" for each line that breaks the file
 */
function yamlShapeProblems(text) {
  const bad = [];
  let block = null; // { parent, content } while inside a block scalar
  text.split('\n').forEach((line, i) => {
    if (!line.trim()) return;
    const indent = line.length - line.trimStart().length;
    if (block) {
      if (block.content === null) block.content = indent > block.parent ? indent : -1;
      if (block.content >= 0 && indent >= block.content) return;
      block = null;
    }
    const body = line.trimStart();
    if (/\t/.test(line.slice(0, indent))) bad.push(`${i + 1}: a tab in the indentation`);
    const shaped = body.startsWith('#') || body === '-' || body.startsWith('- ')
      || /^[^\s#'"{[\]][^:]*:(\s|$)/.test(body) || /^(['"]).*\1:(\s|$)/.test(body);
    if (!shaped) bad.push(`${i + 1}: ${body.slice(0, 70)}`);
    if (/^(?:- )?[^#\s][^:]*:\s*[|>][-+0-9]*\s*(#.*)?$/.test(body) || /^- [|>][-+0-9]*\s*$/.test(body)) {
      block = { parent: indent + (body.startsWith('- ') ? 2 : 0), content: null };
    }
  });
  return bad;
}

test('actionlint reads every workflow in the required job, from a download checked against its hash', () => {
  /* The shape check below is this suite's own and knows one kind of break. actionlint parses the
     files as GitHub does, checks expressions and needs, and runs shellcheck on each run block. It
     sits in the `test` job, which every pull request and the merge queue have to pass. */
  const job = read('test.yml').split(/\n {2}windows:\n/)[0];
  assert.match(job, /- name: Check the workflows with actionlint/, 'nothing runs actionlint');
  assert.match(job, /ACTIONLINT_SHA256: [0-9a-f]{64}\n/, 'the binary is not pinned by its hash');
  assert.match(job, /sha256sum -c -/, 'the download runs without being checked against the hash');
  assert.match(job, /\.\/actionlint\b/, 'the binary is downloaded and never run');
  assert.doesNotMatch(job, /-shellcheck=(\s|$)/, 'the run blocks are not handed to shellcheck');
  assert.match(read('test.yml'), /\n {2}merge_group:/, 'the merge queue would not run it');
});

test('every workflow is YAML GitHub can read', () => {
  /* On 2026-09-26 an edit put a printf with real line breaks into release.yml: two lines at column
     zero in the middle of a run block. Every test above reads the file as text and passed; OpenSSF
     Scorecard could not parse it, and the next tag would have started no release at all, because
     GitHub refuses a workflow file it cannot read before running a single job. */
  const bad = [];
  for (const f of workflows) for (const p of yamlShapeProblems(read(f))) bad.push(`${f}:${p}`);
  assert.deepEqual(bad, [], bad.join('\n'));
  // and the check knows the break when it sees it: the step as it was merged
  const merged = [
    'jobs:',
    '  notify:',
    '    steps:',
    '      - name: Note in the release that it was announced',
    '        run: |',
    "          if ! grep -qF 'x' body.md; then",
    "            printf '",
    '',
    '<!-- announced in Discord -->',
    "' >> body.md",
    '          fi',
  ].join('\n');
  assert.deepEqual(yamlShapeProblems(merged), ['9: <!-- announced in Discord -->', "10: ' >> body.md", '11: fi']);
});

test('the program is analysed as well, and its crates are kept up to date without a new range', () => {
  /* In codeql.yml, so on every pull request: the code scanning rule holds one that lacks an analysis
     main has. #1221 moved this one to the night and could not enter the merge queue. The queue itself
     is the one place it may stay out of: it does not wait for this job, and deletes its branch first. */
  const rust = jobOf('codeql.yml', 'analyze-rust');
  const conditions = [...rust.matchAll(/\n {4}if: ([^\n]+)/g)].map((m) => m[1]);
  assert.deepEqual(conditions, ["github.event_name != 'merge_group'"], 'a pull request without it cannot merge');
  assert.match(rust, /languages: rust\n\s+build-mode: none\n/);
  assert.match(rust, /security-events: write/);
  const cargo = fs.readFileSync(path.join(ROOT, '.github', 'dependabot.yml'), 'utf8').replace(/\r\n/g, '\n')
    .split(/\n {2}- (?=package-ecosystem:)/).find((e) => e.startsWith('package-ecosystem: cargo')) || '';
  assert.match(cargo, /directory: \/gpui\n/, 'nothing proposes updates of the crates');
  // a 0.x crate breaks with a minor, which merges by itself (dependency-updates.yml)
  assert.match(cargo, /versioning-strategy: lockfile-only/);
});

test('no commit on main has its analysis cancelled by the next one', () => {
  /* One group per ref with cancel-in-progress cancelled the analysis of #134 and #145 when the next
     merge landed: a red cross on main that meant nothing, and a commit Scorecard's SAST check
     counts as never analysed. A pull request may still replace its own older run. */
  const text = read('codeql.yml');
  const block = (/\nconcurrency:\n((?: {2}[^\n]*\n)+)/.exec(text) || [])[1] || '';
  assert.match(block, /group: [^\n]*github\.sha/, 'commits on main share a group, so one waits on or cancels another');
  assert.match(block, /cancel-in-progress: \$\{\{ github\.event_name == 'pull_request' \}\}/, 'a push to main can cancel an analysis still running');
});

test('the old address is published only when pages/ changes, and never cancelled by the next push', () => {
  /* GitHub's own branch build ran on every push to main and cancelled itself when merges landed
     close together: #155 carries a red cross for a signpost that had not changed. */
  const text = read('pages.yml');
  assert.match(text, /push:\n\s+branches: \[main\]\n\s+paths:\n\s+- 'pages\/\*\*'/, 'the signpost is rebuilt on pushes that do not touch it');
  assert.match(text, /concurrency:\n\s+group: pages\n\s+cancel-in-progress: false/, 'a publish can cancel the one before it');
  assert.match(text, /actions\/upload-pages-artifact@[0-9a-f]{40}[^\n]*\n\s+with:\n\s+path: pages\n/, 'something other than pages/ would be published');
});


test('a step that waits on a package mirror gives up on its own', () => {
  /* On 2026-10-01 "Install xvfb" sat in apt-get update for two hours: a mirror took the connection
     and never answered, and a step with no limit waits for the job's six-hour one. The pull request
     looked stuck rather than failed, so nobody knew to run it again. */
  const missing = [];
  let seen = 0;
  // most steps call this one, which installs only what the image has not
  const script = fs.readFileSync(path.join(ROOT, 'tools', 'apt-missing.sh'), 'utf8');
  for (const line of script.split('\n').filter((l) => /^\s*sudo apt-get/.test(l))) assert.match(line, /Acquire::http::Timeout=\d+/);
  for (const f of workflows) {
    // a step starts at "- name:", "- uses:" or "- run:" and runs to the next one
    for (const step of read(f).split(/\n\s*- (?=name:|uses:|run:)/).slice(1)) {
      if (!/\bapt-get\b|apt-missing\.sh/.test(step)) continue;
      seen += 1;
      const name = (/^name: ([^\n]*)/.exec(step) || [])[1] || step.split('\n')[0];
      if (!/\n\s*timeout-minutes: \d+/.test(step)) missing.push(`${f}: ${name}`);
      if (!/Acquire::http::Timeout=\d+/.test(step.replace('tools/apt-missing.sh', script))) missing.push(`${f}: ${name} (apt waits on a silent mirror forever)`);
    }
  }
  assert.ok(seen >= 4, `only ${seen} apt-get steps found, so the split stopped finding steps`);
  assert.deepEqual(missing, [], `give these a timeout-minutes and Acquire::http::Timeout: ${missing.join('; ')}`);
});

test('every job gives up on its own, well before the six hours GitHub would wait', () => {
  /* A step that waits on a mirror has its own limit (above); the job around it did not. Every job
     but four ran with GitHub's default of 360 minutes, so anything that hung - a window that never
     closed, a network call nobody answered - left a check "pending" for six hours, which reads as
     "still running" on the pull request and blocks the merge queue behind it. Each job now says how
     long it may take, with room over what it really takes (a minute or two for most). */
  const missing = [];
  let jobs = 0;
  for (const f of workflows) {
    const lines = read(f).split('\n');
    const start = lines.indexOf('jobs:');
    if (start < 0) continue;
    let job = null;
    const check = () => {
      if (!job || job.reusable) return;
      jobs += 1;
      if (job.minutes === null) missing.push(`${f}: ${job.id} has no timeout-minutes`);
      else if (job.minutes > 360 || job.minutes < 1) missing.push(`${f}: ${job.id} waits ${job.minutes} minutes`);
    };
    for (const line of lines.slice(start + 1)) {
      if (/^\S/.test(line)) break;
      const id = /^ {2}([\w-]+):\s*$/.exec(line);
      if (id) { check(); job = { id: id[1], minutes: null, reusable: false }; continue; }
      if (!job) continue;
      const t = /^ {4}timeout-minutes: (\d+)/.exec(line);
      if (t) job.minutes = Number(t[1]);
      if (/^ {4}uses:/.test(line)) job.reusable = true; // a reusable workflow takes no timeout of its own
    }
    check();
  }
  assert.ok(jobs >= 30, `only ${jobs} jobs found, so the walk stopped finding them`);
  assert.deepEqual(missing, [], missing.join('\n'));
});

test('the fingerprint job writes to the branch the app reads, and to nothing else', () => {
  const root = path.join(__dirname, '..');
  const read = (p) => fs.readFileSync(path.join(root, p), 'utf8').replace(/\r\n/g, '\n');
  assert.match(read('gpui/crates/mm-core/src/catalog/fingerprints.rs'), /FP_URL[^;]*\/catalog-data\/fingerprints\.json/, 'the app reads another branch');
  const job = read('.github/workflows/fingerprints.yml');
  assert.match(job, /ref: catalog-data/, 'the job no longer checks out the branch the app reads');
  assert.equal(job.split('\n').filter((l) => /^\s*git push\b/.test(l)).length, 1);
  const pushStep = job.slice(job.lastIndexOf('- name:', job.indexOf('git push')), job.indexOf('git push'));
  assert.match(pushStep, /working-directory: data\n/, 'the push is not made from the catalog-data checkout');
  const codeCheckout = job.slice(job.indexOf('uses: actions/checkout'), job.indexOf('ref: catalog-data'));
  assert.match(codeCheckout, /persist-credentials: false/, 'the code checkout keeps credentials a push to main could use');
  assert.doesNotMatch(codeCheckout, /ssh-key/, 'the code checkout carries the deploy key');
});

// 2026-12-24: mac-v6.3.0 was the newest release, and the update rehearsal looked in it for a Windows installer
test('the release to update from is never the one that holds only the Mac files', () => {
  for (const f of ['gpui.yml', 'release.yml']) {
    const text = read(f);
    const picks = text.split('\n').filter((l) => l.includes('last=$(gh release list'));
    assert.equal(picks.length, 1, f);
    assert.ok(picks[0].includes('startswith("v")'), f);
  }
});

test('the pull request judges run from the default branch and never hold a write token on pull_request', () => {
  for (const f of ['cla-sign.yml', 'cla-remind.yml']) {
    const text = read(f);
    assert.ok(!/\n {2}pull_request(_target)?:/.test(text), `${f} runs on a pull request with a token that can write`);
    assert.ok(!/ref: \$\{\{ github\.event\.(pull_request|workflow_run)\.head/.test(text), `${f} checks out the pull request`);
  }
  const cla = read('cla.yml');
  assert.ok(!/contents: write|pull-requests: write/.test(cla), 'the check on the pull request has a token that can write');
  assert.match(cla, /ref: \$\{\{ github\.event\.repository\.default_branch \}\}\n\s+path: judge\n/, 'cla.yml does not build its judge from the default branch');
  assert.match(cla, /run: judge\/gpui\/target\/release\/mm-ci cla check\n/, 'cla.yml does not run the judge built from the default branch');
  const pr = read('pull-request.yml');
  assert.match(pr, /ref: \$\{\{ github\.event\.repository\.default_branch \}\}\n\s+path: judge\n/, 'pull-request.yml does not build its judge from the default branch');
  assert.match(pr, /run: judge\/gpui\/target\/release\/mm-ci pr-test-rule\n/, 'pull-request.yml does not run the judge built from the default branch');
  // a job that runs a pull request's code could leave a program of its own under a key it can write
  for (const f of workflows) {
    for (const step of read(f).split(/\n\s*- (?=name:|uses:|run:)/).filter((x) => x.includes('mm-ci-judge-'))) {
      const uses = /uses: (actions\/cache\S*)@/.exec(step)?.[1];
      assert.equal(uses, f === 'main-cache.yml' ? 'actions/cache' : 'actions/cache/restore', `${f} keeps the judges' program`);
    }
  }
  assert.ok(read('main-cache.yml').includes('mm-ci-judge-'), 'nothing keeps the judges a program, and every pull request builds it');
});
