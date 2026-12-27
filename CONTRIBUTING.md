# Contributing

Thanks for looking. Bug reports, translations and pull requests are all welcome, and so is a
question in an issue when something in the code makes no sense.

One thing shapes every rule below: this app writes into somebody else's Dota 2 installation. A
mistake here does not throw a stack trace, it silently breaks a game the person paid nothing for
but plays every day. So the bar for a change is not "it works on my machine", it is "a stranger's
game still works after this".

[ARCHITECTURE.md](ARCHITECTURE.md) explains how the app is put together and is worth reading
before a first change.

## Running it

You need Rust 1.100 or newer (`gpui/rust-toolchain.toml` asks rustup for it) for the program, and
Node 24 or newer for the scripts around it and their tests. [gpui/README.md](gpui/README.md) says
what each system needs to build.

```bash
git clone https://github.com/dota2modmanager/dota2-mod-manager.git
cd dota2-mod-manager
npm install                # for the scripts and their tests
cd gpui
cargo run -p mm-gpui       # the app, against your real settings
```

## Do not test against your own game

There is a throwaway Dota tree for exactly this:

```bash
npm run sandbox:seed     # build sandbox/ and download real catalog mods into it
npm run start:sandbox    # run the app against that tree, with its own settings
npm run sandbox:status   # what is on disk right now
npm run sandbox:reset    # back to a clean state
```

The seeder copies `gameinfo.gi` out of your real installation and builds a `pak01_dir.vpk` with
the game's own `items_game.txt`, so slot allocation, load order, the schema patch and language
folders behave the way they do in a real install. It downloads around fourteen real mods from the
catalog, because synthetic VPKs agree with our own parser and prove nothing. It reads the game
with `mm-ci`, so build that first (`cargo build --release -p mm-ci` in `gpui/`). It looks for the
game in the usual Windows Steam folders; elsewhere, such as a Steam library on Linux, name it with
`MM_DOTA_GAME=".../steamapps/common/dota 2 beta/game" npm run sandbox:seed`. Without a game it
writes stubs, and the item builder has nothing to build.

CI installs, switches and removes a fixture mod by clicking in the packed program
(`mm-ci e2e`) on Linux and on Windows, and a pull request cannot merge until both pass.

Nothing in `sandbox/` is committed, and nothing in it touches
`steamapps/common/dota 2 beta`. `start:sandbox` passes `--write-jail=sandbox`, so the app itself
refuses to write outside it, whatever path it computes (`gpui/crates/mm-core/src/app/write_jail.rs`). Please keep it
that way in your own changes: a test that needs a real game folder is a test nobody else can run.

## Tests

```bash
cd gpui
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd ..
npm test
```

The program's tests are in the Rust crates. `npm test` is plain `node:test`, no test framework,
for the scripts, the workflows and the documents, and runs on every pull request. The program's run on
every pull request that changes something they read, and every night. Forks get the same.

Four modules get special attention because they are the ones that write into the game folder:

| Module | What its tests hold down |
|---|---|
| `gpui/crates/mm-core/src/game/patcher.rs` | The search-path patch and the signature file, byte for byte, both directions |
| `gpui/crates/mm-core/src/formats/vpk.rs` | The reader against the writer, round trips |
| `gpui/crates/mm-core/src/game/gamelang.rs` | Which folder the game will actually mount |
| `gpui/crates/mm-core/src/schema/schema_service.rs` | Building `items_game.txt` and deploying it |

If your change touches any of them, start by finding the test that covers the behaviour you are
about to change, and make new behaviour bring its own test. A red test is not a formality here:
every one of those tests exists because something in it broke somebody's game once.

## Fuzzing the parsers

```bash
cd gpui
cargo run --release -p mm-ci -- fuzz
cargo run --release -p mm-ci -- fuzz --target zip
cargo run --release -p mm-ci -- fuzz --target kv
cargo run --release -p mm-ci -- fuzz --seed 20260916 --iterations 500000
```

A mod's VPK index is written by whoever made the mod, and the app reads it on every start. The
walkers used to trust it: a file cut short came back as a crash rather than a refusal, in paths
that did not catch one. The command above throws truncations, forged lengths and
seeded byte noise at them for as long as you like.

