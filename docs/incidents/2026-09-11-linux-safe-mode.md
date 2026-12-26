# Safe mode could not be switched off on Linux

| Field | Value |
| --- | --- |
| Date | 2026-09-11 |
| Versions | 1.12.0 to 2.6.8, Linux build |
| Fixed in | 2.6.9 |
| Impact | On Linux the game could load no mod at all. The switch answered "dota.signatures not found". |

## What happened

To load mods, the app edits `gameinfo_branchspecific.gi` and, on Windows, signs that edit into
`bin/win64/dota.signatures`. `apply()` required all three files. Valve's Linux build ships
`bin/linuxsteamrt64/` with the client and forty shared libraries, and no signature list. A player
reported it with a photograph of that folder.

## Why

The patcher was written against the Windows tree. The Linux folder was a name in a table that no
test or sandbox had ever built the way Valve ships it.

## Why nothing caught it

- `test/patcher.test.ts` pinned the text transforms byte for byte and never called `apply()`,
  `state()` or `revert()`.
- The sandbox wrote a signature list into `bin/linuxsteamrt64` as well, so the Linux CI job ran
  against the only Linux install in the world that had one.

## What catches it now

- `gpui/crates/mm-core/tests/patcher.rs` "an_install_that_ships_no_signature_list_is_still_patched"
- `gpui/crates/mm-core/tests/patcher.rs` "an_install_with_no_list_reports_that_rather_than_an_unsigned_patch"
- `gpui/crates/mm-core/tests/patcher.rs` "reverting_puts_both_files_back_exactly_as_they_were"
- `.github/workflows/rust.yml` "Rust tests on Linux": runs these on every pull request.
- `gpui/crates/mm-ci/src/sandbox/mod.rs` "Valve's Linux build ships no dota.signatures at all": the sandbox writes the list only
  where the platform it runs on keeps one.
