# The Node port

The `node-electron` branch runs the current window on the Electron and Node backend of v3.8.0,
instead of the Rust and Tauri one `main` moved to in 4.0.

## How it fits together

- `renderer/` is `main`'s window, unchanged. It calls the app through `window.api`.
- `src/page/api.js` is `main`'s `src-tauri/src/page/api.js`, unchanged. It builds `window.api`
  on `window.__mm`.
- `tools/gen-preload.mjs` writes `preload.js`: `window.__mm` over Electron's `ipcRenderer`, then
  `api.js` run in the page. `tools/ui-build.mjs` runs it with every build, and
  `test/preload-sync.test.ts` fails when the two disagree.
- Every channel the window calls has an `ipc-*.ts` module that answers it. While the port went on,
  `src/unported-channels.ts` answered the rest with "This is not in the Node build yet."; it went
  when the list was empty.
- `main`'s `config/app.json` switches installing off in every copy from 2.6.13 to 3.99.99, so this
  build is 5.0 and reads `config/app.json` and `config/presets.json` from `main`
  (`src/remote-config.ts`, `src/ready-presets.ts`).

## Bringing `main`'s window over again

```sh
git checkout origin/main -- renderer vendor
git show origin/main:src-tauri/src/page/api.js > src/page/api.js
node tools/gen-preload.mjs
npm test
```

`test/ipc-contract.test.js` and `test/window-guard.test.ts` then name any new channel that has
no handler and no argument check. Since the merge (5.0.0) this branch is `main`, so the window
changes here directly; this section is how it was brought over during the port.

## Ported from `main`

- **The way over from the Rust build.** Copies of 4.0 to 4.15 update through
  `tauri-plugin-updater`, so every release signs its installer, AppImage, `.deb` and `.rpm` with the
  same Tauri key and writes the `latest.json` and `beta.json` those copies read
  (`tools/tauri-release.mjs`, in `release.yml`). They install this build as their next version:
  - the Windows installer runs the Rust copy's own uninstaller as an update, which keeps the data in
    `%APPDATA%\Dota 2 Mod Manager`, the folder both builds use. It then removes that copy's
    uninstall entry and WebView2 cache (`build/installer.nsh`);
  - the `.deb` and `.rpm` carry the Rust packages' name, `dota-2-mod-manager`;
  - the update mirror carries the `.json` feeds too, pointed at its own copies.

  `try-update` runs this path on every release while the last release is a Rust one.
- **Match mode** (`src/match-*.ts`, `src/ipc-match.ts`): Dota's Game State Integration
  (a cfg file in the game and a listener on 127.0.0.1, ports 53176 to 53185), Restart & play,
  Force close, "Plan to play as" up to five heroes, and the heads-up notification in the draft
  with its `d2mm://restart-and-play` and `d2mm://show-restart` links. Ported from
  `crates/mm-core/src/owner/owner_match*.rs`, with its tests under `test/match-*.test.ts`.
  Two things work differently from Tauri:
  - On Windows the heads-up is the same "reminder" toast XML, sent through Electron's
    `Notification`. Electron cannot update a notification in place, so a hero swap puts it up
    again quietly instead of renaming it.
- **Dota Plus and every emoticon** (`src/gameinfo-convars.ts`): console variables in gameinfo.gi,
  from `crates/mm-core/src/game/gameinfo_convars.rs`.
