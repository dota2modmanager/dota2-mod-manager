# Architecture

How the app is put together, and why it is put together that way. Written for somebody who wants
to change it. The individual files carry the fine detail in their header comments; this is the map
between them.

## The shape

One Rust program: a window drawn with GPUI over a core that does everything else.

```
gpui/app/              the window (binary mm-gpui): screens, dialogs, tray, single instance
gpui/crates/mm-core/   everything that touches disk, network or the game folder
gpui/crates/mm-render/ the hero preview drawn through Vulkan with the game's own shaders
gpui/crates/modkit/    the program for making mods, which the modding skill runs
gpui/crates/mm-ci/     mm-core on a command line, for people, for tools/ and for CI
```

There is no browser engine and no page. The window calls mm-core's `Owner` by channel name
(`mods:toggle`, `diag:send`), from `gpui/app/src/backend.rs`, and hears its events there. The
`Owner` (`gpui/crates/mm-core/src/owner/mod.rs`) holds settings, the library, the installer and the services, is the
only writer of `settings.json` and `manifest.json`, and answers the channels with one `owner_*`
module per group.

What a channel may be handed is still checked before its handler runs
(`gpui/crates/mm-core/src/owner/channel_args.rs`): types, sizes, the keys of an object, and only the settings the
window has a control for. The window shows mod names and guide text from a repository we do not
control, and those handlers write the game folder, open folders and launch programs.

## Where a feature lives

1. What it does goes into mm-core, in the module of its subject.
2. A channel in an `owner_*` module calls it, and `channel_args.rs` says what it may be handed.
3. A screen under `gpui/app/src/pages/` calls the channel and draws the answer.

Long work runs off the window's thread: a call runs on a thread of its own and takes its turn at
the owner's lock.

## Where mods end up

Dota mounts one folder named after the language of its **voices**, and that folder is mounted
before the game's own content, which is what makes mods possible at all. The name comes from
`AudioLanguage` in `game/dota/cfg/boot.vcfg`, so `gpui/crates/mm-core/src/game/gamelang.rs` reads that file rather than
guessing. A `-language X` in Steam's launch options overrides it: when X is a language Dota knows,
the engine mounts `dota_X` whatever boot.vcfg says, and the app follows it rather than fight it
(`gpui/crates/mm-core/src/game/gamelang.rs`). The invented values older guides recommend (`dota_123`,
`-language mods`) stopped mounting anything in July 2026.

Inside that folder:

| What | Where it goes |
|---|---|
| A normal mod | `pakNN_dir.vpk`, slots 30 to 99 |
| A mod whose category must load early (trees, river, shaders, hero fx, ranged attack, hero items, optimization) | slots `pak02` to `pak29`, because a lower number wins; when those are full, the first free slot after them |
| The app's own pak | `pak64_dir.vpk`, the game's anti-cheat notice in plain words (`gpui/crates/mm-core/src/app/notice_text.rs`), never given to a mod |
| Minify's | `pak65` to `pak67` stay Minify's, so the two apps can share one folder |
| A terrain | its paks, plus the `maps/` folder it ships |
| A font | `game/dota/panorama/fonts`, originals backed up |
| A cursor | `game/dota/resource/cursor`, originals backed up |

Switching a mod off renames its file to `.off`, so the game skips it and the bytes stay. The
master switch uses a separate `.moff` suffix, on purpose: one state must never clobber the other,
or turning mods back on would resurrect the ones you had deliberately switched off.

## Installing one mod

`gpui/crates/mm-core/src/install/installer.rs` and its neighbours, roughly in order:

1. Resolve the catalog entry to a URL and a file name. The name comes from a repository we do not
   own, so it is treated as a name and can never become a path.
2. Download through `gpui/crates/mm-core/src/catalog/net_fetch.rs`, which tries mirrors when `raw.githubusercontent.com` is
   unreachable, and keeps the archive in the download cache keyed by that name. A second install of
   the same mod never leaves the disk. The built-in chain can be extended after a build has
   shipped: the signed `config/app.json` may name other places the archives are kept, which join
   the chain after our own copy and before the proxies. None of them is ever the origin, so what a
   host named there can do is serve a download or fail its checksum.
