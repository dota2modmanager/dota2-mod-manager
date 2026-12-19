# Working on the GPUI port with an AI coding agent

Most of the GPUI port and its 3D renderer was written with Claude Code. This folder records the
setup and the working method so the same results can be had by anyone with an agent. Nothing here
is required for building or testing; the project's general rules are in the root `AGENTS.md`.

## Contents

| Path | What it is |
| --- | --- |
| `agents/scout.md` | read-only search subagent on a small model: answers "where is X" in at most 30 lines |
| `agents/checker.md` | subagent that runs tests and clippy and returns only the verdict |
| `agents/dev.md` | subagent that implements a fully specified task and returns a short summary |
| `hooks/delegate-nudge.js` | hook that reminds the main session to delegate when it starts a check loop or a heavy read |
| `hooks/settings.example.json` | how the hook is wired into `.claude/settings.json` |
| `skills/grilling/` | skill: an interview, one question at a time, that settles a plan before any code |
| `worker/` | a second, headless agent that takes whole tasks in a worktree of its own |
| `q.mjs` | quiet runner: one line on success, only the errors on failure |
| `../tools/live/` | the live map window and the game driven over its console |
| `../docs/game-data.md` | where the game's numbers are read from |

## Setup

Claude Code reads its project settings from `.claude/` at the repository root. That folder is
personal and not in the repository, so the files here are copied into it:

```
mkdir -p .claude/agents .claude/hooks .claude/skills
cp gpui/ai/agents/*.md .claude/agents/
cp gpui/ai/hooks/delegate-nudge.js .claude/hooks/
cp -r gpui/ai/skills/grilling .claude/skills/
```

Then merge `hooks/settings.example.json` into `.claude/settings.json`. The agents, the hook and
the skill load on the next start. `q.mjs` and `worker/run.mjs` run from the repository as they are.

## Three levels of delegation

| Level | Who | For | Returns |
| --- | --- | --- | --- |
| Main session | the strongest model | decisions, design, review, code that writes into the game or sets the renderer's formulas | the shipped change |
| Subagent (`agents/`) | a smaller model inside the same session | search, heavy reading, check loops, a specified piece of code | a short answer in the same turn |
| Worker (`worker/`) | any headless agent, in its own worktree | whole tasks: a fix, a feature by a decided design, tests, tools | a branch with commits and a report |

The main session writes a worker task from `worker/TASK_TEMPLATE.md` into `worker/tasks/<name>.md`
and starts it in the background:

```
MM_WORKER_CMD='claude -p --permission-mode acceptEdits' node gpui/ai/worker/run.mjs run <name>
```

When the run ends, the session reads the report and `git diff` in the worktree, fixes or sends a
follow-up task under the same name, ships the branch, and runs `run.mjs clean <name> --branch`.
Independent tasks run in parallel, each in its own worktree. `worker/RULES.md` goes in front of
every task: the worker never pushes, never writes into the game and never reads secrets.

What has worked:

- **A task names its files and its done check.** A worker that has to explore spends its budget
  reading. Three file ranges and one `cargo test` line beat a paragraph of context.
- **Run the worker without network.** It needs no push and no downloads; a sandbox that denies
  them turns a mistake into a failed run instead of a pushed branch.
- **The reviewer ships, not the worker.** Every worker diff is read before it reaches a shared
  branch. Code that writes into the game is not handed out at all.
- **One writer per set of files.** Parallel workers on the same files produce merge conflicts that
  cost more than running them one after another.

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
   bytecode or a RenderDoc capture (`../docs/game-data.md`). The fix uses that number and its comment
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