- **The Match options' builds** (`src/schema-extras.ts` and the modules it names):
  - "Everyone wears mine", with heroes left out and the cap that keeps it under the game's limit
    (#414). The heroes it had to leave out show in the dialog.
  - Default cosmetics on everyone else, including a plan's "everyone else in stock looks". Without
    the table (safe mode), these are files in the picks' pak.
  - Default ward and courier. These need the table, as on `main`.
  - Stock hero portraits (`src/stock-portraits.ts`): no picture swap and no portrait files, with
    the table or without it.
  - Ward rings (`src/ward-rings.ts`, `src/ward-rings-service.ts`): a pak of their own in My mods,
    put in step with the setting when it changes (or at the next start, if Dota was running).
  - Hero pedestals (`src/hero-pedestals.ts`, `src/loadout-pedestal.ts`): sewn into the hero's
    loadout clips, with the picker's list and pictures (`src/ipc-pedestals.ts`) and the 3D
    preview's stage. As on `main`, Dawnbreaker and Kez keep the game's pedestal: their clips are
    too big for the KV3 writer.
- **`main`'s TypeScript fixes from before its Rust core** (#624, #669, #679): a download is cut
  only after 30 seconds of silence, not 10 seconds in all; a settings key that cannot be shown is
  refused instead of crashing the guard; and an item builder pick can replace another item of
  its slot (`targetItemId`, `src/item-replacement.ts`).
- **`main`'s fixes from its Rust core**, ported to the TypeScript one:
  - After a Dota patch (#754, `src/game-repair.ts`): a mod whose old Panorama layouts or scripts
    would stop the game starting is switched off and named in the banner, and the own map is
    built again when the game's `maps/dota.vpk` changed (`mapMoved` in `src/update-impact.ts`).
  - A pack of localization alone keeps its tables on install (#874, `src/installer-repack.ts`):
    only a skin with the game's whole table baked in loses it.
  - A pack's file marked to load first (`!pak02_dir.vpk`) takes a slot in 02-29 on import (#876,
    `src/import.ts`).
  - A pak copied in by hand as `pakNN.vpk` is renamed `pakNN_dir.vpk` before My mods is listed
    (#877, `src/dir-names.ts`).
  - The search-path patch is signed again when an update or Steam's check takes our line out of
    `dota.signatures`, without rewriting gameinfo (#991, `patcher.resign`); the watcher reports
    that as `signature-missing`. Safe mode takes any patch left on off, signed or not, and
    turning the patch off takes it off even when the table's pak cannot be removed.
  - Mods whose particles name a function the patched game no longer has are marked
    (`staleParticles`) and named in the log, at start and after a patch (#1064,
    `src/particle-check.ts`). As on `main`, the window does not show the mark yet. `main`'s
    generator version stamp is not ported: it does nothing until the version is raised. The
    background fit's `play.vxml_c` came with the fit (#1046, below).
  - The app's own paks can't be mistaken for unknown files (#1069): a pak named in the ownership
    note but with no record is listed `own`, and the foreign-file channels refuse it (and pak64);
    `dota2modmanager-readme.txt` sits beside the note. A generated pak deleted by hand keeps its
    record and is built again at the next start; the report notes it (`ownPaksMissing`).
  - The shared pack (main's #755, `src/shared-pack.ts`): when an install would leave fewer than
    two pak slots, mods are folded into one "Shared pack" until ten are free (off ones first,
    then the newest; never priority, generated or preset-named mods). `autoPack` switches it off.
  - Catalog archives come from the GitHub release the releases' manifest names, then the Hugging
    Face dataset, then the old files tree (#769, #1013, `src/release-manifest.ts`); a manifest
    name written with dots for spaces is found by the catalog's spaced name. The manifest's hash
    counts only for an archive the signed list does not have.
  - The older binary KV3, `VKV\x03`, is read by `readKv3` itself (#800, `src/kv3-legacy.ts`): all
    338 such blocks in pak01 are particle snapshots, which the 3D preview read as nothing. A
    changed one is written back as a newer block.
  - Stale whole-map terrains the once-per-map pass missed (#1057, `src/terrain-age.ts`): one
    turned on afterwards is refused with the reason, one installed afterwards goes in off
    (`staleOff`), and a failed catalog fetch is asked again instead of kept as "no map". The
    "Own map" half waits for the map maker (`decor:*`).
  - An updated terrain carries its new archive's map date (#1063): before, the stored date was
    read first and the row stayed marked stale for good. An update still built for the old map
    stays off and is named in `staleOff`. The row's one-click fix is the window's own.
  - One menu background at a time (#1054, `src/background-choice.ts`): one installed from the
    catalog or switched on switches the others off, the player's own included, and the answer
    names them in `replacedBackgrounds`.
  - A menu background over Dota's 20 MB movie limit is refused (#1014, `MAX_MOVIE`): a bigger
    one plays as a black screen. The encoder's 15 MB aim came with main's renderer.
  - The effect editor's lifetime reaches `C_INIT_InitFloat` into field 1 (from #1046), which the
    game's own particles now use: before, the slider changed nothing on them.
  - A catalog movie background is fitted to the game as it is now (#1046,
    `src/background-fit.ts`, `src/background-fit-service.ts`): the app's pak goes above the mod
    with the game's current layouts and the mod's movie, the home page's column off when the mod
    had it off, and the game's play page over the mod's old one. Kept in step at start, after a
    patch's repair and after every channel that can change the background. The menu's panel
    switches (`menu_panels.rs`) are not ported; the cut of old interface files from mods put on
    after a patch is, below.
  - An item slot can be worn empty (#807, `src/item-builder-empty.ts`): the window's "Empty"
    card is the slot's own stock item, and the build puts the model that draws nothing under its
    path, with no particle of it left. The 3D preview still shows the stock item until the build.
  - An ability effects pick goes over the worn item's (#778, #809, `src/item-builder-fx-first.ts`):
    its particles, ability icons and sound events are taken out of the other patches and of
    every game item that replaces them, and a slot takes the music of the ability whose icon it
    marks.
  - Hero paint's ability icon layer takes every icon the game has for the ability (#777, #804,
    #805, `src/recolor-layers.ts abilityIconFiles`, `src/icon-paint.ts`): cosmetic icons in the
    hero's folder by name or by what their name ends with, the pictures the item table's
    `ability_icon` modifiers draw, and an icon picked in Ability icons, painted onto the files it
    covers, with the paint's pak ahead of the hero's icon record.
  - A set's piece swapped out leaves My mods (#960): the rows a whole set makes carry `setPiece`,
    and another pick in that slot removes such a row instead of switching it off. Picked again by
    hand, the row is the player's own.
  - The Techies arcana's gem colours the cart and the ability effects (#1051): the recolour set
    bakes Techies' own particles, as the Terrorblade arcana's does.
  - HUD editor: a tint greys the panel before its `wash-color` (#1117), and a moved event feed
    keeps the game's `scaleY(-1)` after the shift, so its text stays upright (#1049).
  - A HUD is carried over to a patched game instead of switched off (#808, `src/hud-repatch.ts`):
    when a mod's old layouts or scripts would stop the start, its own files whose game file
    changed are dropped and its stylesheets are merged into the game's new ones, so its look
    stays. A mod that still fails is switched off as before.
  - Item pictures read in place (#745, with the DXT decoder of main's #648 and the cut to size
    of #678, `src/vtex.ts`): DXT1, DXT5 and uncompressed BGRA textures turn into a PNG here, so
    all 11 481 item icons of the installed game come out without the toolchain, and a picture the
    toolchain found no file for is not looked for again until a new build drops the cache.
  - An own sound in place of the game's goes in at the game's own file (#819, `src/ability-sounds.ts`
    `soundPlan`): a pak that carried the hero's events file froze it, and once Valve changed that
    file the game crashed on the sound. The events file is written only for a sound on top of the
    game's or an event whose files are not plain paths (one in 2875 on the current game); the
    volume goes into the samples, and each event says how many others share its files. Records
    carry `rule: 2`. After a Dota update the records it reached, and any built before `rule: 2`,
    are built again (`createAbilitySounds` `due`/`rebuildLater`, in main.ts's rebuildGenerated),
    one after another, a switched-off record staying off.
  - Such a sound is as loud as its slider says (#1053): the game's event still applies its own
    volume on top of the file (977 of 2875 hero events play below 1), so the samples are scaled by
    `slider x min(1 / event volume, headroom)`, the headroom stopping the loudest sample at about
    -0.5 dBFS.
  - A pick with no stock path goes into its hero's body (#872, `src/item-files.ts` `unplacedInto`,
    `src/model-merge.ts`): the merge now takes rows of both mesh layouts (a body's `m_n...` with
    MVTX/MIDX blocks), carries every block a row names, fits a morph to the body's face controllers,
    keeps a second model's own level of detail, cuts an older model's stale palette tail and counts
    a missing bone scale or radius as 1 and 0. On the game of 2026-12-14 every Tidehunter head (21)
    and back (18) pick and Brewmaster head pick (10) goes in, and all of Fluid Frenzy into Morphling
    (`test/item-files-unplaced.test.ts`, with `MM_TEST_GAME`). Not ported: sewing such a pick's
    effects in with it (main's `item_in_body.rs`, #730/#739); it goes in bare and says so.
- **Whole features of `main`'s, ported area by area** (step 3):
  - Items in the pack (`mods:parts`, `mods:setParts`; `src/mod-parts.ts`, `src/mod-parts-game.ts`,
    `src/mod-parts-plan.ts`, `src/model-parts.ts`, `src/ipc-mod-parts.ts`): the Library's record menu
    lists the items inside a hero pack, found by the materials their models draw, each with a switch.
    One switched off has its draw calls cut out of the body and its slot, its rows out of a model's
    particle list and the ability effects and icons it swaps out of the pack; a model at one of the
    game's paths with nothing left to draw goes, so the game's own item is back, and an arcana's own
    body off is the hero's again with the items still on sewn in. The pack as installed is kept in
    `userData/mod-parts/` and goes with the mod. Checked on a pack built from the installed game's
    Invoker files (a cape sewn into the body, a crest at the shoulder's path, Magus Accord's five
    ability files): all off, the body draws the game's own material alone again.
  - The hunt for the mod that closes Dota after Play (#1066, `game:bisect*`; `src/bisect.ts`,
    `src/bisect-service.ts`, `src/ipc-bisect.ts`): the quick-exit banner's offer switches half the
    mods that are on off, and each run's verdict from the game watch (a quick exit, or a run of a
    minute or more) narrows the pool until one mod is left, off, with the rest back on. Kept in
    settings (`bisect`), so it survives a restart; each step goes through My mods' batch switch,
    now `src/switch-many.ts`, and the menu background's fit follows. Not ported: the report's
    quiet suspects (`foreignPaks` on the quick exit), which waits for the crash reports.
  - Dress all heroes and its undo (#775, #803, #813; `cosmetics:dressAll`, `cosmetics:undressAll`;
    `src/item-builder-worth.ts`, `src/dress-all.ts`, `src/ipc-dress.ts`): each hero's most prized
    whole set (a Collector's Cache's or a treasure's rare extra first, then rarity and date, drawn
    among the few at the top), with the hero's arcana and immortals over it, golden and in matching
    pairs. What it put on carries `dressedAll`, which a pick by hand clears, so Undress takes off
    that alone; a row it made and covered at once is not kept (#813). The library is written once.
    On the installed game: 125 heroes in 0.7 s, 26 arcanas and 326 immortals.
  - A slot's effects asked apart from the slots (`cosmetics:effects`): answered from the slots'
    answer, read once per item table.
  - The catalog's patch marks (#949, `catalog:patchImpact`, `src/patch-impact.ts`): which catalog mods a
    Dota build reached after their upload, from `patch-impact.json` on the catalog-data branch,
    fetched once a session and kept in userData. On this machine's copy: 346 mods marked of 14
    builds, 133 of them for layouts or scripts.
  - Old interface files cut from mods put on after a patch (from #1046, `src/stale-interface.ts`,
    `src/stale-carry-service.ts`): a catalog mod that is on and marked for layouts loses them when
    the build changed as many as it has, its styles merged as the HUD carry-over does; one with
    nothing else goes off. At start, after the comparison is fetched, and after each install, not
    while Dota or Steam holds the game; the window hears it as a patch's repair.
  - Hero grids in every Steam account (`grid:all`, `src/hero-grid.ts`): the switch for someone
    who swaps accounts, kept in `userData/hero-grid/prefs.json`. On, the signed-in account's grids
    go into every account that has played Dota; off, the others lose the app's grids. A switch
    that could not write stays off. The numbers come from main's copy on the app's site when
    OpenDota does not answer. The accounts are now also looked for in Steam's own folder (the
    registry, or `~/.steam` and the others; `MM_STEAM_ROOT` overrides it, as in main). Before, a
    game in a second library found no account at all: grids and the `-language` launch option
    were both blind there. On this machine that finds 4 accounts for a game on a second drive,
    where before it found none.
  - Hero paint by part, zone and material, and drawings over a part (`paint:parts`, `paint:art*`,
    `src/paint-recipe.ts`, `src/paint-art.ts`, `src/hero-paint-parts.ts`, `src/hero-paint-pictures.ts`):
    the window's `body@part~zone` keys, the `grad` and `trio` looks, and the material set in the masks
    of the materials drawn from a painted texture. A model texture's copies of the same name are
    painted with it. The repaint is this app's own PNG codec now, with Electron's as a fallback for a
    PNG it does not read. On this machine's game the parts and their materials list for Juggernaut,
    Invoker and Kez; ValveResourceFormat is not downloaded here, so the part pictures were not tried
    on real textures.
  - A hero's portrait in the hero picker (`portraits:*`, `src/hero-portrait-service.ts`): no
    compiler, the user's PNG after the game picture's header and the WebM at the picker's path,
    kept by sha1 in `userData/hero-portraits`. On this machine's game every picker hero has both
    targets, the block-compressed ones included.
  - A cursor set of the user's own (`cursor:*`, `src/cursor-files.ts`, `src/cursor-maker.ts`,
    `src/cursor-maker-service.ts`): the game's cursors read from the backup the first write kept,
    never from another set's write; the drawn cursors written as Valve's BMP, ANI and cursor.res;
    one record, the other sets off. On this machine's game every cursor reads back the same,
    and all of the cosmetics' sets list.
  - Background music of the user's own (`music:*`, `src/own-music.ts`, `src/own-music-service.ts`):
    the songs kept by their sha1, every music pack's events rewritten and compiled with them. After
    a Dota update that reaches the record, or one built before its rule, it is built again once the
    repair has answered (main's "later" builds), without holding the repair. On this machine's game
    all 26 music packs take the songs as main's test asks. Main keeps the record out of the catalog
    (`own_work.rs`); Node has no own-work check yet, and the cloud channels must keep that rule.
  - The main menu's panel switches (from #1046, `menupanels:*`, `src/menu-panels.ts`,
    `src/menu-panels-service.ts`): the right column's tiles, titled in the window's language from
    the game's localization files, and the event's art and block of buttons. The pak starts from
    the copies in force and goes before the earliest mod it started from; it follows the background
    fit's pass and a Dota update. On this machine's game: the Dark Carnival's two parts and two
    tiles, "Emporium of Curiosities" and "Trove of Terror".
  - Listening to a catalog sound mod, and seeing a menu background's movie, before either goes in
    (`catalog:modSounds`, `catalog:modSound`, `catalog:modMovie`; `src/mod-sounds.ts`,
    `src/mod-sounds-service.ts`, `src/vsnd.ts`): from `crates/mm-core/src/catalog/mod_sounds.rs` and
    `formats/vsnd.rs`. The archive's VPKs go side by side into `userData/mod-sounds`, once per
    version of the archive and one mod at a time, and are read by their trees. A mod is heard by the
    sounds it brings; a mod that brings none (many announcers and mega-kills only point events at the
    game's sounds) by the sounds its events name, read out of the game's pak01. MP3 goes to the
    window as it is, PCM with a WAV header, ADPCM is said to be unplayable. A sound or movie bigger
    than one message comes over `preview3d:slice`, whose store is now shared by every channel. The
    folder counts with the download cache and goes with it. On this machine's game: Lion's taunt
    (MP3), Witch Doctor's maledict (PCM), the Meepo announcer's 287 lines and Axe's 22 mega-kill
    lines out of pak01, a 45-track music pack, and the Brewmaster background's WebM.
  - A catalog mod on the mod window's 3D stage (`preview3d:modHero`, `preview3d:modModels`,
    `preview3d:modProps`; `src/mod-look.ts`, `src/mod-props.ts`, `src/mod-look-service.ts`): from
    `models/mod_look.rs`, `models/mod_props.rs` and `owner/owner_mod_look.rs`. The archive is
    unpacked loose under the models cache, once per version, with a gameinfo.gi that searches the
    mod's folder before the game; `src/model-glb.ts` exports a model or decodes a picture the mod
    brings out of that folder (`looseGlb`, `looseSprites`). A hero or item mod is drawn by a hero
    preview of its own (`src/hero-preview.ts` takes a `pak` for it: the mod's files over pak01), in
    every stock slot of the hero (`stockSlotsOf`), with none of the user's installed looks. A mod of
    the world stands its own models, or the game's of its category when it only recolours them,
    grouped as main groups them, with the category's effects and the roots of those the mod
    brings. Pictures on the stage are cut to 1024 px. Not ported: the bodies' hitbox sets, which
    the answer may leave out. On this machine's game: Axe Immortal Rampage (5 parts, its stock
    weapon an empty model as the mod hides it), Bane Origin of the Unmaking, and a ward, a tower,
    a courier, a pedestal, the Dragon King ancient with its dragon effect, Roshan and the
    Tormentor, each in 2.4 to 11 s cold.
  - The backdrop behind a hero in the 3D preview (`preview3d:backdrop`, `preview3d:keepBackdrop`,
    `src/hero-backdrop.ts`): from `models/hero_backdrop.rs`. Every stage now carries the hero's
    gradient, painted picture, wash and opacity out of the loadout backgrounds' stylesheet; the
    picture goes to the window as the game's JPEG until the window keeps its small WebP copy. On
    this machine's game all 128 heroes have one; Tidehunter's water picture is a 10 MB JPEG.
  - A catalog Trees mod on the map's 3D view (`decor:modTrees`, `decor:modModel`,
    `src/map-mod-trees.ts`, answered by `src/mod-look-service.ts`): from `looks/map_mod_trees.rs`.
    Its models and materials go loose under the models cache once, its tree models are listed, and
    each is exported out of its folder with its pictures inside. On this machine: Wooden Trees and
    Crystals Trees, 159 tree models each, a first model of 686 KB and 31 KB.
  - The game's whole map in 3D for the Optimization window (`decor:scene`, `decor:map`,
    `src/map-world.ts` over `src/map-scene.ts` and the files it leans on): from
    `looks/map_scene.rs`, `map_overlays.rs`, `map_swaps.rs`, `map_layers.rs`, the reading half of
    `map_build.rs` and `model_glb.rs` `map_world`. The world is exported once per game build, each
    copy tinted as the world node says, the layers the map starts with off left out, the world
    node's material swaps and the shown layers' trees laid on, every material's colour picture
    shrunk to 256 px and the geometry put in meshoptimizer's codecs (the npm encoder, where main
    wrote its own). On this machine the default map takes 48 s cold and comes to 92 MB, with the
    same nodes, meshes, materials, pictures and extras as main's copy; its geometry is the same
    size to the byte, its pictures 6% bigger (the PNG encoder squeezes less than Rust's).
  - A catalog terrain on the 3D map (`decor:paint`, and catalog names for `decor:scene` and
    `decor:map`; `src/map-terrain.ts`, `src/map-base.ts`, `src/map-paint.ts`, `src/map-lights.ts`):
    from `looks/map_paint.rs`, `map_base.rs`, `map_global_light.rs`, the zone-light half of
    `map_build.rs`, `owner_studios.rs` `map_lights`, `owner_preview3d.rs` `world_of` and
    `model_glb.rs` `sprites_in`. A terrain is downloaded once and kept; a whole map is exported
    like the game's and lit by its own zones, a pak's materials are read (hidden, waters, ground
    blends, plain) and their pictures exported side by side. On this machine: LowPoly 94 hidden,
    86 plain and 11 ground materials and 2 waters, its 88 pictures in 0.6 s, its map in 27 s;
    TI6 Immortal Gardens lit by its own 10 looks, its map in 41 s; the default map's everyday
    colour [216, 208, 207] as main's test reads default_RF.
  - Another map's ground on the 3D map (`decor:ground`, `src/map-ground.ts`,
    `src/ground-facets.ts`, answered by `src/map-terrain.ts`): from `looks/map_ground.rs`,
    `ground_facets.rs` and `map_decor.rs` `grounds`/`own_grounds`. Each of the map's terrain blends
    pairs with the one another map uses in the same role, its layers' pictures out of pak01, in
    flat facets if asked; the facets' random sequence is main's 64-bit xorshift, so a picture
    gets the same facets as in main's build. On this machine seven terrains have a ground to give
    (autumn 8, carnival 10, coloseum 9, desert 10, journey 3, spring 9, winter 10 of the map's
    grounds), found in 0.4 s; the map's own 14 grounds and winter's 10 come with their pictures.
  - What `decor:state` carries beside the decor's own (`src/map-terrain.ts` `stateExtras`,
    `src/video-settings.ts`): from `owner_studios.rs` and `game/video_settings.rs`. The default
    map's zones' light (`weatherLight`), the game's terrain and weather items and the default
    weather, the player's video settings, and `grounds` empty as main sends it. On this machine
    12 terrains, the 9 weathers and Default Weather, 10 looks and 47 video settings, 1.6 s the
    first time and 2 ms after; `map` and `lineStyle` came with the map record.
  - Optimization's steps (`decor:install` groups, `decor:state` counts and samples;
    `src/map-optimize.ts`, `src/map-optimize-files.ts`, `src/map-optimize-samples.ts`,
    `src/map-walk.ts`, `src/map-fow.ts`, `src/fx-in-use.ts`, `src/highground.ts` grids,
    `src/map-decor.ts`, `src/map-decor-pak.ts`): from `looks/map_optimize.rs`, `fx_in_use.rs`,
    `map_fow.rs`, `map_decor.rs` and the grid readers of `highground.rs`. The two groups of before
    became main's 19 steps: grass and critters, stains, small debris and rocks, waterfalls and the
    river, the map's effects, rays and fires, the towers', couriers' and events' effects, the
    weather, the fog's sharp edge, the trees made lighter, and the dusk and dark grounds (the map
    record's now). The navigation grid keeps what blocks the way and Roshan's pits, the Radiant
    bushes' model is pointed at the transparent material, and a particle the game, the item table
    or another installed mod still plays is spared. On this machine's game the plan comes in 2.8 s
    and is main's to the entry: 5,346 files in the same groups with the same fills, the same
    samples.
  - The high-ground line and the ground marks a map record can carry (`src/map-line-style.ts`,
    `src/highground.ts` ramps, `src/highground-ribbon.ts`, `src/highground-vmdl.ts`,
    `src/line-material.ts`, `src/kv3-detach.ts`, `src/map-marks.ts`, `src/map-marks-extract.ts`,
    `src/map-marks-ward.ts`): from `looks/map_line_style.rs`, `highground.rs`, `highground_vmdl.rs`
    and `map_marks.rs`. The ramps traced where the ground crosses a tier and a hero can walk, the
    camps' spawn boxes, the cliffs' ward spots, the no-ward zones, the runes, a ward's vision from
    each hill, Roshan's pits and the Tormentor's area, each a ribbon in a model patched from one of
    the map's own, its colour and width by `mapLineStyle`. On this machine's game every file comes
    out as main's to the byte (101 ramps, 28 camps, 4 ward spots, 5 no-ward zones, 4 runes, 4 hills,
    2 pits, 2 Tormentors), but for 28 of the ward vision's 2,880 vertices, within 8 ulps of a float
    (0.00025 units: Rust's f32 sine against JavaScript's double one). 2.7 s, main 0.8 s.
  - The map of one's own (`decor:install` with "map" fourth, its tint and polygons; `decor:state`
    `map` and `lineStyle`; `src/map-make.ts`, `src/map-make-install.ts`, `src/map-build.ts`,
    `src/map-build-lump.ts`, `src/ground-build.ts`): from `looks/map_make.rs`, `map_build.rs`,
    `map_light.rs`, `ground_build.rs` and `owner_studios.rs` `decor_install`. The base (the default
    map, a terrain of the game, a catalog terrain downloaded and taken again when re-uploaded) built
    as maps/dota.vpk with the weather copied in from the default map's zone for it, the dusk or dark
    light, the trees at one size or on their side's models, the bushes hidden when Optimization takes
    the grass, and the lines and marks; a pak beside it for the darker or tinted ground, the ground in
    polygons (compiled by Valve's resource compiler) and a catalog pak of materials. One record in
    My mods, dated by its base, in off when the base is older than the game's map; the Optimization
    record of before split in two; after a Dota update the map is built first, then Optimization on
    it. On this machine's game the built maps are main's to the byte, the whole VPK: the default map
    with snow, the dark look, both tree options and the bushes hidden (31.5 MB, 1.9 s), and winter
    with rain and dusk (0.7 s); with every line and mark, all but the ward vision's model above.
  - The catalog's account service, likes and follows (`social:state`, `social:mark`; `src/cloud-social.ts`,
    `src/ipc-social.ts`, `src/discord-loopback.ts`, `src/net-direct.ts`): from `catalog/social.rs` and
    `owner_social.rs`. The signed config's `cloud.api` (a bare https origin; `MM_CLOUD_API` overrides
    it for a test, https or this machine only) turns it on: sign-in then goes through the service,
    which hands back a session token of its own, kept in `userData/cloud-session` and dropped on a
    401; signing out ends it on the service too. The account it fills in carries the author names,
    the profile handle, the frame and the label. Everyone's numbers are asked at most once a minute.
    The loopback page takes the service's `d2pfx_token` (or its `d2pfx_err`) from the query or the
    fragment. The cloud channels' argument checks are all in `src/channel-cloud-args.ts`, each in
    force once its channel is ported. The `node-electron` branch's `config/app.json` names no
    service yet, so until it does (or the build reads main's file) sign-in stays the plain one.
  - The profile page's numbers and an author's submissions (`profile:stats`, `profile:submissions`;
    `src/usage-stats.ts`, `src/catalog-submissions.ts`, `src/ipc-profile.ts`): from
    `app/usage_stats.rs`, `catalog/submissions.rs` and `owner_profile.rs`. Counted where main counts
    them: a catalog install, a mod switched on, a preset applied, Play with every mod that is on,
    and the hours with Dota open and a mod on (the play clock rides the game watch's every look,
    a minute written at a time, a gap of minutes taken as sleep). One file, `usage-stats.json`,
    kept on this machine. The submissions are GitHub's search of the catalog's data repository,
    kept ten minutes per author; on the live repository, Harlord's 37 come back, all accepted.
  - The account beyond likes (`authors:*`, `people:*`, `badges:*`, `profile:syncStats`,
    `profile:readStats`; `src/cloud-account.ts`, `src/ipc-account.ts`): from `owner_account.rs`.
    Author names claimed and decided, the profile page (a person by handle or by author name, the
    picture as a data URI only from the service's own path), the badge events and their grants,
    levels and revokes, the pumpkin's badge (asked once a run, not again after a proof is used or
    rejected) and an event's own. The profile's hours and installs go to the report worker
    (`MM_PROFILE_STATS_URL` for a test) under the key the service hands out, at most every half
    hour, from a random id kept in `userData/profile-device`, and come down once when hidden. A
    refusal answers `{ error, code }` with the service's code.
  - Community presets (`community:*`; `src/community-presets.ts`, `src/ipc-community.ts`): from
    `presets/community_presets.rs` and `owner_community.rs`. The public list straight from the
    service, each preset read out of its link's code (a broken one dropped) and kept in
    `userData/community-presets.json` for offline; the signed-in person's presets and votes beside
    it. Publishing sends the preset's share link (now `presets.presetShareLink`, which
    `presets:shareLink` uses too) and marks the preset `source.published`; taking a preset adds it
    as a received one marked `source.community` and resolves it against the signed catalog, or puts
    on the one taken before. The preset flows are built by `presetFlowsFor` for both channel modules.
    The service's refusal codes are said in words.
  - Anonymous usage statistics (`telemetry:preview`, `telemetry:newId`; `src/telemetry.ts`,
    `src/ipc-telemetry.ts`): from `app/telemetry.rs` and `owner_telemetry.rs`. Once a day, from a
    build CI made (it carries the download counter's token) or one pointed at `MM_TELEMETRY_URL`,
    never a jailed run: the version, system, language, build kind, whether signed in, how many mods
    and own mods, the catalog keys that are on, the heroes with builder picks, and how often each
    channel was called (the window guard counts by name, never arguments), window errors by where
    they were raised and Dota's quick exits. A random install id lives a year; Settings can start a
    new one, and switching off drops the counts and asks the service to delete the install's raw
    pings. The `telemetry` setting now defaults to on, as main's does, and the signed config can
    switch `telemetry` (and `report`) off. Main's count of an update installing itself without the
    window has no place here: the Node build has no such install.
  - Report a problem and the app's own crashes (`diag:send`, `diag:sent`, `diag:forget`,
    `crash:unseen`, `crash:seen`, `crash:send`; `src/report-send.ts`, `src/crash-log.ts`,
    `src/ipc-report.ts`): from `owner_report.rs` and `app/crash_log.rs`. The support report the
    save button writes (now gathered in `src/diagnostics-gather.ts` for both buttons) goes to the
    report service with the user's words first and up to three pasted PNG or JPEG pictures, the
    Discord name only when ticked; the number and secret it answers are kept in
    `userData/reports-sent.json`, the newest five asked what became of them, and one can be taken
    back. An exception nothing caught in the main process is written to `userData/crashes.json`
    with the home folder taken out; the next start counts it in the statistics (`crash:app`) and
    the window offers its short report: the crashes, the ping's facts without the install number,
    and the last 50 log lines with every path and the user's own mods' names taken out, signed by
    the first `at` line. Main's native stack frames and webview retry chains are Rust and Windows
    things with nothing here to match.
  - The author's drafts in main's shape (`creator:accept`; `src/creator.ts`,
    `src/creator-premod.ts`, `src/creator-preview.ts`): from `tools/creator.rs` and
    `creator_preview.rs`. A draft keeps main's fields (subcategory, the author mode and link, a
    second credit, a video, the catalog's tag switches, two circle colours per style), reads an
    older draft into them and keeps fields it does not know; the catalog's rules add a picked hero
    and a title after the hero's name; each style's zip holds `pakNN_dir.vpk`, named from the mod;
    mod.json credits the author and the second credit as names or links. The 854x480 WebP preview
    is made here, as main makes it, by Chromium in a hidden sandboxed window, because main's form
    no longer sends one. The upload terms are recorded per install in `creator/consent.json`.
  - Publishing from My mods (`creator:fromRecord`; `src/own-work.ts`): from `tools/own_work.rs`.
    Each row of the listing says `publish`: ok, or what the mod lacks before it is the user's own
    work for the catalog; a catalog mod, a cursor set or a file from a shared preset has none. The
    channel starts a draft around the mod's single VPK. For packs to be judged the way main judges
    them, a pack member now keeps `generated` and `shared`, and a mod taken out of a pack gets them
    back; files installed from a shared preset are marked `shared`.
  - Sending a mod to the catalog (`creator:upload`, `creator:history`; `src/creator-upload.ts`,
    `tools/uploader-token.mjs`): from `tools/creator_upload.rs`. The draft goes to the catalog's
    upload worker as the form its site posts, one `pakNN_dir.vpk` per style's zip, with the bearer
    token a release build carries: `tools/uploader-token.mjs` writes it encrypted to
    `src/uploader-token.bin` from the same `UPLOADER_APP_TOKEN` secret, key and format as main
    (release.yml runs it before both builds; main's fixture reads back here). The history joins the
    token's own record with the pull requests that credit the account's confirmed author names,
    and a turned-down one without a reason gets the moderator's last comment, kept in
    `creator-notes.json`.
  - The seasonal event (`event:giftRedeem`, `event:road`, `event:download`, `event:state`,
    `event:act`, `event:rewardsManifest`, `event:rewardInstall`; `src/event-api.ts`,
    `src/event-rewards.ts`, `src/ipc-event.ts`): from `owner_event.rs` and `catalog/event_*.rs`.
    The event Worker's calls go as the app (the account service's session, the download counter's
    token, `X-D2PFX-Client: app`); a gift key is read through layout and look-alikes as the pumpkin
    key is. The rewards' manifest comes from the project's CDN at most every ten minutes, kept in
    `event-rewards.json`, and only entries under its /events/ path are taken; a reward's archive
    is fetched to the manifest's own sha256 and size, installed through the catalog install (now
    `src/catalog-install.ts`, shared with `mods:install`) and marked `source: event:<id>`.
  - The catalog's change check (`catalog:changed`; `Catalog.changedUpstream` in `src/catalog.ts`):
    from `Catalog::changed_upstream`. Each refresh keeps GitHub's ETag for `mods.json` in
    `mods.etag`, and the window's ten-minute poll asks GitHub itself, never a mirror, with
    `If-None-Match`; only a changed ETag makes it load again, which still checks the signature.
  - The 3D preview's stage as main's `hero_stage` (`src/hero-showcase.ts`, `src/hero-preview.ts`):
    the loadout page's portraits file before the showcase one, looked up by main's keys (the body,
    a persona's own entry, the hero), its blocks inside read as `cameras/econ_set_preview/...`;
    the loadout's light and camera as `stage.lighting` (#840, #842); the ambient direction read as
    the vector the game reads (#845); a hero without a LoadoutScale at its ModelScale, and an
    item's `hero_scale` over the hero's (#1022's preview half); a hero's debut film is its loadout
    clip only when it has no other (Kez walked off the stage). Not ported: the arcana level an
    item sets, which main's plan uses to pick an arcana's body groups.
  - The item builder's hero drawn by the game's own shaders (`render3d:status`, `install`, `prepare`,
    `open`, `pose`, `frame`, `report`, `close`; `src/render3d-*.ts`, `src/ipc-render3d.ts`,
    `src/page/render3d-gl.js`): from `crates/mm-render` and `src-tauri/src/render3d.rs`. Main
    draws through Vulkan; Electron has no Vulkan, so the main process builds main's scene (the
    `.vcs` shaders unpacked with Node's zstd and the dictionary in `materialsystem2`, the hero's
    models, clips, faces, cloth, materials and pictures, byte for byte main's on this machine's
    game) and writes each SPIR-V shader again as GLSL ES 3.00 (`src/render3d-glsl.ts`, its own
    translator: no outside shader tool). `tools/gen-preload.mjs` puts the WebGL half into
    `preload.js`, which answers the window's `render3d:*` itself: it uploads the scene, asks the
    main process for each frame's bones and camera (`render3d:pose`, the one channel the window
    does not call) and hands back pixels as main does. It is the item builder's preview unless the
    player turns it off with the "Vulkan" button (`renderer/catalog/preview3d/HeroPreview.tsx`).
    What it needs, and what happens without it:
    - **Dota's Vulkan shaders** (`dota/shaders_vulkan_dir.vpk`) and `materialsystem2`.
      `render3d:status` names what is missing; the window keeps the older WebGL preview, and the
      Vulkan button warns and explains (`VulkanHelp.tsx`, open by itself the first time). Its button
      runs `render3d:install`: `steam://install/476580` on Windows, where the shaders are Dota's
      free Vulkan add-on (DLC 476580), and `steam://validate/570` elsewhere, where they come with
      the game. The window asks again when it gets the focus back.
    - **WebGL 2.** Without it (`--disable-gpu`, a broken driver) `render3d:status` says `webgl`.
    - **S3TC, RGTC and BPTC are not needed.** The preload sends the compressed formats its WebGL
      lacks with `render3d:open`, and the host decodes those pictures on the CPU
      (`src/render3d-decode.ts`, `src/render3d-bptc.ts`) to RGBA8, RG8, R8 or RGBA16F, leaving out
      mips over 1024 pixels. BC6H and BC7 decode to the bit as an RTX 3060 and SwiftShader do; BC1
      to BC5 within one step of SwiftShader (`test/render3d-decode.test.ts`). Every hero picture
      today is BC1 or BC3, about 15 ms a 1024x1024 picture; Axe's all take 39 ms.
    - **A shader that will not translate or compile** leaves out only its own draws: the host names
      the pair in the log (`glScene`), and the window names a program its GPU would not compile
      (`render3d:report`). A hero that fails whole puts the older preview back for that hero.
    `npm run render3d-audit` opens every hero (`--items`: every item the builder offers, tried
    on), lists the draws left out and the shaders that fail, compiles every program with the sim's
    renderers (`--compile`), and times frames (`--bench`, `--plain` for the decoded pictures). On
    2026-12-15, on this machine's game: 10 842 looks, 190 programs, none failing translation or
    linking on ANGLE over OpenGL and Vulkan (RTX 3060) or SwiftShader; one draw left out, Pudge's
    Feast of Abscession naming `materials/debug/debugempty.vtex`, which the game does not have.
    The translator now refuses a stage with no entry point or of the other stage, which it used to
    write as an empty shader (`readStage`). The sim's `vulkan` scenario opens Axe in the item
    builder and times the window's own frames: on the 1366x768 laptop screen with SwiftShader, the
    weakest renderer the sim profiles have that still gives WebGL 2, the stage is 418x464 and a
    frame takes 46 ms (p95 50 ms, 21 fps); the same scene takes 2 ms a frame on the RTX 3060.
    Differences from main: a draw whose shader will not translate is left out and named in the
    log, where main fails the whole hero; the cloth runs in 64-bit floats, main's in 32; a depth
    picture a shader reads plainly is sampled at the nearest texel, as WebGL cannot filter one. On
    this machine (ANGLE on an RTX 3060) Axe at 1920x1020 matches main's Vulkan picture with 0.15%
    of its pixels more than 8 apart, most on edges, and a frame takes 15 ms after the first.
- **KV3 packed with zstd before version 5** (`src/kv3.ts`), as about thirty heroes' animations
  are: read, and written back through `src/kv3-write.ts`. From `crates/mm-core/src/formats/kv3_zstd.rs`.

## Known gaps

Every channel the window calls is answered. Beyond that:

- **Arguments the backend takes and does not use yet:** `cosmetics:icons` (`quick`), `decor:install` (`tint`,
  `facets`, `kind`). `creator:export` is called without the pictures it used to be handed.
- **Settings the window keeps that nothing acts on yet:** the map's line style, the profile's privacy, links and pins, `modPreview3d`. (`crashAutoSend` is read by the window itself, `renderer/ui/crash.ts`, and the profile's choices go to the account service from the window.)
- **Accessibility:** `main`'s window no longer has `renderer/ui/a11y.ts`. See the note in
  `docs/accessibility.md`.