3. Open the archive through `gpui/crates/mm-core/src/formats/safe_zip.rs`, the single door every foreign zip comes through.
4. Compare its contents against what is already installed and report conflicts (see below).
5. Pick a free slot: 02 to 29 for categories that must load early, otherwise the first free number
   from 30 up (`gpui/crates/mm-core/src/install/slot_zones.rs`). Combined packs exist for the same reason and are described in `gpui/crates/mm-core/src/formats/vpk.rs`.
6. Write everything through `gpui/crates/mm-core/src/install/file_tx.rs`.
7. Record it in `manifest.json` through `gpui/crates/mm-core/src/install/library.rs`, inside the same transaction as the files.

## All of it or none of it

`gpui/crates/mm-core/src/install/file_tx.rs` is the reason the app can be trusted with a game folder. One install is five or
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
`userData/tx/` before it is taken (the same module), so an app killed halfway, from Task
Manager, by Windows Update or by a power cut, is undone on the next start before anything reads the
library or touches the folder; one killed after its commit line is finished instead. The library
record is a step of the same transaction, so an install cannot leave paks without a record or a
record without its paks. The tests in `gpui/crates/mm-core/src/install/file_tx_tests.rs` kill a change halfway,
recover and compare byte for byte. `manifest.json` and `settings.json` outside a transaction are
replaced in one rename (`gpui/crates/mm-core/src/install/atomic_file.rs`), so a save cut short leaves the old file whole.

## VPK

`gpui/crates/mm-core/src/formats/vpk.rs` is a full reader and writer for Valve's v1 and v2 pack format, written here
rather than pulled in, and it is the piece most worth reading first; `vpk_pack.rs` packs a folder,
and `vpk_analyze.rs` says which heroes and slots a mod's paths touch. It parses the directory
tree, reads entries with their CRCs, writes single and multi-volume archives, merges a multi-volume
mod into one file, splits an archive that carries two heroes into one file per hero, and combines
several mods into a single pak so a hundred mods can share the slots.

*Check:* `gpui/crates/mm-core/tests/vpk.rs`, and `cargo run --release -p mm-ci -- fuzz` in `gpui/`.

## Knowing what a file is

Two mechanisms, for two different questions.

**What is in this archive?** `vpk_analyze.rs` reads the canonical paths inside a VPK and works
out which hero it changes and which equipment slots it replaces, so an imported file shows up as
"Nyx Assassin (model, arms, head, weapon)" instead of "unknown file".

**Is this the mod I think it is?** The fingerprint (`gpui/crates/mm-core/src/catalog/fingerprints.rs`) hashes the sorted list of `path:crc` pairs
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
own files, so it is off until the user agrees to it once. The first look, set or preset that needs
the table asks, and Settings, Game files turns it back off. `gpui/crates/mm-core/src/game/patcher.rs` performs it and
reverses it byte for byte, and `gpui/crates/mm-core/src/schema/schema_service.rs` decides when the schema is rebuilt:
always from the installed game's own item table, never from a copy a mod happened to ship.

It is rebuilt on every pick, switch and removal, so `gpui/crates/mm-core/src/schema/schema_build.rs` keeps each item
builder pick as it was built until the game or the app changes. The build runs off the window's
thread, Cancel takes the change back with it (`schema/build_undo.rs`), and Play waits for the
last build.

A category of looks is a slot with a free item in it, and a pick dresses that item. The slots with
none (`OWNERLESS_SLOTS` in `gpui/crates/mm-core/src/schema/mod.rs`: Roshan, the Ancients, map effects, emblems, the
Tormentor and the multikill banner) have the picked item flagged as the free one instead. A Roshan
look also takes the terrains' swap of plain Roshan's material out of the table
(`gpui/crates/mm-core/src/schema/roshan_paint.rs`): every look has a part drawn with that material, and Dota
repainted the whole body over it.