Every zip the app opens comes through `gpui/crates/mm-core/src/formats/safe_zip.rs`, and `--target zip` fuzzes that
door. Valve's text KeyValues parser (`gpui/crates/mm-core/src/formats/kv.rs`) is fuzzed with `--target kv`.

A finding is written to `fuzz-output/` together with the seed that made it. Add it to the test
before touching the parser, so the fix has proof.

## When something broke for players

Fix it the way you fix anything else, with a test. Then add a file to
[docs/incidents/](docs/incidents/README.md): what happened, why, why nothing caught it, and what
catches it now. The last section names the tests, workflow steps and files that stand guard.
`mm-ci repo-check` (`gpui/crates/mm-ci/src/repo_check/incidents.rs`) fails when one of them is renamed or deleted and the write-up still
points at it, so removing a guard means saying in the same change what replaced it.

An issue labelled `regression` gets a write-up with its number in the `Issue` row. The radar lists
a closed one that no write-up names.

## Every user-facing string has a translation

The interface ships in Russian, English and Simplified Chinese. Russian text remains the key. The
twins are in `gpui/app/assets/i18n.json` and `i18n-own.json` for the window, and in
`gpui/crates/mm-core/src/app/i18n.rs` for what the core says.

A string with no English twin would show an English speaker Cyrillic in the middle of their app,
and nothing would crash to tell anybody, so a test in `gpui/app/src/i18n.rs` fails on a text in
the code without its English and Chinese. Catalog mod titles, file references and saved records
stay as the catalog writes them. Official item names in Chinese are read from the installed game
(`gpui/crates/mm-core/src/item_builder/cosmetic_names.rs`), and the complete Valve localization files are not
shipped. Release notes use English when no Chinese text is available.

