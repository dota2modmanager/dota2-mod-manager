# Releasing

How a version goes out, what stops it on the way, and what to do when one that went out is wrong.

## The path

1. Both changelogs get a section for the new version, `CHANGELOG.md` and `CHANGELOG.ru.md`, covering
   everything since the last tag, in the shape described [below](#writing-the-changelog). `mm-ci repo-check` fails the pull request if the
   version in `package.json` has no section or an empty one.
2. The version in `package.json` goes up in the same pull request, which merges like any other.
   Changing `package.json`'s version makes `gpui.yml` run every install and package check on the
   pull request (`passed-gpui-all-<tree>`), so the merge queue and the release can skip repeating
   them when `main` has not moved.
3. A maintainer puts two tags on the merged commit and pushes them together. `vX.Y.Z` starts the release,
   and nothing else does. The Mac images go out under `mac-vX.Y.Z`, which a workflow may not create
   once main has newer workflows.

   ```bash
   git tag -a vX.Y.Z -m vX.Y.Z <commit>
   git tag mac-vX.Y.Z <commit>
   git push --atomic origin mac-vX.Y.Z vX.Y.Z
   ```

   The `gate` job refuses a commit that is not on main, and a release without its Mac tag.

## Writing the changelog

The app's "What's new" window opens after every update and sizes each change by the heading it stands
under. The same section goes on the release page, the site and Discord. `gpui/crates/mm-ci/src/release/changelog.rs`
checks it, and a section of another shape fails the pull request and the release.

```markdown
## 6.2.0

### Highlights

- **The one thing to know about this release.** What it does for you, in a sentence or two.
- **The next most important.** Up to five in all.

### New

- **A smaller new thing.** What it does.

### Fixed

- **What works again** and what went wrong before.
```

| Heading | In Russian | In the window |
|---|---|---|
| `### Highlights` | `### Главное` | Cards. The first item is the largest, across the whole window |
| `### New` | `### Новое` | Rows in two columns, with a bold title |
| `### Fixed` | `### Исправлено` | Small print in two columns |

- Only these three headings, in this order. Leave out the ones with nothing under them, but `New` needs
  `Highlights` above it.
- One to five highlights, the most important first. A fix that many people waited for belongs there too.
- Every item starts with bold. Under `Highlights` it is a title that ends with a full stop, and the
  explanation follows it.
- Both files list the same changes in the same order: the check compares the headings and the number of items.
- A paragraph about the update as a whole can stand above the first heading.

## What the tag starts

The tag starts `.github/workflows/release.yml`:

| Job | What it does | Who can see it |
|---|---|---|
| `gate` | Refuses a tagged commit that is not on main, then waits until it has passed every check in `.github/required-checks.json` (up to an hour), and fails if one failed. Then `mm-ci release-preflight` checks what the jobs after `publish` will need: `package.json` carries the tag's version, the tag is not published already, both changelogs have the section, the Discord webhook answers, the mirror's bucket takes the keys, and `virustotal.yml` and `release-watch.yml` are switched on | nobody |
| `passed` | Checks whether this exact git tree (`HEAD^{tree}`) already has a verified `passed-gpui-all-<tree>` or `passed-rust-<tree>` artifact from a green run of this repository (not a fork, not expired). If so, `program` or `rust` is skipped and the passing run's URL is logged; any API error or doubt runs them in full | nobody |
| `windows` | Beside `gate`, like the next two. Stops if the tag is not `package.json`'s version, since that is the version the program says it is. Writes the two tokens `gpui/app/build.rs` builds in, builds the program with cargo and packs it with `mm-ci package-win` into the installer, the portable exe, `latest.yml` and `portable.yml`. Its token only reads: the files are left as an artifact of the run | anybody signed in to GitHub, as a file of the run |
| `linux` | The same on Ubuntu 22.04, whose glibc is the oldest the program has to start on, packed with `mm-ci package-linux` into the AppImage, the `.deb`, the `.rpm` and `latest-linux.yml` | the same |
| `macos` | The same for the Apple Silicon and the Intel `.dmg` (ad-hoc signed, not notarized), each on a runner of its kind with MoltenVK inside (`mm-ci package-mac`). Checks its version, architecture and signature, and runs `mm-ci e2e` against the app inside it. Only `macos-release` waits for it | the same |
| `rust` | The program's tests on Linux and Windows, and clippy (the Macs' run at night): `rust.yml`, called for the tagged commit unless `passed` found a verified `passed-rust-<tree>` record from this repository | nobody |
| `program` | `gpui.yml`, called the same way unless `passed` found a verified `passed-gpui-all-<tree>` record (a pull request that changes `package.json`'s version produces one): installing over older versions, the update from the last release, and the AppImage, the `.deb` and the `.rpm` on their systems. Nothing it builds goes into the release | nobody |
| `draft` | Waits for `gate`, `passed`, both sets of checks (or their verified skip records) and the Windows and Linux builds, so a commit that did not pass has no draft and no signature. Checks every file came, signs the installer, the AppImage and both packages with the Tauri key for the Rust copies' updater and checks the signatures (`mm-ci tauri-release`), opens the release as a draft with its changelog section, uploads everything, and checks the draft is the only release on the tag | the maintainer |
| `checksums` | Downloads every file on the draft, copies `latest.yml` and `latest-linux.yml` to `beta.yml` and `beta-linux.yml` for the beta channel, writes `latest.json` and `beta.json` from the signatures for the Rust copies, writes `SHA256SUMS` and an SBOM of the crates in the program (`mm-ci sbom`), attests the build provenance of every file and the SBOM through Sigstore, and puts all of it on the draft | the maintainer |
| `try-windows` | Downloads the installer from the draft, checks it against `SHA256SUMS`, installs it, and runs `mm-ci e2e` against the installed app | the maintainer |
| `try-linux` | Downloads the AppImage from the draft, checks it against `SHA256SUMS`, unpacks it, and runs `mm-ci e2e` against it on a software Vulkan | the maintainer |
| `try-update` | Installs the last published stable release, gives it a mod and a favourite, runs the draft's installer over it the way an update arrives (`/S`, and for a Rust release also the `/P /UPDATE` its updater passes), checks the new version has them (`mm-ci e2e --upgrade`), checks the old copy, Electron or Tauri, is gone and Windows lists one program, answers the removal window three ways, and removes the app with its own uninstaller | the maintainer |
| `publish` | Checks the draft carries every file in `mm-ci release-state`, takes it out of draft, then checks it is the latest | everybody |
| `macos-release` | Puts both `.dmg` files, their `SHA256SUMS` and its provenance bundle on a release of their own, `mac-vX.Y.Z`, which is never the latest. Runs once the release is public and a Mac has built them | everybody |
| `antivirus` | Asks `virustotal.yml` to scan the release and put the verdict in its notes | everybody |
| `mirror-update` | Brings the update mirror to what GitHub serves, the release and a newer beta together, and reads back each file's version and size | everybody |
| `notify` | Posts the changelog section to Discord, whatever `mirror-update` did, and notes in the release that it was announced | everybody |

The program is `gpui/app`, built with cargo from the tagged commit in each of the three build jobs, about
ten minutes on Windows and on Linux and longer on the Intel Mac. The builds and the gate run at the same
time. Nothing of a release comes from a cache: pull requests write there, and
`mm-ci repo-check` fails a change that lets this workflow read one. The file names are the
ones electron-builder gave them, because the installed 3.x and 5.x copies ask for them.

The Tauri build (4.0 to 4.15) is still installed on many machines, and it updates through
`tauri-plugin-updater`: it reads `latest.json` and installs only a file signed with the project's
Tauri key (the `TAURI_SIGNING_PRIVATE_KEY` secret). Every release therefore carries `latest.json`,
`beta.json` and a `.sig` beside the installer, the AppImage and both packages, and `publish` refuses a
draft without them. Those copies install this build as their next version; from then on they update
through `latest.yml` like any other. The Windows installer removes the Rust copy it replaces
(`gpui/installer/windows/installer.nsi`), and the packages carry its name, `dota-2-mod-manager`, so a package manager
replaces it.

Installed copies look for updates at `/releases/latest`, and a draft never shows up there. So nobody
receives a version before both builds of it installed a mod and removed it, and after `publish`
everybody receives it together.

Releases are **immutable**: once one is published its files and its tag are fixed, and its tag
cannot be used again, even after the release is deleted. That is why every file goes on the draft
and the draft is checked for all of them before `publish`. Nothing after `publish` adds a file, and
`mm-ci repo-check` fails a pull request that tries. A published release that turns out wrong
is followed by a new version, never replaced under the same number.

### The Mac images

GitHub has few Apple Silicon runners. `v6.3.0` was ready everywhere else in fifteen minutes and then waited
for one, so nothing but `macos-release` waits for the Mac jobs. When no Mac comes, the release is
out, its run is red, and `release-watch.yml` starts the failed jobs again every three hours, up to eight runs.
To do it by hand: `gh run rerun <id> --failed`. A Mac copy looks for the newest `mac-v` tag in GitHub's list
of releases, so it hears of a version once its image is there, and it opens that release's page.

## After the release: `release-watch.yml`

The three jobs after `publish` do not wait on each other succeeding, and a failure in one is a red
job, not a skipped release. What they leave undone, `release-watch.yml` does. It runs when a release
run ends and every three hours, and `mm-ci release-watch` checks:

- the release and the beta the updater reads carry every file;
- the update mirror serves the same versions and the same sizes as GitHub, and if not, brings it up
  to date with `mm-ci r2-release --current`;
- the release was announced in Discord, and if the release run did not post it, posts it once;
- the Mac images are out, and if not, starts their jobs again;
- the antivirus report is in the notes, and if nothing ran the check, asks for it.

What it cannot put right turns its run red and shows on the radar: a published release missing a
file, a webhook Discord keeps refusing, a check that ran and wrote nothing. Releases published before
2026-09-26 are held to the mirror only.

To see where the mirror stands without changing anything:

```bash
cargo run -q --release --manifest-path gpui/Cargo.toml -p mm-ci -- r2-release --check
```

## Betas

A beta is a tag with a prerelease part: `v2.7.0-beta.1`. It goes through the same `gate`, the same
builds and the same `try-windows`, `try-linux` and `try-update` install runs, because a build nobody has
installed is not worth handing to a tester either. After that it parts company with a release:

- it stays a **prerelease** and never becomes `/releases/latest`, which is the endpoint every copy
  on the stable channel follows;
- it carries `beta.yml` and `beta-linux.yml`, and that is what the app reads for somebody on the
  beta channel. It carries the `latest` pair too, because the packing scripts write it for every
  version, and nobody on the stable channel reads a prerelease;
- it goes to the update mirror beside the release, with `-beta` in the name of every binary and
  its two manifests rewritten to ask for those, so it can never stand where the installer
  `latest.yml` describes. A tester whose GitHub is down reads `beta.yml` there;
- `notify` is skipped: the people it is for were picked by name, and the app offers it to them.

Who is offered a beta is a list of Discord accounts in the signed `config/app.json`, as hashes:

```bash
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- invite 123456789012345678
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- uninvite 123456789012345678
npm run rollback -- list
```

The id comes from Discord itself: Developer Mode on, right-click the person, Copy User ID. It is
hashed on the way in, because this file is published here and a list of a dozen people's accounts
is not ours to publish. The file and its `.sig` go in one pull request, like any other change to it.

A tester taken off the list, or signed out of Discord, is back on the stable channel at the next
check without anybody touching their machine, and the switch in their settings disappears.

A release carries `beta.yml` and `beta-linux.yml` too, copies of its own feed, and `mirror-update`
writes the same beside it on the mirror, so a tester moves on to the released version whether they
reach GitHub or the mirror. Once no beta is newer than the release, the beta's binaries leave the
bucket.

A beta that went out wrong is followed by the next number (`-beta.2`): its tag cannot be used again.

## A job before `publish` failed

Nobody outside the repository saw anything. The draft sits on the releases page, visible only to
people with write access.

1. Read why. The two `try-*` jobs upload `e2e-release-windows` and `e2e-release-linux`, and `macos`
   uploads `e2e-release-macos-arm64` and `e2e-release-macos-x64`: what each launch showed, the step report and the app log.
2. Delete the draft:

   ```bash
   gh release delete vX.Y.Z --yes
   ```

3. Delete the tag, here and on GitHub:

   ```bash
   git tag -d vX.Y.Z mac-vX.Y.Z
   git push origin :refs/tags/vX.Y.Z :refs/tags/mac-vX.Y.Z
   ```

4. Fix it through a pull request and tag the new merge commit with the same version. No copy ever
   received that version, and a draft was never published, so the number is still free.

Do not publish the draft by hand. The jobs that stopped it are the only thing that ran the build
about to go out.

## A published release is broken

Copies that already updated stay on it: the updater never moves anybody to a lower version. You
control how many more copies take it, and what the ones on it are told.

**Ship a fix.** A patch release through the path above is the normal answer, and the only one that
reaches copies already on the broken version.

**Stop the broken version doing damage, and tell its users why.** Every running copy fetches
`config/app.json`, signed with a key that is not in this repository. `npm run rollback` writes that
file, signs it and refuses the mistakes that matter under pressure:

```bash
npm run rollback -- list
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- block install --versions 2.7.0 --until 2026-09-27 --en "Installing is paused in 2.7.0. Update to 2.7.1." --ru "В 2.7.0 установка на паузе. Обнови до 2.7.1."
```

A **block** switches a feature (or a single channel `channel:<name>`) off for a range of versions (`2.7.0`, or
`2.7.0-2.7.2`) until a day, and adds a notice for exactly those versions. The release with the fix is
not touched, and the block lets go by itself the day after `--until`. Copies before 2.6.13 do not
read blocks at all, which is what made adding them safe, and the tool refuses a range that reaches
them rather than write a block that does nothing there. Copies on 6.10.0 and older read only the
original five feature names (`install`, `cosmetics`, `voice`, `report`, `telemetry`) and ignore the
newer names and `minSupported`.

| Switch | What it turns off |
|---|---|
| `install` | Installing, updating, importing, reordering and packing mods |
| `cosmetics` | Items tab and applying hero cosmetics |
| `voice` | Sound and voice mods |
| `report` | Sending problem and crash reports |
| `telemetry` | Anonymous daily usage pings |
| `presets`, `community` | Presets tab, saving/applying presets, community presets |
| `likes`, `follows` | Catalog likes and author follows |
| `profiles`, `catalog_accounts`, `sign_in` | Profile tab, author claims and Discord sign-in |
| `events`, `minigames` | Event tab, event actions and mini-games |
| `catalog` | Catalog tab, catalog refresh and background patch/fingerprint checks |
| `workshop`, `map`, `recolor`, `creator` | Workshop tab/tools, Own map and 3D map, Hero recolor, Author's desk |
| `preview3d`, `movies` | 3D preview stages, mod/portrait movies and preview clips |
| `item_table` | Turning the item table on (turning it off stays allowed) |
| `match_mode`, `shuffle`, `presence` | Match mode, shuffle lists and Discord Rich Presence |
| `channel:<name>` | One switchable channel (any channel outside `Always` in `gpui/crates/mm-core/src/owner/switches.rs`) |

For older copies, or when the cause is outside the app (a Dota patch), switch the feature off
in **every** version, and restore it once that is safe:

```bash
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- everywhere install --en "…" --ru "…"
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- restore install
```

To **require a minimum version** (`minSupported`), locking copies below it until they update:

```bash
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- require 6.12.0 --en "Update to 6.12.0." --ru "Обнови до 6.12.0." --until 2026-12-31
CATALOG_KEY=/path/to/config-key.pem npm run rollback -- require off
```

`require` checks that GitHub has a published release for that version unless `--force` is passed. A
running copy locks only when it has a fresh signed config from the last 7 days and its own update
check found a release for its system at or above the required version; switching mods off and other
`Always` actions keep working. Running copies re-read `config/app.json` every 90 minutes (plus or
minus 30 minutes) and apply changes live.

`lift <id>` takes a block out early, `prune` takes out everything past its day, and `sign` signs the
file as it stands. A key that is not the one the app pins is refused before anything is written,
because every copy would ignore what it signed. Without `CATALOG_KEY` the tool writes the file and
says it is unsigned; `gpui/crates/mm-core/tests/published_config.rs` then fails the Rust tests on the
pull request. Do not merge it unsigned.

`config/app.json` and `config/app.json.sig` go in one pull request, merged through the checks. A
notice hides itself after its day, but copies released before that field existed ignore it, so run
`prune` once the date has passed.

**Stop it spreading, when the build damages game folders.** Mark the release a pre-release.
`/releases/latest` skips pre-releases, so copies that have not updated stop being offered it, and the
files stay on the page for anyone who needs them:

```bash
gh release edit vX.Y.Z --prerelease
gh api repos/dota2modmanager/dota2-mod-manager/releases/latest --jq .tag_name
```

The second command has to print the previous version. `release-watch.yml` then brings the update
mirror back to that version on its next run; start it by hand to have it now:

```bash
gh workflow run release-watch.yml --repo dota2modmanager/dota2-mod-manager
```
