# Pressing Install did nothing

| Field | Value |
| --- | --- |
| Date | 2026-09-10 |
| Versions | 2.6.5 and 2.6.6; opening a shared preset also in 2.6.7 |
| Fixed in | 2.6.7 (Install), 2.6.8 (shared presets) |
| Impact | No mod could be installed, by anyone. The button sat on "Installing..." and nothing reached the disk. |

## What happened

On 6 September the main-process handlers were split into one file per subject, and 2.6.5 was the
first release with the split. The `mods:install` handler starts by asking whether installing has
been switched off remotely. That call moved to `ipc-mods.js`, and the `blocked` helper it calls
stayed in `ipc-game.js`. Every click threw `ReferenceError: blocked is not defined` before a byte
was downloaded.

The window awaited a promise that had already rejected and showed nothing, so a plain error looked
like a hang for two releases. Opening a preset file from another player broke the same way, one
line before the mods were switched on. The contract tests written for the Install fix found that
one, and 2.6.8 fixed it.

## Why

The split moved a call without the function it calls. JavaScript looks a name up when the line
runs, so the file loaded and every handler registered.

## Why nothing caught it

- The IPC tests read the source files as text and checked that each channel name was present. All
  of them were.
- The repository had no linter. ESLint's `no-undef` names this bug without running any code.
- No test pressed Install. The Linux job started the app against the sandbox and took a
  screenshot, and a window that cannot install looks like one that can.
- A rejected call wrote its reason to the log file and nowhere on screen.

## What catches it now

- `gpui/crates/mm-core/src/catalog/feature_gate.rs`: the remote switch has one definition.
- `.github/workflows/rust.yml` "Rust clippy": the program is compiled, so a name that is not there does not build.
- `gpui/crates/mm-ci/src/e2e/mod.rs`: installs, switches and removes a mod by clicking in the packed program.
- `eslint.config.js` "no-undef": an undefined name in a JavaScript file fails `npm run verify` and CI.
- `.github/workflows/gpui.yml` "Install a mod through the window": runs it on Linux and Windows
  for every pull request, as a required check.
- `.github/workflows/release.yml` "Install a mod with the installer on the draft": a release stays
  a draft until the built installer and AppImage have both installed a mod.