Check named abilities against the [official hero data](https://www.dota2.com/datafeed/herodata?language=schinese&hero_id=109),
not a literal translation of the English or Russian name. Generic numbered ability slots remain
numbered; they do not identify a particular ability. Use official terms such as 至宝, 身心,
连杀配音 and 连杀特效, distinguishing audio from visuals. Cosmetic terms can be checked in
[Valve's Diretide page](https://www.dota2.com/diretide?l=schinese) and
[workshop requirements](https://www.dota2.com/workshop/requirements/announcers?l=schinese);
痛苦魔方 is also named in the [Chinese official update notes](https://www.dota2.com.cn/wapnews/article/details/20260325/220462.html).

New languages are welcome. Say so in an issue first, so two people do not translate the same file
in the same week.

## Open an issue before you build

For a fix, go straight to a pull request. For anything larger, say what you intend to do first.

It costs one message and it saves the two expensive cases: two people building the same thing in
two different shapes, and a change that gets turned down for a reason that was never written
down anywhere ("the language folder is chosen that way on purpose, and here is the measurement").
An issue also gets you the part of the domain nobody has documented yet, which in this project is
usually the part that matters.

If you are working with a coding assistant, [AGENTS.md](AGENTS.md) is the same ground stated for
it: what the project is, what it refuses, and how work gets signed.

## What a good pull request looks like

- One change. A fix and a refactor in the same branch take three times as long to review.
- A description that says what to click to see it work. "Install two skins for the same hero and
  look at the library banner" saves a reviewer twenty minutes.
- Screenshots for anything visual, both languages if the text changed.
- No reformatting of code you did not otherwise touch. A diff where the change hides among two
  hundred moved brackets will be sent back.

## Dependencies

The program's dependencies are the crates in `gpui/Cargo.toml` and the crates' own manifests. The
VPK parser and writer, the KeyValues reader and the update logic are written here, because every
dependency is a stranger with write access to a game folder on 27,000 machines.

That is a bias, not a ban. A pull request that adds one needs to say what it replaces and why
writing it ourselves is worse. What `package.json` lists only checks the scripts and ships in
nothing.

Dependabot proposes updates every Monday. A minor or patch update queues itself to merge and goes
in once every required check has passed. A major one gets the
`major-update` label and waits for the maintainer's decision, because a new major version of a library or of the site generator can pass every check and still
ship something broken.

## What will not be merged

- More telemetry or analytics than [PRIVACY.md](PRIVACY.md) lists, or any of it without its off
  switch.
- Anything that downloads and runs an executable from somewhere other than that program's own
  releases.
- Writes to the game folder that skip the transaction helper. If it cannot be rolled back, it does
  not go in.
- Mods. The catalog belongs to [h6rd](https://github.com/h6rd/Dota2PornFxWeb) and its authors; a
  new mod goes to them, not here.
- Whole-project reformatting, style rules added to the linter config, or a rewrite of the window in
  another framework.

## Style

Rust in `gpui/`, JavaScript for the tools and their tests. Comments explain why a thing is the way it is, especially when it looks wrong: most of them
exist because a game update, a VPK edge case or a user's report made the obvious version fail.
Match the surrounding code and the surrounding comment density.

`.editorconfig` covers indentation and `.gitattributes` covers line endings. `cargo clippy` reads
the Rust, and `npm run lint` runs eslint over the JavaScript, and its config carries no style rules on purpose - only rules that answer whether a line
will throw the first time somebody reaches it, `no-undef` chief among them. A run with formatting rules on would produce a reformatting commit nobody can review,
and a CI gate that fails on spacing teaches people to skim CI, which is worth nothing on the day
it has something real to say. Send a change that fails `npm run lint` and CI will stop it before
the suite even runs; send one with unusual spacing and nothing will.

**Anything that needs the network fails quietly.** The catalog, the fingerprint index, the
update check, the icon toolchain: every one of them has to leave a working app behind when it
cannot reach anything. A user with no connection still has the mods already on disk, and a
feature that throws because GitHub is unreachable is a bug rather than an outage. Cache what
came back, use the cache when nothing comes back, and say so in the interface rather than in a
dialog nobody can act on.

## How a change reaches main

Through a pull request, the maintainers' own changes included. Once the required checks are green
it joins a merge queue, which runs the checks again on top of the newest main and then lands it.
No approval is required: the checks are the gate (DECISIONS.md, "Every change reaches `main`
through a pull request"). A pull request from outside the project still needs a maintainer to
merge it, and that is when it is read. The checks: the suite on
Linux and on Windows, CodeQL, the Linux build and its start-up run,
installing a mod through the window on Linux and on Windows, and one rule of its own. CodeQL has
to come back clean as well: a pull request that adds an alert at High or higher does not merge. A pull
request that fixes something changes a test as well, or carries a line `No-Test-Because: <reason>`
in a commit message or in its description. `npm run verify` runs the same lint and script tests on
your machine before you push.

A version goes out from a tag, as a draft that becomes public only after its installer and its
AppImage have each installed a mod. [RELEASING.md](RELEASING.md) has the steps, and what to do when
a release goes wrong.

## Response times

An issue gets a first reply from the project within 72 hours. A pull request is looked at within
3 days: merged, sent back with what to change, or closed with the reason. A report sent the way
[SECURITY.md](SECURITY.md) describes gets a reply within 48 hours.

These are checked rather than hoped for. Every morning a workflow reads what is open and rewrites
the pinned "Project status" issue, and anything past these times is marked overdue there and
sent to the maintainer.

## Reporting a bug

The app writes a diagnostic archive: Settings, Diagnostics, Export report. It holds the app log, the manifest,
the load order and what the app thinks about your installation. Attaching it turns most reports
into a five minute fix.

Read it before you send it. It carries logs (the app's and the game's console), the list of your
mods and your settings. The home folder is taken out of the paths the report writes itself, but a
line in a log can still name it. What it holds is described in
[PRIVACY.md](PRIVACY.md#the-diagnostic-report).

Security problems go to [SECURITY.md](SECURITY.md) instead of a public issue.

## Licence

GPL-3.0. Opening a pull request means your change ships under it as part of this program.

Before your first pull request merges, a bot asks you to sign the
[Contributor Licence Agreement](docs/CLA.md) with one comment. You keep your copyright. The
agreement confirms the licence your code ships under, rules out any closed licence for it, and
lets the maintainers send takedown notices for your code when somebody repacks or steals it,
without asking you each time. One signature covers your earlier and later contributions too.

Section 7 of that licence allows a short list of extra terms, and this repository uses them: keep
the credit the app shows, give your own build its own name and icon, and say on its download pages
that it is not an official build. [NOTICE](NOTICE) has the text. None of them restricts what you
may do with the code; they restrict passing it off as something else.

## Where to ask

Open an issue, or find the `#mod-manager` channel in the catalog's
[Discord](https://discord.gg/PBvG8D9MxT).
