# Architecture

How the app is put together, and why it is put together that way. Written for somebody who wants
to change it. The individual files carry the fine detail in their header comments; this is the map
between them.

## The shape

Electron, three processes, one bridge.

```
src/main.ts        Electron lifecycle and the order the app starts in; everything else is a module
  ├─ src/services.ts   every long-lived service, built once
  ├─ src/ipc.ts        every IPC module, registered over one AppContext
  └─ src/*.ts          everything that touches disk, network or the game folder
preload.js         the only channel between the two sides: window.api, built with contextBridge
renderer/          the window: TypeScript and React, built by Vite into out/renderer
```

The renderer can do nothing on its own. It has no Node integration, no file access and no network
beyond what `window.api` exposes, and the window refuses to navigate away from its own page. That
is not ceremony: the app renders guide text and mod names that come from a repository we do not
control, so the renderer is treated as a place where hostile strings end up.

So the main process does not trust it either. Every channel is registered through
`src/window-guard.ts`, which answers a call only when it comes from the top frame of one of the
app's two pages (the main window's and the removal window's) and its arguments fit the channel's
entry in `src/channel-args.ts`: types, sizes, the keys of an object, and for `settings:set` the
eight settings the window has a control for, so the game folder and the Discord account are not
one call away from a script. A channel with no entry there refuses to register, so the app does
not start with one. The same guard grants the page two browser permissions (the clipboard and
fullscreen) and nothing else, and locks every web contents the app creates against webviews, new
windows and navigation off its pages. Both windows run their page in Chromium's sandbox.
`test/window-guard.test.ts` holds the registry against every channel in the source and the
preloads, makes one real call of each to show the window is let through, and a list of hostile
ones to show a script is not; the window e2e fails on any refusal in the app's log.

## Where a feature lives

Anything a user can do to a mod touches four files, in this order:

1. A `src/ipc-*.ts` module gets an `ipcMain.handle('mods:something', ...)` that calls into `src/`,
   and `src/channel-args.ts` says what it may be handed
2. `preload.js` exposes it as `api.mods.something`
3. `renderer/api/` gives it a type: what it takes and what its handler answers
4. `renderer/views/` calls it and draws the result

Miss the second and the button exists but does nothing; miss the third and TypeScript refuses the
call. `test/ipc-contract.test.js` and `test/api-types.test.ts` hold the four together. The renderer is split by view
(`catalog.ts`, `library.ts`, `presets.ts` and `settings.ts`, the larger ones with their parts in a
folder of the same name) with shared pieces under `renderer/ui/`. Each draws with React components
from the folder of its name under `renderer/`: `catalog/`, `library/`, `presets/`, `settings/`,
`studio/`.

## Where mods end up

Dota mounts one folder named after the language of its **voices**, and that folder is mounted
before the game's own content, which is what makes mods possible at all. The name comes from
`AudioLanguage` in `game/dota/cfg/boot.vcfg`, so `src/gamelang.ts` reads that file rather than
guessing. A `-language X` in Steam's launch options overrides it: when X is a language Dota knows,
the engine mounts `dota_X` whatever boot.vcfg says, and the app follows it rather than fight it
(`modFolderFor` in `src/gamelang.ts`). The invented values older guides recommend (`dota_123`,
`-language mods`) stopped mounting anything in July 2026.

Inside that folder:

| What | Where it goes |
|---|---|
| A normal mod | `pakNN_dir.vpk`, slots 30 to 99 |
| A mod whose category must load early (trees, river, shaders, hero fx, ranged attack, hero items, optimization) | slots `pak02` to `pak29`, because a lower number wins; when those are full, the first free slot after them |
| The app's own pak | `pak64_dir.vpk`, the game's anti-cheat notice in plain words (`src/notice-text.ts`), never given to a mod |
| Minify's | `pak65` to `pak67` stay Minify's, so the two apps can share one folder |
| A terrain | its paks, plus the `maps/` folder it ships |
| A font | `game/dota/panorama/fonts`, originals backed up |
| A cursor | `game/dota/resource/cursor`, originals backed up |

Switching a mod off renames its file to `.off`, so the game skips it and the bytes stay. The
master switch uses a separate `.moff` suffix, on purpose: one state must never clobber the other,
or turning mods back on would resurrect the ones you had deliberately switched off.

## Installing one mod

`src/installer.ts`, roughly in order:

1. Resolve the catalog entry to a URL and a file name. The name comes from a repository we do not
   own, so it is treated as a name and can never become a path.
2. Download through `src/net.ts`, which tries mirrors when `raw.githubusercontent.com` is
   unreachable, and keeps the archive in the download cache keyed by that name. A second install of
   the same mod never leaves the disk. The built-in chain can be extended after a build has
   shipped: the signed `config/app.json` may name other places the archives are kept, which join
   the chain after our own copy and before the proxies. None of them is ever the origin, so what a
   host named there can do is serve a download or fail its checksum.
3. Open the archive through `src/safe-zip.ts`, the single door every foreign zip comes through.
4. Compare its contents against what is already installed and report conflicts (see below).
5. Pick a free slot: 02 to 29 for categories that must load early, otherwise the first free number
   from 30 up (`src/slot-zones.ts`). Combined packs exist for the same reason and are described in `src/vpk-write.ts`.
6. Write everything through `src/file-tx.ts`.
7. Record it in `manifest.json` through `src/library.ts`, inside the same transaction as the files.

## All of it or none of it

`src/file-tx.ts` is the reason the app can be trusted with a game folder. One install is five or
six writes, a removal is as many deletes, and switching a mod off renames every file it owns.
A failure halfway through, a locked file because Dota just started, a full disk, an antivirus
holding a handle, used to leave the folder in a state the game would happily load half of.

Every install, removal, switch and move between slots goes through one transaction that either
lands completely or rolls back completely, including files that were displaced to make room. Moves
between slots joined on 2026-10-01, after a test that refused each rename in turn found a swap that
could write one mod over another. The master switch is the one sweep outside: it only ever adds or
strips its own suffix, so a sweep that stops half way is finished by the next press. Nothing writes
there while `dota2.exe` is running, and the app checks that the game files are actually present
before it downloads anything, after a user moved their Steam library and had the app cheerfully
install forty three mods into the empty folder Steam left behind.

A transaction also outlives the process that ran it. Each step is written to a journal in
`userData/tx/` before it is taken (`src/file-tx-journal.ts`), so an app killed halfway, from Task
Manager, by Windows Update or by a power cut, is undone on the next start before anything reads the
library or touches the folder; one killed after its commit line is finished instead. The library
record is a step of the same transaction, so an install cannot leave paks without a record or a
record without its paks. `test/file-tx-crash.test.ts` kills each kind of change at every write the
process makes, recovers, and checks the game folder and the library byte for byte against the state
before the change and after it. `manifest.json` and `settings.json` outside a transaction are
replaced in one rename (`src/atomic-file.ts`), so a save cut short leaves the old file whole.

## VPK

