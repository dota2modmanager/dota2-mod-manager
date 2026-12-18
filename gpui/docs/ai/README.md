# Working on the GPUI port with an AI coding agent

Most of the GPUI port and its 3D renderer was written with Claude Code. This folder records the
setup and the working method so the same results can be had by anyone with an agent. Nothing here
is required for building or testing; the project's general rules are in the root `AGENTS.md`.

## Contents

| Path | What it is |
| --- | --- |
| `agents/scout.md` | read-only search agent on a small model: answers "where is X" in at most 30 lines |
| `agents/checker.md` | runs tests and clippy, returns only the verdict |
| `agents/dev.md` | implements a fully specified task and returns a short summary |
| `../../tools/q.mjs` | quiet runner: one line on success, only the errors on failure |
| `../../tools/live/` | the live map window and the game driven over its console |
| `../game-data.md` | where the game's numbers are read from |

To use the agents, copy the three files into `.claude/agents/` at the repository root. Claude Code
picks them up on the next start.

## The method

### Context is the budget

An agent's context fills with whatever it reads. The setup above exists to keep that small:

- **Searching and heavy reading go to `scout`.** CI logs, `items_game.txt`, entity dumps and other
  pull requests are boiled down on a small model, and only the answer comes back.
- **Check loops go to `checker`.** A failing test run is hundreds of lines; the verdict is eight.
- **Commands run through `q.mjs`.** The full log is saved to a temporary file and only the error
  lines are printed.
- **Pictures go in one sheet.** `tools/live/sheet.py` puts the game's shot and ours side by side
  with captions. One sheet costs about as much as one picture.
- **Large files are searched, not read.** Find the symbol, read its slice.

The main conversation keeps the decisions, the design, the review and the code that writes into the
game or the renderer's formulas.

### Matching the game, not guessing

The renderer is judged against the game at the same point on the map:

1. The game runs behind the other windows, driven over VConsole2 (`tools/live/dota`). No mouse or
   keyboard input is needed, so work on the desktop goes on while it runs.
2. `look.py` takes the game's shot of a point. `ours.sh` renders the same point with our CLI.
3. The difference is traced to a number: the material's parameters, the entity's keys, the shader's
   bytecode or a RenderDoc capture (`../game-data.md`). The fix uses that number and its comment
   says where it came from.
4. In the live window a Ctrl+click records what lies under the cursor in `picks.jsonl`, so a bug
   report like "pick 3 is too bright" points the agent to a material and a draw without a
   description.

### Fast iteration

- `cargo build --profile live` rebuilds the window in seconds (no LTO, many codegen units,
  incremental).
- `tools/live/map/restart.sh` rebuilds, reopens the live window and goes back to the map page.
- With `MM_MAP_SHADERS` set, shader changes reload in the open window.
- `tune.json` in the live folder hides or relights draws without a rebuild.

A full release build and the whole test suite run before every commit, in the background.

### Rules the agent follows

- The game's folder is read-only. Test runs use their own user-data folder and `--write-jail`.
- A sandbox copy of the game may be made of hard links to the real files, so nothing in it is
  edited by hand.
- Public text (commits, pull requests, docs) is in English, written plainly. Commits made with the
  agent carry a `Co-Authored-By` trailer; the person who ran it stays the author and answers for
  the change.
- Secrets never enter the repository or a prompt that leaves the machine. Signing keys, tokens and
  account logins stay with the people who own them.
- `main` changes only through pull requests. The GPUI work lives on `feat/gpui-port`.

### A session, start to finish

1. Read `gpui/MAP3D.md` (or the README of the area) for what is done and what is next.
2. Open the live window and the game at the point in question.
3. Click the problem in the live window; read `pick.json` and the game's shot.
4. Find the number in the game's data, change the code, `restart.sh`, compare again.
5. `cargo test`, clippy, commit with the trailer, update `MAP3D.md` when an item is closed.
