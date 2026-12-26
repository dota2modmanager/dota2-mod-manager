# Checking what this project claims

The README and the assurance case make claims. This page is for someone who
would rather not take them on trust: each claim, the file that holds its evidence, the CI job that
runs it on every change, and the command that runs it on your own machine.

Everything below runs from a clone with Rust (see `gpui/README.md`), Node 24 and `npm ci`. Nothing here touches a real Dota 2
install: the commands that need a game build a throwaway one first (`npm run sandbox:seed`, see
[CONTRIBUTING.md](../CONTRIBUTING.md)).

## Correctness

| Claim | Evidence | Runs in CI as | Run it yourself |
|---|---|---|---|
| The program does what its tests say | the tests inside `gpui/crates/` and `gpui/app/` | Tests: "Rust tests on Linux"; GPUI: "Rust tests on Windows" | `cargo test --workspace` in `gpui/` |
| The scripts and documents agree with the repository | `test/` | Tests: `test` (Linux), `windows` | `npm test` |
| Malformed archives and VPK files are refused, not trusted | `gpui/crates/mm-ci/src/fuzz.rs`, `gpui/crates/mm-core/src/formats/safe_zip.rs` | the Rust tests | `npm run fuzz` |
| An install interrupted at any point leaves the game folder whole | `gpui/crates/mm-core/src/install/file_tx_tests.rs` | the Rust tests | `cargo test -p mm-core file_tx` in `gpui/` |

No coverage figure and no mutation run are held today: both went with the Electron code they
measured.

## The app as people use it

| Claim | Evidence | Runs in CI as | Run it yourself |
|---|---|---|---|
| A mod installs, switches and uninstalls through the real window, and the game folder ends byte for byte as it started | the e2e of `.github/workflows/gpui.yml` presses the buttons in the packed program over a sandbox game tree, with a fixed catalog so the check does not depend on the live one | GPUI: "Install a mod through the window", on Linux and on Windows | in CI: it installs the program it tries |
| An update keeps your mods, your favourites and your settings | the `update` job of `.github/workflows/gpui.yml` installs the last release, uses it, runs a freshly built installer over it the way an update arrives, and checks everything is still there | GPUI: "Update the last release with an installer built here", on pull requests that touch the path, on main and weekly | in CI only: it installs software |

## Security

| Claim | Evidence | Runs in CI as | Run it yourself |
|---|---|---|---|
| Every threat the project knows about has an answer and a test | [docs/assurance-case.md](assurance-case.md), a claim per threat with the test that holds it | Tests | read it, then run the tests it names |
| The window can only ask the core for what the UI offers | `gpui/crates/mm-core/src/owner/channel_args.rs` | the Rust tests | `cargo test -p mm-core channel` in `gpui/` |
| The program takes no code from beside itself | `gpui/crates/mm-ci/src/package/win.rs` refuses an exe that needs a library Windows does not have | GPUI | read it |
| No known weakness pattern in the code | CodeQL; no open alerts on 2026-10-11 | CodeQL: "Analyse JavaScript and TypeScript", required, and "Analyse Rust" | the Security tab |
| The project follows OpenSSF practice | [Scorecard](https://scorecard.dev/viewer/?uri=github.com/dota2modmanager/dota2-mod-manager), [Best Practices silver](https://www.bestpractices.dev/projects/14721); [docs/openssf-answers.md](openssf-answers.md) has the answers given | Scorecard, weekly | the links |

## The download

| Claim | Evidence | Run it yourself |
|---|---|---|
| The installer you downloaded is the one this repository's CI built | `SHA256SUMS` and a Sigstore provenance attestation on every release | `gh attestation verify Dota-2-Mod-Manager-Setup.exe --repo dota2modmanager/dota2-mod-manager` |
| You can see what ships inside it | a CycloneDX SBOM on every release, `dota2-mod-manager.cdx.json`, of the crates linked into the program on each system | open it |
| What antivirus engines say about it | the VirusTotal verdict per file, written into each release's notes | the links in the notes |
| A release cannot come from a commit that skipped the checks | `mm-ci release-gate` refuses a tag outside `main` or without the release checks in `.github/required-checks.json` | read the Release workflow's first job |

## How changes get in

Every change reaches `main` through a pull request and a merge queue, and merges only when every
check in `.github/required-checks.json` is green on top of the newest `main`. A pull request that
fixes something brings a test or says why it cannot (`No-Test-Because:`), and the required check
"A fix brings its test" holds it to that. [GOVERNANCE.md](../GOVERNANCE.md) says who decides what, and
[DECISIONS.md](../DECISIONS.md) records the decisions with their reasons.

## What none of this proves

- **The real game.** CI has no Dota 2. The sandbox is assembled from the game's own files and real
  catalog mods, so the app's side of an install is tested end to end, but whether the game then
  shows the mod is checked on a maintainer's machine (`gpui/tools/live/dota/run.py`). The Dota updates
  workflow watches every new game build and says which catalog mods touch the files it changed.
- **Code signing.** The installer is not signed, and SmartScreen says so. The attestation above is
  what stands in for it; [the code-signing policy](code-signing-policy.md) says what would change.
- **The keyboard and a screen reader.** Nothing checks them in the GPUI window.
  [docs/accessibility.md](accessibility.md) says what is known.
