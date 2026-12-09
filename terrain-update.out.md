DONE — commit 27d7d38c on ali/terrain-update (not pushed).

Cause (why recovery was not possible in one click):
- owner_mods.rs:206 update() never replaced mapBuiltAt; terrain_age.rs:159 reads it first, so an updated terrain stayed marked stale forever, and update had no stale-off guard (install:325 has one).
- owner_studios.rs:140 a kept catalog map base was never re-checked after an author re-upload, while map_make.rs:366 dated the record by the catalog's CURRENT upload: new date on old geometry.
- map_make.rs:301/335 put() switched a map built on an old base ON, bypassing #1057's refusal to enable stale records.
- renderer/core/terrain-age.ts showed only the generic mark; the row offered no fix.

Changed:
- terrain_age.rs: pub has_map(). owner_mods.rs update(): mapBuiltAt from the new archive, stale guard + switch_off, answer gains staleOff.
- map_base.rs: base.json sidecar beside a kept base (note_kept/kept_sha/kept_built_at) + test. owner_studios.rs decor:install: refreshes a kept base when the published hash moved (or no sidecar); offline keeps the old copy with a diag line.
- map_make.rs: map_built_at prefers the sidecar's date; put() leaves a stale build off (old-record and new-record branches); date test extended.
- renderer: staleFixOf/staleFix/staleTerrainText (core/terrain-age.ts); the stale pill opens views/library/stale-map.ts with the fix; fixStaleMap (record-actions.ts): update, then switch back on when it came back current; own map rebuilt via decor.install on its saved names; menu items; api/mods.ts update reply type; store.ts type; views/library.ts redraws on the ages answer; i18n EN in locales/en-decor.js (i18n.js hit the 1000-line repo-shape cap) + zh-CN.

Tests: test/terrain-fix.test.js (6 cases on staleFixOf), map_base sidecar test, extended map_make test. Results: cargo test -p mm-core -p mm-cli green (618+148); clippy --workspace --all-targets -D warnings green; cargo fmt --check green; npm run verify green (467 node tests, lint, typecheck); check-i18n green. src-tauri untouched: no new channels (reused mods:update, mods:setEnabled, decor:install), so api.js/CHANNELS unchanged.

Not verified / doubts:
- No end-to-end run of the dialog, the update or the rebuild (needs a real re-upload and network); UI verified by typecheck, tests and the pre-patch dialog pattern only.
- put()'s stale guard has no unit test (needs vpk+game fixtures); map_built_at's date and the guard's inputs are tested.
- First decor:install after this update re-downloads a kept base once (no sidecar yet) even if the upload is unchanged; the hash is noted then, so it happens once per base.
- Auto-enable after update skips the catalog install's mapsOwner question (foreign file in maps/): enable does what the user's own toggle does, and set_enabled refuses stale records regardless.
- Unrelated flake: tools::run_process::output_and_exit_code failed once under CPU contention (10 s spawn timeout); passes alone and in the full re-run.
- The earlier background listing of the report directory was stopped by its time limit; only P66WW3/facts.json was read.