`src/vpk.ts` is a full reader and writer for Valve's v1 and v2 pack format, written here rather
than pulled in, and it is the piece most worth reading first. Every caller imports it from there;
the code sits in the files behind it: `src/vpk-read.ts` (the index and entries), `src/vpk-fingerprint.ts`
(what a mod is, whatever it is packed as),
`src/vpk-write.ts` (building, packing a folder, combining, merging, splitting) and
`src/vpk-analyze.ts` (which heroes and slots a mod's paths touch). It parses the directory tree, reads
entries with their CRCs, writes single and multi-volume archives, merges a multi-volume mod into
one file, splits an archive that carries two heroes into one file per hero, and combines several
mods into a single pak so a hundred mods can share the slots.

Everything it writes is verified round trip in the tests, byte for byte, against real catalog
archives rather than synthetic ones.

## Knowing what a file is

Two mechanisms, for two different questions.

**What is in this archive?** `analyzeVpkPaths` reads the canonical paths inside a VPK and works
out which hero it changes and which equipment slots it replaces, so an imported file shows up as
"Nyx Assassin (model, arms, head, weapon)" instead of "unknown file".

**Is this the mod I think it is?** `fingerprintVpk` hashes the sorted list of `path:crc` pairs
from the index, which is independent of how the archive was packed, so the same mod downloaded
from the site and installed by hand produces the same fingerprint as ours. A published
`fingerprints.json`, regenerated by a scheduled workflow on the `catalog-data` branch, maps
fingerprints to catalog identities.
That is what lets the app adopt a file a friend installed by hand instead of demanding it be
deleted and downloaded again.

## Conflicts

Two mods that carry the same file cannot both win, and the game silently picks by slot number. The
app compares **contents, not paths**: a shared path only counts as a conflict when the CRCs
differ. Without that, every pair of mods looked like a conflict, because Valve's compiler bakes
the same stock materials into every VPK and authors carry the same filler particles between their
own mods. Paths were the first attempt, a blocklist of stock paths was the second, CRC comparison
is the one that works.

## The item schema and the item table switch

Some things cannot be done from a language folder at all. The engine reads
`scripts/items/items_game.txt` through the MOD path only, so skinchanger-style sets with their own
effects and the free cosmetics the game already ships do nothing from where mods normally live.

Supporting them means registering another folder ahead of the game's content, which means editing
`gameinfo_branchspecific.gi` and re-signing it in `dota.signatures`. That is a change to Valve's
own files, so it is off until the user agrees to it once. Since 3.0 there is no switch in the
status bar: the first look, set or preset that needs the table asks (`renderer/ui/game-files.ts`),
and Settings, Game files turns it back off. `src/patcher.ts` performs it and reverses it byte for byte, and
`src/schema-service.ts` decides when the schema is rebuilt: always from the installed game's own
item table, never from a copy a mod happened to ship.

It is rebuilt on every pick, switch and removal, so `src/schema-build.ts` keeps each item builder
pick as it was built, by item and effects, until the game or the app changes, and builds from the
window run in the background a step at a time. Electron draws the window from the main process's
thread, and a build that held it for seconds left the window black after an update (issue #286).
The long walks (the game's index, the table's items, the soundevents, the check of the built
table) are generators that pause every few dozen milliseconds (`src/steps.ts`); a newer request
stops an older build before it writes, the pak is written without holding the thread, and Play
waits for the last build. At start and after a Dota patch the repair builds behind the open window.

### Compiling what has no base

An arcana base (`src/arcana-bases.ts`) is the arcana taken apart and compiled again by hand, so
that every file sits at a path the plain hero reads. An arcana nobody has made one for can go
through the same compiler, Valve's `resourcecompiler.exe` from the Workshop Tools, and
`src/resource-compiler.ts` runs it: sources are written into an addon of ours,
`content/dota_addons/d2mm_<id>/` of the install the compiler belongs to, compiled one at a time
into `game/dota_addons/d2mm_<id>/`, read back as VPK entries, and both folders are deleted whether
the compile worked or not. The compiler is never downloaded, because it is Valve's and not open
source: it is the game's own (`game/bin/win64`), or one picked in Settings through a dialog of the
main process, never a path from the window. The tools exist only for the Windows build of Dota:
on Linux Steam installs them while Dota runs through Proton, and the compiler runs under Wine, in a
prefix of the app's own in `userData/wine` made once with `wineboot` (`src/wine.ts`). Going back to
the Linux build to play, Steam deletes the Windows files and the compiler with them, so once the app
has seen the tools it copies what only the Windows build has into `userData/workshop-tools`:
`game/bin` (about 700 MB), and of `game/dota` and `game/core` their `bin/win64`, DX11 shaders,
`.fgd` files and tools asset list (456 MB more; the whole difference between the two builds there).
Every other entry of those two is a link to the user's game, made again on each use, and the copy
runs whenever the game's own is gone (`src/workshop-tools.ts`). The Check
button in Settings compiles an empty model through all of it, counting its steps on the bar at the
bottom, and the answer is kept until another compiler is picked or a patch replaces it. Taking the item's model apart into
those sources (Source 2 Viewer's export) is the next half and is not here yet.

## Presets

A preset is the set of enabled mods, and the looks from the game that were on, kept slot by slot
(`src/library.ts` picksOn). Applying one switches its mods on and every other mod off, and the same
for the looks: each of its own on in its slot, every other one off, kept in My mods. A preset of 20
is 20 whatever was on before. It travels two ways.

**As a link.** `src/preset-link.ts` encodes catalog identities, not file names, into
`d2mm://preset/<code>`, and a look as its slot and item: deflate, base64url, a code short enough for a chat message. Catalog file
names change when their author renames them; the identity triple does not. The clickable form is
an https page that hands the code to the app, because chat clients only linkify http and https.

**As a file.** `src/preset-share.ts` writes `.d2mm`, a zip holding the manifest and, for anything
with no catalog identity, the mod itself. It is parsed as if it came from a stranger over Discord,
because it did: paths are matched against a strict pattern, a record that does not parse is
dropped whole rather than half trusted, and a buffer is validated as a VPK before it reaches the
game folder.

A single mod has a link of its own, `d2mm://mod/<category>/<name>[/<look>]`, each part
URL-encoded (`src/deep-links.ts` parseModLink). It installs nothing either: the window opens the
catalog on the mod's category with the mod's window on top, on the look the link names. A link
that started the app waits in `renderer/views/catalog.ts` until the catalog has loaded, and a mod
behind the adult question stays behind it.

## Shuffle

A category of looks from the game can shuffle, and so can a hero's saved looks in the Hero builder:
the player flags looks on their cards, and each time Dota closes the category or the hero gets
another one of them. One that shuffles with nothing equipped gets its first look the same way, a
category and a hero alike. Dota reads the item table once, at its start, so a look can change
between launches and never during one.

The lists and their switches are one settings object (`src/shuffle-state.ts`), a roll is
`src/shuffle-roll.ts`, and `src/shuffle.ts` decides when one happens. There are two ways in. A close
of Dota comes from match mode's `onRunning`, which already owns that moment: the roll changes the
library before match mode asks for its build, so a close is one build. It needs Dota to have been
seen open, because the game watch says "closed" at every start and every reload, and it is not asked
for when Restart & play is the one closing Dota, or when match mode last heard of a match still being
played (one with a match id, before the post-game screen): that is a crash or a quit the player
reconnects after. The other way is ReShuffle in the status bar, or a category's own button in the
rail for that category alone, which asks for a build of its own and is refused while a build or a
restart is under way. Shuffle all uses the same roll for a group with nothing equipped, when it would
not be refused, and otherwise leaves it to the close.

A shuffle action is all or nothing. A look reaches the game by a build, and a build that is
cancelled or fails takes the action back with it: the look, the list and the switch, which for
Shuffle all means no list at all if there was none (`src/shuffle-undo.ts`). Cancel restores the
lists and switches beside the looks it already restores; a failed build restores only what a roll
changed, since a look picked by hand is kept for the next build.

A look flagged from its card switches the shuffle on when the list then has two looks or more, because
that is when it can shuffle, and whatever it was switched off for. Into an empty list it brings the
equipped look with it, and at no other time: one the player took out stays out. A list given whole (Shuffle all, Clear shuffle) starts nothing here.

A roll rewrites the category's one row in My mods, or every look it landed on would leave a row.
Nothing that picks a look knows about any of this: a group keeps what it wore when it last shuffled,
and a category found wearing something else was changed by hand, which switches its shuffle off.
What a preset does with the lists is `src/shuffle-preset.ts`.

The window keeps one copy of the lists (`renderer/catalog/shuffle/store.ts`) and asks for them again
only when something has happened that can change them: a look on or off, a preset applied, a saved
look deleted, Dota opening or closing, match mode, the Mods switch, and a build starting or ending,
which the app says as `shuffle:changed`.

## The catalog is somebody else's

Chinese item labels are resolved from Valve's installed localization by `src/cosmetic-names.ts`.
The renderer's `renderer/ui/cosmetic-name.ts` uses these labels for display and bilingual search,
keeping canonical names for icon lookup, favourites and saved picks. Missing names keep English.

Mods, previews and guides come from [Dota2PornFxWeb](https://github.com/h6rd/Dota2PornFxWeb), and
when GitHub is unreachable they come through public proxies. That whole path is untrusted: guide
HTML goes through an allowlist of tags, and a file name from a catalog record is a name and not a
path. Who is allowed to have written the bytes in the first place is the next section.

In Chinese, `renderer/ui/catalog-name.ts` supplies display labels for catalog titles, styles and
groups from the locale JSON dictionaries. Search accepts both labels and original names; record
keys, downloads and saved styles remain canonical. `renderer/ui/guide-name.ts` translates known
guide strings by exact match before the existing HTML sanitizer, preserving commands and links.

## Who is allowed to have written this

Everything the app downloads travels a route it does not control. `raw.githubusercontent.com` is
slow or blocked for a good part of the userbase, so `src/net.ts` falls back to public proxies,
and a proxy is a stranger handing over bytes that claim to be GitHub's. TLS proves you reached
the proxy. It says nothing about where the proxy got the file.

So each thing carries its own proof, and each has a different answer to a proof that fails.

| What | Proof | A failed check means |
|---|---|---|
| Catalog data: `mods.json`, `constants.json`, `guides.json`, `mod-hashes.json` | ed25519 signature by the catalog's author, public key pinned in `src/catalog-signature.ts` | keep the last good copy; on a first run, no catalog and an error |
| A mod archive | sha256 from the signed `mod-hashes.json` | drop that mirror's copy, delete the part file and ask the next mirror; refuse the mod only when every mirror fails the same check |
| `config/app.json`, the switches and notices this project can change after a release | ed25519 signature by this project's own key, pinned in `src/remote-config.ts` | ignore the file, exactly as if it were unreachable |
| `config/presets.json`, the ready-made presets the Presets screen offers | ed25519 signature by the same key, checked in `src/ready-presets.ts` | keep the last good list, or show none |
| The item builder's hero bases: `manifest.json` in `dota2modmanager/hero-base-fixes` | ed25519 signature by the bases' author, a key of its own pinned in `src/arcana-base-store.ts` | keep the last good list and the bases already here; a base not here yet is built from the game's files |
| A hero base's file | git's hash of it, from that signed manifest | the base is not ready; asked for again in five minutes |
| The Source 2 toolchain executable | version and sha256 pinned in `src/toolchain.ts`, checked before anything is unpacked | do not unpack it; item icons fall back to the wiki |

The three answers differ because what each file costs differs. Without a catalog there is nothing
to show, so the app keeps yesterday's rather than nothing. Bytes that fail their hash never reach
a game folder. The switches are an improvement on knowing nothing, so a copy that cannot be
trusted is worth exactly as much as no copy, and the app carries on without it.

### A mirror can be wrong about a mod without the mod being wrong

A failed checksum says one host handed over the wrong bytes. It does not say the mod is bad, and
for the first day of hash checking the app treated the two as the same thing: the download
stopped on the first mismatch and the other mirrors, which had the right file, were never asked.

The bucket had gone stale to make that visible. `tools/r2-sync.mjs` skipped any object already
there under the same name, so 24 archives their author had replaced still sat in the bucket in
their old versions - one of them since August. Anybody who cannot reach GitHub is served from the
bucket first, got the old bytes, and watched the install stop with a checksum error while three
proxies carried the current file.

So `downloadFile` in `src/net.ts` now spends the mirror rather than the mod: a wrong checksum
stands that host down for this file, the part file goes, and the next mirror is asked from the
start. Only a file that every mirror disowns is refused. And the sync compares what is here
against the size upstream reports, then measures the bytes it fetched against the published
checksum before uploading, so this bucket cannot be the reason a check fails.

*Check:* `test/net.test.ts`, "a mirror serving a stale copy costs that mirror its turn".

### And the list can be wrong about the file

`mod-hashes.json` is rebuilt by a bot in the catalog's repository. On 2026-09-10 it named a hash
for `heroes/Axe Kratos.zip` that no copy of that archive has ever had - not GitHub's, not the
API's, not any proxy's - so that mod was refused for everybody, working GitHub included. One mod
in 1,178 checked, and complete for that one.

A published hash is worth having because a proxy is a stranger, and it proves the bytes are the
ones the catalog's author signed for. It proves nothing about GitHub itself: the list lives in
the same repository as the archives, so whoever could rewrite one could rewrite the other. So
when no copy matches, the file the catalog's own host serves is taken and the result is marked
unverified, rather than the mod being refused over a list that has not caught up.

The guarantee that survives, and the one that was actually worth having: no proxy can get bytes
installed that the catalog's own host did not serve. A mod hosted somewhere else entirely (the
catalog keeps its heaviest on Hugging Face) gets no such waiver, because there the published hash
is the only thing tying those bytes to the catalog. Neither does the app's own update or the
Source 2 toolchain: those hashes are pinned in this repository, and a mismatch there is the thing
being guarded against.

*Check:* `test/net.test.ts`, "a published hash no copy matches is a stale list, and the origin
wins", next to the three tests that say who does not get that treatment.

### And the cache in front of the mirror has its own copy

Writing a new object into R2 does not change what Cloudflare has already handed out, and `.zip`
and `.vpk` are among the extensions it caches without being asked. So a replaced archive keeps
arriving from the edge in its old form until that entry expires: measured on 2026-09-10, one of
the twenty-three archives refreshed that day was still being served in its 28 August version an
hour later.

`tools/r2-sync.mjs` now purges every object it replaced, and only those - an object nobody could
have downloaded yet is in no cache. It needs `CLOUDFLARE_ZONE_ID` and a token allowed to purge
that zone; without them the run says which objects wanted purging and finishes green, because a
sync that copied everything correctly is not a failed sync.

The app is not relying on any of this. A copy that fails its checksum costs the mirror its turn
either way. This is so the mirror stops being wrong, not so the app stops coping.

*Check:* `test/r2-purge.test.js`, and `curl -sI https://cdn.dota2modmanager.com/assets/files/<a
recently changed archive> | grep cf-cache-status`.

### The archives the list has not caught up with

`mod-hashes.json` is rebuilt by a bot after mods are added, so the newest archives are not in it
yet: 21 of 992 on the day it arrived. Those fall back to what the app did before the list
existed, which is to remember the sha256 of the first copy it ever downloaded and refuse
different bytes under that name afterwards. That catches a substitution on every download except
the first. Refusing them instead would break the newest mods for everyone until somebody else's
bot ran.

### Data and its signature can arrive from different moments

The catalog writes a file and its signature in one commit, so the repository is never
inconsistent. `raw.githubusercontent.com` is: it caches and purges per file, and on 2026-09-10 it
served this project its own config from one commit and that config's signature from the one
before, for minutes after the push. A cache-busting query string does not shake it loose.

To a signature check that looks exactly like a forgery. So `Catalog.fetchSigned` asks again from
the one source that cannot be half-updated: the site's own copy at `dota2modmanager.com/mirror/`,
which goes out in a single deploy. It can be a day behind, and a day-old catalog that verifies
beats no catalog at all. Whoever rewrote a proxy did not write the site, so a real forgery fails
there too.

### Where the keys are

Two pinned public keys, both in the source and both meant to be read: the catalog's author holds
the private half of the first, this project holds the private half of the second outside the
repository. `*.pem` is in `.gitignore` and a test walks the tree to make sure neither private
half was ever committed. `tools/sign-catalog.js` is the whole signing side, has no dependencies,
and is what the catalog's author runs.

Editing `config/app.json` without re-signing it would publish a file every client quietly
refuses, and nobody would notice until a switch was needed. `test/remote-config-signature.test.ts`
fails the build instead, and prints the command that re-signs it.

What none of this covers is in [DECISIONS.md](DECISIONS.md) under Known gaps, including the one
that matters most to a new user: the installer itself carries no code-signing certificate.

## Surviving a patch

A game update overwrites the search-path patch and moves the item table underneath the built
schema. `src/patch-watch.ts` notices the update while the app is open, because Steam patches in
the background and most people press Play in Steam, and the repair runs by itself. The patch is
also rebuilt when it was copied from an older `gameinfo.gi` than the game has: build 6946 renamed
the language path key, and a patch from the day before stopped mounting the language folder.

The built table is rebuilt the same way when the app's own code changed, at the next start or press
of Play. Picks are kept as records and built from the game's files, so their models, sounds and
pictures are only as right as the code that built them: the stamp in settings names both the game's
item table and a fingerprint of `src/` (`builderStamp`). Before it, a fix to the item builder never
reached a pick until the pick was taken off and made again.

After the repair, `src/update-impact.ts` compares Valve's files that installed mods replace with
what the update shipped. A mod whose copies the patch changed or removed is marked "pre-patch" in
My mods and named in the banner about the update: it now puts old files back over new ones.

The game's own index only describes the build on disk: the one before it is gone the moment Steam
writes the new one. So the module keeps a note, `update-impact.json` in userData, of Valve's CRC
for every path an installed mod replaces. That is thousands of paths, not the 388 000 in the index,
and the index is read again only when it changed or a new mod brought paths the note lacks. The
mark stays until the mod's own file changes, or until its owner takes it off from the row's menu.
Nothing here goes over the network.

## Watching Dota updates

The app learns about a patch when it lands on the player's disk. This repository learns about it
when it ships, from [SteamTracking/GameTracking-Dota2](https://github.com/SteamTracking/GameTracking-Dota2),
which commits every Dota build as text within the hour: `steam.inf` with the build number,
`gameinfo.gi`, a listing of every file in `pak01` with its CRC and size, and the strings of the
game's binaries. Build 6946 renamed a search-path key in a public commit there the same hour;
this project heard about it from a Discord announcement that evening.

- `tools/dota-diff.mjs` (`npm run dota:diff`) compares two builds. It leads with what the app's
  patch depends on: the search paths in `gameinfo.gi`, the search-path keys the engine reads
  (`engine2_strings.txt`), `gameinfo_branchspecific.gi` and the item table. Then the `pak01` diff
  by folder and by hero, and with `--mods`, which files of the given mods the update reached.
- `.github/workflows/dota-watch.yml` runs `tools/dota-watch.mjs` twice an hour. A build the
  [Dota updates](https://github.com/dota2modmanager/dota2-mod-manager/issues/225) issue has not
  reported becomes a comment there, and the issue body remembers the last one. A change to what
  the patch is built from also messages the maintainer on Discord.
- The comment names the catalog mods that replace files the build changed or removed. Their file
  lists come from `mod-paths.json`, which the fingerprint job (`tools/gen-fingerprints.js`) writes
  to the `catalog-data` branch out of the archives it already downloads.

The app never asks GameTracking anything. If it goes away, the issue goes quiet and nothing a
player has changes ([DECISIONS.md](DECISIONS.md)).

## Updates

The installed build updates through `electron-updater` from GitHub Releases. The portable build
deliberately does not: an unsigned executable that renames and relaunches itself is the shape
antivirus vendors flag, and this project has already had one false positive. It downloads the new
build next to the old one instead and says so (`src/portable-update.ts`).

## Checks, tests and the sandbox

`npm run lint` is eslint with no style rules at all: `no-undef` and a short list of others that
answer whether a line will throw the first time somebody reaches it. It runs before the suite,
because when it fails there is nothing below it worth reading.

`npm test` is plain `node:test`, no framework, more than 80 files, run on every push and every pull request
on Linux and on Windows. Five of them hold this project against itself rather than testing a
module: the IPC contract (every channel has a handler, every handler runs, and `src/ipc.ts` hands each
module what it unpacks), the renderer's imports, the release contract, `DECISIONS.md`
against the repository it describes, and the write-ups in `docs/incidents/` against the tests
and workflow steps they name as guards.

The checks are checked too, for the ways a green run can prove nothing. `test/suite-integrity.test.ts`
parses every test file with TypeScript and fails on a test that reaches no assertion (in its own
body, a helper, or a function it hands its body to), on a test skipped or marked `only` on every
machine, and on a test file the runner's globs would never pick up. `test/workflows.test.js` fails
on a job with no `timeout-minutes`, so a hung step fails within its limit instead of holding a
check "pending" for GitHub's six hours. The e2e fails a launch whose window script reported no
steps, and the simulator fails a scenario that wrote no check. `tools/mutate.mjs` then asks
whether the assertions that are there would notice a deliberate breakage.

`tools/sandbox.js` builds a throwaway Dota tree with the real game's `gameinfo.gi` and a
`pak01_dir.vpk` built from its own item table, then downloads real catalog mods into it. Install,
load order, packs, the schema patch and language folders are tested there rather than against
anybody's actual installation. See [CONTRIBUTING.md](CONTRIBUTING.md).

Every launch against it is held to it. `npm run start:sandbox`, the e2e and the simulator start
the app with `--write-jail=sandbox`, and `src/write-jail.ts` then refuses every Node call that
would change the disk anywhere else (a write, either end of a rename, a delete, a folder, a file
opened for writing), judged by the real path, so `..` or a junction inside the sandbox pointing
out of it does not get past. Steam's detection is held to the same folders, so the app never sees
the real game in the first place. On 2026-10-03 a sandbox whose saved path had gone stale wrote
into the real game; `test/write-jail.test.ts` replays that with the folder check broken on purpose
and checks that the real game stays byte for byte as it was, and the e2e fails unless every launch
logged that it was held and none logged a refused write.

`tools/e2e.mjs` drives the app in that tree the way a player does. It writes a fixture catalog and
a fixture archive into the app's caches, starts the app twice, and clicks: install, switch off,
restart, switch on, remove. Then it starts the app the way the uninstaller does and answers the
removal window three ways: Cancel (exit 3, nothing touched), nothing ticked (exit 0, the mod
stays), everything ticked (exit 4, the language folder and the game's own gameinfo files byte for
byte as before the first launch). After each launch it compares the disk with what should be
there. No network is involved. That is the Electron window, run by hand (`npm run e2e`). The program that
is released is `gpui/app`: `.github/workflows/gpui.yml` builds and packs it, and drives the packed program
the same way on Linux and on Windows with an e2e of its own under `gpui/tools`, and both jobs have to pass
before a pull request merges and before a release builds. The built program is kept in the cache under the
hash of all that goes into it, so a change that touches none of it is checked in minutes;
`test/program-inputs.test.js` holds that list to the code.

The update is checked on the packages people install, not on the source tree. `release.yml`'s
`try-update` installs the last published release, gives it a mod and a favourite through its own
window, runs the draft's installer over it with `/S` as an update does, and runs
the same e2e with `--upgrade`, which requires the new version to report itself and to find the mod, its
state and the favourite where the old one left them; then the uninstaller the new version installed
removes it. The `update` job of `.github/workflows/gpui.yml` does the same with an installer built from
the commit, on a pull request that touches what an update goes through, on `main` and weekly, so the
release step has run before a release depends on it.

`tools/sim/` runs the app on simulated machines. A machine is a screen (the work area and the
scale Windows would give the window) and a renderer (the Chromium switches that decide how the page
reaches the graphics card), both listed in `tools/sim/profiles.json`. Scenarios drive the real
window with real input events and check what a person would see: `scroll` flicks through the
463 hero mods, then compares each resting frame with a forced repaint of it, which is how stale
tiles on some graphics drivers show up, and checks that the end of the list is inside the window
and the window inside the screen. `browse` visits every section, category, the search and the mod
window. `mods` installs seven real mods from their cards, reorders two that replace the same file,
switches them off and removes them. `presets` saves a preset, applies it over a changed state and
again after one of its mods was deleted. `import` picks renamed catalog mods in the file dialog
and a folder of them (the dialog's answer is played by `tools/sim/steps.js`), checks the app
recognises and links them, and cancels once. `settings` switches the language and reads every screen
for text left in the other one, and changes the scale and the switches. `game-session` plays the
game starting, quitting and being updated or checked by Steam (`tools/sim/world.js`). `a11y` runs
axe-core and reads Chromium's accessibility tree over every section and window, walks the app with
Tab, and opens, installs and removes a mod with the keyboard alone; what it holds the app to is in
[docs/accessibility.md](docs/accessibility.md). The first
machine of a set runs every scenario; the others run the ones a screen or a renderer can change
(`looks` in the profiles). `tools/sim/dota.js` is a model of the game's
loader, run over the sandbox after each step: what it mounts, which pack wins each file, whether
our packs' bytes match their CRCs, and whether the item schema points at files the game can load.
Every scenario also fails on an error in the page's console. `npm run sim` runs the set for this
system and writes `e2e-output/sim/index.html`.

## On disk

```
%APPDATA%/Dota 2 Mod Manager/
  settings.json      the game path, the language folder, UI preferences
  manifest.json      installed mods, pack members, presets
  downloads/         the archive cache, keyed by catalog file name
  packs/             the source VPK of each member of a combined pack
  backups/           the originals of any Valve file the app replaced
  tools/             external tools, downloaded on demand
  wine/              on Linux, the Wine prefix resourcecompiler.exe runs in
  workshop-tools/    on Linux, the copy of the Workshop Tools kept after Steam removes them
```

The portable build puts the same tree next to its executable, and falls back to `%APPDATA%` when
that location is not writable.

## File map

| File | What it owns |
|---|---|
| `src/main.ts` | Electron lifecycle, auto-update, and the order the app starts in |
| `src/services.ts` | Every long-lived service, built once in the order they depend on each other |
| `src/large-answer.ts` | An IPC answer too big for one message: its big pieces stay in the main process and `preload.js` fetches them in slices. |
| `src/ipc.ts`, `src/ipc-*.ts` | Every IPC module registered in one place, and the handlers themselves, one file per group of channels, each naming what it needs |
| `src/page/api.js` | The window's bridge, as main's Tauri build had it; `tools/gen-preload.mjs` puts `api.js` into `preload.js` over Electron's IPC. Every channel it calls is answered by an `ipc-*.ts` module |
| `src/schema-extras.ts`, `src/everyone-budget.ts`, `src/stock-props.ts`, `src/stock-files.ts`, `src/stock-portraits.ts` | The Match options' part of the build: the user's look on everybody (but the heroes left out), the game's default cosmetics on everyone else, and the default ward and courier, each within the budget of entries the game can take ([#414](https://github.com/dota2modmanager/dota2-mod-manager/issues/414)); without the table, the default cosmetics as files in the picks' pak; and, when asked, the heroes' own portraits instead of the ones the items swap in |
| `src/gameinfo-convars.ts` | Dota Plus forced on the client and every chat emoticon unlocked: console variables in gameinfo.gi's ConVars block, each line marked as ours, written at start and when the switch flips, signed where the game keeps a signature list, and taken out by Remove everything |
| `src/shuffle.ts`, `src/shuffle-state.ts`, `src/shuffle-roll.ts`, `src/shuffle-undo.ts`, `src/shuffle-preset.ts`, `src/ipc-shuffle.ts` | Shuffle: another look from the player's list in a category of looks from the game each time Dota closes, or now from ReShuffle in the status bar; the lists and switches, and what a preset keeps of them |
| `src/match-mode.ts`, `src/match-watch.ts`, `src/match-listen.ts`, `src/match-restart.ts`, `src/match-plan.ts`, `src/match-notify.ts`, `src/match-hold.ts`, `src/match-gsi.ts`, `src/match-app.ts`, `src/ipc-match.ts` | Match mode: Dota's Game State Integration names the player's hero in the draft, and Restart & play closes Dota, builds only that hero's item-builder looks (every other hero's are held back, so other players keep theirs) and starts it again; "Plan to play as" up to five heroes, and a heads-up notification in the draft. The Tauri build's `owner_match*.rs`, ported |
| `src/app-context.ts`, `src/electron.ts` | What the IPC modules are handed, and Electron asked for when a module registers |
| `src/window-guard.ts`, `src/channel-args.ts`, `src/channel-checks.ts`, `src/channel-cloud-args.ts` | Who may call the main process and with what: the sender, every channel's arguments, the page's permissions and navigation |
| `src/main-window.ts`, `src/app-page.ts` | The window: its size on the screen it opens on, the one page it may show, Ctrl +/-/0 |
| `src/dev-harness.ts`, `src/capture.ts` | `MM_SHOT`, `MM_EVAL` and the other switches a script drives the window with, and the screenshot they take |
| `src/game-upkeep.ts` | The work done at start: the game path, the mod folder following the audio language, the load-order layout, the migrations |
| `src/game-watch.ts` | Whether Dota is open, asked every few seconds and told to the window when it changes |
| `src/crash-watch.ts` | Dota closing seconds after Play, told to the window with the mods installed since the last normal game |
| `src/game-launch.ts` | The two watches on the game: open or not, and closed seconds after Play |
| `src/tray.ts`, `src/background.ts` | Start with Windows and hide in the tray on close, so the app is there when a Dota update lands; the logic, then the Electron side |
| `src/game-repair.ts` | Putting the game back after something else changed it: a Dota patch, Steam's file check, waiting while Dota runs |
| `src/app-repair.ts` | Settings' "Repair the app": the game patch, missing mod files and the rebuildable caches, a line per step |
| `src/patch-watch.ts` | Noticing a game update the moment it lands |
| `src/update-impact.ts` | Which installed mods a game update reached: Valve's files they replace that the patch changed or removed |
| `src/mod-update.ts` | Whether the catalog has another version of an installed mod (its fingerprint is not among the catalog's), and replacing it in its own slot ([#171](https://github.com/dota2modmanager/dota2-mod-manager/issues/171)) |
| `src/kv3.ts` | Binary KV3, versions 1 to 5, LZ4 or (version 5, a model's animations) zstd: every number in a compiled resource found where it lies, changed there, binary blobs given new bytes, and the block written back |
| `src/kv3-walk.ts`, `src/kv3-legacy.ts` | The walk over a KV3 block's lanes, and the older binary KV3 (`VKV\x03`, the game's particle snapshots) read through the same walk as version 0 |
| `src/kv3-blobs.ts` | Binary blobs in a KV3 block: read, and written back at a new length |
| `src/kv3-cells.ts` | The numbers in a parsed KV3 block: read and changed where they lie |
| `src/kv3-write.ts` | A KV3 block written anew from its tree, for changes bigger than a number (an array element added) |
| `src/kv3-nodes.ts` | Nodes of one KV3 block taken into another: a number carries its bytes; what model merging and morph fitting share |
| `src/lz4.ts` | LZ4 block format: decoding, chained frames, and literals-only encoding |
| `src/material.ts` | A material's expressions (KV3 blobs or NTRO): a read of `$GemColor` swapped for a constant |
| `src/resource.ts` | Compiled resources at the block level: a block replaced, the resources a file names (RERL) added to or set; `src/resource-rename.ts` a path renamed throughout a file |
| `src/recolor.ts`, `src/recolor-sets.ts` | An item's particles and materials in a chosen colour, out of the game's own pak01, as one VPK: what its gem colours, pointed at the chosen colour ([#118](https://github.com/dota2modmanager/dota2-mod-manager/issues/118)), and the items it knows, the immortals with no gem baked in ([#392](https://github.com/dota2modmanager/dota2-mod-manager/issues/392)) |
| `src/gem-colors.ts` | The game's own prismatic gem colours, read out of the "colors" section of items_game, for a colour picker to offer and for `mm-ci recolor --gem` ([#392](https://github.com/dota2modmanager/dota2-mod-manager/issues/392)) |
| `src/unusual-effects.ts` | The game's unusual and ethereal effects out of items_game (`attribute_controlled_attached_particles`), with the particle, how it attaches and the English name of each, for drawing one with a file mod ([#393](https://github.com/dota2modmanager/dota2-mod-manager/issues/393)) |
| `src/arcana.ts` | An arcana as a mod built from the game's own files, for a player who has not got it: its models, glow and pictures under the plain hero's names, its colour written in |
| `src/arcana-sets.ts` | The arcanas the app can build, as data: models put under the hero's own names, pictures, the host particle and the swaps of each (Terrorblade [#118](https://github.com/dota2modmanager/dota2-mod-manager/issues/118), Techies [#392](https://github.com/dota2modmanager/dota2-mod-manager/issues/392)) |
| `src/tower-looks.ts` | Tower looks as a file mod: an item's tower models, destruction stages and particles out of pak01, put under the default tower's names for one side or both, for `mm-ci tower-looks` ([#446](https://github.com/dota2modmanager/dota2-mod-manager/issues/446)) |
| `src/tree-sets.ts` | Trees on the map from another of the game's tree sets, one for Radiant and one for Dire: the set's models put under each side's default tree names, for `mm-ci trees` ([#421](https://github.com/dota2modmanager/dota2-mod-manager/issues/421)) |
| `src/item-visuals.ts` | What an item changes while it is worn, read from its `visuals` in items_game, and what a mod built from the game's files has to do for each change. How to build one: [docs/item-mods.md](docs/item-mods.md) |
| `src/mod-doctor.ts` | What is wrong with a mod's VPK, read from its files and the game's: a model's animations that need an item (in its animation clips, which the game picks by, and its sequences), sequences in another order than the game's, a particle's child drawn on the wrong attachment or missing |
| `src/arcana-service.ts` | The arcana window's side in the main process: what the window shows, the mod built into My mods in an early slot, and built again after a Dota update |
| `src/generated-pak.ts` | A pak the app built itself, written into the mods folder in an early slot, and on a rebuild swapped into the slot the old one had (the arcana window, the map looks) |
| `src/map-looks-service.ts` | Towers and trees from the game's own looks, one per side, built in the app into one My mods record per kind and built again after a Dota update ([#446](https://github.com/dota2modmanager/dota2-mod-manager/issues/446), [#421](https://github.com/dota2modmanager/dota2-mod-manager/issues/421)) |
| `src/menu-background.ts`, `src/menu-background-service.ts` | A picture, GIF or video of your own behind the main menu: the game's three dashboard layouts rewritten so the last match's background plays your WebM under a veil and blur, in one My mods record built again after a Dota update ([#418](https://github.com/dota2modmanager/dota2-mod-manager/issues/418)) |
| `src/background-choice.ts` | One menu background at a time: one installed or switched on switches the others off, as a cursor set does ([#1054](https://github.com/dota2modmanager/dota2-mod-manager/pull/1054)) |
| `src/background-fit.ts`, `src/background-fit-service.ts` | A catalog movie background fitted to the game as it is now: the app's pak above the mod with the game's current layouts and the mod's movie, kept in step at start, after a patch and after the channels that change backgrounds ([#1046](https://github.com/dota2modmanager/dota2-mod-manager/pull/1046)) |
| `src/panorama-files.ts` | Panorama's compiled styles (`vcss_c`: a CRC, the pictures named with their size, then the CSS as text) and scripts (`vjs_c`: the JavaScript as text) read and written without Valve's compiler; a picture new CSS names is listed and referenced as the compiler would |
| `src/hud-scale.ts`, `src/hud-scale-service.ts` | The HUD editor: the HUD's stylesheet in force (a HUD mod's or the game's) read, a rule per changed panel added (Panorama's `ui-scale`, `transform`, `opacity`, `wash-color`, `visibility`), written again by `src/panorama-files.ts` into one My mods record that is built again after a Dota update ([#420](https://github.com/dota2modmanager/dota2-mod-manager/issues/420)) |
| `src/hud-repatch.ts` | After a Dota update, a HUD mod whose old files would stop the start is carried over: its files the game changed are dropped and its stylesheets merged into the game's new ones, before the repair switches anything off ([#808](https://github.com/dota2modmanager/dota2-mod-manager/pull/808)) |
| `src/ward-rings.ts`, `src/ward-rings-service.ts` | Rings on the ground around placed wards (the Match options' `wardRings`): the Observer's vision and the Sentry's true sight, read from the game's scripts, drawn by a ring made from the game's range particle and hung as a child on each ward's own particle; one My mods record whose switch and the setting follow each other, built again after a Dota update |
| `src/hero-pedestals.ts`, `src/loadout-pedestal.ts`, `src/pedestal-pictures.ts`, `src/ipc-pedestals.ts` | Each hero's own pedestal on the loadout screen (`heroPedestals`, `heroPedestalHeights`, `pedestalHideBase`, or the one an arcana worn brings): a particle drawing it, created by an event sewn into the hero's loadout clips; with the item table the game's pedestal is hidden for that hero alone, without it for everybody when asked. The picker's list of every pedestal of the game, the pictures the window drew of them, and the 3D preview's stage |
| `src/item-replacement.ts`, `src/library-pick.ts` | An item builder pick worn over another wearable of its slot instead of the hero's default item (#679): both items checked to sit in the same builder slot; a cosmetic record as the pick a preset keeps, its target with it |
| `src/effect-edit.ts`, `src/effect-edit-service.ts`, `src/effect-finder.ts`, `src/ipc-effects.ts` | The effect editor: a game effect's size, count, life, speed and colour changed in its KV3 tree, and a pak with the changed files under the paths they have in the game, one My mods record per effect |
| `src/map-decor.ts`, `src/map-decor-pak.ts`, `src/ipc-decor.ts` | Optimization: the steps the window takes off the map in force, as one My mods record in Optimization built again after a Dota update, its pak each file of the groups asked for with what goes in its place (and the map record's look: another map's ground, the ground in a colour, files under and over); the other installed mods' particles are spared; channels `decor:state` (the record, each step's count and the scene's samples, the map record and its line style), `decor:install` (the groups, or the map record's names) |
| `src/map-optimize.ts`, `src/map-optimize-files.ts`, `src/map-optimize-samples.ts`, `src/map-walk.ts`, `src/map-fow.ts`, `src/fx-in-use.ts`, `src/highground.ts` | Optimization's 19 steps read off the map: each material, effect and tree sorted into a step (grass, critters, stains, small debris, rocks, water, effects, light, the trees made lighter, the dusk and dark grounds, the fog's sharp edge), what blocks the way kept by the navigation and height grids, the bushes' model pointed at the transparent material, the particles the game or the item table still plays spared; the fills (transparent material, silent particle, lighter tree, darker ground) and what the window's scene stands for each step |
| `src/map-line-style.ts`, `src/highground-ribbon.ts`, `src/highground-vmdl.ts`, `src/line-material.ts`, `src/kv3-detach.ts`, `src/map-marks.ts`, `src/map-marks-extract.ts`, `src/map-marks-ward.ts` | The high-ground line and the ground marks: the ramps traced on the grids (`src/highground.ts`), the camps' boxes, ward spots, no-ward zones, runes, a ward's vision, Roshan's pits and the Tormentor's area read off the map's lumps and world node, each laid as a ribbon in a model patched from the map's own overlay and registered in the world node, in a tinted white material, colour and width by the `mapLineStyle` setting |
| `src/map-make.ts`, `src/map-make-install.ts`, `src/map-build.ts`, `src/map-build-lump.ts`, `src/ground-build.ts` | The map of one's own: one record in My mods built from its names (base, weather, dusk or dark, the trees, the lines and marks, the ground's tint and polygons) as maps/dota.vpk in the language folder and a pak beside it; a game terrain's files moved to the default map's names, the weather copied into every everyday light zone, the light lowered, the trees sized and sided, the bushes hidden; a catalog base downloaded first and the record dated by it; the ground's pictures cut into polygons and compiled; `decor:install` over both map records, and the map built before Optimization after an update |
| `src/rank-look.ts`, `src/rank-look-script.ts`, `src/rank-look-service.ts`, `src/ipc-rank.ts` | The rank medal and Dota Plus hero levels of the player's own screen: the medal's rules copied with the chosen picture at the end of the two styles that draw it, a script (`rank-look-script.ts`) that gives the hero grid, the card over a hero, the pick, the strategy screen and the hero page the chosen levels, included into those five layouts through their LaCo tree, all written by `src/panorama-files.ts` into one My mods record that is built again after a Dota update; channels `rank:state`, `rank:pictures`, `rank:install` |
| `src/ability-icons.ts`, `src/ability-icons-service.ts`, `src/ipc-icons.ts` | A hero's ability icons picked from his own cosmetics': the item table's `ability_icon` modifiers of his items, and of the shared `asset_modifiers` sets for his abilities, offered per ability; the picked icon's compiled file copied to the ability's own path and over every picture a worn cosmetic would draw for it, the record moved ahead of any switched-on mod carrying the same icons, one My mods record per hero, built again after a Dota update |
| `src/ability-sounds.ts`, `src/ability-sounds-service.ts` | A sound of your own on a hero's sound event: in place of the game's sound, compiled at the game's own file with the events file left alone ([#819](https://github.com/dota2modmanager/dota2-mod-manager/pull/819)); over it, the events written as KV3 text with a layer of your sound; compiled with your WAV by Valve's resourcecompiler into one My mods record per hero ([#423](https://github.com/dota2modmanager/dota2-mod-manager/issues/423)) |
| `src/app-log.ts`, `src/error-text.ts` | The app's own log, and what a caught error says as one line |
| `src/deep-links.ts` | d2mm:// links and .d2mm files opened from the system (macOS events included), and the Linux desktop entry that lets them arrive |
| `src/discord-auth.ts`, `src/discord-presence.ts`, `src/presence-status.ts` | Signing in with Discord, and what the Discord status says and whether it is on |
| `src/telemetry.ts`, `src/ipc-telemetry.ts` | Anonymous usage statistics: the counts by channel name, the install number that lives a year, the daily ping from a build CI made, and what Settings shows of it |
| `src/report-send.ts`, `src/crash-log.ts`, `src/ipc-report.ts` | Report a problem: the support report sent with the user's words and pictures, the reports sent from here and taking one back; the app's own crashes kept for the next start and their short report |
| `src/event-api.ts`, `src/event-rewards.ts`, `src/ipc-event.ts` | The seasonal event: the gift key, the road's count, the game's state and moves (the event Worker's), and the rewards from the project's CDN installed as catalog mods |
| `src/diagnostics-gather.ts` | The support report as the app gathers it, for the button that saves it and the one that sends it |
| `src/usage-stats.ts`, `src/catalog-submissions.ts`, `src/ipc-profile.ts` | The profile page's numbers, counted on this machine (installs, mods switched on and on at Play, presets applied, hours played with mods on), and an author's submissions to the catalog as GitHub's search finds them |
| `src/community-presets.ts`, `src/ipc-community.ts` | Presets people published from the app, on the account service: the list kept between starts, your votes and your own, publishing one of yours as its link's code, taking one down, voting, and taking somebody else's in and putting it on |
| `src/cloud-account.ts`, `src/ipc-account.ts` | The account beyond likes: the author names a person claims and a moderator decides, the public profile page and what it shows, the badges (by hand, by proof, the event's own), and the profile's numbers on the report worker |
| `src/cloud-social.ts`, `src/ipc-social.ts`, `src/discord-loopback.ts` | The session with the catalog's account service once the signed config names it: sign-in through it, likes on mods and follows of authors, everyone's numbers; the loopback page both sign-ins come back to |
| `src/release-notes.ts` | The "What's new" text, out of the changelogs shipped with the build |
| `src/repo-stars.ts` | The project's GitHub star count on Home, asked at most every six hours and kept on disk |
| `src/feature-gate.ts` | Whether a write to the game may go ahead: not while Dota is open, not when `config/app.json` switched the feature off |
| `preload.js` | The `window.api` surface, and nothing else crosses |
| `src/installer.ts` | The door to everything below that writes a mod into the game folder or takes it out |
| `src/installer-downloads.ts` | Getting a catalog archive onto this machine |
| `src/installer-write.ts` | Writing a mod into the folder, switching its files on and off, removing them |
| `src/disk-space.ts` | Room on the disk, checked before a mod is written, so a full drive is an error in megabytes instead of a half-written pak |
| `src/installer-slots.ts`, `src/slot-zones.ts` | The load order: pak slots, moving and swapping them, its two parts, and which mod hides whose files |
| `src/installer-packs.ts` | Several mods in one pak slot |
| `src/installer-repack.ts` | What is already installed, read and rewritten: merged, unpacked, folded, split by hero |
| `src/installer-folder.ts`, `src/installer-files.ts` | The language folder as a whole: the mods-off switch, the note of which files are ours, foreign files, and the names they share |
| `src/overlays.ts`, `src/overlays-cursor.ts` | Fonts and cursors: files written over the game's own, their kept originals, putting them back after Steam's file check, and each cursor set's own copy |
| `src/import.ts` | Taking a mod in: a `.vpk`, a `.zip`, an author's folder, or bytes off a drop |
| `src/item-icons-drop.ts` | A mod written again without its item pictures, by the user's choice, kept through updates |
| `src/ui-lang.ts` | The window's language on the first start, taken from the system's (src/services.ts sets it) |
| `src/emblem-ring.ts` | The r_draw_selected_ring line in autoexec.cfg an emblem needs, kept while one is on |
| `src/cursors.ts` | Which cursor set is live, which look a slot wears, and the repair at startup |
| `src/adopt.ts` | What a VPK goes through before it counts as a mod: named, harvested, split |
| `src/dir-names.ts` | A pak copied in by hand as `pakNN.vpk` renamed `pakNN_dir.vpk`, the name the game reads, before My mods is listed |
| `src/particle-check.ts` | The particle classes the game's own pak01 still uses, cached per build, and the enabled mods whose particles name one it no longer has, marked `staleParticles` |
| `src/shared-pack.ts` | When the pak slots run out, older mods folded into one shared pack before an install |
| `src/catalog-install.ts` | A catalog mod's install as mods:install does it, for every channel that installs one: room made, the record in the install's transaction, the item blocks lifted, the download counted |
| `src/release-manifest.ts` | The releases' manifest.json: where each catalog archive lives now, fetched with the catalog and cached; downloads try its release link, then Hugging Face, then the old files tree |
| `src/mods-listing.ts` | What My mods is drawn from: the library squared with the folder, foreign files named, which mod hides whose files |
| `src/patch-impact.ts`, `src/stale-interface.ts`, `src/stale-carry-service.ts` | Catalog mods a Dota update reached after their upload, from the catalog-data branch's comparison, for the mod window; and the old layouts and scripts cut out of the marked mods that are on, at start and after an install, so one put on after a patch does not stop Dota |
| `src/hero-portrait-service.ts`, `src/ipc-portraits.ts` | A hero's picture and movie of your own in the hero picker: the PNG after the header of the game's picture (a block-compressed one borrows a PNG picture's header of its size), the WebM at the picker's path, one record per hero |
| `src/cursor-files.ts`, `src/cursor-maker.ts`, `src/cursor-maker-service.ts`, `src/ipc-cursor.ts` | A cursor set of your own: Valve's cursor files (BMP, one-frame ANI, cursor.res) written from what the window drew over the game's own cursors and the cosmetics' sets, put in My mods as one cursor record like a catalog one |
| `src/own-music.ts`, `src/own-music-service.ts`, `src/ipc-music.ts` | Songs of your own as the game's music: kept in `userData/own-music` by their sha1, compiled with every music pack's events so they play on the menu and the calm layer of a match, the fights' and Roshan's where the game tells a fight; one record, built again after a Dota update reaches it |
| `src/mod-sounds.ts`, `src/mod-sounds-service.ts`, `src/vsnd.ts`, `src/ipc-mod-sounds.ts` | A catalog sound mod heard, and a menu background's movie seen, before either goes in: the archive's VPKs kept in `userData/mod-sounds` (one mod at a time) and read by their trees, the sounds it brings or else those its events name out of the game's pak01, each compiled sound made into MP3 or WAV for the window; counted with the download cache and cleared with it |
| `src/mod-look.ts`, `src/mod-props.ts`, `src/mod-look-service.ts`, `src/ipc-mod-look.ts` | A catalog mod on the mod window's 3D stage before it goes in: its archive unpacked loose once per version under the models cache, read over the game's pak01; a hero or item mod drawn by its own hero preview in the stock slots, a mod of the world (wards, towers, Roshan, the ancient, couriers, pedestals, trees) as its own models or the game's it recolours, with the category's effects |
| `src/map-world.ts`, `src/map-scene.ts`, `src/map-meshopt.ts`, `src/map-scene-materials.ts`, `src/map-world-node.ts`, `src/map-layers.ts`, `src/map-overlays.ts`, `src/map-entities.ts` | The game's whole map in 3D for the Optimization window: the world exported by the toolchain once per game build and made light (shapes, colour pictures and the pictures its shaders read, in meshoptimizer's codecs), with the world node's tints, layers and material swaps, the shown world layers' trees, and the map's clouds and water flow inside; channels `decor:scene`, `decor:map` |
| `src/map-terrain.ts`, `src/map-base.ts`, `src/map-paint.ts`, `src/map-lights.ts`, `src/map-ground.ts`, `src/ground-facets.ts`, `src/video-settings.ts` | The 3D map by the window's name for it, another of the game's maps' ground on it (paired by each blend's role, in flat facets if asked), and a catalog terrain on it: downloaded once and kept, a whole map exported and lit by its own zones (each weather's light, the small lights, the standing effects, where each zone stands), or a pak whose materials are read and whose pictures come out side by side; channels `decor:paint`, `decor:ground`, and catalog names for `decor:scene`, `decor:map`; and what `decor:state` carries beside the decor's own: the zones' light, the game's terrain and weather items, the player's video settings |
| `src/map-mod-trees.ts` | A catalog Trees mod on the Optimization window's map before it goes in: its models and materials unpacked loose once, the tree models it brings listed, each exported for the map to stand in place of the game's tree of that name |
| `src/menu-panels.ts`, `src/menu-panels-service.ts`, `src/ipc-menu-panels.ts` | The main menu's tiles and the current event's art and block of buttons, each shown or hidden: read from the game's own layouts, so a tile Valve adds is in the list; the pak starts from the copies the mods have and goes before them, and is built again after the background's pak and after a Dota update |
| `src/item-builder-worth.ts`, `src/dress-all.ts`, `src/ipc-dress.ts` | "Dress all heroes": each hero's most prized whole set by where the treasures put it, its rarity and date, with the hero's arcana and immortals over it, golden and in pairs; what it put on is marked, so its undo takes off that alone |
| `src/bisect.ts`, `src/bisect-service.ts`, `src/ipc-bisect.ts` | The hunt for the mod that closes Dota right after Play: half the mods that are on go off, and each run's verdict from the game watch (a quick exit, or a minute or more) narrows the pool until one mod is left; kept in settings, so it survives a restart |
| `src/switch-many.ts` | A selection of mods switched on or off with one rebuild of the item table, for My mods' bulk switch and the hunt |
| `src/mod-parts.ts`, `src/mod-parts-game.ts`, `src/mod-parts-plan.ts`, `src/model-parts.ts`, `src/ipc-mod-parts.ts` | The items inside an installed hero pack, found by their materials, each with a switch: an item switched off has its draw calls cut out of the body and its slot, so the game's own item is back; the pack as installed is kept in `userData/mod-parts/` |
| `src/minify.ts` | Living next to Minify: its paks, its marker, the folder it builds into |
| `src/updater.ts`, `src/portable-update.ts` | Where an installed copy looks for a new version, and updating the portable build without self-overwrite |
| `src/updater-mac.ts` | A Mac copy's look for a new version: GitHub's newest release or the mirror's feed, offered as the release page |
| `src/beta.ts` | Who the beta channel is offered to, from the signed list of Discord accounts, and which update feed a copy reads |
| `src/vpk.ts`, `src/vpk-read.ts`, `src/vpk-write.ts`, `src/vpk-pack.ts`, `src/vpk-analyze.ts` | The VPK format: reading one, writing one, packing a folder into one, and what a mod's paths say it changes |
| `src/vpk-shared.ts` | The game's pak01 index opened once for a burst of reads, the item builder's, and let go 30 seconds after the last one |
| `src/vpk-fingerprint.ts` | A mod's fingerprint from its index or its files, the same whatever it is packed as |
| `src/steps.ts` | Long work as generators that pause every few dozen milliseconds, run at once with `drain` or a step at a time in the background, so the main process never holds the thread the window draws on for long (issue #286) |
| `src/file-tx.ts`, `src/file-tx-journal.ts` | One transaction per change to the game folder, and the journal that finishes or undoes it after a crash |
| `src/atomic-file.ts` | `manifest.json` and `settings.json` replaced in one step |
| `src/library.ts` | `manifest.json`: installed records and presets |
| `src/settings.ts`, `src/settings-view.ts` | `settings.json` and its defaults, and everything the Settings screen is told in one answer |
| `src/support-prompt.ts` | When the window asking for support opens on its own: from the third launch, a week between reminders, three at most, never again after the user helped |
| `src/catalog.ts`, `src/catalog-signature.ts` | Catalog data and who is allowed to change it |
| `src/download-stats.ts` | The catalog's download counter: the counts on the cards, and one hit per catalog install, never in an install's way |
| `src/net.ts`, `src/net-mirrors.ts`, `src/net-fetch.ts`, `src/net-download.ts`, `src/download-proxy.ts`, `src/net-direct.ts` | Downloads across the mirror chain: the hosts and how each is doing, an optional user proxy, a request along it, a file to disk checked against its hash, and one plain call to somebody else's service |
| `src/preview-cache.ts` | The catalog's pictures on this disk: the window's requests redirected here, the mirror asked first, the rest fetched in the background |
| `src/remote-config.ts`, `src/remote-config-format.ts` | The switches and notices this project can change after a release, the version ranges a switch can be held to, the signature over them, and the checks the fetched file goes through |
| `src/ready-presets.ts`, `src/ready-presets-format.ts` | The ready-made presets (`config/presets.json`): fetched and checked like the remote config, kept between starts, cut down to catalog mods with a name in both languages |
| `src/creator.ts` | The author's drafts of mods for the catalog in main's shape (credits, tags, style colours), kept under userData, the upload terms, and one written out as the archive PreMod makes |
| `src/creator-premod.ts` | PreMod's archive of a draft (the VPK zipped as `pakNN_dir.vpk`, a WebP preview, mod.json, hash.json) and the catalog upload page's rules for a mod |
| `src/creator-preview.ts` | A style's picture as the catalog's 854x480 WebP preview, drawn by Chromium in a hidden window |
| `src/own-work.ts` | Which of the user's mods are theirs to send to the catalog: real work of their own, never a catalog mod, a shared preset's file or their own music |
| `src/creator-upload.ts` | A draft sent to the catalog's upload API: the site's form, the encrypted token a release build carries, what was sent and the moderators' notes on what was turned down |
| `tools/sign-catalog.js` | The signing side, for whoever holds a private key |
| `src/safe-zip.ts` | Every foreign archive comes through here |
| `src/steam.ts` | Finding Steam and the game, and proving the folder is really a game; Steam's own folder asked without waiting, for the accounts in it |
| `src/steam-appstate.ts` | What Steam's manifest says about Dota before Play: an update still downloading is said, not left for the user to wonder about |
| `src/gamelang.ts`, `src/gamelang-steam.ts`, `src/gamelang-folders.ts` | Which folder Dota will mount, what Steam says about the game's language, and moving mods across when that changes |
| `src/hero-grid.ts` | Hero grids for the pick screen out of OpenDota's heroStats, merged into the Steam account's `hero_grid_config.json` beside the user's own, or into every account that has played Dota with the switch on |
| `src/patcher.ts`, `src/patcher-gameinfo.ts`, `src/patcher-signatures.ts` | The search-path patch: the two gameinfo files and the signature list, byte for byte, both directions |
| `src/schema.ts`, `src/schema-kv.ts`, `src/schema-items.ts`, `src/schema-merge.ts` | `items_game.txt`: walking it, reading its items, merging a mod's blocks, building the item pak |
| `src/pak-stamp.ts` | Whether the game's pak01 changed: a listing of its 679 files' stats, made again only when pak01_dir.vpk, which every update rewrites, has changed; the key of everything the app keeps of the game (the item table, its pictures, the 3D models) |
| `src/schema-service.ts`, `src/schema-cosmetics.ts`, `src/schema-pick-many.ts`, `src/schema-harvest.ts` | The item table as the app keeps it: the build and the repair, the free cosmetics, the builder's choices on several slots put on in one write, and a mod's own blocks |
| `src/schema-build.ts`, `src/background-builds.ts`, `src/build-bar.ts` | Building the table: each item builder pick built once and kept, and a build a step at a time in the background, a newer one stopping an older one before it writes, with the Play button waiting for the last; and the bar at the bottom of the window while it runs |
| `src/build-undo.ts` | Cancel on the table's bar: the build stops before it writes, and the records the table reads go back to how they were at the last table written, so My mods and the game agree ([#425](https://github.com/dota2modmanager/dota2-mod-manager/issues/425)) |
| `src/quit-after-build.ts` | Quitting while the item table is written waits for it, up to a limit, so the game is not left a change behind My mods |
| `src/cosmetic-names.ts` | Official Chinese item names, and every text token of the game in the app's language (`gameTokens`), from the installed game's localization tokens; read-only and cached per game build and language |
| `src/item-builder.ts`, `src/item-builder-slots.ts`, `src/item-builder-effects.ts`, `src/item-builder-donor.ts`, `src/item-builder-unusual.ts`, `src/item-builder-kinetic.ts`, `src/item-skin.ts` | The item builder: what it offers each hero and slot, the effects, the game's unusual effects ([#393](https://github.com/dota2modmanager/dota2-mod-manager/issues/393)), another item's effect on the one worn ([#383](https://github.com/dota2modmanager/dota2-mod-manager/issues/383)), and what a pick writes |
| `src/item-builder-ability-fx.ts`, `src/item-builder-fx-patch.ts` | An item's ability effects without its model, as the game's hidden `ability_effects_N` loadout slots wear them (Bracers of the Cavern Luminar's Enchant Totem on other arms): a slot per hero and ability an item of his fits (`can_equip_as_ability_effects`), named by the ability his script gives it, the item's modifiers marked for that slot written into the slot's stock item, which every hero shares, so each slot's picks of all heroes are one block; their files ahead of the other picks', as the slot wins in the game, and kept on when a set goes on |
| `src/item-builder-empty.ts` | A slot worn empty: its own stock item picked for it puts the model that draws nothing under the stock path ([#807](https://github.com/dota2modmanager/dota2-mod-manager/pull/807)) |
| `src/item-builder-fx-first.ts` | An ability effects pick goes over what the worn items give the same ability: their particle, icon and sound swaps of it taken out ([#778](https://github.com/dota2modmanager/dota2-mod-manager/pull/778), [#809](https://github.com/dota2modmanager/dota2-mod-manager/pull/809)) |
| `src/icon-paint.ts` | What a hero's ability icon layer paints past the file names: the item table's pictures for the ability and the icon picked by hand, and the record ordering that keeps the paint in front ([#805](https://github.com/dota2modmanager/dota2-mod-manager/pull/805)) |
| `src/item-builder-personas.ts` | Personas: the slot a persona is picked in and one for each of its own, each worn under one of the plain hero's slots over the persona's base, the game's own item where nothing is picked, and the rule that a hero with a persona on wears its items alone |
| `src/persona-base-effects.ts` | A persona's base without another item's effects: an effect folder none of the persona's own items names goes, with the plain paths that lead into it (the Acolyte's base carried Magus Apex's orbs) |
| `src/model-scale.ts` | A persona's items made as big as its body: each model worn in a persona's slot scaled about its origin (vertices through meshopt's codec, bones, bind poses, bounds), by how much bigger the persona's base body measures against Valve's persona model; a body compiled as Valve's measures 1, and nothing is scaled |
| `src/item-builder-sets.ts`, `src/item-builder-details.ts`, `src/ipc-looks.ts` | The item builder as a changing room: a hero's sets with the rarity, release date and event the game gives each, the event by the name the game's text gives it in the player's language ([#526](https://github.com/dota2modmanager/dota2-mod-manager/issues/526)), each hero's main attribute out of its script so the hub follows the game's hero grid, and a saved look put on in one write, channel `cosmetics:wearLook` ([#527](https://github.com/dota2modmanager/dota2-mod-manager/issues/527)) |
| `src/item-builder-styles.ts` | An item's styles, and its visuals with the chosen one made its only one: a pick in another style rides in its effect key as `style-N` |
| `src/item-builder-everyone.ts` | Every other player of a hero the user built in the user's look, behind a switch in Settings: each of that hero's wearables under what the user's hero wears in its slot (the build's file, else the stock item, else the pick's own model, else Valve's invisible box), an arcana's body under the user's hero's body, and their blocks given its visuals |
| `src/item-builder-refits.ts` | A pick worn with an item that makes its model again for another body (Faceless Void's and Drow's arcanas refit dozens): the refit in place of its own, and its own model keeping its stock path over the other item's swap of the stock model there |
| `src/item-builder-assets.ts` | What a pick needs beyond its block: the game's files under the plain paths (models, particles, an arcana's hero model, a summon's model, the hero's portrait, minimap and ability pictures) and the sounds, voice, portrait settings and minimap sprite it switches |
| `src/model-sequences.ts` | A model put under another model's path that numbers its sequences as that one does, so the numbers a lobby's server sends play the same animations (a summon's model from the item builder, a courier's) |
| `src/model-attachments.ts` | A model put under a plain hero's path with its attachments numbered as the plain model's, so the attachment numbers a lobby's server sends land where they should (Invoker's orbs on the Acolyte of the Lost Arts) |
| `src/courier-models.ts` | A courier look's models under the Default Courier's paths, since the server sets a courier's model from its own table and only the particles came through |
| `src/item-files.ts`, `src/item-files-service.ts`, `src/item-in-body.ts` | The item builder's picks as files alone, one pak in the language folder: what a pick's table block asks for said in its model and the hero's body, and what is left for the table; a pick for a slot with no stock model carried in the hero's body, its effects on the body. See the decision in `DECISIONS.md` |
| `src/item-files-arcana.ts` | The worn arcana's level as the default "arcana" body group of each of its hero's models, since the game sets that group from the hero_base item of the table the picks' pak goes without |
| `src/model-particles.ts`, `src/model-hitboxes.ts`, `src/particle-surface.ts` | A wearable that carries its own effects: the systems in its key values, hitboxes laid over its vertices, and copies of an effect that start on those boxes |
| `src/model-bodygroups.ts` | A model with some of its body groups chosen by default, so an item hides the hero's parts with no line of the item table; and the meshes that turns off, for the 3D preview. |
| `src/model-merge.ts` | A second model carried inside the first: its mesh blocks of either layout, bones, morph and materials, for an item's `additional_wearable` and for a pick with no stock path put into the hero's body, built as files. |
| `src/model-morph.ts` | A face's morph fitted to another model's controllers, for a model carried inside another (a hat with a beard) |
| `src/model-skin.ts` | A model made to wear one of its material sets by default, for a courier worn in another set (Collector's Baby Roshan 2018's silver), which the server leaves at the first |
| `src/model-cloth.ts` | A wearable copied under Centaur's stock paths without its cloth simulation (m_pFeModel in PHYS set to null, every other block as it was): his body's own cloth, the one of 129 heroes' with a local force other than 1, dragged it behind him. On every other hero the cloth stays |
| `src/png-strip.ts` | A cube map's six faces, as the toolchain writes them, made the one strip the 3D preview's hero shader reads, with a PNG reader and writer of its own: the main process has no image codec in the tests |
| `src/hero-preview-fx.ts` | The 3D preview's particles, gathered out of the game's files before the models export so their models and pictures fetch alongside, and moved to their parts' places once the models are in |
| `src/arcana-notes.ts` | What each arcana does in the game once the builder puts it on, from a pass through every one: a note with its problems, or that it is broken or not checked, which the slot window shows on the item |
| `src/arcana-bases.ts` | The arcana bases, each arcana compiled again by hand so it works as the hero's own look: which base a pick puts on, by item, style and what is worn with it, and the rule that every other pick wins over the base where both write a path, the arcana's own parts excepted |
| `src/arcana-base-store.ts` | The bases brought down from their repository (dota2modmanager/hero-base-fixes) and kept in userData: listed from its manifest only with a good signature against `BASES_PUBLIC_KEY`, each file checked against its git hash, a base used only once all of it is here, and the build asked to run again when one comes |
| `src/arcana-base-color.ts` | Terrorblade's base in the arcana window's colour: the gem's colour written into its particles and materials moved to the chosen one, for the window's mod and for the builder's copy while the window's record is on |
| `src/item-portraits.ts` | A hero's HUD portrait camera and lights (`scripts/npc/portraits.txt`) and minimap sprite (`scripts/mod_textures.txt`) as the picks make them, every pick's in one copy of each file |
| `src/item-sounds.ts` | An item's sounds and an arcana's voice, which the server gives only to the item's owner: the plain sound events rewritten as the item's in the game's soundevents files, every pick's in one copy of each |
| `src/notice-text.ts`, `src/notice-texts.ts` | The game's anti-cheat notice in words that say what to do, in every language Dota ships |
| `src/terrain-age.ts` | Terrains that replace the whole map, and whether the game's map has moved on since |
| `src/mod-id.ts`, `src/fingerprints.ts`, `src/hero-names.ts` | What a mod replaces, asked of the game; recognising a file somebody else installed; which hero a name means |
| `src/icons.ts`, `src/icon-match.ts`, `src/icon-wiki.ts` | Pictures off the Dota wikis: the cache and its misses, which file is an item's picture, and asking the two wikis |
| `src/game-icons.ts`, `src/vtex.ts`, `src/toolchain.ts`, `src/toolchain-bucket.ts` | Item pictures out of the installed game (a PNG inside, or DXT or plain pixels decoded here, [#745](https://github.com/dota2modmanager/dota2-mod-manager/pull/745)), and the Source 2 tools fetched only when something needs them |
| `src/model-glb.ts`, `src/model-glb-files.ts` | The game's models as GLB with their textures, exported by the Source 2 tools in one call per batch and cached per game build, for the 3D preview of [#417](https://github.com/dota2modmanager/dota2-mod-manager/issues/417); a catalog mod's own models and pictures exported out of its loose folder |
| `src/glb-embed.ts` | A GLB with the PNG textures it links to put into its binary chunk, so the window loads a model from bytes alone; a picture it cannot have becomes one grey pixel |
| `src/hero-preview.ts` | The 3D preview's models for a hero: the body out of its script (or an arcana's), and for each slot the pick or its stock item, exported through `model-glb` and handed over with their textures inside |
| `src/hero-backdrop.ts` | The painted panels behind a hero on the game's hero page, read out of the loadout backgrounds' stylesheet into the stage, and the 4K picture inside its texture, of which the window keeps a small WebP in `userData/preview-backdrops` |
| `src/razor-crest-preview.ts` | Resolve Severing Crest's preview rig and carry over the original helmet's materials and attachments |
| `src/hero-preview-picks.ts`, `src/hero-particle-styles.ts` | Resolve equipped and default models, selected styles, and their ambient particle replacements |
| `src/model-style-meshes.ts`, `src/model-snapshot-fallback.ts` | Select style meshes and recover missing particle surfaces from exported geometry |
| `src/model-loadout.ts` | The sequences a hero model has, out of its own ASEQ block, and the loadout one the game plays for the items worn (an item's activity modifiers pick the variant) |
| `src/hero-showcase.ts` | How the game stages a hero on its loadout: the loadout camera, the hero's LoadoutScale, and its light, ambient, background colour and pedestal out of `portraits_showcase.txt` |
| `src/particle-spec.ts` | The particles an item (`particle_create`) or a hero (its loadout) brings, as the system's KV3 tree in JSON with children inlined, and a model's attachment points; the full loadout runtime consumes them |
| `src/loadout-resources.ts`, `src/loadout-material.ts`, `src/loadout-sheet.ts` | Full particle dependencies, native Dota material inputs and VTEX frame timing for the loadout engine; shared by the hero and recolor editor |
| `src/particle-snapshot.ts` | Decompresses SNAP blocks and keeps positions, joint weights, colors and particle attributes |
| `src/sprite-frames.ts` | Discovers every exported sprite-sheet sequence and frame in numeric order |
| `src/render3d-host.ts`, `src/ipc-render3d.ts`, `src/page/render3d-gl.js` | The item builder's hero drawn by Dota's own shaders (`render3d:*`, main's Vulkan `mm-render`): the main process reads the game's Vulkan shaders, the hero's models, animations, cloth and pictures, and hands the window a scene whose shaders are already GLSL; the preload draws it with WebGL 2 and asks for each frame's bones and camera (`render3d:pose`) |
| `src/render3d-vcs.ts`, `src/render3d-tables.ts`, `src/render3d-library.ts` | The game's compiled shaders: `.vcs` files out of `shaders_vulkan_dir.vpk`, their combos and switches, unpacked with the zstd dictionary in `materialsystem2` |
| `src/render3d-spirv.ts`, `src/render3d-glsl.ts` | SPIR-V read, and written again as GLSL ES 3.00 for WebGL: uniform buffers as raw words, storage buffers as integer textures, each picture and sampler pair as one sampler |
| `src/render3d-material.ts`, `src/render3d-expression.ts`, `src/render3d-texture.ts` | A `.vmat_c`'s shader, switches, constants, pictures and samplers; its dynamic expressions; a `.vtex_c` as GPU-ready mips |
| `src/render3d-model.ts`, `src/render3d-animation.ts`, `src/render3d-pose.ts`, `src/render3d-face.ts`, `src/render3d-cloth.ts` | A `.vmdl_c`'s meshes, bones, clips and face shapes; bones posed at a moment; cloth swung 60 times a second as the game swings it |
| `src/render3d-stage.ts`, `src/render3d-loadout.ts`, `src/render3d-assembly.ts`, `src/render3d-kv.ts` | The loadout's camera and light; the hero dressed and posed with its items on its pedestal; everything turned into buffers, pictures and draws |
| `src/ipc-preview3d.ts` | The channel `preview3d:models`: the hero's body and its slots' models as GLB bytes, or why there are none (no toolchain, no game, no body) |
| `renderer/settings/PreviewCacheBlock.tsx` | Optional per-hero preparation of the GLB and particle-resource disk cache via `preview3d:warm` |
| `src/recolor-layers.ts` | A hero split into layers for a colour each: every ability's particles and icon, the rest of his effects, his portraits, the colour textures of his body, and each worn item's effect and its model's own colour textures ([#422](https://github.com/dota2modmanager/dota2-mod-manager/issues/422)) |
| `src/recolor-modes.ts` | How a picture takes its layer's colour: tint, keep details, whole, rainbow, gradient, three colours. One rule for the build, the window's pictures and the 3D preview's shader |
| `src/paint-recipe.ts` | The paint finer than a layer: a key per model part and colour zone, the material (metalness, gloss, shine, rim, detail), the gradient and three-colour looks, zones that meet softly, and the masks set where a zone says |
| `src/paint-art.ts`, `src/hero-paint-parts.ts`, `src/hero-paint-pictures.ts` | The player's drawings over a part, kept in `userData/paint-art`; a model's parts with their materials and pictures with their zones; the compressed pictures and the masks of their materials compiled again |
| `src/hero-paint-service.ts`, `src/ipc-paint.ts` | The channels `paint:*`: the hero recoloured layer by layer, part by part and zone by zone into one record of My mods, its compressed pictures read out by ValveResourceFormat and compiled again, built again after a Dota update |
| `src/resource-compiler.ts`, `src/wine.ts`, `src/workshop-tools.ts` | Valve's resourcecompiler.exe from the Workshop Tools, found in the game, picked in Settings or kept, compiling sources staged in an addon of ours and handing back the compiled files; on Linux it runs under Wine in a prefix of the app's own, and a copy of the tools is kept for when Steam takes the Proton build's away |
| `src/mod-preview.ts`, `src/mod-preview-pick.ts` | A picture for a mod that came with none, taken out of the mod itself, and which one is worth showing |
| `src/preset-link.ts`, `src/preset-share.ts` | Presets as a link and as a file |
| `src/presets-service.ts`, `src/preset-plan.ts` | Presets: applying, packing and receiving one, and how one travels to somebody else |
| `src/preset-install.ts` | Putting a preset on: an own one with mods to fetch back, a received one to resolve; the window and the command line share it |
| `src/cli.ts` | The command line: `--apply <link>`, `--list`, `--disable-all`, run to an exit code with no window |
| `src/pumpkin.ts` | The title bar pumpkin's key, checked once against its worker (`tools/pumpkin-worker`), and what it opens |
| `src/scream-guard.ts` | What the pumpkin opens stays with the install that opened it: a copy found anywhere else is switched off and marked |
| `src/diagnostics.ts`, `src/diagnostics-files.ts`, `src/diagnostics-render.ts` | The support report: what it gathers, what it reads off the disk, and how it is laid out |
| `src/uninstall-args.ts`, `src/uninstall-window.ts` | Whether this run is the uninstaller asking what to take along, and the window that asks |
| `src/remove-everything.ts` | Every mod out of the game and the patch reverted, in one go: the uninstaller and the Settings button share it |
| `src/folder-size.ts` | Bytes under a folder, for the caches in Settings and the removal window |
| `src/types.ts` | The shapes the main process hands between its modules |
| `src/i18n.ts`, `src/i18n-en.ts`, `src/i18n-zh-CN.ts`, `renderer/i18n.js`, `renderer/locales/*` | Russian, English and Simplified Chinese, for the main process and the window |
| `renderer/app.ts`, `renderer/shell/*` | The window's start, and its own elements every screen reaches: the title bar, search, the switches, progress, drops, updates |
| `renderer/api/*` | What every channel the window calls takes and answers |
| `renderer/catalog/*`, `renderer/library/*`, `renderer/presets/*`, `renderer/settings/*`, `renderer/studio/*`, `renderer/home/*`, `renderer/event/*`, `renderer/profile/*` | The screens, in React; Home is where the window opens and where the name in the title bar leads; Event is the seasonal event's screen and Profile an author's page; Items is the catalog screen with the game's looks (`views/catalog/sections.ts`), the Workshop gathers the tools built from the game's own files |
| `renderer/creator/*` | The author's window: drafts of mods for the catalog, opened from the account menu |
| `renderer/views/*` | What each screen reads and does around its components |
| `renderer/ui/*` | Dialogs, toasts, the media player, the install queue, shared chrome, and the focus and names a keyboard and a screen reader need (`a11y.ts`) |
| `renderer/core/*` | What the screens share: the store, the router, the records, the categories, the 18+ question |
| `renderer/motion/*` | How things move: travel, fold, swap, reveal |
| `renderer/styles/*`, `renderer/fonts/*` | The tokens every size and colour comes from, and the faces |
| `renderer/uninstall.html`, `renderer/uninstall.js`, `renderer/uninstall-bridge.d.ts` | The removal window, a classic script loaded without a build, and the types of the bridge its preload gives it |
| `tools/sandbox.js` | The throwaway game tree |
| `src/write-jail.ts` | A run started with `--write-jail` writes nowhere else |
| `tools/e2e.mjs`, `test/fixtures/e2e/*` | Installing, switching and removing a mod by clicking through the real window, offline, in the sandbox |
| `tools/r2-sync.mjs`, `tools/r2-release.mjs`, `tools/r2-client.js`, `tools/mirror-plan.js` | The picture mirror, the update mirror, the signing they share, and which pictures the mirror copies again or refuses |
| `tools/gen-fingerprints.js` | Regenerating the published fingerprint map, and `mod-paths.json`, the files each pak mod replaces |
| `tools/dota-diff.mjs`, `tools/dota-watch.mjs` | What a Dota build changed, read from GameTracking-Dota2: by hand with `npm run dota:diff`, and twice an hour in the "Dota updates" issue |
| `gpui/crates/mm-ci/src/tools.rs` (recolor) | `mm-ci recolor`: the recolour, or with `--arcana` the whole arcana, as a VPK to import, before the window offers it |
| `tools/clean-arcana-bases.mjs` | A compiled arcana base stripped to models, materials and particles, the editor's files, sounds, pictures and particles every hero shares moved aside |
| `gpui/crates/mm-ci/src/bases.rs` (pack-arcana-vpks) | Every base in a folder packed into a VPK with VPKTool, one at a time, each checked against the files it was made from |
| `gpui/crates/mm-ci/src/bases.rs` (arcana-bases-manifest) | manifest.json and its signature for the bases' repository: the only list of files and hashes the app takes, written and signed in one step |
| `gpui/crates/mm-ci/src/tools.rs` (item-plan) | `mm-ci item-plan <item>`: `item_visuals.rs` from the command line, the first step of building an item as a mod |
| `gpui/crates/mm-ci/src/pick_audit/` | `mm-ci pick-audit`: every pick the item builder offers, alone, with its persona, and each arcana with every item over its base, built as the app builds it into a folder of its own and read back: the model at each pick's stock path is its own or a base's that is the same part, every model names files a pak has, and without the table its style's material set and the arcana level's body group are in its files. A ranked report of what breaks |
| `gpui/crates/mm-ci/src/modkit/` | `mm-ci modkit`: the steps of making a mod of your own, one command each, for people and for the skill in `skills/dota2-modding` |
| `gpui/crates/mm-ci/src/tools.rs` (doctor) | `mm-ci doctor <mod_dir.vpk>`: `mod_doctor.rs` from the command line, against the game folder in the app's settings |
| `tools/dota-bench.mjs`, `tools/dota-bench/*.ps1` | `npm run dota:bench -- --vpk <mod_dir.vpk>`: a mod tried in the real game on Windows with nobody at the keyboard: hero demo started with the mod in a free slot, the hero levelled, set on a dummy, its abilities pressed, and pictures taken, a burst of them through the swing, and whether the attack swings (`tools/dota-bench/verdict.mjs`); a build's item table tried through `dota_mods` (`schema.mjs`), and a sound heard in what the game played (`record.ps1`, `hear.mjs`) |
| `tools/seo-report.mjs`, `tools/seo-state.mjs` | The weekly reach and search report posted to [issue #3](https://github.com/dota2modmanager/dota2-mod-manager/issues/3), and the numbers it carries from one week to the next inside the comment |
| `tools/release-gate.mjs` | First job of every release: waits until the tagged commit has passed the checks in `.github/required-checks.json`, and refuses it otherwise |
| `tools/check-credentials.mjs`, `tools/google-auth.mjs` | Every morning before the radar: tries each secret against its service and writes what works, what fails and when each expires, for the radar to report |
| `tools/virustotal.mjs` | Reads what the antivirus engines say about each published release and writes the report into its notes; skipped when no key is set |
| `tools/radar.mjs` | The daily "Project status" issue and the maintainer's overdue alerts; reads expiry dates from `.github/credentials.json` and lists a closed `regression` issue that no file in `docs/incidents/` names |
| `tools/pr-test-rule.mjs` | The pull request check that a fix changes a test or says why it cannot |
| `tools/gen-doc-facts.js` | Writes the sentences in the READMEs that come from `package.json`, between `facts:` markers |
| `tools/sync-labels.mjs` | Makes the repository's labels match `.github/labels.json` |
| `tools/typecheck.mjs` | Runs `tsc` over the four projects (the two preloads through their JSDoc, then the main process, the tests and the window, all three strict) and holds the error count per file at or below `.github/typecheck-baseline.json` |
| `gpui/crates/mm-ci/src/fuzz.rs` | Throws damaged VPK indexes at the tree walkers and damaged zips at the archive door for as long as you let it, from a seed, and keeps anything they mishandle |
| `tools/coverage.mjs` | Runs the suite and holds coverage per file and per platform against `.github/coverage-baseline.json`, plus the aggregate floor everywhere |
| `tools/size-budget.mjs` | Holds the files listed in `.github/size-budget.json` at their length, and stops any other file crossing 300 lines unnoticed |
| `tools/mutate.mjs` | Breaks one promise at a time from `.github/mutants.json` and fails where no test goes red, or where the mutant no longer applies to the code it names |
| `tools/rollback.mjs` | Switches a feature off for the broken releases only, or everywhere, writes and signs `config/app.json`, and refuses a range old copies cannot read or a key the app does not pin |

### 3D loadout renderer

The preview uses `vendor/dota-loadout` as a local npm dependency, with desktop integration maintained in this repository. The TypeScript modules `renderer/catalog/preview3d/scene.ts`, `loadout-source.ts`, `loadout-textures.ts` and `loadout-controls.ts` own desktop data adaptation, cancellation and input. The vendored engine owns animation, bone merging, particles, material shading and HDR. `EffectStage.tsx` and effect thumbnails share that engine. The older independent runtime is retained for its existing regression tests, but is not used to render these views. No remote assets or iframe are used. See `vendor/dota-loadout/PROVENANCE.md`.