### Compiling what has no base

The app has its own compiler for sounds, sound events, particles, hero materials and Panorama
styles (`gpui/crates/mm-core/src/tools/own_compiler.rs`). A job with a source of a kind it does not know goes to
Valve's `resourcecompiler.exe` from the Workshop Tools (`gpui/crates/mm-core/src/tools/resource_compiler.rs`), which is
never downloaded, because it is Valve's and not open source: it is found in the game, or picked in
Settings through a dialog. On Linux it runs under Wine in a prefix of the app's own, and a copy of
the tools is kept for when Steam takes the Proton build's away (`gpui/crates/mm-core/src/tools/wine.rs`,
`gpui/crates/mm-core/src/tools/workshop_tools.rs`).

## Presets

A preset is the set of enabled mods, and the looks from the game that were on, kept slot by slot
(`gpui/crates/mm-core/src/install/library.rs`). Applying one switches its mods on and every other mod off, and the same
for the looks: each of its own on in its slot, every other one off, kept in My mods. A preset of 20
is 20 whatever was on before. It travels two ways.

**As a link.** `gpui/crates/mm-core/src/presets/preset_link.rs` encodes catalog identities, not file names, into
`d2mm://preset/<code>`, and a look as its slot and item: deflate, base64url, a code short enough for a chat message. Catalog file
names change when their author renames them; the identity triple does not. The clickable form is
an https page that hands the code to the app, because chat clients only linkify http and https.

**As a file.** `gpui/crates/mm-core/src/presets/preset_share.rs` writes `.d2mm`, a zip holding the manifest and, for anything
with no catalog identity, the mod itself. It is parsed as if it came from a stranger over Discord,
because it did: paths are matched against a strict pattern, a record that does not parse is
dropped whole rather than half trusted, and a buffer is validated as a VPK before it reaches the
game folder.

A single mod has a link of its own, `d2mm://mod/<category>/<name>[/<look>]`, each part
URL-encoded (`gpui/crates/mm-core/src/catalog/deep_links.rs`). It installs nothing either: the window opens the
catalog on the mod's category with the mod's window on top, on the look the link names.

## Shuffle

A category of looks from the game can shuffle, and so can a hero's saved looks in the Hero builder:
the player flags looks on their cards, and each time Dota closes the category or the hero gets
another one of them (unless that is turned off, below). One that shuffles with nothing equipped gets its first look the same way, a
category and a hero alike. Dota reads the item table once, at its start, so a look can change
between launches and never during one.

The lists and their switches are one settings object (`gpui/crates/mm-core/src/looks/shuffle_state.rs`), a roll is
`looks/shuffle_roll.rs`, and `gpui/crates/mm-core/src/owner/owner_shuffle.rs` decides when one happens. There are two ways in. A close
of Dota comes from match mode's `onRunning`, which already owns that moment: the roll changes the
library before match mode asks for its build, so a close is one build. It needs Dota to have been
seen open, because the game watch says "closed" at every start and every reload, and it is not asked
for when Restart & play is the one closing Dota, or when match mode last heard of a match still being
played (one with a match id, before the post-game screen): that is a crash or a quit the player
reconnects after. The other way is ReShuffle in the status bar, or a category's own button in the
rail for that category alone, which asks for a build of its own and is refused while a build or a
restart is under way. Shuffle all uses the same roll for a group with nothing equipped, when it would
not be refused, and otherwise leaves it to the close.

One setting stands over all of it, which presets do not keep: whether a close of Dota rolls
(`shuffleOnClose`, on unless turned off). Off, only ReShuffle changes a look. It is set in the window
that the arrow beside ReShuffle opens in the status bar (`gpui/app/src/shuffle_popup.rs`).

A shuffle action is all or nothing. A look reaches the game by a build, and a build that is
cancelled or fails takes the action back with it: the look, the list and the switch, which for
Shuffle all means no list at all if there was none (`looks/shuffle_undo.rs`). Cancel restores the
lists and switches beside the looks it already restores; a failed build restores only what a roll
changed, since a look picked by hand is kept for the next build.

