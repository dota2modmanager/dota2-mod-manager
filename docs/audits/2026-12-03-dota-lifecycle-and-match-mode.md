# What reacts to Dota opening and closing, and where match mode sits among it

Read on 2026-12-03, against `main` after #952. It was written for the three match mode pull
requests, to find where a restart done by the app itself (Restart & play, and later Auto close)
could collide with anything else that watches or writes around the game. What was done: every place
that asks whether Dota runs, and every listener of `game:running` and `game:quickExit`, found by
search and read. Nothing here was run against a real game.

## How the app knows

`crates/mm-core/src/game/game_watch.rs` takes a snapshot of the process table: every second while
Dota is open and every five while it is closed (`crates/mm-core/src/owner/owner_watch.rs`), and
tells the window `game:running` when the answer changes. Everything below reads that one answer.

## What reacts to it

| What | When Dota runs | Where |
|---|---|---|
| The gate in front of installing, switching and picking looks | Refuses with "close Dota first". 26 call sites: install 11, toggle 8, cosmetics 7 | `Owner::blocked` in `crates/mm-core/src/owner/mod.rs` |
| The item table patch switch, and hero grids | Each refuses on its own | `crates/mm-core/src/owner/owner_game.rs`, `crates/mm-core/src/owner/owner_studios.rs` |
| Upkeep at the app's start | Writes nothing | `crates/mm-core/src/game/game_upkeep.rs` |
| Repair after a Dota patch | When Dota or Steam holds the game, it looks again later | `repair_after_patch` in `crates/mm-core/src/owner/owner_game.rs` |
| Play | Waits for the item table's build, puts right what an update broke, arms the crash watch, opens the Steam link | `launch` in `crates/mm-core/src/owner/owner_app.rs` |
| The crash watch | A Dota started within five minutes of Play that closes within a minute is a quick exit: a log line, a `crash:dota` count if statistics are on, and a bar in the window naming the mods installed since the last normal game, with a button that switches them off. A session of a minute or more counts as the last good one | `CrashWatch` in `crates/mm-core/src/game/game_watch.rs`, `renderer/shell/updates.ts` |
| The window | The status bar says Dota is open, and the My mods check window knows | `renderer/ui/statusbar.ts`, `renderer/views/library/check.ts` |

Nothing in this list writes a pak under a running game. Match mode keeps to the same rule: its
switch is kept while Dota runs and the rebuild waits for it to close, or for the next Play or start
of the app, which build whatever is pending (`schemaPending`). A test turns the switch with a running
Dota and checks that no build was asked for and nothing in the game folder changed.

## Restart & play

It asks Dota to close, waits, builds the hero's looks and starts Dota again through Play's own path.
Reading the list above against that sequence found two things to handle, and two that need nothing.

1. **The crash watch would call it a crash.** If Dota was started from Play and a restart closes it
   within a minute (pressed twice, or a hero swap soon after reconnecting), the close reads as a quick
   exit: the "Dota closed N s after launch" bar offers to switch off the player's newest mods, and a
   `crash:dota` count is sent. The restart marks its own close as expected, so the crash watch does
   not count it.
2. **Between the close and the start, the gate is open.** Dota is not running then, so an install or
   a switch pressed in that minute is allowed, and may write a pak while the build or the start is
   under way. The one gate in front of all 26 actions refuses while a restart runs, and so does Play.
   This is one condition in `Owner::blocked`, with no list of actions to keep up to date.
3. **Builds started meanwhile are safe.** A build asked for while one runs stops the older one before
   it writes, and the newest builds from the library as it is then. The restart waits for the answer
   of whichever build took over, and Play waits for all of them.
4. **What comes off after the match waits for Dota to close.** It never acts on a Game State
   Integration post alone, and the restart's own close does not count as the match ending, whether the
   game watch tells of it while the restart runs or a second later, once the restart is over: the
   restart marks that close as its own when it asks for it.

## Auto close

The same restart, so all four points hold, and it goes through the same gate. What it adds, each a
reason it cannot surprise the player:

- It is off until the player turns it on, and the dialog that turns it on says a reconnect is needed.
- It acts only in hero selection and strategy time, so switching it on in the middle of a game does
  not take the player out of it.
- A countdown of five seconds is shown in the status bar with a Cancel, and a cancel holds for that
  hero in that match.
- It stands down for a hero swapped with another player: the first hero Dota names in a match is
  kept, and a different one later in the same match ends it for that match.

## Not checked

- The updater installing a new version in the minute between the close and the start. The file
  transaction journal is meant to leave the game folder whole (`docs/ARCHITECTURE.md`, "All of it or
  none of it"), and Dota would stay closed.
- Dota itself answering the close on macOS and Linux. There the app sends a termination signal with
  `pkill`, and a kill only when the player presses Force close after five seconds, which is what
  `taskkill` does on Windows. Inside an AppImage the command runs in the host's environment, as the
  app's other launchers do. A test ends a stand-in process the same way on each system in CI, so what
  is proved there is the command and not Dota's reply to it, which has only been seen on Windows.
- What Dota reports in a hero swap. Whether `hero.name` changes, and when, is unknown until it is
  seen in a lobby with a second player.
