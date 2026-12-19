# Rules for a headless worker on the GPUI port

A reviewer (the main agent session) wrote the task below, will read the diff and ship it. Nobody
answers questions: make the reasonable call and write doubts into the report.

## Project
Dota 2 Mod Manager, a public GPL-3.0 desktop launcher for Dota 2 mods. The GPUI port is in `gpui/`:
the window `gpui/app`, the core `gpui/crates/mm-core`, the Vulkan renderer `gpui/crates/mm-render`.

## Hard limits
- Never push, tag, merge or release. Commit only on your own branch.
- Never write into a real game folder. Reading it is fine.
- No downloads and no installers. If a tool is missing, stop and say so in the report.
- Never read secrets: `.env` files, tokens, keys, credential stores.
- Stay inside the files the task names, plus what must change to keep the build green (name them
  in the report). No refactors or renames on the side.

## How to work
- Find code with a search for the symbol, then read only the slice needed. No whole large files.
- Checks, from `gpui/`: `cargo test -p mm-core -p mm-render`, `cargo test -p mm-gpui`,
  `cargo clippy --workspace --all-targets -- -D warnings`. Run the ones the task names.
- Match the surrounding code. Comments in English, short, only where the reason is not obvious.
- User-facing strings exist in Russian and English.
- Tests on behaviour, not on wording. A failing test you did not cause: say so, do not weaken it.
- Commit as soon as the checks are green, then write the report.

## Commit
One commit, or a few logical ones. English, plain: a title saying what changes, a short body on
why, and a `Co-Authored-By` trailer naming the model that wrote it.

## Report (max 30 lines)
What changed (files), what was checked and the result, what is left or doubtful. Facts only.
