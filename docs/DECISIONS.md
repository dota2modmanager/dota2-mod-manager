# Decisions, gaps and repeated claims

Reviews of this repository, by people and by models, keep arriving with the same three problems.
They file a deliberate trade-off as a flaw. They miss a real weakness because nothing points at
it. They repeat something that was true in August and stopped being true in September.

So this file carries three lists: what was decided on purpose and what the alternative cost, what
is genuinely missing, and which claims keep coming back with the command that settles them.

**Every entry ends with a check you can run.** Nothing here asks to be believed. If a check
disagrees with what is written above it, the check is right and the text is stale, and an issue
saying so is welcome.

Until 2026-11-15 two tests held the countable claims here to the code. They went with the rest
of the suite that tested wording rather than the app, so the check under each entry is now the
proof, and `test/repo-shape.test.js` still fails when a link in this file points at a file that is
gone. The date below records when the whole file was last read against the repository.

Last gone over on 2026-10-14, at version 2.11.0.

---

## Decided on purpose

### The linter looks for code that cannot run, and never for style

`eslint.config.js` turns on `no-undef`, `no-unused-vars` and about fifteen other rules that all
answer one question: will this line throw the first time somebody reaches it. No formatting
rules, no opinions about spacing or quotes. `.editorconfig` covers indentation and
`.gitattributes` covers line endings, and nothing enforces shape beyond that.

That split is the whole decision. A full style config would produce a reformatting commit nobody
can review, and a CI gate that fails on spacing teaches people to skim CI - and a lint run people
skim is worth nothing on the day it has something to say. This one had something to say on the
day it arrived: it named two live bugs, one of which had already shipped in two releases.

Until 2026-09-10 there was no linter at all and this entry argued for that. What changed it:
splitting a file left a call to `blocked('install')` in a module where `blocked` was not, every
test passed, and nobody could install a mod in 2.6.5 or 2.6.6.

*Check:* `npm run lint`, `eslint.config.js` for the rule list, and `.github/workflows/test.yml`,
where it runs before the suite.

### The app ships no npm dependencies

Since 4.0 the app is Rust, and the crates it is built from are listed in `Cargo.lock`. Nothing from
npm reaches a user's machine: `adm-zip` and `meshoptimizer` serve the tests and the tools, and
`eslint`, `typescript`, `fast-check`, `axe-core` and `@tauri-apps/cli` (which builds the installer)
only build and check it. The VPK reader and writer, the
KeyValues parser, the zip guards, the mirror logic and the update checks are written here,
because every dependency is a stranger with write access to a game folder on tens of thousands
of machines. That is a bias rather than a ban: a pull request adding one has to say what it
replaces and why writing it here is worse.

`meshoptimizer` was added on 2026-10-31 to make a persona's items as big as its body
(`crates/mm-core/src/models/model_scale.rs`). Most of the game's item models keep their vertices in meshopt's vertex
codec, 107 of the 168 buffers the five scaled personas' items have, and a position cannot be
changed without decoding the buffer and encoding it again. The codec is Valve's own choice and has
one reference implementation, this package, by its author: a decoder written here would be a
second implementation of a format whose only test is whether the game draws the result, and an
encoder would be two. It has no dependencies of its own, and the app uses its decoder and encoder
and nothing else.

`qrcode-generator` was added on 2026-11-03 for the QR code on a preset's picture (issue #433).
It is built into the window, has no dependencies, makes no network call and writes nothing: it
turns the preset's link into a grid of dark and light squares. A QR encoder is Reed-Solomon codes,
forty sizes and eight masks, and a mistake in one only shows as a phone that cannot read it.