A look flagged from its card switches the shuffle on when the list then has two looks or more, because
that is when it can shuffle, and whatever it was switched off for. Into an empty list it brings the
equipped look with it, and at no other time: one the player took out stays out. A list given whole (Shuffle all, Clear shuffle) starts nothing here.

A roll rewrites the category's one row in My mods, or every look it landed on would leave a row.
Nothing that picks a look knows about any of this: a group keeps what it wore when it last shuffled,
and a category found wearing something else was changed by hand, which switches its shuffle off.
What a preset does with the lists is `gpui/crates/mm-core/src/presets/shuffle_preset.rs`.

## The catalog is somebody else's

Mods, previews and guides come from [Dota2PornFxWeb](https://github.com/h6rd/Dota2PornFxWeb), and
when GitHub is unreachable they come through public proxies. That whole path is untrusted: a file
name from a catalog record is a name and not a path, and guide text is drawn as text by the window,
which runs no HTML or script. Who is allowed to have written the bytes in the first place is the
next section.

Item names in Chinese come from Valve's installed localization
(`gpui/crates/mm-core/src/item_builder/cosmetic_names.rs`); canonical names stay the keys for icons, favourites and
saved picks, and missing names keep English.

## Who is allowed to have written this

Everything the app downloads travels a route it does not control. `raw.githubusercontent.com` is
slow or blocked for a good part of the userbase, so `gpui/crates/mm-core/src/catalog/net_fetch.rs` falls back to public proxies,
and a proxy is a stranger handing over bytes that claim to be GitHub's. TLS proves you reached
the proxy. It says nothing about where the proxy got the file.

So each thing carries its own proof, and each has a different answer to a proof that fails.

| What | Proof | A failed check means |
|---|---|---|
| Catalog data: `mods.json`, `constants.json`, `guides.json`, `mod-hashes.json` | ed25519 signature by the catalog's author, public key pinned in `gpui/crates/mm-core/src/catalog/catalog_signature.rs` | keep the last good copy; on a first run, no catalog and an error |
| A mod archive | sha256 from the signed `mod-hashes.json` | drop that mirror's copy, delete the part file and ask the next mirror; refuse the mod only when every mirror fails the same check |
| `config/app.json`, the switches, notices and `minSupported` this project can change after a release | ed25519 signature by this project's own key, pinned in `gpui/crates/mm-core/src/catalog/remote_config.rs` | ignore the file, exactly as if it were unreachable |
| `config/presets.json`, the ready-made presets released 5.x copies offer | ed25519 signature by the same key, for released 5.x copies; this program does not read it, and `gpui/crates/mm-core/tests/published_config.rs` checks the signature | a 5.x copy keeps its last good list |
| The Source 2 toolchain executable | version and sha256 pinned in `gpui/crates/mm-core/src/tools/toolchain.rs`, checked before anything is unpacked | do not unpack it; item icons fall back to the wiki |

The three answers differ because what each file costs differs. Without a catalog there is nothing
to show, so the app keeps yesterday's rather than nothing. Bytes that fail their hash never reach
a game folder. The switches are an improvement on knowing nothing, so a copy that cannot be
trusted is worth exactly as much as no copy, and the app carries on without it.

Remote switches are enforced in one place: `gpui/crates/mm-core/src/owner/switches.rs` maps every
channel to either a feature name (`install`, `cosmetics`, `voice`, `report`, `telemetry`,
`presets`, `community`, `likes`, `follows`, `profiles`, `catalog_accounts`, `sign_in`, `events`,
`catalog`, `workshop`, `recolor`, `creator`, `map`, `preview3d`, `movies`, `minigames`,
`item_table`, `match_mode`, `shuffle`, `presence`) or `Always` (turning off/removing mods, game
repair, app updates, problem reports, settings, reading installed mods and launching Dota). Single
channels can also be switched off as `channel:<name>`. Window-only features and whole tabs read the
same state through `gpui/app/src/switches.rs` (`config:state` at start and live `config:changed`
events from the 90 ± 30 min refresh in `gpui/crates/mm-core/src/owner/owner_start.rs`).
`minSupported` locks copies below that version behind an update modal only with a signed config
fetched within 7 days and an update check confirming a newer release for that system; `Always`
channels and the modal's "Turn off mods" button keep working. `npm run rollback -- require` writes
and signs it.

### A mirror can be wrong about a mod without the mod being wrong

A failed checksum says one host handed over the wrong bytes. It does not say the mod is bad, and
for the first day of hash checking the app treated the two as the same thing: the download
stopped on the first mismatch and the other mirrors, which had the right file, were never asked.

The bucket had gone stale to make that visible. `mm-ci r2-sync` (formerly `r2-sync.mjs`) used to skip any object already
there under the same name, so 24 archives their author had replaced still sat in the bucket in
their old versions - one of them since August. Anybody who cannot reach GitHub is served from the
bucket first, got the old bytes, and watched the install stop with a checksum error while three
proxies carried the current file.

So `download_file` in `gpui/crates/mm-core/src/catalog/net_fetch.rs` now spends the mirror rather than the mod: a wrong checksum
stands that host down for this file, the part file goes, and the next mirror is asked from the
start. Only a file that every mirror disowns is refused. And the sync compares what is here
against the size upstream reports, then measures the bytes it fetched against the published
checksum before uploading, so this bucket cannot be the reason a check fails.

*Check:* `download_file` and its tests in `gpui/crates/mm-core/src/catalog/net_fetch.rs`.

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

*Check:* the same function, `from_published_list`.

### And the cache in front of the mirror has its own copy

Writing a new object into R2 does not change what Cloudflare has already handed out, and `.zip`
and `.vpk` are among the extensions it caches without being asked. So a replaced archive keeps
arriving from the edge in its old form until that entry expires: measured on 2026-09-10, one of
the twenty-three archives refreshed that day was still being served in its 28 August version an
hour later.

`mm-ci r2-sync` now purges every object it replaced, and only those - an object nobody could
have downloaded yet is in no cache. It needs `CLOUDFLARE_ZONE_ID` and a token allowed to purge
that zone; without them the run says which objects wanted purging and finishes green, because a
sync that copied everything correctly is not a failed sync.

The app is not relying on any of this. A copy that fails its checksum costs the mirror its turn
either way. This is so the mirror stops being wrong, not so the app stops coping.

*Check:* `gpui/crates/mm-ci/src/r2/tests.rs`, and `curl -sI https://cdn.dota2modmanager.com/assets/files/<a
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

To a signature check that looks exactly like a forgery. So the catalog (`gpui/crates/mm-core/src/catalog/mod.rs`) asks again from
the one source that cannot be half-updated: the site's own copy at `dota2modmanager.com/mirror/`,
which goes out in a single deploy. It can be a day behind, and a day-old catalog that verifies
beats no catalog at all. Whoever rewrote a proxy did not write the site, so a real forgery fails
there too.

### Where the keys are

Two pinned public keys, both in the source and both meant to be read: the catalog's author holds
the private half of the first, this project holds the private half of the second outside the
repository. `*.pem` is in `.gitignore` and a test walks the tree to make sure neither private
half was ever committed. `mm-ci sign-catalog` (`gpui/crates/mm-ci/src/sign_catalog/mod.rs`) is the whole signing side,
and is what the catalog's author runs.

Editing `config/app.json` without re-signing it would publish a file every client quietly
refuses, and nobody would notice until a switch was needed. `gpui/crates/mm-core/tests/published_config.rs`
fails the build instead.

What none of this covers is in [DECISIONS.md](DECISIONS.md) under Known gaps, including the one
that matters most to a new user: the installer itself carries no code-signing certificate.

## Surviving a patch

A game update overwrites the search-path patch and moves the item table underneath the built
schema. `gpui/crates/mm-core/src/game/patch_watch.rs` notices the update while the app is open, because Steam patches in
the background and most people press Play in Steam, and the repair runs by itself. The patch is
also rebuilt when it was copied from an older `gameinfo.gi` than the game has: build 6946 renamed
the language path key, and a patch from the day before stopped mounting the language folder.

The built table is rebuilt the same way when the app's own code changed, at the next start or press
of Play. Picks are kept as records and built from the game's files, so their models, sounds and
pictures are only as right as the code that built them: the stamp in settings names both the game's
item table and the build of the app (`builder_stamp`). Before it, a fix to the item builder never
reached a pick until the pick was taken off and made again.

After the repair, `gpui/crates/mm-core/src/game/update_impact.rs` compares Valve's files that installed mods replace with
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

- `gpui/crates/mm-ci/src/dota_watch/` (`npm run dota:diff`, `mm-ci dota-diff`) compares two builds. It leads with what the app's
  patch depends on: the search paths in `gameinfo.gi`, the search-path keys the engine reads
  (`engine2_strings.txt`), `gameinfo_branchspecific.gi` and the item table. Then the `pak01` diff
  by folder and by hero, and with `--mods`, which files of the given mods the update reached.
- `.github/workflows/dota-watch.yml` runs `mm-ci dota-watch` twice an hour. A build the
  [Dota updates](https://github.com/dota2modmanager/dota2-mod-manager/issues/225) issue has not
  reported becomes a comment there, and the issue body remembers the last one. A change to what
  the patch is built from also messages the maintainer on Discord.
- The comment names the catalog mods that replace files the build changed or removed. Their file
  lists come from `mod-paths.json`, which the fingerprint job (`mm-ci gen-fingerprints`) writes
  to the `catalog-data` branch out of the archives it already downloads.

The app never asks GameTracking anything. If it goes away, the issue goes quiet and nothing a
player has changes ([DECISIONS.md](DECISIONS.md)).

## Updates

The app finds and fetches its own updates (`gpui/crates/mm-core/src/app/updater.rs`, `update_fetch.rs`): GitHub
first, the project's bucket only after GitHub fails, on the stable or the beta channel. The feeds
are the ones electron-builder wrote, because copies of 3.x and 5.x still read them.
`app/update_install.rs` puts a fetched version in place: Windows runs the release's Setup.exe
(`gpui/installer/windows`), an AppImage replaces its own file, a .deb or .rpm goes through the
system's package manager. A Mac copy installs nothing and opens the release page. The portable build
deliberately does not replace itself: an unsigned executable that renames and relaunches itself is
the shape antivirus vendors flag, and this project has already had one false positive. It puts the
new build next to the old one and says so (`app/portable_update.rs`).

## Checks, tests and the sandbox

`cargo test --workspace` in `gpui/` runs the program's tests, and `cargo clippy --workspace
--all-targets -- -D warnings` reads it. `npm run repo-check` (`mm-ci repo-check`) holds the
repository's documents, changelogs, cache keys, configs and test suite to their rules; `npm test`
is plain `node:test` for the scripts and workflows, no framework, more than 8 files; `npm run lint`
is eslint with no style rules at all, over the JavaScript.

`mm-ci sandbox` (`gpui/crates/mm-ci/src/sandbox/`) builds a throwaway Dota tree with the real game's `gameinfo.gi` and a
`pak01_dir.vpk` built from its own item table, then downloads real catalog mods into it. Install,
load order, packs, the schema patch and language folders are tested there rather than against
anybody's actual installation. See [CONTRIBUTING.md](CONTRIBUTING.md).

A run started with `--write-jail=<folder>`, which `npm run start:sandbox` passes, may write only
inside it (`gpui/crates/mm-core/src/app/write_jail.rs`), judged by the real path, so `..` or a junction pointing out
does not get past, and it does not search for the game Steam has. On 2026-10-03 a sandbox whose
saved path had gone stale wrote into the real game; that is what the jail is for.

`.github/workflows/gpui.yml` builds and packs the program, starts it against the sandbox, and
installs, switches and removes a mod by clicking in the packed program (`mm-ci e2e`, `gpui/crates/mm-ci/src/e2e/`) on
Linux and on Windows. The `update` job runs an installer built from the commit over the last
release.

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

The formats are the ones the 5.x copies wrote, so an update keeps the library. The portable build
puts the same tree next to its executable, and falls back to `%APPDATA%` when that location is not
writable. One copy runs per data folder (`gpui/app/src/single.rs`).

## File map

Counts are of files in the tree; the header comment of each file says what it owns.

### The window

| Folder | Files | What is there |
|---|---|---|
| `gpui/app/src/` | 144 | The shell: title and status bars, backend, tray, updates, theme, text, video; the pages below included |
| `gpui/app/src/pages/` | 104 | One screen or part of one per file |

Fonts, icons, themes and effect pictures the program builds in are in `gpui/app/assets/`.

### mm-core

| Folder | Files | What is there |
|---|---|---|
| `gpui/crates/mm-core/src/app/` | 32 | Settings, language, tray, updates, logs, support, Discord, statistics, the write jail |
| `gpui/crates/mm-core/src/arcana/` | 10 | Arcanas and personas built from the game's files, the rank look |
| `gpui/crates/mm-core/src/catalog/` | 26 | The catalog, its signatures, mirrors and downloads, remote config, accounts and events |
| `gpui/crates/mm-core/src/formats/` | 31 | KeyValues, VPK, compiled resources, textures, images, archives |
| `gpui/crates/mm-core/src/game/` | 28 | Finding Dota, its language folders, the gameinfo patch, watching it run and patch |
| `gpui/crates/mm-core/src/install/` | 24 | The installer, the library, file transactions, imports and removal |
| `gpui/crates/mm-core/src/item_builder/` | 36 | The item builder: what each hero and slot can wear and what a pick writes |
| `gpui/crates/mm-core/src/looks/` | 72 | The map, menu, HUD, cursors, recolours, effects, music, shuffle |
| `gpui/crates/mm-core/src/models/` | 38 | Models, particles and the data of the 3D preview |
| `gpui/crates/mm-core/src/owner/` | 66 | The state and the channels the window calls |
| `gpui/crates/mm-core/src/presets/` | 9 | Preset links, .d2mm files, plans, community presets |
| `gpui/crates/mm-core/src/schema/` | 22 | items_game.txt: reading, building, deploying, undoing |
| `gpui/crates/mm-core/src/source2/` | 4 | A compiled Source 2 model read into plain data |
| `gpui/crates/mm-core/src/tools/` | 13 | Compilers, the Source 2 toolchain, ffmpeg, Wine, Workshop Tools, the creator |
| `gpui/crates/mm-core/src/util/` | 4 | Small shared helpers |

The item builder was written by h6rd and is developed with TheFleece; see [NOTICE](NOTICE).

### The renderer and the command line

| Folder | Files | What is there |
|---|---|---|
| `gpui/crates/mm-render/src/` | 49 | Vulkan rendering of heroes and props with Valve's shaders read from the player's disk; particles in `particle/` |
| `gpui/crates/modkit/src/` | 27 | `modkit`, the program for making mods: reads the game's files, builds, checks and draws a mod |
| `gpui/crates/mm-ci/src/` | 24 | the doctor, pick audit, fuzzing, arcana base tools, and what `tools/` ask in JSON |

### Around the program

| Folder | Files | What is there |
|---|---|---|
| `tools/` | 87 | Scripts that are not shipped: sandbox, release, mirror, radar, signing, workers |
| `gpui/tools/` | 29 | Packing for Windows, Linux and macOS, the window e2e, fonts, the live view |
| `site/` | 280 | The documentation site (Astro), separate from the app |
| `packaging/` | 2 | The Arch package |
| `config/` | 4 | `app.json` and `presets.json` with their signatures |
