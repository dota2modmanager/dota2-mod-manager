# The update mirror carried nothing for Linux

| Field | Value |
| --- | --- |
| Date | 2026-09-11 |
| Versions | 2.6.5 to 2.6.8 |
| Fixed in | release.yml on 2026-09-11, first used by 2.6.9 |
| Impact | Linux players who cannot reach GitHub got no updates. The second update source from 2.6.5 existed for Windows only. |

## What happened

2.6.5 added our own mirror as a second source for app updates (issue #9). The step that copies a
release onto it was the last step of the Windows job in `release.yml`. The Linux job waits for the
Windows job, so it had not started yet. Every run copied `latest.yml`, `portable.yml` and the two
`.exe` files, then failed to find `Dota-2-Mod-Manager.AppImage` and `latest-linux.yml`, which did
not exist for a few more minutes.

## Why

The copy ran before one of the two builds it copies had finished.

## Why nothing caught it

- The step had `continue-on-error`, so both missing files printed a line and the release stayed
  green.
- Nothing read the mirror back after writing to it. Four releases went out this way.

## What catches it now

- `.github/workflows/release.yml` "Bring the update mirror to what GitHub serves now": a job of its
  own that runs after both builds, and reads back every file of both platforms from the mirror, a
  feed by the version it announces and a binary by its size. Since 2026-09-26 this is
  `mm-ci r2-release --current`; the separate step that only asked for an answer of 200 is gone,
  because an old file answers 200 too.
- `gpui/crates/mm-ci/src/release/tests.rs` "the_mirror_holds_the_release_and_the_beta_beside_it": the Linux feed and the AppImage are on the list the mirror is held to.
- `gpui/crates/mm-ci/src/repo_check/workflows/release_after.rs` "workflows/releasing-doc-jobs"