`three` and `@types/three` were added on 2026-11-03 for the 3D preview of a hero in the item
builder (issue #417). three.js reads the GLB the toolchain exports, plays the body's idle and
draws it with WebGL; the models never leave the computer, and the library makes no network call.
A glTF loader, skinning, an orbit camera and physically based lighting are each a project of their
own, and the window loads the 640 KB with `import()` only when someone opens the preview.

`dota-loadout` is bundled by Vite from a local npm package in `vendor/dota-loadout`.
The bundled version is based on 0.1.0. It replaces the independent approximate particle renderer: three.js supplies
WebGL, loaders and geometry, but not Dota's particle operators, snapshots, material
semantics or attachment rules. The desktop adapter is TypeScript; the library runtime
is retained in JavaScript, with MIT notices and the import provenance alongside it.
Both the dressed hero and recolor preview use it. The renderer receives only local
resource packets over IPC; it never loads models from the upstream hosting service.


`eslint` was added on 2026-09-10 and is the one case where writing it here would have been the
wrong answer. Two releases shipped in which no mod could be installed, because splitting a file
left a function call pointing at a function that had stayed behind. Every test passed: they read
the files as text, or never loaded a module that needs Electron. `no-undef` names that in under
a second, and a scope analyser is exactly the kind of thing not to write by hand - the version
attempted here first reported 240 problems, of which one was real.

`typescript` was added on 2026-09-16 for the same kind of reason, when the app was still plain
JavaScript: it read the JSDoc already written here and said where the code and its own
documentation disagreed. Its first run found a `require` that had never resolved, which had been
answering two features with "Cannot find module" for as long as they existed, and three functions
whose JSDoc described a different signature than the code below it. Inferring types across thirty
thousand lines is not something to write by hand either. Since then the main process and the window
have become TypeScript themselves (below), and the count of what is left, per file in
`.github/typecheck-baseline.json`, is zero; `tools/dev/typecheck.mjs` refuses a run where it grows.

`fast-check` was added on 2026-09-20, and it replaces something written here rather than adding a
habit. The parsers were already fuzzed with generators of our own (`tools/dev/fuzz-parsers.mjs`,
`crates/mm-core/src/formats/safe_zip.rs`), and those have one flaw that cannot be written around cheaply: when
they find something they hand over the four kilobytes of rubbish that broke it instead of the two
bytes that mattered. fast-check shrinks a failure to the smallest input that still fails, which is
the difference between "an archive broke it" and "a name of one dot breaks it". Its properties are
in `crates/mm-core/src/formats/vpk.rs`, and the first of them already earns its keep: our hand-written crc32
is checked against `zlib.crc32` on random bytes rather than on the cases somebody chose.

`axe-core` held the window to WCAG in the Electron simulator from 2026-10-11 and went with it in
4.0; on 2026-11-15 the keyboard and screen-reader work went too, since nobody installs Dota mods
without a mouse.

It also flips a check on the OpenSSF Scorecard, which recognises fuzzing in JavaScript only
through a short list of libraries and not through generators of our own. That is a real reason and
not the reason: the shrinking is.

Seven more came on 2026-09-27 with the decision below, `axe-core` on 2026-10-11 (above), `qrcode-generator` on 2026-11-03 and `three` with `@types/three` the same day (above), `dota-loadout` for the Studio renderer, and `@tauri-apps/cli` on 2026-11-14 for the Tauri shell's installer, eighteen
devDependencies in all. `vite` and
`@vitejs/plugin-react` build the window's page. `react`, `react-dom` and `motion` are written into
that page once a screen imports them, which makes them part of the app in every sense but the
installer's: Vite copies their code into `out/renderer-tauri`, and the packages themselves stay behind.
`@types/react` and `@types/react-dom` only check it. The facts block in the README names which of
them the window imports (`tools/dev/gen-doc-facts.js` reads `renderer/` for that).

*Check:* `node -e "const p=require('./package.json');console.log(p.dependencies,p.devDependencies)"`
and `npm run typecheck`

### Valve's `vpk.exe` is deliberately absent

It is proprietary, and a project that bundles it is not open source in the sense a code-signing
programme means. Reading and writing VPK archives is this repository's own code.

*Check:* `crates/mm-core/src/formats/vpk.rs`, and `crates/mm-core/tests/vpk.rs`, which runs the writer against the reader.

### The window is built by Vite, in TypeScript and React

Until 2026-09-27 the renderer was plain JavaScript with no build step, so that a reviewer reading
renderer/app.js read the program itself. That cost more every month. The catalog screen reached
1,699 lines and the library 1,374, a redesign meant editing strings of HTML inside them, and an
animation meant timing code written by hand. The size budget stopped the growth; it could not
undo it.

The page is now built by Vite into `out/renderer-tauri`, and every screen is TypeScript and React, with
Motion for animation: one component per file, and no new file past 300 lines. The screens moved one
at a time, and the last of them on 2026-10-02.
Types catch a wrong property before a run does, and the model that writes most of this code makes
fewer mistakes in TypeScript and React than in anything else, because that is what it has read the
most of.

Tauri was weighed and not taken. On Windows its window is the same Chromium, but its back end is
Rust: the VPK writer, the patcher and everything else that writes to a game folder would be
rewritten, with the 900 tests of the time and the release pipeline, to make a 108 MB download about ten times
smaller. 97% of downloads are the Windows installer, and nobody has asked for a smaller one.

The build had to show first that it costs nothing. The same window built by Vite and loaded as
written, on the same Electron, three runs each in the sandbox, alternating: opening Heroes (611
cards), scrolling 14,400 px, a search and memory came out the same within noise, about 40 ms,
150 fps, 190 ms and 690 MB for both. Each screen that moves is measured the same way before it
reaches `main`.

The uninstall window still loads `renderer/uninstall.html` as written. The documentation site
under `site/` is a separate package, built by Astro.

*Check:* `node tools/dev/ui-build.mjs`, `vite.config.mjs`, and `src-tauri/src/window.rs`, which names the only page the
window loads.

### The documentation site lives in this repository

The site's numbers come from the app's own version and from the catalog at build time, so a page
cannot claim a version the repository does not have. Typed-in numbers had already drifted once,
in August 2026, when the landing said 1,150 mods against a catalog holding 1,090.

*Check:* `site/src/lib/stats.ts`, and the fact sheet at <https://dota2modmanager.com/facts/>.

### The catalog job commits to a branch of its own

A workflow checks the upstream catalog every thirty minutes and writes what it found:
`fingerprints.json`, `hero-index.json`, and the site's hero and category data with the mod
previews. Until October 2026 it committed them to `main`, more than a quarter of all commits,
through a deploy key on the branch rule's bypass list. Those commits went through no pull request,
which is what OpenSSF Scorecard's Code-Review check counts against, and the bypass is what its
Branch-Protection check reads as a rule that does not hold for everybody.

Since 2.8.0 it commits to `catalog-data`, a branch that holds those files at the same paths and
nothing else. The app reads `fingerprints.json` from there, the site's mirror copies it from
there, and the site build copies the rest in before it builds. Copies of the app before 2.8.0
read the file from `main`, so for the first days after that release the job wrote it there too.
That stopped on 2026-10-07: the job no longer writes to `main` at all, the deploy key came off
the bypass list, and `main` holds code and documents only. The copies on `main` stay as they
were that day, so a copy that never updates keeps reading them and still runs: it only stops
recognising mods added to the catalog after that.

*Check:* `crates/mm-core/src/catalog/fingerprints.rs`, the `FP_URL` constant, `ref: catalog-data` in
`.github/workflows/fingerprints.yml`, which pushes from the catalog-data checkout only.

### The catalog job commits every thirty minutes, and its commits stay readable

The job above commits when the catalog moved. They are not squashed away and the interval is not
lowered: freshness is the point, and since 2026-09-08 the files are written one record per line
with a subject naming what arrived or left, so the commits can be read like any other. They live
on `catalog-data` now, and `git log catalog-data` reads them.

*Check:* `git log --oneline catalog-data` for the subjects, `tools/catalog/json-lines.js` and `tools/catalog/index-delta.js`
for how they are produced.

### Dota's builds are read from GameTracking-Dota2, and only by this repository's checks

Dota build 6946 (2026-10-07) renamed the search-path key the language folder is mounted by,
`Game_Language` to `Game_AudioLanguage`. Search-path patches written before it kept the old name,
and mods in the language folder stopped loading behind them. SteamTracking's
[GameTracking-Dota2](https://github.com/SteamTracking/GameTracking-Dota2) had the change in a
public commit within the hour. This project heard about it from a Discord announcement that
evening.

So the project reads that repository instead of building a tracker of its own. It is the one
public source with every build as text: the `pak01` listing with CRCs, `gameinfo.gi`, the strings
of the binaries, a commit per build. SteamDB has build numbers but no file contents and no API.
Fetching the depots in CI ourselves would put a Steam account into a workflow secret.

Only the checks depend on it: the [Dota updates](https://github.com/dota2modmanager/dota2-mod-manager/issues/225)
issue and `npm run dota:diff`. The app reads the game on the player's disk and never asks
GameTracking anything: the patch is rebuilt from the `gameinfo.gi` it finds there, and the
pre-patch mark works from the game's own index. If GameTracking stops, the issue goes quiet and no
player notices.

GameTracking states no licence. Nothing from it is copied into this repository. The tools read it
over the network, and the issue quotes counts, folder names and the few search-path lines that
changed.

*Check:* `tools/mods/dota-diff.mjs`, `tools/ops/dota-watch.mjs` and `.github/workflows/dota-watch.yml`
are the only code that reads GameTracking, and nothing under `crates/mm-core/src/` names it.

### The source is mirrored, and the workflow does not name where

A copy of `main` and every tag goes to <https://gitlab.com/TheFleece/dota2-mod-manager>. This is
a Dota modding tool: the realistic ways it disappears are a takedown, a suspended account, or a
decision about the catalog it installs from, and none of those give notice. The mirror carries no
issues and no merge requests, because it is a copy rather than a second place to work.

The workflow does not name the host. A mirror was set up on Codeberg on 2026-09-08 and stood down
the same day, when their terms of use turned out to ask projects written with heavy use of
language models not to host there, and moving cost a code change it should not have cost. It now
pushes wherever the `MIRROR_PUSH_URL` secret points and exits green saying nothing is configured
when it points nowhere, so the next move is a secret and not a commit.

*Check:* `git ls-remote https://gitlab.com/TheFleece/dota2-mod-manager.git`, which needs no
account and should answer with the same commit on `main` and the same tags as this repository.

### This project is written with Claude Code, and says so

Since the first commit, on 20 July 2026. Commits carry a `Co-Authored-By` trailer, `README.md`
has a section about it above the dependency table, and `AGENTS.md` asks anyone sending a change
to keep the trailer on theirs.

Two entries used to stand here instead. One explained why eleven commits from August had a
trailer nobody had cleaned out of them. The other said that working with an assistant was
"stated rather than hidden", while `AGENTS.md` on the same day asked contributors not to state
it. Together they read as a project embarrassed by a tool it uses every day, which was never the
position and is not worth the room.

So nobody has to open a review with "was this AI-generated". Yes, it is on the front page, and
every question worth asking after that one is answered elsewhere in this file with a command.

*Check:* `git log --grep='Co-Authored-By' --format='%h %ad %s' --date=short`, the "Written with
Claude Code" section of `README.md`, and **Attribution** in `AGENTS.md`.

### Every change reaches `main` through a pull request, the maintainer's own included

Until 15 September the maintainer pushed straight to `main`, on the grounds that a solo project
gains nothing from reviewing itself in a web form. What it gains is the gate. Four releases went
out in one evening on 10 September, and 2.6.11 was built from a commit whose suite was red. The
ruleset now requires a pull request and every check in `.github/required-checks.json`.

Since 17 September it also requires a CodeQL result with no new alert at High or higher. Pull
request #62 had merged itself the day before with one, because the rule asked for the analysis to
run and nothing about what it found. Nothing bypasses the rule: the catalog bot's deploy key was
the one exception until 2026-10-07, when its commits moved to the `catalog-data` branch (above).

From 23 September to 2 October it also required an approving review from a maintainer who did not
write the change, and a fresh one after every new push. A second maintainer had joined, and OpenSSF
Scorecard's Code-Review and Branch-Protection checks measure exactly that. It cost more than it
caught. One person writes nearly all of the code, so every change waited a day or more for the
other maintainer, and a conflict fixed after an approval threw that approval away: the same pull
request was approved two and three times before it merged. Since 2 October no approval is
required. The checks above still gate every merge, a pull request is still the only way into
main, and a change from outside the project still needs a maintainer to merge it. The two
Scorecard checks that count approvals score lower for it, and that is the price.

A pull request also goes through a merge queue since the repository moved into an organization,
which is where GitHub offers one. The queue puts the change on top of the newest main, runs the
required checks there once more, and only then lands it. That is what lets the rule require a
branch to be up to date without the cost it had before: the catalog bot pushed to main several
times a day until 2026-10-07, every merge still moves main, and without the queue every open pull
request would have to be updated and rerun by hand after each of them. A probe repository showed a pull request left behind by such a push
going through the queue on its own, with CodeQL, the code scanning rule and a skipped
pull-request-only check in the way.

The same day the release gate started refusing a tag on a commit that is not on main. Checks run
on pull request branches as well, so without that a tag on a green branch that never merged
would ship it.

*Check:* `curl https://api.github.com/repos/dota2modmanager/dota2-mod-manager/rules/branches/main`, which
needs no token, or `gh api repos/dota2modmanager/dota2-mod-manager/rulesets`. `tools/ops/radar.mjs` compares
that answer with `.github/required-checks.json` every morning and reports a rule that drifted.
Note that `gh api repos/dota2modmanager/dota2-mod-manager/branches/main/protection` answers **404 Branch
not protected**, because this is a ruleset and not classic branch protection. Reviewers have read
that 404 as an unguarded branch.

### The coverage numbers are a floor, not a target

Superseded on 2026-11-15: the suite keeps only the tests that guard a user's game, files, update
or window, or a bug that already happened once, and the coverage floor, the size budget and the
mutants went with the rest. They held the suite to numbers, and every refactor spent its time
moving the numbers instead of the app. What follows is how it stood before.

They sit just under what the suite reaches, so the gate does not fail on the state it was written
in and does fail the moment somebody adds code nothing exercises. Node only reports files a test
loaded, so a module with no test at all is invisible here rather than counted as zero. The gate
holds the line; it does not claim the line is where it should be.

*Check:* the `test:coverage` script in `package.json`, and the comment above the step in
`.github/workflows/test.yml`.

### The catalog is verified, and the key was pinned later than it arrived

`crates/mm-core/src/catalog/catalog_signature.rs` checks an ed25519 signature over every catalog file the app reads, so
a proxy handing over a rewritten `mods.json` fails here rather than at the point where somebody's
machine acts on it. The catalog's author holds the private half.

The key arrived on 2026-09-09 and was pinned on the 10th. In between, the catalog published its
data and its signatures in separate commits, which left one to eight minutes after every update
where the published files disagreed with their own signatures - indistinguishable here from an
attack, and really a bot that had not run yet. Existing users would have kept their cached
catalog; anyone installing the app in those minutes would have had none at all, about five times
a day. The author now writes data and signatures in one commit, so the disagreement has no moment
to happen in.

The whole chain this belongs to - what carries a proof, what each failed check costs, and what
none of it covers - is written out in [ARCHITECTURE.md](ARCHITECTURE.md) under "Who is allowed
to have written this".

*Check:* `crates/mm-core/src/catalog/catalog_signature.rs`, `crates/mm-core/src/catalog/catalog_signature.rs`, and, in the catalog's own
repository, [update-catalog.yml](https://github.com/h6rd/Dota2PornFxWeb/blob/main/.github/workflows/update-catalog.yml),
where one `git add` stages the data and the signatures.

### The switches this project can pull are signed too, and a failed check ignores them

`config/app.json` can turn a feature off after a release and put a notice in front of everyone
who opens the app, and it travels the same public proxies as everything else. It is signed with a
key of this project's own, pinned in `crates/mm-core/src/catalog/remote_config.rs`.

A copy that does not verify is treated as no file at all, which is what that module already does
with every other failure. Refusing to start would be the wrong trade: the worst an attacker gets
from breaking the signature is that the notices stop arriving, and dropping the request achieved
that already. What they no longer get is to put words on the screen in this project's name.

*Check:* `crates/mm-core/src/catalog/remote_config.rs`, which fails the build when the committed file
and its signature disagree - the failure an unsigned edit would otherwise cause in silence, on
the day somebody reached for a switch and it did not work.

### The hero bases are signed, by a key of their own

*Superseded on 2026-12-04:* the app makes every base from the player's own game files
(`crates/mm-core/src/arcana/game_base.rs`) and downloads none. The store, its key and the manifest
tool are gone; the app deletes the bases it downloaded before. What follows is how it worked.

Since 2.13.0 the item builder puts on arcanas, personas and some immortals that J0nathan550
compiled again by hand, downloaded the first time somebody picks one. Until 2026-10-30 the app
listed them from his repository's git tree: each file was checked against its hash, but whatever
was pushed to `main` reached everybody who picked that arcana, with no signature of ours.

Now the repository is the organisation's (`dota2modmanager/hero-base-fixes`, renamed because it
fixes more than arcanas), and the app takes the list of bases only from `manifest.json` with a
good signature in `manifest.json.sig`, against a key pinned in `crates/mm-core/src/arcana/arcana_base_store.rs`. Every
file is still checked against its hash in that list, so the list and the files can both travel
the mirrors. A push without the key changes nothing anybody downloads: the list from last time
stays, and the bases already here keep being built with. The tree is no longer read at all: a
list nobody signed is no list, and dropping it took api.github.com out of the path.

The key is not the catalog's. The catalog's author holds that one, and these files are not his
to vouch for; J0nathan550 compiles them and holds this one. Pinning a commit in the app was the
other way, and was turned down because every fix would then wait for a release.

*Check:* `crates/mm-core/data/arcana-bases.json`, where every row is `"game": true`.

### Anonymous usage statistics, on by default, with the switch and the JSON in plain sight

Until December 2026 this entry said the app collects nothing and has no opt-out because there is nothing to
opt out of. That held while the people asking for help could also say what broke. By the end of
2026 most complaints in Discord came without a version, a screenshot or a report, and nobody could
say how many people still ran a version with a known bug. The maintainers asked in
#dev-mod-manager on 2026-11-24, and the thread that followed raised no objection.

So the app now sends one small JSON a day (`crates/mm-core/src/app/telemetry.rs`): a random install
number, version, system, language, mod counts, the public keys of catalog mods that are on, item
builder picks per hero, and calls per function by name. It names nobody: no Discord ID, no paths,
no names of the user's own mods, no log. The server keeps a keyed hash of the address only for its
rate limit.

What makes this acceptable rather than a quiet phone-home:

- one switch per kind in Settings → Privacy, named on the one-time notice after the update. The
  notice has one button, *Continue*, and does not close on Escape: it is read once and says where
  the switches are, rather than asking a question with only one answer;
- *What is sent* shows the exact JSON that goes next;
- only builds the release workflow makes send anything, never a self-built one or the sandbox;
- the signed remote config can switch it off for everybody;
- the daily totals are public (`report.dota2modmanager.com/stats`).

Opt-in was turned down: a statistic only the most engaged users switch on describes them and not
the people whose problems it is meant to find.

The full problem report stays manual: *Report a problem* sends only when the user presses *Send*
(`crates/mm-core/src/owner/owner_report.rs`). A crash of the app sends a short report on its own at
the next start (the error, the statistics' JSON, the end of the log without the home folder), on by
default and off in Settings → Privacy. It carries no game path, settings or screenshots: those are
what the user decides to send, the crash is what we need to fix.

*Check:* `PRIVACY.md`, the field list in `telemetry.rs`'s `payload` and its test
`the_ping_has_exactly_these_fields`, and `readPing` in `tools/ops/report-worker/worker.mjs`, which
drops any field it does not know.

### The catalog's preview images live in the R2 bucket, not in git

Decided 2026-11-19, replacing "The catalog's preview images are committed, and stay committed".
`site/public/mods/` had grown to 1,584 files on `main` and kept growing on `catalog-data`, in a
repository that keeps every version of every file: most of a 133 MB pack. They are in the bucket
now, under `site/mods/`, and git holds none of them.

The public addresses do not change, which was the reason the old decision gave for keeping them.
The bucket is where the files are kept, not where the site points: the site build downloads them
into `site/public/mods/` (`tools/catalog/site-previews.mjs pull`), so every page still shows
`/mods/<file>` on our own domain, and what search engines indexed stays where it was. The catalog
job sends each new picture up (`push`) after it rebuilds the pages. The cost is that a site build
needs the bucket to answer, the same bucket every mod download already needs; a build that cannot
get every picture fails instead of deploying pages with holes in them.

*Check:* `git ls-files site/public/mods` prints nothing; `node tools/catalog/site-previews.mjs pull`
fetches what the page data names.

### TypeScript stays on 5.x, for its compiler API

The type check here is not a compiler step for the main process: nothing is emitted, and Node
strips the types when it loads a file (below). `.github/typecheck-baseline.json` holds the count of
errors, which is zero, so it can only stay there.

On 2026-09-22 TypeScript 7, the Go rewrite, took the tree from 66 known errors to 303, nearly all
of them `Property does not exist on type 'object'` in JSDoc, and taking it meant writing out those
shapes first. That reason is gone. Measured again on 2026-10-14, now that the code is TypeScript:
7.0.2 checks all four projects with no errors, the main process's 304 files in a tenth of a second.

What held it back was that 7 has no stable compiler API, and two tests parsed source through
`ts.createSourceFile`. Both were removed on 2026-11-15; until the bump is tried again, moving to 7
is a piece of work rather than a dependency bump, so the bot is told to stop
offering the major version until somebody does it.

*Check:* `.github/dependabot.yml`, the `ignore` block for the app's dependencies, and
`npx -p typescript@7 tsc -p test/tsconfig.json --noEmit`, which prints nothing.

### The main process is TypeScript, with no build step

Superseded in 4.0: everything behind the window is Rust (`src-tauri/`, `crates/mm-core/`). What
follows is how it stood from 2026-10-01.

Every file of the main process is TypeScript since 2026-10-01, the entry included: package.json
starts src/main.ts. Nothing compiles it. Electron 45 runs on Node 24, which strips the types
itself when it loads a `.ts` file, and it does so from inside `app.asar` as well: checked with a
packed test app before the first module moved, and again with the installer built from the last
one, which installed, switched and removed a mod through the window. So the installer, the updater
and the release pipeline see the same kind of files they always did, and there is no build output
that can drift from the source.

That rules some TypeScript out. Only syntax that can simply be erased is allowed (no enums, no
namespaces, `erasableSyntaxOnly`), and imports name the `.ts` file, because that is the path Node
loads. The modules are ES modules, and `package.json` says so, so Node reads each one once
instead of trying CommonJS first. A CommonJS `.ts` file has no way to type a `require` without
syntax that would need compiling.

The compiler is also the lint for these files. `eslint.config.js` reads the JavaScript; for the
TypeScript, `test/tsconfig.json` turns on what strict leaves out: a name nobody reads, code nothing
reaches, a switch case falling into the next. Adding `typescript-eslint` instead would be a second
parser for rules the compiler already holds.

The preload bridges stay JavaScript, because Electron runs them in the sandbox as CommonJS before
the page. The tools and most tests stay JavaScript too. Neither ships, and rewriting them would be
a diff nobody can review for no change in what runs. The exception is the tests of a module: they
are `.test.ts` importing it, because Node's coverage leaves out a `.ts` file that was only ever
loaded through `require`, and a module tested that way would drop out of the coverage baseline
without anything else changing.

*Check:* `renderer/tsconfig.json` and `test/tsconfig.json`, both strict and with nothing in the
baseline, run by `npm run typecheck`; `ls crates/mm-core/src/*.js` finds nothing.

### Simplified Chinese is kept by the people who wrote it, and falls back to English

The project writes Russian and English itself, and a string without its English twin fails the
build (`tools/dev/check-i18n.js`). Simplified Chinese arrived on 2026-10-14 from a contributor,
[#240](https://github.com/dota2modmanager/dota2-mod-manager/pull/240), who keeps it up on a best-effort
basis, about once a week. Nothing here waits for them: a string with no Chinese yet shows in
English, in the window, in native dialogs and in the removal window, and never as an empty label
or a key. Cosmetic names are read from the player's own game in Chinese where Valve has one, and
catalog titles and guide text from the contributor's dictionaries, which only display and never
change what is installed or where a link goes.

*Check:* `translation` in `renderer/i18n.js` and `t` in `crates/mm-core/src/app/i18n.rs` for the fallback, and
`crates/mm-core/src/app/i18n.rs`, whose tests check Chinese coverage and placeholders.

### The window's languages are one list, and a further language falls back to English

Since 2026-12-05. The languages are named once on each side, `UI_LANGS` in `renderer/i18n.js` and
`Lang::ALL` in `crates/mm-core/src/app/i18n.rs`, and `test/languages.test.ts` holds the two to the
same codes. The pickers, the settings list and what the core reads all come from those lists.
`Lang::valve()` gives the game's own name for each language (`schinese`, and for later ones
`latam` or `brazilian`, which are not the codes), so cosmetic names and the item builder's game
words are read from the player's game in any window language, not only in Chinese.

A further language is a table on `window.L10N` (strings keyed by the Russian, plural words per
`Intl.PluralRules` category) and one in `util/data.rs` for the core. It follows the Chinese rule:
what it has not translated shows in English, so a pull request is still written in Russian and
English only. Which languages ship, and who keeps them current, is decided through the
translation platform (CONTRIBUTING), not in a pull request that adds a language whole.

*Check:* `node --test test/languages.test.ts`, and `cargo test -p mm-core i18n`.

### Hero items go in as files, and the item table keeps only what files cannot do

Decided on 2026-11-06. A pick from the item builder is a pak in the language folder. The game reads that folder by itself, so nothing of the game's is edited and no permission is asked.

The table needs `gameinfo_branchspecific.gi` patched and signed in `dota.signatures`. A pak needs neither. A pick was already mostly files: its model under the stock path, its swapped particles, sounds and pictures. The block in the table added four things, and three of them fit in files:

| The table said | A file says |
|---|---|
| `particle_create` | `particle_cfg_list` in the wearable's key values, the mechanism 68 of the game's own models use |
| `model_skin` | the material set made the model's default |
| `activity` | the hero body with the modifier taken off, one body per hero for all picks |
| the rest (`TABLE_ONLY` in `crates/mm-core/src/schema/item_files.rs`) | nothing yet |

An added effect also has to reach the item's surface. Calvin's constructor at dota-studio showed how: hitboxes from the item's vertices and a copy of the effect that starts on them. We use the idea, not his code. `crates/mm-core/src/models/model_hitboxes.rs` and `crates/mm-core/src/models/particle_surface.rs` were written from the game's files. His way of merging items into the hero's body stays out for a pick as it is: he reports bone conflicts on some items, a wearable under a stock path has none, and a merged body would lose the item's own motions and hide rules.

A pick with an effect the person added is the exception: there the item is sewn into the body as his constructor does (`crates/mm-core/src/schema/item_in_body.rs`), with the boxes as a set of that pick alone (`mm_fx_<token>`, a copy of the effect under `particles/mm_fx/<token>/`), so two items sewn into one body each keep their own effect. The item's stock path is left with nothing to draw. Its points (attachments) go in under names of its own (`mm_<token>_<name>`, as his tester build namespaces them) and its own particles are copied to look for them there: by the old names they found the body's point of that name, and an arm's effect sat in the head.

Some items keep their own model and carry the effect there, with a set of their own just the same: one that moves by itself (a clip other than its bind pose, or cloth: the simulation lives in the item's PHYS and the body would not run it, so it would stand still in a match as it does in the loadout), one with morphs, an arcana, and one that changes the hero's motions, model or ability effects (`activity`, `entity_model`, `hero_model_change`, `particle`, a persona: sewn in, such items broke in a match while the lobby showed them whole). Of the game's 10 134 paid items with a model, 7 263 go in plain. Crownfall's feathers keep their own motion instead of being locked to a box, as his constructor learned for Ravenblight's petals. A pick whose models do not join keeps its effect on itself, as before. An added effect goes on any item; the user chose that on 2026-11-17 over the narrower rule of the day before. A courier's effect (its system under `particles/econ/courier/`: Ethereal Flame, Trail of Burning Doom, Touch of Frost) is not the item's: a courier wears it on its whole body, so it goes as it is on the hero's body and its free mount, as his constructor puts all of them on the hero, and the item stays as it is (user, 2026-11-17).

What stays on the table: a slot with no stock model, a second model (`additional_wearable`), hidden hero parts (`bodygroup_visibility`), item scale, kill effects, the game's non-hero looks, personas, and mods that carry item blocks. A pick with such a part still goes in, and the window counts it as waiting for the table.

Someone who already allowed the table stays on it. New picks with the table off go as files. Moving everyone is a later step, after enough items have been compared in the game.

*Check:* `crates/mm-core/src/schema/item_files.rs` for what a pick's block asks of its files, and `npm run dota:bench -- --vpk <the pak> --hero axe` for the real game.

### The anti-cheat notice is rewritten, and there is no switch for it

When Dota cannot verify the game before matchmaking, Valve's window says the anti-cheat "was
unable to verify that your machine is secure". Players with mods read that as a ban coming, open
issues with a screenshot of it, and the usual cause is a damaged install or a Steam that needs a
restart. The app replaces the four strings of that window with text that says what to do,
in all 28 languages the game ships, through its own `pak64` in the language folder.

It has no setting. A switch would be one more thing to explain for text that only ever says what
to do next, and turning it off would put back the wording that caused the issues. The pak is
never listed as a mod either, so nobody removes it by accident; the site says it is there, and
the uninstaller takes it out.

*Check:* `node --test test/notice-text.test.ts`, and `crates/mm-core/src/app/notice_text.rs` for every word of it.

### Match mode narrows the item builder's looks to one hero in a match, and changes nothing else

The item builder writes each hero's looks over his stock item paths, so in a match every player on
a hero the player dressed wears the player's look, not what they chose. Match mode leaves every hero's
looks but the player's own out of the game, once the player has restarted for their hero.

Outside a match every look stays on, as with match mode off. The first version paused every look
while match mode was on, which hid the player's looks in the menu, the hero showcase and demo and bot
games, where people look at them, and left a player who forgot the button with their own look
missing too. Now a player who forgets it gets what they had without match mode, and turning match
mode on or off builds nothing unless a hero was narrowing the build.

The player can choose to pause ahead, though: "Plan to play as" in the dialog builds only the hero
they name, with Dota closed, so a restart in the middle of the draft is not needed, and a Dota that
reports nothing can be narrowed. That pauses before the match, which is what the first version did,
and what keeps it from being the same mistake is who decides. Nothing is paused unless the player
picks a hero; the dialog says what picking does and the status bar shows the hero; one click clears
it; and it ends by itself when Dota closes, so a choice that was forgotten cannot outlast the next
game. A close in the middle of a match, by a crash or a quit, ends it the same way, and a Dota that
reports nothing tells the app nothing else, so the pill says the plan for the hero ended, until the
player chooses again or presses Play. A Dota started from Steam does not clear that, because the
player may not have seen it.

It does that in the build and nowhere else. Switching the picks off and on again would have moved
the ticks, My looks and the presets with every match, and a crash in between would have left them
off. The hold lives in the copy of the records a build works from, so the library is as it was and
turning the mode off has nothing to put back. A look that dresses no hero (a courier, wards, the HUD)
is never held. Imported mods and arcana recolours are their own paks and are not held yet.

The game's files are never written while Dota runs: the switch is kept, and the build waits for Dota
to close, or for the next Play or start, which build whatever is pending. That is the rule everything
else that writes into the game folder already keeps, which
[the audit](audits/2026-12-03-dota-lifecycle-and-match-mode.md) went through.

*Check:* `cargo test -p mm-core --lib -- match_hold owner_match schema_service` and
`node --test test/match-pill.test.ts test/hero-choose.test.ts`.

### Match mode learns the hero from Dota's own feed, and only match mode does

The hero a player picked is the one thing match mode needs from the game. Dota already tells
programs that ask: Game State Integration posts the match state to an address named in a small file.
That is the only way match mode learns anything about a match; nothing here reads the game's memory
or files (`docs/ROADMAP.md`). The file asks for `provider`, `map` and `hero` and never `player`, the
section with the Steam id and the account name, and the match id never reaches the log.

The listener is on 127.0.0.1 and takes the first free port from 53176. Dota reads the file once, at
its start, so a port that moved between two runs would leave the game posting to nothing. The app
tries the port it used last first, so the file stays as it was. It opens the listener before it writes
the file, so the file never names a port nobody listens on.

It is part of match mode and not of the app in general: the file and the listener exist only while
match mode is on, and go with it (switching off, the uninstaller, "Remove everything"). Steam's
`localconfig.vdf` is read and never edited. Dota is documented to post only when it starts with
`-gamestateintegration`, and when it stays silent the pill says why and the dialog offers the option
to copy. On the Windows build this was written on, Dota reported without it (its command line had no
such option, and no other program's file was in the folder), so it is a fallback the dialog offers,
and not a requirement it claims. Play opens the plain Steam link: a link that carries the option makes
Steam ask for confirmation at every start, which is a cost for a flag that was not needed. Only a
Windows machine was tried: whether Linux and macOS need it is not known, and a player there whose Dota
stays silent adds the option in Steam.

*Check:* `cargo test -p mm-core --lib -- gsi owner_match`.

### Restart & play is a button the player presses, never an automatic restart

Dota reads its paks when it starts, so the hero's looks need a restart in the middle of the draft. That
closes the game, and the player has to reconnect and may lose some of the draft's time, so the app
asks before it does it and it never does it on its own. The pill offers the button only when a restart
would change what the game has.

The sequence closes Dota, builds the hero's looks, and starts Dota through Play. If Dota does not close
in five seconds the pill offers Force close. A restart is a window in which Dota is closed and a pak
may be written, so installs, switches and Play are refused while it runs, by the gate that already
refuses them while Dota is open. The looks come off again only when Dota closes by itself, never
because of a report, and the restart's own close is neither a crash nor the match ending. A Dota that
closes late, while Force close is offered, carries the restart on; and a Dota that does not start
within 60 seconds of it gives the hero's looks up, so a start that Steam dropped does not leave one
hero's looks on and the rest off.

Closing Dota is one function for Windows, Linux and macOS. It is tested on stand-in programs and never
on the game. What Dota does when it is asked to close on Linux and macOS has only been seen on Windows,
which is why Force close exists.

*Check:* `cargo test -p mm-core --lib -- owner_match game_watch`.

### The heads-up is a notification that points at the pill, once a match, and is off until asked for

With Dota in front, the pill in the status bar is behind it, so a player who picked a hero has no way
to know Restart & play is on offer without leaving the game to look. The heads-up is a system
notification for that moment, and it never restarts anything by itself: its button brings the app
forward and asks the same question the pill's button asks. A click on the rest of it only shows where
that button is, since a banner is easy to click by accident.

It has its own switch in the dialog, off by default, and not in Settings, which has no switch for
notifications. It appears only in hero selection and strategy time, because a restart later costs game
time; once a match, because the first hero Dota names is the one to restart for; and only when the pill
offers the restart. A hero swapped with another player keeps the cosmetics it came with, so a swap does
not show a second notification (the maintainer's call). The one still on screen takes the new hero's
name, since the old one would be wrong, and goes when the new hero has nothing to restart for.

On Windows it is a reminder, not a plain notification. Windows turns Do not disturb on by itself while
a game runs, borderless or not, and a plain notification then went to the panel unseen. The other ways
were tried or checked: the player turning that rule off or adding the app to the priority list is a
setting nobody finds; no app can add itself to the list; the "urgent" kind gets through only after the
player answers a question from Windows. A reminder showed over borderless and full screen Dota with
nothing to set. It asks Windows to treat it as more than it is, which is why it comes only from a
switch the player turned on, and Windows' own settings still silence it. A reminder stays until
dismissed, so the app takes it down shortly after the spawn. Windows 10 has not been tried.

*Check:* `cargo test -p mm-core --lib -- owner_match::tests::heads_up`.

---

## Known gaps

Real ones. Listed here so a review does not have to find them and so the answer is the same
whoever asks.

### glib on Linux, through Tauri's tray icon

The Linux build carries `glib` 0.18 (RUSTSEC-2024-0429, an unsound iterator over a GVariant's
strings) and `proc-macro-error` 1 (RUSTSEC-2024-0370, unmaintained), both through Tauri's tray
icon: `tray-icon` -> `libappindicator` -> `gtk` 0.18. Nothing here calls `VariantStrIter`, and the
macro helper runs only at build time. glib is fixed in 0.20, which no Tauri 2 release takes; it
comes with Tauri's GTK 4 port. Windows builds do not contain either.

Both are accepted in `osv-scanner.toml` until 2027-01-08, with the npm ones.

*Check:* `osv-scanner.toml`, `cargo tree -i glib --target all`.

### zbus 5 on Linux, through three Tauri plugins

`zvariant`, `zvariant_derive` and `zbus_names` (RUSTSEC-2026-0370, -0371, -0372) were folded into
zbus 6 and are marked unmaintained. None of them has a known flaw. They arrive with zbus 5, which
Tauri's notification, opener and single-instance plugins use for D-Bus on Linux; their newest
releases still ask for zbus ^5, so the lockfile cannot move to 6 until they do. Windows builds do
not contain zbus.

All three are accepted in `osv-scanner.toml` until 2027-01-08.

*Check:* `osv-scanner.toml`, `cargo tree -i zbus@5 --target all`.

### chrono in the lockfile, built by nothing

`chrono` (RUSTSEC-2026-0543) is unmaintained, with no known flaw. The core used it for five dates
and now uses `jiff`. It stays in `Cargo.lock` only as an optional dependency of `serde_with`, which
`tauri-utils` brings with its default features: no build of the app compiles it.

Accepted in `osv-scanner.toml` until 2027-01-08.

*Check:* `cargo tree -i chrono --target all -e all` prints nothing.

### The installer is not signed

Windows SmartScreen says "unknown publisher" on first run. SignPath Foundation, which signs open
source for free, turned the first application down in August 2026 for not having enough public
visibility, and accepted the project on 2026-11-19. The Windows build already goes through
SignPath (`code-signing.yml`, `.github/actions/signpath-windows`); releases start being signed once
SignPath has reviewed that setup and issued the release certificate (`docs/ROADMAP.md`). A
commercial certificate would have run a few hundred dollars a year against a program nobody pays
for. Until the first signed release, what stands in for a signature: every binary is built by a public workflow from
a public commit; every release carries `SHA256SUMS`, a Sigstore build-provenance attestation that
`gh attestation verify` checks against this repository, and an SBOM; the update metadata beside the
installer carries a SHA-512 of it; and the notes give the VirusTotal verdict for each file.

*Check:* `gh attestation verify Dota-2-Mod-Manager-Setup.exe --repo dota2modmanager/dota2-mod-manager`
on a downloaded installer, the run that produced any release under
<https://github.com/dota2modmanager/dota2-mod-manager/actions/workflows/release.yml>, and
[docs/evidence.md](evidence.md) for the rest.

### Two maintainers, and one of them holds the keys

One person writes nearly all of it. Since 2026-09-23 a second maintainer co-owns the
[dota2modmanager](https://github.com/dota2modmanager) organization the repository moved into that
day, so either can release without the other. They read changes when they choose to; since
2026-10-02 a merge needs no approval (see the branch rule above). What still sits with one
person: the knowledge of how the app keeps up with a game update, and the keys outside GitHub
(the `config/app.json` signing key, the domain, the mirror bucket).
[GOVERNANCE.md](GOVERNANCE.md) says what losing those costs.

*Check:* `git shortlog -sne HEAD`, `.github/CODEOWNERS`, and the "Who can merge" table in
GOVERNANCE.md.

### The coverage floor is measured on one platform only

Superseded on 2026-11-15: the suite keeps only the tests that guard a user's game, files, update
or window, or a bug that already happened once, and the coverage floor, the size budget and the
mutants went with the rest. They held the suite to numbers, and every refactor spent its time
moving the numbers instead of the app. What follows is how it stood before.

The suite runs on both since 2026-09-09, which is what issue
[#5](https://github.com/dota2modmanager/dota2-mod-manager/issues/5) asked for: `ubuntu-latest` carries
the coverage gate, `windows-latest` runs the same tests for correctness, and that job earned
itself on its first run by finding a libuv abort Linux cannot see.

What is still one-sided is the floor. `crates/mm-core/src/game/steam.rs` takes a different half of itself on each
operating system, so the two platforms report different figures, and a number calibrated against
one of them fails on the other.

Since 2026-09-16 the gate is two things. `tools/coverage.mjs` reads the suite's own lcov and holds
the aggregate floor in `.github/coverage-baseline.json` on every platform, because a floor that
sits under both is honest everywhere. The per-file lines are held per platform, in a map keyed by
the operating system they were measured on: a line measured on one machine is not evidence about
another, but it is evidence about that machine, and holding only one of them left the per-file
half of the ratchet unenforced everywhere in CI. A platform with no measurement of its own is held
to the aggregate and nothing else, and says so. The Linux numbers are taken by running the
`coverage-baseline` job in `.github/workflows/test.yml` by hand and committing what it uploads;
that is manual because a baseline that rewrites itself on every push is not a ratchet.

Per file, because the aggregate hid the thing worth catching: it read 76.10% on the day this
changed, while `crates/mm-core/src/presets/presets_service.rs` sat at 13.8% of its lines and `crates/mm-core/src/install/installer.rs` at 48.5%,
and a new module with no tests at all moves the aggregate by a fraction of a point.

*Check:* `git log -- tools/coverage.mjs` for the gate as it was; the file itself is gone.

### A mod the published hash list is wrong about is installed anyway

Since 2026-09-09 the catalog publishes a signed sha256 for every archive. A copy that does not
match it is refused and the next mirror is asked instead. When no mirror matches, the file the
catalog's own host serves is taken and marked unverified, rather than the mod being refused.

That last part is a deliberate hole, and it is there because the list is not always right. On
2026-09-10 it named a hash for one archive that no copy of that file has ever had - one wrong in
1,178 checked - and until this changed, that mod was uninstallable for everybody, whatever their
connection. The list is built by a bot in the same repository as the archives, so it can prove
nothing about that repository in the first place. What it does prove is that bytes handed over by
a proxy are the ones the catalog's author signed for, and that is the part worth keeping.

Mods the list has not caught up with at all are a smaller version of the same thing: they fall
back to the hash remembered from the first download.

*Check:* `crates/mm-core/src/catalog/net_fetch.rs`, `downloadFile`, and `crates/mm-core/src/catalog/net_fetch.rs` for the four cases it separates - a
stale mirror, a stale list, a proxy inventing bytes, and a hash pinned in this repository, which
is never waived.

### The five biggest files are split, and a budget keeps them that way

Superseded on 2026-11-15: the suite keeps only the tests that guard a user's game, files, update
or window, or a bug that already happened once, and the coverage floor, the size budget and the
mutants went with the rest. They held the suite to numbers, and every refactor spent its time
moving the numbers instead of the app. What follows is how it stood before.

`main.js` was the first file on this list. It went from 3,102 lines to about 1,300 when the IPC
handlers moved into `crates/mm-core/src/owner/owner_*.rs`, and to about 1,150 on 2026-09-16, when the cursor rules went to
`crates/mm-core/src/looks/cursors.rs` and everything a freshly landed VPK goes through before it counts as a mod went to
`crates/mm-core/src/install/adopt.rs`. On 2026-09-30 the log, the "What's new" text, the Discord status, d2mm:// links,
the window, the screenshot harness and the upkeep of the game folder went to modules of their own,
each with tests, which took it to about 450. What was left moved to src/main.ts the same day,
TypeScript like the rest of the main process: the order the app starts in, which services exist,
what each one is handed, and auto-update. That is one subject, and main.js no longer exists.

On 2026-09-16 it was one of five files carrying 6,754 lines between them while the median module
in `crates/mm-core/src/` was 171: src/installer.js, renderer/views/catalog.js, renderer/views/library.js, this one
and src/vpk.js. All five have since been split along their subjects: the installer into
`crates/mm-core/src/install/installer.rs` and `crates/mm-core/src/install/installer_*.rs`, the VPK code into `crates/mm-core/src/formats/vpk*.rs`, the two screens into
`renderer/views/catalog/` and `renderer/views/library/` on 2026-09-28, and this file as told above.
None of them arrived that size; each grew a hundred lines at a time with nobody deciding to. Each
has its length written in `.github/size-budget.json`, and `tools/size-budget.mjs` fails a run
where one grows, or where a file nobody listed crosses 300 lines. The budget does not split
anything: it stops the drift, and every split shows up in it as a number going down.

Since 2026-11-15 one simple cap stands in for the budget: no source file grows past a thousand
lines, and the four already over are held at today's length.

*Check:* `test/repo-shape.test.js`, and `docs/ARCHITECTURE.md` for what is supposed to live where.

### CI clicks through one mod, and only one

Until 4.0 `.github/workflows/linux.yml` ran the Electron window against the sandbox under xvfb on
every change to the code; it builds the Tauri AppImage now. Since 2026-09-15 `.github/workflows/e2e.yml` runs
`tools/dev/e2e.mjs` on Linux and on Windows: it presses Install on a fixture mod, switches it off,
restarts the app, switches it on and removes it, and compares the language folder on disk after
each launch. Run against the 2.6.6 code it stops at Install with `blocked is not defined`, the
error that left installing dead in 2.6.5 and 2.6.6
([#19](https://github.com/dota2modmanager/dota2-mod-manager/issues/19)). These jobs are required before
a pull request merges and before a release builds.

Since 2026-10-11 the same tool also answers the removal window the uninstaller opens, three ways,
and checks the game folder is byte for byte what it was. `release.yml`'s `try-update` installs the
last release and runs the draft's installer over it the way an update arrives, and
`.github/workflows/tauri-handover.yml` runs an installer built from a pull request that touches the
install path over the last Electron release, until that takeover goes (below).

What it still does not cover: the required check installs one mod of one shape, a zip holding a
single VPK, in one category; the update rehearsal is not required, so a red one does not stop a merge
by itself, and the radar reports it the next morning. The AppImage is built
on every pull request and installed only on a tag.

*Check:* `.github/workflows/e2e.yml` and the `e2e-linux` and `e2e-windows` artifacts it uploads:
a screenshot per launch, the window's own step report and the app log; the `try-update` job in
`.github/workflows/release.yml`; and `.github/workflows/tauri-handover.yml`.

### The simulator runs at night

Superseded in 4.0: the simulator drove the Electron window, and went with it. Until then it ran
every night rather than on every pull request, because on a busy runner it marked 17 of 60
commits red for timing and caught one real bug in that time.

*Check:* `git log -- tools/sim`, the last commit before 4.0.

### A preset is the whole state, looks included

Until 2.14.0 a preset held mods only, on purpose: applying a build used to switch off every free
look it did not name, and people lost their courier and wards to a preset that had never mentioned
them. So the looks were left out, and a build made with the item builder came back without any of
it ([#284](https://github.com/dota2modmanager/dota2-mod-manager/issues/284)).

Since then a preset keeps the looks that were on, slot by slot, apart from its mods. Until
2026-10-29 applying one put each of its looks on and left every slot it did not name as it was, so
switching from a build of a hundred to a build of twenty added to the hundred, and the first hero
stayed dressed. Now a preset's looks are switched as its mods are: its own on, every other look
off, nothing deleted, each kept in My mods to be put on again. That is safe for the reason the old
rule was not: a preset that knows which looks were on can say which were not. The cost: a courier
picked after a preset was saved goes off when it is applied, and has to be saved into it. A preset
saved before 2.14.0 keeps no looks and changes none.

*Check:* `node --test test/presets-service.test.ts`, the tests under "the looks in a preset".

### Nothing holds the main process for long

Electron runs the main process's JavaScript on the thread that draws the window. In 2.13.0 a new
version of the app made every built item table stale, and the repair at start built it again in
one go before the window opened; the build in the background still held the thread for most of a
second at a time. With many items picked the window stayed black
([#286](https://github.com/dota2modmanager/dota2-mod-manager/issues/286)).

Long work in the main process became a generator that paused every few dozen milliseconds: run at once with `drain` where the caller needs the answer before it returns,
or a step at a time with the rest of the app let in between. The item table, the game's index,
the list of free looks and the check of a built table all work this way. Measured on the installed
game with 60 picks and six arcana bases, the longest stretch is 0.27 s, one arcana's model with no
base; the cold list of free looks at start holds it for 0.08 s.

Since the Rust core, a build runs on a worker thread instead, and the window's thread never waits
on it.

*Check:* `refresh_schema_in_background` in `crates/mm-core/src/owner/mod.rs`.

### The Electron builds are no longer supported, and stopped being fed

Until 4.7.1 every release carried `latest.yml` and `latest-linux.yml` (and the `beta` pair) for the
Electron builds people still had, up to 3.x: electron-updater read them, fetched the Tauri
installer, and the installer took the Electron install over. On 2026-12-03 that ended. Releases
carry only the Tauri feeds (`latest.json`, `beta.json`) and `portable.yml`, and the mirror drops
the old feeds at its next run.

A copy that never updated still has to hear about it, and two signed entries in
`config/app.json` say so until 2027-06-30. Copies from 2.6.13 to 3.x read `blocks`: installing a
mod is switched off in them, with a notice that the version is unsupported and a link to the
site. Copies below 2.6.13 do not read `blocks`, so they get the notice alone. Mods already in the
game stay where they are in both cases.

The cost is the copies that would have moved on their own at the next release: from now on they
move when their owner reads the notice. Keeping the feed would have kept two update systems and
their tests alive for builds that are a year old.

Two pieces stay until the notice ends, because they serve a person who follows it: the installer
still takes an Electron install over (`src-tauri/windows/hooks.nsh`), so installing the new
version over the old one leaves one app rather than two, and the Tauri build still finds the
Electron data folder (`kept_from_electron` in `src-tauri/src/command_line.rs`), so the library,
favourites and settings come along. `.github/workflows/tauri-handover.yml` rehearses that on a pull
request that touches the installer. All three go after 2027-06-30.

*Check:* `REQUIRED_ASSETS` in `tools/release/release-state.js`, `npm run rollback -- list`, and the
assets on the first release after 4.7.1.

### A macOS build, for Apple Silicon only

The Mac client was read before anything was built for it. Dota's folder there is the same one the
rest of this file talks about: `game/dota`, pak files, one mounted folder named after the voice
language. The game binary sits at `game/bin/osx64/dota2.app`. There is no signature list under
`bin/osx64`: the Mac depot ships `bin/win64/dota.signatures`, so the item table patch writes its
line into the same file it does on Windows (`crates/mm-core/src/game/patcher.rs`). Steam keeps its
data at `~/Library/Application Support/Steam`, with the `libraryfolders.vdf` and `localconfig.vdf`
the code already read on other systems, so the library lookup and the user data are found without
a new rule.

The window is frameless on Windows and Linux. On macOS it is an overlay title bar with the native
traffic lights, and the page is told `macos` so the title bar leaves room for them instead of
drawing its own controls under the green button. An unsigned bundle cannot install its own update
there: replacing a running app in place needs a signature macOS trusts, and the app has none, so
the update check says a new version exists and opens the release page.

One build ships, arm64 and macOS 12 or newer. An x86_64 build would have to be built and run on a
machine nobody here owns, and Rosetta does not run an arm64 bundle on an Intel Mac, so an Intel
Mac gets the release page and no install rather than a build nobody has started.

The port lives as long as Valve's Mac client does. That client is x86_64 and runs on Apple Silicon
through Rosetta (ValveSoftware/Dota-2#3575), and Apple keeps full Rosetta only through macOS 27.

The honest half stays. Windows has a year of people using it. Linux has shipped an AppImage since
2.4.0 and CI starts the app against a game tree, but a fraction of that running time. macOS has
neither yet: the port is tested on the machine it was written on, not by a year of reports.

*Check:* the assets on any release, `.github/workflows/linux.yml`, the macOS roots in
`crates/mm-core/src/game/steam.rs`, and `src-tauri/src/window.rs` for the title bar.

---

## Open questions

Weighed, not settled. Listed so nobody files them as an oversight.

None right now. The last one, applying to SignPath again, was settled on 2026-11-19 when SignPath
accepted the project; "The installer is not signed" above says where that stands.

---

## Claims that keep coming back

Each of these has arrived in a review. Each is answered by one command.

| Claim | What is true | Check |
|---|---|---|
| "The repository cannot be opened, so the open-source promise is unverifiable" | It is public and has been. A fetch failing at one moment is not a private repository | `gh repo view dota2modmanager/dota2-mod-manager --json visibility` |
| "`main.js` is a 3,100 line monolith" | It is gone. Since 4.0 the app starts from `src-tauri/src/main.rs`, about 350 lines; since 2026-09-06 the IPC handlers went to `crates/mm-core/src/owner/owner_*.rs` and every other job to a module of its own, each with tests | `wc -l crates/mm-cli/src/main.rs` |
| "The catalog counts on the site disagree between pages" | They are counted when each page is built. Two pages built an hour apart show two numbers, and both were right when they were made | `site/src/lib/stats.ts` |
| "The state files in the root are why the repository is 61 MB" | The generated JSON at the root is 1.3 MB of the pack. The preview images are 47.3 MB of 57.2 MB | the command under the open question above |
| "It is a Windows-only app" | Every release since 2.4.0 also carries a Linux AppImage, and releases now carry a .dmg for Apple Silicon | `gh release view --json assets` |
| "`main` is unprotected" | It is guarded by a ruleset, which the branch-protection endpoint does not report | `gh api repos/dota2modmanager/dota2-mod-manager/rulesets` |
| "There are 25 test files" | More than 100 of them, run on Linux and on Windows on every push, and the Rust tests beside the code | `ls test/*.test.* \| wc -l` then `npm test` |
| "An open issue asks for tests that already exist" | Issue #4 was closed on 2026-09-08 when that was pointed out, and `#5` on 2026-09-09 when Windows CI landed. `#6`, `#7` and `#9` were closed when the work landed; what is open is open | `gh issue list --state open` |
| "There is no static analysis, only tests" | `eslint` runs before the suite in CI and again in the commit guard, with rules about code that cannot run rather than about style | `npm run lint` |

---

## Reviewing this project

Nothing here is off limits and a finding that is uncomfortable is still welcome. Two requests.
Say which commit or release you looked at, because this repository moves quickly and a review of
last month's tree reads as wrong rather than as dated. And run the check next to a claim before
filing it, because most of what arrives has one.

Where to put it: an [issue](https://github.com/dota2modmanager/dota2-mod-manager/issues) for anything
public, and a [private advisory](../SECURITY.md) for anything exploitable.
