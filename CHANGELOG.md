# Changelog

What changed in each release. The app updates itself, so you get all of this without reinstalling.

## 6.14.0

### Highlights

- **The app no longer closes inside NVIDIA's driver.** Nearly half of the crash reports were one fault in that driver. The app now keeps the
  driver off the thread it fell on.
- **Most looks from the game work without the item table.** Creeps, siege, Roshan, the Tormentor, map effects, music, versus and loading
  screens, and your look on everyone now go in as plain files. HUD skins, emblems and a few others still need the table.
- **Change mods while Dota is open.** Press a switch, a delete or a pick, and the app keeps it until you close the game. The status bar says
  how many changes wait.
- **Mods that take turns.** Tick a few in My mods and press "Take turns": each time Dota closes, another one goes on.
- **Find an item by what it does.** A hero's items can be filtered by effects and sounds, and one button dresses every hero in a random set.

### New

- **A Wallpaper Engine wallpaper in the main menu.** Paste its link in the Workshop. You need to own the program and be subscribed to the
  wallpaper.
- **Louder sounds.** A sound of your own can be up to three times louder than its file.
- **My mods sorted** by name, date or category.
- **Auto Shuffle switch.** Turn it off, and your looks stay put when Dota closes.
- **Keys.** Arrows go through heroes and their parts, and Settings let you choose the keys.
- **Mods from the command line.** Search the catalog, install, switch and remove.
- **An empty slot in place of an item you wear in Dota.**
- **A game terrain without the item table.** Pick one, and the app offers to install it as a map. A map built on such a terrain now has the
  grid heroes walk by.

### Fixed

- **Dota no longer stops with "Failed to initialize event schema"** when the app changed the item table while the game was loading it.
- **"Error reading from loaded packed store".** The app refuses a mod packed without its data, and it names the mod when Dota stops.
- **The search for a mod that closes Dota** no longer clears the guilty half when the game falls in its second minute, and it names the mod
  inside a pack.
- **Overlays such as RivaTuner** no longer close the app during a 3D preview.
- **A graphics driver that restarts** no longer leaves you without the app: it opens again by itself.
- **Items without the item table.** Tinker's laser, Ember Spirit's second chain, Invoker's pauldrons, both of Legion Commander's arcana
  swords, Crystal Maiden's arcana aura and the Oracle Automaton are where they should be. Oracle's cape, Tidehunter's ship and rope and
  Alchemist's sack of gifts no longer fold or tear.
- **Personas** lose the plain hero's flies, water and glow, and no longer bring a pedestal into the match.
- **Colours.** Gems take the exact colour you pick, items that paint the hero's body do so, and Monkey King's arcana wears the style you
  picked.
- **Effects that cover an item** now show in Dota on items that move by themselves.
- **An item's effect plays once.** The smoke of Chaos Knight's hounds and the orb of Underlord's helmets no longer show a second time at the
  hero's feet.
- **Earthshaker's Planetfall** says any of its Echo Slam lines, not one and the same.
- **An emblem from Items** shows on your own hero too.
- **Dota2SkinChanger's folder** no longer stays in the game's files when you switch mods off.

## 6.13.1

### Highlights

- **Earthshaker stays above ground.** With Judgement of the Fallen on, Enchant Totem sank him into the ground in online matches. He swings
  the totem as he should.
- **Skywrath Mage flaps his arcana's wings.** Standing still in an online match, he hung there with his wings frozen.
- **Weather without the item table.** Pick one on the Items page and the app offers a choice: build a map of your own with it, or turn the
  item table on.

### Fixed

- **Planetfall speaks when Echo Slam hits one hero.** Dota has no line for that, so the arcana now says one of its big slam lines.
- **Night Stalker keeps his head and arms at night.** Without the item table they went missing after dark, and with it a reconnect turned
  him into ERROR.

## 6.13.0

### Highlights

- **Your own font in Dota.** The Workshop has a new window, "Fonts": take one from the catalog or a file of yours, for the text, the bold
  text and the titles. A catalog font now goes over every weight, so install the one you had again to get that.
- **Your own words on abilities.** Change the name, description, notes and lore of any hero's abilities in the Workshop. After a patch the
  app keeps your lines and takes the new text for the rest.
- **Icons of items.** In the Workshop, give any of the game's items your picture or the icon of another item.
- **Couriers and wards without the item table.** The ones you pick now go into the game as plain files, with their effects. Four of 304 do
  not go in whole, and the app names what stayed behind.
- **Demons and dragons move as they should.** Terrorblade's demon forms, Dragon Knight's dragons and most of Gyrocopter's missiles showed
  the wrong animations in online matches: a demon stood in the pose of an attack.

### New

- **An arcana's portrait and icons without its model.** For a hero who wears a model of a mod: a switch under the item in the hero's window.

### Fixed

- **ERROR in place of a head after a reconnect.** Pieces like the head of Earthshaker's Planetfall are now a part of the hero's body with
  the item table on too.
- **Old looks and animations that would not go away.** A build made while Dota was open could stay in the folder without a trace in the
  app, and Dota read it first. The app switches such leftovers off.
- **Items that waited for a restart.** If Dota held the files, the app now builds your items as soon as you close the game.
- **The "Mods" switch takes fonts out too** and brings them back.

## 6.12.1

### Fixed

- **Dota that did not start with a mod in the shared pack.** Mods like Grey Play Button brought an old menu page with them. The app now takes
  such pages out of packs too, as it does with mods on their own.
- **A crash as the app opens** while Windows wakes from sleep.
- **A cursor mod that does not show.** If you wear a bought cursor pack in Dota, the app names it after the install: Dota keeps that pack
  in a folder of its own, and it may hide the mod.
- **Effects of a few items** that already stood in the right place no longer move or fade: Grimstroke's horns glow in full again.
- **Less waiting with a match running.** The app looked through the mods folder each second and could hold up its own window on a busy disk.

## 6.12.0

### Highlights

- **Items keep their effects in a match with the item table off.** Flames, sparks and glows of many weapons and sets vanished or played
  away from the hero, and the plain item's glow shone through the new one. Now they are where they belong: on Wraith King's
  Winterblight, Warlock's staff, Kunkka's swords and hundreds more. The app rebuilds your items after the update.
- **Arcana effects are back on the weapon.** Razor's sword and shield glow again, and so do the weapons of Skywrath Mage, Legion
  Commander and Spectre. Razor still strikes from afar at any distance: only a real arcana knows how close the enemy is.
- **Tiny and Night Stalker keep their sets.** Tiny lost his with each growth and slid around frozen, and Night Stalker went back to his
  plain wings every night.
- **One hero no longer wears two looks at once.** An old build of many heroes could dress him under the new one. The hero's window now
  names such builds, and "Take off this hero" removes him from them.
- **Rubick's arcana changes Rubick alone.** It repainted the spells of 35 other heroes and swapped the Spirit Bear, Warlock's Golem and
  Lycan's wolves for Rubick's. Spells he steals now look plain on him too.

### New

- **Styles of HUDs, couriers and wards.** Pick any style of the item, as you do with heroes' items.
- **3D on a press after driver crashes.** If your video card driver crashes the app in 3D twice, the app offers to open 3D only when you ask.

### Fixed

- **A clip of an unusual width** could damage the app's memory while it played and close the app a moment later.
- **A kinetic gem** on any item no longer turns the hero's arcana back into his plain body.
- **Juggernaut's arcana mask** keeps its fire and smoke on him with the item table off. They stayed where he appeared.
- **Mounts** keep their glow and fire with the item table off: Mirana's, Luna's, Batrider's, Chen's, Chaos Knight's and Abaddon's.
- **Pangolier's parrot** flies beside him with the item table off.
- **Monkey King's arcana** colours his plain armour and staff in the second style too.
- **Zeus's arcana** keeps its cloud after he is banished.
- **Effects made for two items together**, such as an arcana's Omnislash with Serrakura, show with the item table off.
- **Ember Spirit's Sindur Sensei** has its beard back. The left nunchaku still hangs in the air for now.
- **A damaged mod file** that keeps Dota from starting is named at once, without switching your mods off one by one.
- **Failed downloads** show the real reason instead of "HTTP 404".
- **"Replace item"** shows the new item on the hero.
- **"My look over what I wear in Dota"** no longer writes over a mod's own model.
- **Linux** without fixed-width fonts starts the app.

## 6.11.3

### Highlights

- **Arcanas move right in online matches.** On Valve's servers Razor in Voidstorm Asylum slid around in a frozen attack pose. Now he
  runs, stands and hits as he should, and the other arcanas and personas got the same fix. If you recoloured an arcana, build
  it again.
- **An arcana's pedestal is in sight.** Dota's plain floor covered it on the hero's page: Spectre's whole, others' by half. The
  floor now goes from under the heroes with a pedestal of their own and stays under the rest, so the switch that hid it for
  everybody is gone.

### Fixed

- **The second style of an arcana** stands on a pedestal of its own colour. Pudge in green used to stand on the red one.
- **Monkey King's arcana** colours his body in the style you picked. His armour stays gold for now.
- **The highlight in the list on the left** stays on its row at an interface scale such as 85%.

## 6.11.2

### Highlights

- **Weaver's Golden and Crimson Cyrridae no longer close Dota.** The game crashed when you changed your hero or left a match with one
  of them on.
- **Empty mod files no longer keep Dota from starting.** A failing disk could leave a mod file with nothing in it, and the game
  stopped with "VPK directory corrupt". The app now deletes such files before it starts Dota.

### Fixed

- **Faceless Void's arcana** has one head. With the item table off, his plain head stuck out through it.
- **Rare slots** in My mods and presets have proper names instead of technical words.
- **Hero movies of mods you took off** no longer stay on your disk.

## 6.11.1

### Highlights

- **Dota starts with chat wheel phrase mods again.** "Profile Graffiti & Phrases" and "Any Hero Dotaplus Phrases" together stopped
  the game at the start, because the first one knows nothing of the new hero Bex. The app now adds the missing phrases itself.
- **Marci's Brightfist Back no longer closes Dota.** The game crashed when you changed your hero or left a match with it on.
- **An item you pick shows up in the game.** If the line with the heroes' items was off in My mods, new picks went into it
  unseen. Now a pick switches it on.

### New

- **Your own sound can be an MP3.** The sounds window of the Workshop also takes FLAC, OGG and M4A.

### Fixed

- **The event feed in the HUD editor** goes the way you move it. It used to go down in the match when you moved it up.

## 6.11.0

### Highlights

- **See a hero's abilities in 3D.** Open a hero in Items or a mod in the catalog and pick an ability by its name from the list over
  the hero. He casts it with all its effects, in the items and the colours you gave him.
- **The camera goes where you want.** Press the camera button over the hero, then tilt it with the mouse and zoom in with the
  wheel, up to the face. The same button puts it back.
- **Timbersaw's Controlled Burn no longer closes Dota.** The game used to crash now and then as you left a match with it on.
- **Io wears his items in Dota.** With the Benevolent Companion on he stayed a ball of light. Now you see the cube.

### New

- **Pets can leave the 3D preview.** The switch is in Settings, beside the 3D preview.
- **An update can be required.** If an old version starts to break the game, the app will ask you to update before it installs
  anything else. You can still switch your mods off and remove them.
- **Support for the developer.** The window that asks for support has a new part with donations. They go to TheFleece and unlock
  nothing.

### Fixed

- **Axe with Blood Chaser** stops running when he stands. Other heroes whose items change only part of their animations
  could freeze the same way.
- **Razor in his arcana** swings as he attacks.
- **A pedestal under an arcana** stands in Dota as you picked it.
- **Wings and scythes on Terrorblade** take the arcana's colour even when you put them on after it.
- **An arcana from the app** leaves the hero's picture in the pick grid alone, as Dota does. A persona still changes it.
- **Heroes whose cast sank into the floor** in the 3D preview, such as Razor and Leshrac, stay in the picture.

## 6.10.0

### Highlights

- **The hero grid works as in Dota.** Start typing a name and the hero lights up, nicknames such as "SF" included. Point at a hero and
  his portrait plays. With a persona or a portrait mod on, you see that one.
- **Look inside a preset before you install it.** Click a mod in your own preset or someone else's and it opens in the big window.
  Items from the builder open on the hero in 3D.
- **The app rests in the background.** While you are in the game or another program, the 3D preview, movies and animations stand still.
  You can turn this off in Settings, under General.
- **Leaving a match with Monkey King no longer crashes Dota.** The game used to close as you left.

### New

- **Catalog terrains and trees** show on the 3D map.
- **Heroes with a mod on** have a green frame in the catalog, as in Items.
- **Ctrl+Backspace** deletes a whole word in text fields.

### Fixed

- **The 3D preview** flickers less, animations repeat, and pets stand level with the hero.
- **An item you remove in My mods** comes off in Items at once. The hero used to keep it there.
- **The extra "Hero items" row** is gone from My mods: it was a file the app keeps for itself.
- **If Dota lost its `gameinfo.gi`** and the app cannot bring it back, it sends you to Steam's file check.

## 6.9.0

### Highlights

- **Arcana gem colours reach everything.** The fire in the Techies cart takes the gem you chose. So do blades and armour from other
  sets on Terrorblade with his arcana. They kept Valve's colour before.
- **Match mode takes up to 15 heroes.** It used to stop at five.
- **Add an effect to an item you own.** Open its slot and go to Effects: Frostbloom and the rest go on the item you wear in Dota.

### New

- **The app tells you when Dota did not start.** If the game is not there two minutes after Play, you see what to do next.

### Fixed

- **Signing in with Discord** no longer gets lost if you close the browser tab early. The tab says "Done" once the app has signed you in.
- **Match mode's panel** scrolls in a small window.
- **Names with an underscore**, such as `dota_english`, keep it in What's new.

## 6.8.0

### Highlights

- **See your hero as he stands in Dota.** Items and the 3D preview open with what your account has equipped. Pick anything over an
  item you own, even over an arcana, and you see your pick in the game. Before, the owned item always won. Other players still see yours.
- **The preview wears your installed mods.** Catalog sets, your own mods and recolours are on the hero, and what you try on goes over them.
- **The 3D camera is the one from Dota's hero page.** Drag to turn the hero, double-click to face him forward.
- **Keep mods in a folder of your own.** In Settings, Game, press "Own folder" and type any name, even `dota_english`. It needs the item table.

### New

- **Press the wheel to scroll.** The page follows the pointer, as in a browser.

### Fixed

- **Effects added to an item**, such as Frostbloom, show in the game with the item table on.
- **Weather** you picked plays while Optimization is on. Optimization used to turn it off.
- **The glow around bright parts** in the 3D preview is as strong as in Dota.
- **Creatures from items** have the right size in the 3D preview: Broodmother's spiderling, Beastmaster's boar and hawk.
- **The tentacles from Bex's cauldron** hang over the rim. They used to stick out through the bottom.
- **Enchantress's butterflies and the glow on Sven's Endless Fury shoulder** look as in Dota in the 3D preview.
- **Dota's `gameinfo.gi`** comes back when it goes missing. Without that file Dota closes with an error at start.
- **The mouse wheel** no longer throws a page to its end when Windows is set to scroll one screen at a time.

## 6.7.0

### Highlights

- **Techies' arcana moves as it should on Valve's servers.** In online matches the cart kept the plain Techies' animations, while a
  local match looked right. Dota now plays the arcana's own ones there.
- **Pets stand beside their hero in the 3D preview.** Crystal Maiden's arcana brings her wolf, and you can look at him alone.
- **Animations in the 3D preview pass into each other.** A hero goes from an attack back to his stance without a jump, as in Dota.

### New

- **Bex and Largo stand before their own backgrounds.** The preview shows the pictures Valve painted for the two of them.

### Fixed

- **Heroes in an arcana** stand in the 3D preview as large and as high as on Dota's hero page. Zeus, Windranger and Crystal Maiden were off.
- **Bex's cauldron** hangs from its handle. The preview had it upside down.

## 6.6.0

### Highlights

- **Arcanas and items look the same in a match as in the menu.** With the item table off, a match sews a hero and the items
  into one model, and some of them changed: Spectre's blue arcana had red hair, and Monkey King wore four styles on top of
  each other. Each item keeps its own look now.
- **The beam and the glows in the 3D preview no longer flicker.** The light from above and the effects burn steady, as in Dota.
- **Look at forms and summons one at a time.** Pick a form or a creature and the preview shows it alone, large and centred.

### New

- **A closer match with Dota in 3D.** Glowing materials bloom, pedestals move, and highlights and fine relief are right on a hundred heroes.
- **Recoloured effects work with the item table on.** Some of them used to keep the old colour there.

### Fixed

- **Terrorblade's wings and blades** take the colour of his arcana. The preview showed them in it, and in Dota they stayed blue.
- **The fire at Night Stalker's feet** and other item effects sit on the points the item gives them.
- **The pink dots on Drow Ranger** and other effects of animations appear where Valve put them.
- **A crash at start** with a menu background among the mods.
- **A crash after closing the 3D preview** and one in a text field.

## 6.5.0

### Highlights

- **The 3D preview looks like Dota's hero page.** Light, shadows, backdrop, pedestals, poses and the way a hero turns under
  the mouse now follow the game. We checked it against photos of 129 heroes taken in Dota.
- **Effects in the preview play by the game's rules.** Glow, smoke, trails, rays and the light an effect throws on the hero
  are drawn as in Dota, and so are the effects many mods bring along.
- **Heroes come in as they do in Dota.** Kez drops onto the stand and Void Spirit steps out of his portal. Beastmaster's
  boar, Warlock's golem and the other summons stand beside their heroes.
- **Items keep all their parts and effects.** With the item table off, some picks reached the game without their effects,
  their pedestal or half of the hero. They are complete now, and your picks are rebuilt after the update.

### Fixed

- **Effects in the wrong colour** with the item table off: Sven's Vigil Triumph glowed white, Troll Warlord's axes lost
  their blue and Ursa's feather turned yellow. They have the item's own colours.
- **Flames of a transformation on the hero himself.** Effects made for Lycan's wolf, Undying's golem and Dragon Knight's
  dragon stay on that form.
- **Items in the colour of another style** with the item table off, among them King of Vipers and Razor's arcana whip.
- **Tiny's looks** change his body at each of his sizes.
- **Pedestals of Drow Ranger, Pudge and Rubick** in their arcanas, and of Crystal Maiden in hers, show up in the game.
- **Cards in "Ability icons"** are no longer flattened for heroes with many abilities.
- **Updates from our own server**, for those who cannot reach GitHub, arrive minutes after a release. They used to take up to four hours.

## 6.4.0

### Highlights

- **Try a whole set on first.** Click a set and the hero wears it in 3D. Swap any piece, pick the set's style, then
  put it all on with one button. The game's files are written once. A random look works the same way.
- **Looks go on faster.** With a pedestal of your own chosen, a change took about 6 seconds on our test PC and now takes 1.
  The default cosmetics for everyone are kept between changes too.
- **Less memory and processor time.** Minimised, in the tray or behind Dota, the app rests: on the Items
  tab it gave back about 500 MB when minimised. It also starts with a third of the processor work it needed before.
- **Mods from a link and from any archive.** "From link" in My mods installs a mod from a direct https link. .7z and .rar
  archives go in like .zip, and so do archives with loose game files inside. On Windows 10 that takes 7-Zip installed.

### New

- **Four more kinds of looks in Items**: Roshan, Ancients, Map effects and Emblems. Thanks to dluffy121.
- **Cards with only a video** show a still frame from it.
- **The cursor editor** takes a picture dropped onto it.

### Fixed

- **Arcana pieces that were not drawn** with the item table off are back on nine heroes: Planetfall's bracers and totem,
  Drow's arcana weapon, Razor's armour, pieces for Faceless Void, Windranger, Pudge, Spectre, Juggernaut and
  Vengeful Spirit.
- **A look the game does not show yet** is no longer marked as worn. With the item table off, Items says so and offers to
  turn it on.
- **Match mode** shows your hero as soon as Dota reports your pick, while the others are still picking. It
  often waited for Strategy Time. Thanks to dluffy121.
- **Mod authors' pages and pictures** come from the CDN and open when the server is over its daily limit.

## 6.3.1

### Highlights

- **Like counts and community presets load again.** Since 21 December the free servers ran out of their daily
  limits. The app now reads like counts, presets, mod authors and download numbers from a file on our CDN, which has
  no such limit. Signing in, pressing a like and your own profile still need the server itself.
- **Mod downloads change servers on the way.** If one breaks off or slows to a crawl, the next one carries on from
  the same place.

### New

- **A way round a blocked address.** Some providers block the address our servers live at. The app then goes
  through our own domain. Signing in with Discord still needs the first address.

### Fixed

- **"HTTP 416" on a mod** no longer comes back on every try. The app takes the file it had already downloaded.
- **Item rarity** is shown in the app's language.

## 6.3.0

### Highlights

- **The Workshop shows what it does.** Each tool has a picture of its result: maps, medals, icons and cursors in
  place of lines of text. All of it fits one screen with no scrolling, and a card moves when you point at it.
- **Home fits one screen.** The version stands large at the top, and a click on it opens the list of changes. The
  GitHub, Discord and website buttons have colours of their own.

### New

- **"What you see in a match" is one card.** Hero looks, wards and couriers, Dota Plus and emoticons share a window.
- **The hero builder and repainting live in Items.** They left the Workshop, and the catalog search still finds them.

### Fixed

- **The plus and the heart** on a mod's card no longer shake when you press them. They fade into the new colour.
- **The hero grid** comes in evenly. Strength used to appear in order while the other heroes jumped in at once.
- **Profile awards.** The light on the steel shield stays inside its edges, and Practitioner lost its odd outline.
- **The profile picture** is round, like its frame.
- **The help menu** looks like the notifications.

## 6.2.1

### Fixed

- **Sign in with Discord** opens the browser again. On Windows the button opened the Documents folder.

## 6.2.0

### Highlights

- **The window moves again.** Buttons, cards, menus and windows answer the mouse and fade in, as they did in
  4.x. The app takes under a fifth of one core while it does nothing.
- **Winter games have been drawn anew.** A night sky, presents, imps and garlands in place of plain boxes.
- **Windows look alike.** "What's new", match mode, deleting, settings of the map and the rest share one look and
  say less. "What's new" shows the main things first.
- **Messages keep out of the way.** They come up in the bar at the bottom, and the bell keeps a log of them.
  Errors get a small window of their own.
- **Deleting says what you lose.** The window tells which mods you can install again and which you cannot.

### New

- **A clear button for an empty search.** When the catalog, Items or My mods find nothing, one press clears the
  search and the filters.
- **Home says more.** How many mods are on, and whether match mode is.
- **3D back on from the preview.** If you switched 3D off, the preview says so and has a button for it.
- **The item table on the spot.** A Workshop tool that needs it turns it on there, with no trip to Settings.
- **Panels you can resize.** Drag the edge of the left menu, the top bar or the bottom one. A double click puts it back.
- **The install list explains itself.** Press it while it is empty, and it says how to add mods.

### Fixed

- **Presets with cosmetics** no longer say "1 not installed". They took the app's own file for a mod.
  Presets you saved before are fine now too.
- **The heart on a mod** answers at once.
- **A fast scroll** stays in the list you were scrolling.
- **Open menus** close when the page under them moves.
- **The question about the item table** opened under the Workshop window.
- **Back to the Workshop.** After you close a hero opened from a Workshop tile, you return to the Workshop.
- **Theme lights.** RGB, Neon, Plasma, Abyss, Toxic, Sunset and Winter have them back.
- **The check mark on a landscape** was white on white in some themes.
- **A narrow window** keeps the Play button and all the tabs within reach.
- **The 3D map** says that it does not draw landscapes and trees from the catalog. You see those in Dota.

## 6.1.0

### Highlights

- **Mods wait for Dota to close.** Press Install while the game is open, and the mod goes to the install
  list and installs by itself once you close Dota.
- **You see Dota's own error.** When Dota closes with an error, the app shows the text of that error. If it
  names a file, the app names the mod that brought it, or tells you to verify the game's files in Steam.
- **The search finds tools.** Type "weather", "music" or "cursor", and the Workshop tool for it comes first.
- **Recolour: material for every part.** Set one material or pattern for the whole hero at once.
- **Interface editor: three more panels.** Move, resize or hide the FPS counter, the score and the Dota Plus challenge.

### New

- **A preset as a picture.** "Copy the picture" in the share window makes one with the mods' covers and a QR
  code, ready to paste into Discord.
- **A picture onto a cursor.** Drop an image on a tile in the cursor editor, and it becomes that cursor.
- **3D quality.** Settings, "3D preview": Sharp, Medium or Fast. Pick Fast if the hero moves in jerks.
- **Your own clip on a hero's portrait.** A video or a GIF that plays when you point at it: Workshop, "Hero portraits".
- **Costumes take paint.** Paint a hero in a Diretide Shimmer costume, and the costume changes colour with the hero.
- **No internet.** The catalog says that you are offline, or that the server does not answer, and tries again by
  itself. My mods open without it.
- **A Dota that hangs without a window.** The app sees that only its process is left and offers to end it.

### Fixed

- **Big presets install whole.** Mods past the game's limit of about seventy go into a pack by themselves.
- **"Merge into a pack"** asks which mods to merge. It used to tick every one of them.
- **Force Dota Plus** warns that the results screen after a match can stay empty.
- **Mods that vanished from the game.** Dota could switch its voice language to English as it closed, and
  then it did not load your mods. The app now checks the language when Dota closes and before Play.
- **Announcers and mega-kills** picked in the item builder speak in a match. Dota used to keep the default ones.
- **Announcers work without the item table**, and picking weather, a courier or another item that needs the
  table offers to turn it on.
- **One hero's glow on every hero.** The ability effect of Winter Wyvern's Iceflight Edifice lit the feet of all
  heroes. Eight more items could do the same.
- **A bald Earthshaker.** Planetfall keeps its head with the item table off, and heads of other sets fit it.
- **The pedestal** stays in sight when you look at a hero from above in the 3D view. It used to go dark.
- **Techies' embers** take the colour of the arcana's gem. They used to stay orange.
- **Install right after the start** works. The app used to ask for the path to Dota for a second, though it knew it.
- **Steam starts** also when Windows has lost the `steam://` link.
- **Persona voices** speak all of their lines. Axe's automaton replaced 264 lines of 673, Pudge's Toy
  Butcher 228 of 1103, and the voices sold for Spectre said nothing.
- **Less memory.** The app takes about a fifth less, and a hero's page no longer jumps to 3 GB while it opens.
- **Arrow keys in the interface editor** move the chosen panel by a pixel, by ten with Shift.
- **Your own music** has its play button back, for installed songs too.
- **Item colours** show on the picture when you point at them, as in 5.x.
- **Tyrian Rectifier** for Timbersaw goes into the game: one effect missing from Dota kept the whole item out.
- **Dark Artistry Hair** for Invoker gives its ability effects in either style.
- **Disk space.** The app deletes the caches that 4.x and 5.x left, hundreds of megabytes.
- **"What's new" on the home page** lists the changes themselves instead of the words "New" and "Fixed".
- **Pictures** in the catalog and in My mods that did not load are asked for again.
- **A message tells you** when the app moved your mods to another language folder or load order.
- **Pop-up messages** have a cross to close them.
- **A map mod's menu** says "Change the look". It used to offer a rank and levels.

## 6.0.0

We rebuilt the app in Rust with a window of its own, drawn on your graphics card. Electron is gone, and
the app does not use your system's browser engine the way 4.x did, so you have nothing extra to install.

5.1.0 updates itself to 6.0.0 and keeps your mods, presets and settings:

- On Windows the update replaces the old version. A portable copy downloads the new one beside it.
- On Linux the AppImage replaces itself, and the .deb and .rpm go through your package manager. You need
  glibc 2.35 or newer (Ubuntu 22.04, Mint 21) and a Vulkan driver.
- On a Mac you need macOS 12 or newer. The app opens the release page; download the .dmg and drag the
  app over the old one.

### New

- **Shuffle.** Put several looks on a list for a category or a hero, and you get another one each time
  Dota closes. Presets keep the lists. Thanks to dluffy121.
- **The catalog refreshes while the app is open.** New mods show up without pressing Refresh.
- **Upload rules.** The upload window links to what we ask of a mod. Thanks to h6rd.
- **A warning about launch options.** My mods tells you when `-insecure`, `-dev` or `-tools` stops Dota
  from searching for a match, and where to remove it.

### Fixed

- **A menu background from the catalog** keeps its movie after you install, remove or switch another mod.
- **Turning the Mods switch off** puts Valve's `gameinfo` files back too. Turning it on restores your edits.
- **Turning the item table off** restores the game's file even when the app's backup of it is gone.
- **Items carried in the hero's body** keep their effects with the item table off, such as Morphling's
  Blade of Tears.
- **3D preview effects** move and stop as they do in the game, such as the stones under Enigma.
- **Sign-in, likes and community presets** should run out less often: the app asks our service for far less.
- **Problem reports** no longer carry your Discord name unless you tick the box, nor your home folder or Steam IDs.

## 5.1.0

### Fixed

- **Downloading a mod no longer crashes the app.** In 5.0.0 a download could end in a crash with
  `EPERM: operation not permitted` and a file ending in `.zip.part`. Two downloads of the same mod
  no longer run into each other, and a file held by another program, such as an antivirus, is tried
  again and then saved under another name. If the folder still refuses, you get an error message and
  the app keeps running.
- **Earthshaker's Planetfall** Weapon and Bracers, and **Axe Unleashed's** Torso, Hair and Belt, show
  in the game instead of the stock parts.
- **Arcana pieces in the 3D preview** show the style you picked. Planetfall could be orange in the
  preview and cyan in the game.
- **About a hundred item builder picks** that came out with the wrong style, colour or material, or
  did not build at all. Most of them were broken only with the item table off.

### New

- **Choose items for several slots, then put them all on with one press.** Moving to another slot no
  longer drops your choice: the 3D preview shows all of them together, and the button puts them on at once.

## 5.0.0

The app is back on Node.js and Electron, and the Rust and Tauri version (4.0 to 4.15) is gone. We
removed it because of compatibility problems and bugs that the Node.js version never had. It drew
its window with the browser engine your system already had: WebView2 on Windows, WebKitGTK on
Linux. Where that engine was missing, old or broken, the app ran badly or did not start, and the
fix was to install something else first. Node.js is the more stable of the two, so that is what the
app runs on from now on. This version carries its own engine, so there is nothing to install
besides the app. That is why the installer is about 130 MB again instead of 10 MB.

Everything 4.15.2 does is still here: the catalog, My mods, the item builder with its 3D preview,
the Workshop, match mode, presets, your account and the winter event.

You don't need to do anything. 4.15.2 updates itself to 5.0.0 and keeps your mods, presets and
settings:

- On Windows the update removes the old version, so Apps lists one Dota 2 Mod Manager. The
  desktop shortcut opens the new one.
- On Linux the AppImage replaces itself, and the .deb and .rpm replace the old package.
- On a Mac, 4.15.2 says 5.0.0 is out and opens the release page. Download the .dmg and drag the
  app over the old one. As before, the first start needs **Open Anyway** in System Settings →
  Privacy & Security, and later versions come from the release page too.
- Intel Macs get a version of their own: download the x64 .dmg from the release page.

### Not in 5.0.0 yet

- With the item table off, an item for a slot the game has no model of its own for (Brewmaster's
  hat, Tidehunter's head and back) is on the hero, but without its effects. My mods says so.

## 4.15.2

### Fixed

- **The snow falls again while you scroll.** In 4.15.1 the winter theme's snow and garland froze on
  each turn of the wheel, click and key, and hung there for half a second after. They keep moving
  now, and still stop when the window is hidden or in the background.
- **No more empty places in the catalog.** After scrolling down and back, some cards stayed
  invisible. Cards on screen could also flicker or show twice during a scroll, and new ones
  arrived late on a fast one.
- **My mods, in a long library:** rows could vanish the same way, and scrolling down to the
  external files made the page twice as long.

### Performance

- The winter theme asks less of your PC while you are not touching the window, most of all on
  monitors faster than 60 Hz.

## 4.15.1

### Performance

- **The window stays light when nothing changes.** Looping decorations (the winter garland and
  snow, theme glows, event animations) no longer redraw the whole window at every refresh of
  the screen. They step a few times a second instead, and stop entirely while you scroll, type
  or click, and while the window is hidden or in the background. On a slow PC the idle load of
  the winter theme drops to about a fifth.
- **Clicks during a screen change are no longer lost.** Switching tabs used a full-page
  animation that swallowed every click and scroll while it played. The new screen now fades in
  and takes input at once. Typing in search and quick tab switching respond far faster.
- **Long lists draw only what is on screen.** My mods and the catalog grid keep just the rows
  near the window in the page, so a library of hundreds of mods or a big category scrolls as
  lightly as a short one.
- **Smooth wheel scrolling.** A mouse wheel notch now glides the page to its place instead of
  jumping, at your monitor's full refresh rate. Touchpads, very weak PCs and the system's
  reduce-motion setting keep the usual scrolling.
- **Lighter pictures.** Category tiles, library thumbnails and catalog cards load a copy of the
  picture sized for where it is shown instead of the full one.
- **Presets and Settings open faster the first time**, drawn in parts over a few frames, and the
  community presets list no longer stutters while you scroll it.
- Loading rings out of sight stand still, and hovering a card no longer repaints it.

### Event

- **The app asks the event server far less often.** The server's shared daily request limit ran
  out. Now the app checks the event every minute or two while the Event tab is open, every ten
  minutes otherwise, and not at all while the window is hidden.

### Fixes

- **Dragging the window no longer gets stuck to the cursor.** When the app was busy, a released
  mouse button could leave Windows still moving the window.
- Bex Bogg is listed under Intelligence in the heroes grid.

## 4.15.0

### Winter event

- **Season two runs until January 16.** A new Event tab has a road of rewards that fills with
  real downloads, two sides to join, hide-and-seek in the item builder, mini-games and a live
  feed. Reached rewards wait on a shelf above My mods, where you can download them, remove them
  and get them back. The theme round has a winter look with falling snow.
- **Event badges on your profile.** Signed-in accounts get the road and side badges claimed
  automatically, and awards now go up to level VI.

### Updates

- **Updates install themselves while the app waits in the tray.** On Windows, a downloaded
  version installs silently once the window has been hidden for ten minutes with no install
  running and Dota closed, and the app comes back in the tray. Quitting from the tray installs
  it on the way out. The restart button still works as before.

### Stability

- **Fewer WebView2 start failures.** When the window fails to start twice in a row, the next
  tries use a data folder of the app's own instead of the shared one that kept failing. Your
  settings move with it.
- **Native crashes are recorded on Windows**, so a crash report says what happened instead of
  arriving empty.

### Optimization

- **Fog of war edge.** A new slider makes the edge of the fog sharp instead of blurred.

### HUD editor

- **Tints no longer black out a panel.** A tint greys the panel first, so white or blue stays
  visible over the health bar.

### Window

- **The last titlebar tab fits** at the default window size.

### Privacy

- With usage statistics on, window errors are counted by the file and line they came from,
  never by their text. See docs/PRIVACY.md.

## 4.14.0

### Match

- **Default cosmetics on everyone works without the item table.** With the table off, the app now
  puts the default models and effects into a pak of its own, so every other hero wears stock
  items. Heroes you keep in "Keep cosmetics on" and personas stay as they are.

### Map

- **Your own line colours.** Each kind of map line takes a colour from eight presets or any hex,
  plus brightness and width sliders.

### Settings

- **Any language folder for mods.** Settings → Mods folder now lists every language folder on
  disk that Dota can mount, so mods kept in, say, dota_dutch are no longer moved back into
  dota_russian at every start.

## 4.13.0

### Match mode

- **Plan up to five heroes.** If you don't know which hero you'll get, plan two to five. Every
  planned hero keeps its looks, and the rest of the heroes go back to their game items.
- **Stock looks on everyone else.** A new switch in the Match mode window: while a plan is
  active, every other hero wears stock items, even the ones you dressed in the builder.

### Workshop and Settings

- Settings now holds only app options. Default wards and couriers, ward rings, your look on
  everyone, default cosmetics, Dota Plus and chat, and hero grids moved to a new **Match** group
  in the Workshop.

### Map

- The Watcher circle is gone: a fixed map line can't change between day (800) and night (450).
- New **Ward vision from cliffs** line: a pale dashed circle around each high spot shows what a
  ward placed there would see.

### Trees

- A tree mod whose trees carry their own click box (Grid Blocks Trees after its catalog update)
  is now clicked by the drawn block, not by the game's much bigger box for every tree. The app
  adds `cl_dota_unified_tree_hitboxes 0` to autoexec.cfg while such a mod is on, and removes it
  after.

### Fixes

- The catalog's Installed and Favorites chips no longer empty every category.

## 4.12.0

### Map

- Ward spots on cliffs now trace the real area where the game lets you place a ward, instead
  of a circle that was too big in some places and too small in others.
- Rune rings are tighter and match where the rune actually spawns.
- All map lines are thinner and a little dimmer, and the ward vision line draws under heroes.
- Optimization hides more clutter: gifts, bushes, poles, skull posts near camps, buckets, vases
  and bones. Anything that blocks pathing stays.
- Bushes also disappear when you use a map built by the app.
- Two Grid Blocks Trees tiles standing in the same spot no longer flicker.

### Recolour

- **Three colours** mode: coloured parts take the accent at their own brightness, and metal and
  greys split between a dark and a light colour. Four ready sets turn every layer on in one click.
- **Draw on the texture**: open a part's texture in the recolour window and paint on it with a
  brush, eraser and pipette, or drop in your own picture. Colours and material settings apply
  on top, and the 3D preview shows it.

### Skins

- Skins no longer leave a hero's weapon standing on the map (an axe on the mid stairs, for
  example). Rebuild your skins once after updating to clear it.

## 4.11.0

### Map

- Four more switches under Terrain in the map window:
  - **Rune spots**: a cyan ring around every rune spawn.
  - **Watcher vision**: a violet circle showing how far each Watcher sees in the day.
  - **Roshan's pit**: an orange outline of the area where Roshan can be attacked.
  - **Tormentor area**: a magenta circle around each Tormentor.
- Lines on the map no longer sink under the river, so the river rune rings show.
- Optimization keeps both Roshan's pits whatever you pick.
- Optimization's grass step also hides the Radiant bushes and the cliff-edge grass, and keeps
  every tree you can cut. The small-rocks step also hides team banners and dead fish.
- Grid Blocks Trees v2 blocks in the river stand above the water instead of flickering
  through it.

### Settings

- **Forced Dota Plus** and **All chat emoticons** switches under Settings, Game.

## 4.10.0

### Map

- New switches under Terrain in the map window. Each one draws thin lines on the ground:
  - **High-ground edge**: where the high ground starts and vision changes.
  - **Neutral camp borders**: the spawn box of every camp, so you see where you block a camp
    and where to pull for a stack.
  - **Ward spots on cliffs**: a green circle on each cliff pillar you can put a ward on.
  - **No-ward zones**: a red outline where the game won't let you place a ward (fountains,
    Roshan's pits).
- **Trees by side**: every tree uses its own side's model, Radiant trees on Radiant and Dire
  trees on Dire.
- Optimization's Rocks slider has a new step that takes small debris and bones but keeps every
  rock and cliff, so Roshan's pit and the mid cliffs stay. The Plants slider no longer hides
  rocks.
- Grid Blocks Trees v2 gives each side's blocks that side's colours.

### Game

- **Default cosmetics on everyone**: every hero in the match wears the default items, so you
  read the game by silhouette and not by skin. Your own picks in the item builder still win.
- **Default wards and courier on everyone**: paid ward and courier skins show as the stock ones.
- **Ward vision rings**: a thin ring on the ground around every ward you can see, yellow at the
  Observer's vision range and blue at the Sentry's true sight range.

## 4.9.0

### Match mode

- Choose your hero before Dota starts. **Plan to play as** in the Match mode dialog takes you to
  the Hero builder: click a hero, and the game starts with only that hero's looks. The plan ends
  when you clear it, switch match mode off or close Dota.
- A notification when your hero is picked, so you see that **Restart & play** is on offer while
  Dota is in front. Off by default, with its own switch in the dialog. On Windows it has a
  **Restart & play** button.
- The dialog's sections fold, the chosen hero sits in one pill with a button to clear it, and
  the pill in the status bar rests while your mods are off.

### Menu backgrounds

- Menu backgrounds work on the current patch. The event's own background no longer covers a
  movie background from the catalog.
- A background's window has switches for the main menu's panels: the tiles of the right column
  one by one, the event's art and its buttons, with a preview.
- Installing or switching on a background switches the old one off. Before, the old one kept
  showing, even after you deleted it.

### After a Dota patch

- Mods whose particles name something the patched game no longer loads are marked, instead of
  turning invisible or crashing the game.
- Whole-map terrains that the December map patch broke (tango and Quelling Blade sent heroes
  walking off) are marked and switched off. The mark opens a window with the fix: it updates a
  catalog terrain once its author has re-uploaded it.
- The app's own paks (pak64 and the others) show as the manager's files in the library and can
  no longer be deleted from there. If you delete one by hand, the app builds it again. A readme
  next to them in the mods folder says what they are.

### When Dota closes right after Play

- The early-exit bar offers a hunt by halves: it switches off half of your mods, watches the
  next game, and narrows it down to the one mod to blame.
- Diagnostics no longer say nothing looks wrong while a stale schema, match mode or "everyone
  wears mine" can explain what the game does.

### Fixes

- The window no longer freezes while the app compiles: own music, the map's ground, sound sets,
  recolours, arcanas, map looks, the compiler check and the rebuild after a Dota update all let
  the window work meanwhile.
- A custom sound that replaces a game sound plays as loud as its slider says. It played very
  quietly.
- A large own music playlist gets enough time to compile.
- Moving the event feed in the HUD editor no longer turns its text upside down in game.
- A Techies arcana built in the app colours the cart and the ability effects with the chosen
  gem, as the real one does.
- Hero loadout pedestals load on the current patch.
- **Clear cache** in Settings no longer hangs the app while a mod window unpacks sounds.
- The profile opens and Settings scrolls after the app has been open for a long time.
- On Windows, the app retries for up to a minute when WebView2 refuses to start, mostly at
  sign-in, and no longer tells people to install WebView2 when they have it.
- Fewer crashes: a malformed game file or a sort over a missing number now gives an error
  instead of closing the app.
- When Valve's resourcecompiler crashes, the error says what to try.
- Exports through Source2Viewer retry a refused start.

### Removed

- The ready-made presets and the Clarity profile. Nobody kept them up to date. Your own presets
  and shared links stay.

## 4.8.1

### Fixes

- The young Invoker persona (Acolyte of the Lost Arts) is its full size again. In 4.8.0 it came
  out about a quarter smaller than in the game. Its animations grow with it.
- 16 catalog mods failed to download with a 404: Chaos Baby Roshan, several Roshan hats, a few
  HUDs and the Naga Siren recolours among them. They download again.
- The Hero builder shows catalog hero mods such as Rubick Arcana in its slots, with a button
  that switches them off. Before, every slot read "Default" and **Reset all** changed nothing.
- A menu background stays under Dota's 20 MB movie limit, so a long or sharp clip no longer
  turns the menu black. A ready WebM over 20 MB is refused with a message.
- Sending a mod to the catalog waits for the server's answer. A mod with several styles gave up
  after 10 seconds and said your network blocks workers.dev.
- On Linux, the app no longer crashes when you hide it to the tray.
- On Windows, the window opens on the second try when WebView2 refuses it for a moment right
  after a restart.
- A problem report sent after Dota closed seconds after **Play** lists Dota's crash dumps (name,
  time and size; the dumps stay on your PC), so we can tell a crash from Dota being closed.

## 4.8.0

### Match mode

- A new switch in the status bar pauses your Hero builder looks in the game, so the players you
  meet see their own cosmetics. Catalog mods, VPKs, arcana recolours, couriers, wards and the HUD
  stay as they are, and your looks stay picked in the app. The app writes nothing while Dota runs:
  the change waits until Dota closes or you press Play.
- With match mode on, the app learns which hero you picked through Dota's Game State Integration.
  Press **Restart & play** in the status bar: the app closes Dota, builds that one hero's looks
  and starts Dota again. Dota asks only for the match state and your hero, never your Steam name
  or id. Switching the mode off removes the file it put in Dota's `cfg` folder. Tested on Windows.

### Your profile

- A new Profile screen with your mods, badges, likes, follows and presets. You choose whether
  the page is public and which sections show, pin your best work and add links to your other
  pages.
- Claim the author names you publish under. A moderator confirms the claim.
- Every author in the catalog opens as a full page with their mods, pinned ones first.
- If you show the statistics section, your app sends the hours you played with mods on and how
  many catalog mods you use. Hiding the section deletes those numbers from the server.

### The author's window

- The window follows the catalog site's upload page: drafts, a step-by-step form, a live card
  and a review step before you send.
- **My mods in the catalog** lists what you published, each with an **Update** button that fills
  the form from the catalog.
- The upload history shows each mod's status, a link to its pull request and the moderator's
  reason when a mod was turned down. Before, the history stayed empty.
- Type your author name in a plain field. Your Discord name fills it at first.
- When the upload server does not answer, the app says your network may block workers.dev and
  names what still works: the download proxy in Settings, a VPN, or the archive for the catalog
  maintainer.

### Catalog

- A catalog mod's window reads as a mod page, with a **Pick a style** list, notes and the author
  block.
- Listen to a sound mod in its window before you install it.
- A mod's window tells you when a Dota update changed the interface files the mod replaces.
- The filter row groups its filters, shows active ones as chips with **Reset all**, and the author
  list gets a search field.
- The rail's sections fold, and the app remembers which ones you folded.
- New catalog mods show up while the app is open, without a restart.

### 3D previews

- The 3D map looks like the game: its light, day and night, fog, clouds, shadows, the river and
  its flow, lamps, glows and swaying trees. It follows your own Dota video settings, so cheap
  water, shadows or still trees show up in the preview as they do in your game. The camera moves
  as the game's camera does, and the preview runs smoother.
- Catalog terrains, tree sets, Winter, tower sets and ground weather draw as the game draws them.
- The 3D hero preview uses the hero page's backdrop, camera and lighting. Arcana gold shines,
  arcana levels and material styles show on every item, and stray blobs and haze on wings and
  arcana effects are gone.
- All persona and arcana bases now come from your own game files, including the six persona
  bases that were missing. The app no longer downloads hand-made bases.
- A persona wears its own items over the host hero, and the plain hero's effects come off.

### Problem reports and privacy

- **Report a problem** (help menu or Settings → Diagnostics) sends your description, up to three
  screenshots and the support report. You get a number to quote in Discord, and **My reports**
  shows its status. Your Discord name goes along only when you tick the box.
- Anonymous usage statistics go out once a day: app version, system, language and counts of what
  you use. They never include names, Discord or Steam ids, paths or your own mod names.
  Settings → Privacy shows the exact next message and switches them off. Switching off also
  deletes your install's messages from the server; only daily totals that name no install stay.
- After a crash, the app sends a short report at the next start: the error, the day's counts and
  the end of the log with paths and your own mod names hidden. Switch auto-send off in
  Settings → Privacy, and the app will ask first.

### Presets and packs

- **Low-end PC and a clean picture** leads the ready presets: one press adds optimization mods
  and a shader, and **Put back as it was** removes only what it added.
- **Items in the pack** in a pack's menu lists each item inside a hero pack with its own switch.
- Hero grids can go into every Steam account on the computer, behind a new switch in Settings.

### Window and systems

- The app runs on macOS with Apple Silicon. The first start needs **Open Anyway** in System
  Settings → Privacy & Security, and updates come from the release page.
- Settings has a Themes section, with six new themes. RGB, Plasma and Toxic glow.
- On Windows the window has round corners and capsule buttons.
- If the window cannot open, the app offers to download its own WebView, checked by hash.
- The Linux taskbar shows the app's icon.
- Old Electron builds of the app show a notice that they are no longer supported.

### Fixes

- Opening Settings no longer freezes the app.
- After a Dota update or a Steam file check, the app signs the search-path patch again, so you no
  longer verify game files over and over. Safe mode takes any patch off.
- Dropping VPKs, zips, folders and presets onto the window works again.
- A `pakNN.vpk` you copied in by hand gets the name the game reads, `pakNN_dir.vpk`, so Dota no
  longer reports it as corrupted.
- A mod made of localization alone keeps its tables.
- Optimization's Rocks slider keeps Roshan's lair.
- Hero grids find your Steam account when Steam and Dota sit in different libraries.
- Swapping out a set's piece removes it from My mods.

## 4.7.1

### Community presets

- A new section on the Presets screen lists the presets other people published. Search by name,
  description, author or any mod inside, sort by top rated, most liked or newest, and show only
  presets with or without looks that go in through items_game.
- Each card shows what is inside before you install it: catalog mods as pictures under their
  categories, and each hero's items under the hero's portrait. Install takes the mods from the
  signed catalog, the same way a preset link does.
- Like or dislike a preset. Pressing the same thumb again takes your vote back.
- Publish your own preset from the share window or from its right-click menu, with a few words
  about it, and take it down again from the same place.
- Browsing and installing need no account. Voting and publishing use the Discord sign-in of the
  catalog's service, the same one likes and follows use.

### Your own music

- Your own music is rebuilt after a Dota update, as your own sounds already were. Before, it
  stayed on the old music events until you built it again.
- Your own music cannot be sent to the catalog, alone or inside a pack, and the message says why.

### Halloween

- The event is over until next year: the pumpkin and the bloody night theme are hidden. What you
  earned stays saved and comes back with the event.
- Necrophos Scream, the mod the pumpkin gave out, is in the catalog now, with the original voice
  or a Russian one. A copy you already have is no longer switched off.

## 4.7.0

### Likes and follows

- Like a mod in its window. The card shows how many people liked it, next to the download count.
- Follow an author from the mod window or the author's page. When the app starts, it tells you
  about new mods from the authors you follow.
- Both need a Discord sign-in through the catalog's own service, which keeps your likes and
  follows. Anybody else sees only the totals.

### Presets

- *What's inside* on a preset card shows the catalog mods as pictures under their categories, and
  each hero's items under the hero's portrait.
- The share window lists the mods a link cannot carry because they are not in the catalog, and
  says how to get your own mod there.

### Your own sounds

- A sound you put in place of a game sound now goes into the game's own sound file, and the
  game's list of sound events is left alone. A mod that carried that list crashed the game once
  Valve changed it. Sounds you made before get rebuilt this way at the next update.
- The sound window warns you when a game file plays in other events too, since your sound
  replaces it there as well.

### Linux

- .deb and .rpm packages that run on your system's WebKitGTK. They update through your package
  manager. The AppImage stays for other distributions.
- Without the GStreamer plugins the app no longer crashes. It turns videos and sounds off in the
  window and tells you which packages to install.
- On Linux the update could fetch the Windows installer, because every copy counted as portable.
  It now fetches the right build.

### Fixes

- Dress all heroes no longer starts an endless rebuild, and each slot keeps one row.
- The Chinese translation covers the pedestal controls and the error messages.

## 4.6.0

### Hero paint by part

- Paint a hero part by part: every texture of the body and of each worn item is a part with its
  own colour. Inside a part, nine colour zones (dark, grey and metal, and seven hues) take colours
  of their own, with soft borders so a gradient does not break into patches.
- Material: metalness, gloss, shine and rim light, or one of five ready materials (as in the game,
  matte, gloss, metal, chrome).
- Every icon a cosmetic draws for an ability takes the paint now: Phoenix's TI10 Fire Spirits and
  41 other immortal icons that kept their colours, and an icon you picked by hand in Ability icons.

### Hero builder

- Wear a slot empty: the Empty card after the stock item takes that part off the hero.
- Undress: a button next to Dress all takes off what Dress all put on. What you picked by hand
  stays.
- An effect picked in an ability effects slot brings its own icon and music, not the worn item's
  (Tinker's March of the Machines with the Interstellar Astrarium).
- Stock hero portraits, in Settings: an arcana or persona from the builder keeps Valve's portrait
  in the pick grid, the top bar and the scoreboard. The look in the match stays.
- With the item table off, an arcana whose base is downloaded is built from the base alone, and it
  no longer waits for the table.

### Catalog and authors

- Publish a mod from My mods: a mod made with the app's tools, or a file of your own, opens in the
  Author's desk as a draft with its name, category and file filled in. A pack of your own mods can
  go too. A mod needs real work of yours in it: a recolour in one click does not count.
- The Author's desk history says why a mod was turned down and how often an accepted one is
  downloaded.
- All mods by this author: a button in a mod's window opens everything its author made, in every
  category.
- A category shows the catalog's note about it.
- Catalog tools for Windows and Linux download again, and new catalog categories show in the menu.
- A setting turns off the 3D preview in a mod's window, for the picture as before.

### Fixes

- The app starts on a Windows without the newer common controls library (the TaskDialogIndirect
  error). If a start still fails, a window says why, and the reason is saved to a file in TEMP.
- After a Dota patch, a HUD mod is built again for the new interface instead of switched off.
- The AppImage starts on Linux without WebKitGTK installed (Arch with Hyprland crashed before the
  window opened).
- A mod made in the app names the VPK in its archive pakNN_dir.vpk, so unpacking it by hand works.
- The 3D preview reads the game's older particle files too.

## 4.5.0

### A pedestal for every hero

- The hero builder has a Pedestal tab: stand a hero on any of the game's 68 pedestals, with a
  height of its own. The 3D view shows it, and in the game the hero stands on it on the loadout
  screen. An arcana or persona with a pedestal of its own brings it by itself.
- With the item table off, a switch hides the game's own pedestal under every hero. The tab says
  what that does to heroes without a pedestal of their own.

### Your own sounds for the game

- The sound window now changes the game's own sounds, not only heroes': match found, pings, the
  chat wheel, level up and deny; the menu and lobby; runes and the courier. Replace a sound or put
  yours over it, with its own volume.

### Item pictures

- Every look in Items and the hero builder has its picture from the game. The few Valve never
  made an icon for (the Crownfall fishing poles, Mars' debut set and others) come drawn from their
  models.
- Pictures come at once and scrolling stays smooth: big pictures such as loading screens are kept
  at the size a tile shows, and a slot's pictures load in the background while you look at the
  first ones.

### Items

- With the item table off, the looks that need it (weather, couriers, loading screens and the
  rest of "Looks from the game") show greyed. Click one and the app offers to turn the table on,
  then opens the look.

### Builder

- An ability effect picked in the hero builder now shows over the effect of the immortal the hero
  wears for that ability.
- Hero paint colours every icon an ability has, so a painted Meat Hook shows in the game even
  with an arcana, immortal or persona on.

### Fixes

- The loading screen list stopped at 400 of the game's 2164 screens. Everything after the letter E
  could only be found through search. The whole list is there now.
- Catalog mods download from the catalog's new release files, with the Hugging Face copy and the
  old files as fallbacks, and every archive is still checked against the catalog's signed hashes.

## 4.4.0

### Dress all heroes

- The hero builder has a "Dress all heroes" button. Every hero who wears nothing yet gets the
  best the game has: a set from a Collector's Cache or a treasure's rare drop, and over it the
  hero's arcana and immortals. Golden versions and matching pairs come first, so Anti-Mage gets
  both Golden Bashers of Mage Skulls, not one of each.
- A hero you already dressed keeps your look. Press the button again and the sets are drawn
  again among ones of about the same worth. "Put all defaults back" in a hero's window undoes it
  for that hero.
- Largo and Kez are in the hero builder. They have no paid items yet, and the builder used to
  leave such heroes out. Their windows now open for recolouring and the 3D view.

### Search finds the tools

- Search the catalog for weather, rain, snow, a background or uploading your own mod, and the
  tool that does it comes first: "Map of your own" for the weather, the background tool, and the
  Author's desk.

### Fixes

- After many items went on at once, the first open of My mods took up to half a minute: the app
  wrote its list of mods to disk once for every item. It writes once now.
- The support report names files in the mod folder that the app did not install, with the heroes
  they change. A stray pak there can put items on a hero that the app shows as default.

## 4.3.0

### More mods than the game has slots for

- Dota loads pak01 to pak99 and nothing past them, so a long list used to fail at about the
  sixtieth mod with "No free pakNN slots left". Now, before an install would leave fewer than two free
  slots, the app folds mods you already have into one "Shared pack" and frees ten. Mods that are
  off go first, then the newest. Priority slots, mods the app builds, mods in a saved preset and
  anything that is not a plain pak stay as they are.
- Each mod in the shared pack still switches on and off by itself in My mods. The catalog shows it
  as installed, and its window switches or removes it through the pack.
- Settings > Game > "Shared pack when slots run out" is on by default. Turn it off and nothing is
  folded; the old message then tells you where the switch is.
- The install list keeps the mods that did not go in, with the reason under each, and one toast
  sums up the run instead of one toast per mod.

### After a Dota patch

- When a patch changes a layout or script file that an enabled mod replaces, the app switches that
  mod off and the banner names it. Such a mod used to make Dota quit at start with "Unable to load
  layout file". Mods that only change pictures, sounds or models stay on.
- Mods built from the game's map (own map) are built again on the new map after a patch.
- Exporting the whole map for the 3D preview gets ten minutes instead of one, and a failed export
  shows an error instead of spinning.

### Linux

- The AppImage runs on your system's WebKitGTK when you have one, and uses its own copies only for
  what is missing. On Arch with KDE Wayland the window came up black. Set `D2MM_BUNDLED_LIBS=1`
  to keep the bundled libraries.

## 4.2.0

### Unusual effects on any item

- In the item builder you can now give an unusual to any item, not only the ones the game lists for
  it. A courier's effect (Ethereal Flame, Trail of Burning Doom, Touch of Frost and the rest) burns
  over the whole hero, as on a courier. A seasonal one (Frostbloom and the like) spreads over the
  item.
- An item that goes into the hero's body keeps its own effects on its own points: a weapon's glow
  stays on the weapon instead of jumping to the hero's point of the same name.
- A body arcana in the base slot brings its own aura again, and its second style brings its
  second-step material and aura.
- An item asking for a material set its model does not have (the Dead Heat Coronet) keeps its
  fire and the unusual in a match instead of losing both.

### Faster

- Switching tabs never waits: a screen shows at once as you left it and refreshes in place.
  Opening Heroes in the catalog takes 17 ms instead of 73 ms.
- Building the item table no longer holds up the window. Clicks during a build answer at once
  instead of after up to 2.5 s.
- The app reads a slot's effects only when that hero's window opens, so it loads about a quarter
  less at start.
- Item pictures the game stores uncompressed are read straight away, and pictures missing from
  the game are no longer looked for on every screen.
- Scrolling is smooth on machines that draw without a GPU.
- The window starts with less code to compile: the 3D viewer, the QR code and the bloody night
  theme load when they are first used.

### Fixes

- A build no longer stops with "the file is in use" (os error 32) while removing an empty item
  table folder on a game installed on C:.
- On Linux, Sign in and every link open in your own default browser. From the AppImage they
  could open another one, for example Chromium instead of a Flatpak Brave, and Wine and the
  tools the app downloads no longer load the AppImage's libraries.
- Notices, the beta list and extra download mirrors reach the app again. Since 15 November it
  rejected the file they come in.

## 4.1.0

### Send your mod to the catalog

Signed in with Discord, open your name at the top and pick **Author's desk**. Make a draft there:
name, category, hero, styles with one VPK each, pictures and tags. The draft stays on your
computer until you send it, and then it goes to the catalog's moderators. **History** shows what
you sent and what happened to it.

### Fixes

- Diretide Shimmer costumes now show in the game. They have no model of their own and only switch
  the hero into another set of materials, which the game server chooses, so the app now writes the
  hero's body and default items in that set into the files.
- On Linux the app starts again on Ubuntu 24.04 and Linux Mint 22. 4.0.0 stopped at
  "GLIBC_2.43 not found" before the window opened.
- On Linux the update from 3.8 no longer starts from nothing: the app finds the settings, mods and
  presets 3.8 kept in `~/.config/Dota 2 Mod Manager`.
- With `-language english` in Steam's launch options the app used to move your mods into a folder
  Dota never reads. They stay where the game sees them now, mods already moved come back, and the
  window tells you to remove the option: you keep English text and voices without it.
- With English text and the Russian voice downloaded, the voices in the game are Russian. The
  window now says so once and tells you where to change it in Steam.
- A download that broke off partway picks up where it stopped, up to five times, instead of
  failing until you press Install again.
- The mod's window no longer starts the same download several times when it opens.
- Hero grids build again for players who cannot reach OpenDota. The app asks the site's copy of
  the hero stats instead.
- When no pakNN slot is left, the message names the slots that files outside My mods hold and
  points to Combine into pack.
- If you turned the app off in Task Manager's startup list, it stays off after an update.
- A recolour that changed no file says why, for example that Dota 2 Workshop Tools are missing,
  and offers to open them in Steam.
- Typing in a slot's search on the Items screen no longer loses focus after the first letter.
- The anti-cheat notice no longer stays in the game folder after you remove or switch off every
  mod.

## 4.0.0

We rewrote the app. The window looks as before, but the code behind it (installing mods, building
the item table, downloads, watching the game) now runs in Rust on Tauri instead of Node.js on
Electron. We measured both versions on the same PC, with the same Dota and the same mods:

- The installer is 9.8 MB instead of 127.6 MB, 13 times smaller.
- The app takes 26 MB on disk instead of 159 MB, 6 times less.
- The window shows up 0.8 s after you start the app instead of 1.1 s, 1.4 times sooner.
- Once started, the app holds 438 MB of memory instead of 612 MB, 174 MB less.
- Reading Dota's item list (items_game, about 26,000 items) takes 41 ms instead of 264 ms,
  6.4 times faster. Counting the items in it takes 27 ms instead of 191 ms, 7.1 times faster.
- Opening the game's main archive (pak01, 388,000 files) takes 92 ms instead of 231 ms, 2.5 times
  faster. Checking it after a Dota patch takes 159 ms instead of 258 ms, 1.6 times faster.

The app reads the item list each time it builds the item table, each time you pick an item in
the builder and after every Dota patch, so you wait less at all three. That work now uses every
core of your processor instead of one.

You don't need to do anything. 3.8.0 updates itself to 4.0.0 in the same folder and keeps your
mods, presets and settings. Shortcuts, the taskbar pin and the tray keep working, and the update
removes the old Electron files.

### My look on everyone

- With many heroes built, the look on everyone wrote so many files that the game started showing
  wrong models. The app now stops before that point, taking the heroes you built last first, and
  Settings names the ones that did not fit.
- In Settings, Game, type a hero's name under the switch to leave that hero out. Click the chip to
  bring them back.

### Window

- On a big screen the app grows a little to use the room, up to 1.3 times at 4K, and the scale you
  set in Settings works on top of that.
- A mod's window opens from its card without dropping the first frames.

### Catalog and Settings

- Heroes in the catalog stand in four columns by attribute (Strength, Agility, Intelligence,
  Universal), as in the hero builder.
- Settings have a list of sections on the left. Each setting takes one row, and long explanations
  fold under "Read more".
- In Weather and the other cosmetics sections, search, sort and filters fit on one line.
- The mods folder button and the mods switch in the bottom bar form one button, the size of Play.

### Preview catalog mods in 3D

- Open a mod's card to see it in 3D before installing it. Alongside heroes and their items,
  previews now cover wards, creeps, towers, Roshan, ancients, the Tormentor, couriers, pedestals
  and trees. You can see the model move and watch its effects.
- For ancient mods, switch between Radiant and Dire. For mods with several models, such as a
  tower set, you can look at each model in turn.

### Your own map

- Pick trees and towers in the Your own map window. Apply one set to both sides or give Radiant
  and Dire different looks. The line under each picker shows what each side is using.
  For example, keep the game's trees on Radiant and pick another set for Dire. Catalog tree mods
  that replace trees across the map apply to both sides.

### Your own music and cursors

- Replace Dota's music with your own tracks in the Workshop. Listen before installing, choose
  whether tracks play in the menu, during quiet parts of a match or both, and mark separate tracks
  for fights and Roshan.
- Apply a whole Dota cursor set, then customise individual pointers. For example, keep the
  default arrow and use your own image for the attack cursor, with a click point you choose.
- Your music collection installs as one mod and appears in My mods.
- Before installing a cursor, compare it with Dota's default for the same action.

### Faster startup, My mods and map windows

- At startup and when opening My mods, the app only rereads mod archives, fonts and cursors
  if their files have changed. This makes the biggest difference when you have a lot installed.
- The app prepares the 3D map in the background after startup. Your own map and Optimization
  open faster, and the 3D view loads from cache once it's ready.
- Map Optimization keeps effects you still need in a match. Teleports and the Mjollnir shield
  stay visible with Optimization on, and abilities from installed mods keep their particles.
- On a test profile with 13 archives totalling 175 MB, cursors and fonts, the first read of
  the mod list went from 890 ms to 35–45 ms. From the second launch, loading cosmetic slots
  took 117 ms instead of 1.7 s.

### Fixes

- A mod that takes longer than ten seconds to download no longer fails halfway. A slow but steady
  mirror finishes; one that sends nothing for 30 seconds still gets dropped.
- The uninstaller asks what to remove in a window drawn like the app, shows how much space each
  choice frees and greys out what you don't have.
- Unusual effects added in the item builder now stay visible after Hex wears off.
- After a Dota update, the app rebuilds your custom map and hero sounds when needed.
- The rest of the screens now have Simplified Chinese.

### Other platforms

- The portable build and the Linux AppImage come from the same code as the installer. The AppImage
  opens `.d2mm` files and `d2mm://` links.

## 3.8.0

### My mods

- New "Check" button: it lists what the app looked at (the game, the folder the game reads, the
  language, Minify, the slots) and says whether everything fits. Before, no banner left you guessing
  whether the app had looked at all.
- A mod's window now says why an installed mod is not in the game: it is switched off, another mod
  covers its files, it waits for the item table, or a Dota update changed what it replaces. A button
  next to it fixes what can be fixed.
- Mods the catalog no longer lists get a "gone from the catalog" tag and a banner. Mods that do harm
  in a match are marked "revoked", with a Remove button.
- "Remove item icons" in a hero mod's menu takes out the Blink Dagger, BKB and other item pictures an
  arcana brings to every hero. An update of that mod keeps them out.
- Ctrl+click ticks a row, Shift+click ticks a range, Ctrl+A ticks everything shown, Delete removes
  the ticked rows.
- The mouse's side buttons (and Alt+Left, Alt+Right) go back and forward between sections.

### Dota updates and Play

- The app can start with Windows and keep running in the tray, so it puts the game right after a
  Dota update even when its window is closed. You can turn this off in Settings.
- When Dota updated while the app was closed, My mods says so and tells you what to do next time.
- When Steam checks the game files, the app waits for the check to finish before it puts the mods
  back, instead of racing it.
- When Dota closes seconds after Play, the app names the mods installed since the last good start and
  offers to switch them off.

### Hero builder

- Item styles that only change colour, like the Crimson Witness goggles on Meepo, now show in the
  match too. Online they came out in the plain colour.
- Personas stand at their real size in the hero screen, in Try out and with bots. The young Invoker
  was a third taller there than in the match.
- The young Invoker's orbs float around him online, not at his feet. Six arcana bodies had the same
  fault and got the same fix.
- A persona speaks with its own voice, and its items' styles show in the builder.
- New "Random look" under the hero: fill the empty slots, shuffle everything, arcanas and immortals
  only, or one whole set.
- Sets show the game's own event names in your language, and their descriptions without markup.
- Arcanas are read in small steps, so the window no longer stalls on a slow disk.

### Everything else

- Emblems work without the console: while an emblem is on, the app keeps r_draw_selected_ring 1 in
  autoexec.cfg for you, and removes it when no emblem is left.
- Ranks and the HUD size no longer need the Dota 2 Workshop Tools.
- The Stoneclaw crab tower look faces forward and moves like a tower.
- Settings can remove everything the app put in the game, without uninstalling it.
- On the very first start the app opens in your system's language.
- Ready presets no longer name mods the catalog dropped.

## 3.7.2

### Hero builder

- Items from the builder have their physics again: tails, capes, tassels and beads swing as they do
  in the game. Only Centaur's items go without it, since on him they dragged along the ground.
- An item worn with an arcana that reshapes it now keeps the style you picked. Queen of Pain's
  Bloodfeather Frock and Boots stayed in their first style under her arcana, and so did items under
  Planetfall and Windranger's, Faceless Void's and Drow's arcanas.
- "Equip the whole set" now changes only the set's own slots, as in the game. A set no longer takes
  your arcana or other items off.
- To change the style of one piece of a set, open that piece. The set's note now says so.
- The builder no longer freezes for seconds when you switch slots with an arcana on.

## 3.7.1

### Hero builder

- Terrorblade's arcana picked in the builder now puts on his arcana body. In the game he wore its
  effects on his plain body, and more so once a gem colour was saved.
- New: "Effects only" next to the prismatic gems, on all five items that have them. It colours the
  effects of an item you already own in the game, without wearing it in the builder.
- Terrorblade's arcana colour now reaches his Aghanim's and shard effects too. They stayed blue.
- Every hero's minimap icon from the builder now shows. A persona picked first could leave out
  everybody else's.

### Personas

- A persona from the builder now works with the item table off. Invoker's Acolyte stood bald, with
  none of his own items, and at the grown Invoker's minimap icon.
- The young Invoker is his real size, with his own orbs, attack and portrait. He was a head
  shorter, wore Magus Apex's eyes as orbs, and had three orbs hanging where he spawned.
- A persona's summon has a slot of its own: the young Invoker gets his own Forge Spirits.
- The 3D preview shows a persona in its own items only, also while you try one on.
- Effects an item shows in the loadout alone no longer play in the match.

### Settings

- New: "Mods folder" under Game files. Keep your mods in dota_russian, dota_schinese or dota_koreana,
  and a -language in Steam's launch options no longer moves and renumbers them on each start.
- When resourcecompiler.exe refuses because the Workshop Tools come from two different updates,
  the app now says so, and what to do in Steam, instead of a page of schema errors.

## 3.7.0

### Recolour

- The Recolour window now shows your hero in 3D, in the items you wear, and repaints him as you
  pick colours. What you see there is what you get in the game.
- Every item you wear can take its own colour, stock ones too. So can the units an item brings:
  Healing Ward, Death Ward, Lone Druid's bear, wolves, hexes, an arcana's body.
- A picture can take a colour in four ways: Tint (as before), Keep details (only the hue changes),
  Whole (greys and metal too) and Rainbow (the hue runs across the texture).
- Pick a part to colour it on its own, or colour everything that is on at once. Ready colours and
  the game's prismatic gems sit next to the colour picker.
- Items that share one texture, such as Troll Warlord's two axes, change colour together, since
  the game can only give that texture one colour.
- If some textures could not be built, the app now says how many instead of "Done".

### Hero builder

- New: a Prismatic Gems tab on items that have one, with the game's gems and a colour of your own.
  The 3D preview changes as you pick. On Terrorblade, the Fractal Horns colour carries over to his
  other items and his blades, and Scythes of Sorrow and Span of Sorrow can take their own.
- Click an item to see it on the hero before you put it on. The camera and the animation stay.
- Items no longer stretch behind a walking hero in the game. Centaur in the Rout of the Emerald
  Marauder dragged his axe and banner along the ground. Their cloth now hangs still instead.
- Putting on a set on Primal Beast no longer closes the app.

### 3D preview

- Many items looked washed out, see-through or black, Abaddon and Spirit Breaker among them. More
  than half of the game's hero and item materials were being skipped; they all load now.
- Metal that shines in the game now reflects light instead of looking flat black.
- The first look at a hero is faster, about a third quicker for most. Opening a slot gets its
  items ready in the background, so trying one on takes seconds.
- A hero whose animation walks off, like Marci's debut, stays on the stand.
- Settings can prepare the 3D preview ahead of time.

## 3.6.0

### Hero builder

- New: kinetic gems. Heroes who have them get a "Kinetic gems" shelf under Effects, such as Fish!
  for Lion. Gems on a few heroes, such as Tusk and Skywrath Mage, play only in offline games.
- Effect tiles show real pictures. Before, many stayed empty or took seconds to draw.
- Meepo's Crimson head now looks red in the game.
- The 3D preview shows the right head on Arc Warden and Tinker, and Mace of Aeons animates on
  Faceless Void. The Abominable Snowbeast changes materials on Primal Beast's head and body.
  Skin and cloth have softer highlights, and one broken particle no longer stops the others.

### Dota 2 Workshop Tools

- When a tool is missing, the error tells you what to do: open Dota 2's properties in Steam, go to
  the DLC tab and tick Dota 2 Workshop Tools. An "Open in Steam" button takes you there, in the
  error and in Settings.

### When GitHub is down

- Tools download from our own server first, so installing VRF takes seconds instead of half a
  minute. Arcana base files have a mirror too.
- The site's download menu also links the installers on our own server.

### Chinese

- Hero and tower names match the game's own: Razor is now 雷泽, and the tower sets name their
  faction.

### Website

- 18+ mods no longer appear on the site's pages. The catalog lists them only after you confirm you
  are 18.
- Each hero's tile on the site shows that hero's own skin.

Thanks to HarlordLeg for the 3D preview fixes and to F21HGG for the Chinese names.

## 3.5.0

### 3D preview

- The hero's 3D preview in the Hero builder and the picture in the effect editor now draw
  particles from the game's own particle data. Effects that were missing or showed as solid
  squares appear, and they stay on the item while the hero moves.
- Putting on another item keeps the current picture and camera until the new one is ready, and
  the line beside the equip button says the preview is updating.
- Items with an animation of their own, such as Io's Altar Ball, move the way they do in the game.
- Known issue: Arc Warden in his default items can show without a head.

Thanks to HarlordLeg for the new renderer, built on dota-loadout by justkiddingxd.

## 3.4.0

### Ability effects

- Each hero in the Hero builder has new tabs, one per ability, such as "Effects: Enchant Totem"
  for Earthshaker. Pick an item there and the hero gets only its effects for that ability:
  particles, sounds and icon, without its model. This is the game's own ability effects slot, so
  you can wear one set and another item's spell effects, like the Intergalactic Orbliterator's
  arms with the Enchant Totem of Bracers of the Cavern Luminar.
- 120 heroes have these tabs, for every ability the game lets an item restyle. One item can fill
  several: Totem of Deep Magma changes all four of Earthshaker's.
- The effects in these tabs win over the ones of the item you wear. Putting on a set leaves them
  as they are.

### Ability icons

- New in the Workshop: "Ability icons". Pick a hero, then any icon his cosmetics have for each
  ability, such as a dozen for Earthshaker's Fissure. The icon stays even with an item on that
  brings its own. "The game's own" takes your pick off.

### Another item's effect

- An item that only restyles an ability, such as Tinker's Interstellar Astrarium head, can now be
  picked as the effect.
- The effect now brings the ability's icon and sound with it, not only the particles.

## 3.3.3

### HUD editor and rank tool

- Builds no longer stop with "ENOENT hud_reborn.css". Interface mods from a recent compiler, such
  as Crystal Interface and Material You Interface, broke the old file reader. Source 2 Viewer 20.1
  reads them.
- The app now updates a helper tool already on your disk, so you do not stay on the old reader.
- If one interface mod has a style the app cannot read, it takes the next copy and keeps building.

### Fixes

- The diagnostic report no longer says "BROKEN: not patched" when you switched the item table off.
- The effect editor refuses an edit it cannot save, with a message, where it used to throw an
  error.

## 3.3.2

### Pictures

- Catalog pictures now load in about a second, even when GitHub is blocked where you live. Before,
  they could stay blank for over a minute.
- The app keeps pictures on your disk, so they show at once next time and work without internet.
- It fetches the rest of the catalog's pictures in the background, about 70 MB once.
- Category covers and style pictures no longer go missing behind a blocked GitHub.

### Downloads

- If GitHub is blocked, your first mod waits about 10 seconds and the next ones start straight
  away. Each mod used to wait 20 seconds.

## 3.3.0

### HUD editor

- The HUD size window is now a plan of your screen with eleven of the game's panels on it. Drag a
  panel, nudge it by a pixel with the arrow keys, resize it, tint it, fade it or hide it.
- Larger abilities widen the bar on the plan the same way they do in the game, and push the
  portrait and inventory aside.
- A moved minimap or bottom bar keeps its place when you mirror the HUD in the game's settings.

### Effect editor

- A new Workshop window opens any of the game's 82,000 effects. Find one through a hero, an
  ability, an item or a search by name, then change its size, count, lifetime, speed and colour.
- Colour shows on any sprite, even an orange fire texture.
- An ability opens as one effect, with all its files changing together. A checkbox adds the
  versions from items, such as an arcana's.
- The picture plays the changed effect once after each edit, and a button plays it again.
- Edited effects rebuild themselves after a Dota update.

### Hero items without the item table

- Hero items now install as files. The app leaves `gameinfo` and the signature file alone, and it
  no longer asks for the item table before a hero item.
- Files now carry an item's effects, material set, the hero's motions, the parts it hides and its
  second model, such as Death Prophet's spirits or Phoenix's fire.
- Effects you add to an item spread over its surface instead of gathering in a ball.
- The window tells you which picks still need the table: item size, kill effects and a few others.
  If you already allowed the table, nothing changes for you.

### 3D preview

- Items sit on the hero the way they do in the game. Bracers and armour that floated or fell
  behind now follow the bones.
- The camera moves freely: drag to tilt, right button to shift, wheel to zoom, WASD with Q and E
  to fly. Double click puts it back.
- The list above the stage plays any animation of the hero, and motions follow what the hero wears.
- Wearables play their own animations, second models show, and parts an item hides disappear.
- Materials, light and glow sit closer to the game's, and styles with their own material set show
  in it.
- Glowing parts of an item only brighten what is behind them, and very strong rim light no longer
  washes a dark item white.
- Effects on a hero play once, as in the game, instead of bursting forever.

### Fixes

- New mods download again for people who reach the catalog through a mirror.
- Mods larger than 1 GB install.
- The rank look builds when another mod carries a broken copy of a layout.
- 18 heroes that refused a custom sound take one now.
- The young Invoker is back to the game's size.

### Thanks

- Harlord (dota-studio.lol) gave this release many of its ideas: how items sit on the hero, the
  look of the 3D preview, and building items as files. Harlord is now in the credits in Settings.

## 3.2.0

### Hero levels in a match

- The chosen Dota Plus level now shows in a match too: on the frame round your hero's portrait,
  on your hero in the top bar, and on the card that opens when you click yourself.
- The rank and levels mod no longer costs frames. It used to search the whole interface on
  every frame, which dropped FPS in the lobby and in a match by a third or more.
- After an app update the mod rebuilds itself when its script changed, so you get the fixes
  without applying it again.

### Workshop windows

- Your own ability sound: pick a hero from a grid of portraits with a search, then find the
  sound in that hero's list with a second search. Crystal Maiden has her name and portrait now.
- Towers and trees: every look is a card with a picture, and both sides fit in one window
  without scrolling. Tree sets and towers with no item picture are drawn from their models.
- The Techies arcana picture shows the whole figure, centred, in its window and on its tile.
- The Hero grids tile opens Settings at the grid switches and highlights them. The switches
  line up in one column.
- The Hero recolour tile opens the first hero in Items and highlights the Recolour button.

## 3.1.0

### A changing room for each hero

The item builder works like Dota's own loadout screen now.

- The hero list is the game's hero grid: Strength, Agility, Intelligence and Universal side by
  side, with the portraits from hero selection.
- Each hero opens in one window. The hero stands on the left, the tabs run down the middle (sets,
  each slot, your saved looks), and the right side shows what the tab offers. Only that part
  scrolls.
- Every slot shows what the hero wears, with a button to take it off. Another button puts every
  default item back.
- A slot has tabs for its items, the chosen item's styles, effects, and an effect taken from
  another item. Effects sit on three shelves: unusual, seasonal and courier. They keep the names
  the game gives them in English, such as Frostbloom or Ethereal Flame, so you can find them the
  way players call them.
- Every item, set piece and persona shows its rarity colour and year.

### Sets and saved looks

- Sets show their rarity, release date and event. Sort them by name, newest, oldest or rarest,
  and filter by rarity, year, event and styles. The app remembers your filters.
- A set with styles has a style switch, and "Equip the whole set" puts each piece on in that
  style.
- Save what a hero wears as a look, rename or delete it, and put it back on in one click. The
  hero's other items switch off and stay in My mods.

### The 3D preview, staged as in Dota

- The hero stands where Dota's loadout screen puts it: the same camera, scale, light, background
  and pedestal, all read from your game files.
- The hero plays the loadout animation for the items it wears, and its materials use the game's
  shading.
- Item effects and the hero's own loadout effects play around the model, with their textures.
- Personas and arcanas show their own body. Crystal Maiden's arcana animates instead of standing
  in a T-pose.

### Hero recolour you can see

- The recolour window shows the hero's portrait, abilities and items as pictures. Each picture
  takes the colour it will get in the game, and an effect you switch on rings its picture in its
  colour.
- Pick one of the game's 45 prismatic gem colours for every layer at once, or switch all layers
  on or off with one button.
- Click an ability's picture or the portrait to switch its icon, and an item's picture to switch
  its effect.

### Fixed

- The recolour window scrolls, so you can reach the items and the "Put it on" button at the
  bottom.
- Sets that Dota shows with an empty slot's picture, such as Witch Rylai, show their first piece.
- The Techies arcana recolour in the Workshop has its picture again.
- Hero level badges show the level you chose from the first frame. The real level no longer
  flashes for a moment when a page opens.

## 3.0.2

### Fixed

- "My look on everyone playing that hero" no longer turns other players' items into the red ERROR
  model. It works the way it did before 3.0.0 again. With a very large library, a few spells (such
  as Skywrath Mage's Arcane Bolt) can again show stray item models.
- Scrolling no longer gets stuck: when the window ignores the mouse wheel, the app scrolls the page
  itself.

### Your own rank medal and Dota Plus hero levels

- The level you choose for a hero now shows on the hero grid, the card that opens over a hero, the
  hero page and its Progress tab, not only on the pick badge.
- Badges show the medal for the level you chose, and no longer flash the real level when a page
  opens.
- A hero you did not choose a level for shows its real level again.

## 3.0.1

### Fixed

- The 3D preview in the item builder works again. For heroes whose body comes with a physics
  model, such as Abaddon, it said it could not get the model out of the game.
- The catalog no longer gets stuck on "Loading the catalog" when you open a category while it is
  still loading.
- The close button in the hero window no longer covers the Recolor button.

### What's new keeps the big release

"What's new" and Home now show this fix together with the 3.0.0 notes, and anything else you missed
since the last version you opened.

## 3.0.0

### A new layout, and a Home screen

The window now opens on Home. It shows the version, the project's GitHub stars, a way into every
section with what is in it now, the newest mods in the catalog, what changed in this version, and
anything that needs your attention, such as Dota not found or mods switched off. Click the name or
the logo at the top left to come back to it.

The title bar has new sections. Items holds the hero builder and the looks from the game, which
used to sit in the catalog's list. Workshop gathers everything the app builds from your own game
files, and marks new tools with a dot. Settings moved to the gear icon. The window opens at
1440x900 so all of it fits, and on 1440p and 4K screens it starts scaled up, now up to 250%.

The "Safe" switch is gone. The app asks for the item table, which the item builder and the looks
from the game need, the first time you open one of them. You can switch it in Settings → Game
files.

### New in the Workshop

- **Hero recolour by layers:** each ability, the body, the portrait and each picked item in a
  colour of its own.
- **Your own sound on a hero's ability**, instead of the game's sound or over it, built with
  Valve's own compiler.
- **Towers and trees from the game's own looks**, a different one for Radiant and for Dire.
- **Map without decor:** take grass, flowers, stones and debris off the map.
- **A main menu background of your own** from a picture, GIF or video.
- **The in-game HUD** smaller or larger, from 60% to 130%.
- **Your own rank medal and Dota Plus hero levels**, seen only on your screen.
- **Hero grids for the pick screen** from this patch's win rates.
- Gem colours for Techies' arcana and for three immortals: Terrorblade's Span and Scythes of
  Sorrow, and Razor's Severing Crest.
- Two more free cosmetic slots: the multikill banner and the Tormentor.

### Item builder

- See the hero in 3D, turning in the items you picked.
- Put the game's unusual and ethereal effects on any item, or another item's effect on the one you
  wear.
- An arcana's body follows the style you picked, and other players' items take your look in
  whatever style they wear.

### Presets

- Ready-made presets: five builds from the catalog, installed and applied with one press.
- Share a preset as a picture with its mods' covers and a QR code.

### When something goes wrong

- Every error ends with "What do I do?", which opens the right part of the guide, and "Send a
  report", which saves the diagnostics and opens Discord.
- Settings has a "Repair the app" button that runs every fix in order.
- While Dota is open, the status bar says so and the app writes nothing to the game until you close
  it.
- Play warns you when Steam is still updating Dota, with a button to Steam's downloads.
- The app checks free disk space before it writes a mod.
- A catalog mod with a known problem carries a "!" with the reason.

### My mods

- Give any row a name of your own.
- Click the "overruled" pill to see which mod covers this one, file by file, and move it above.
- Click the "pre-patch" pill to see what the Dota update changed and what to do about it.
- Settings lists the download cache archive by archive, deletes one at a time and opens its folder.

### Fixed

- Clicking Broodmother over and over no longer fills the window with spiders and slows it down.
- The Halloween look stays under an open mod window, and its spider no longer covers the GitHub
  stars.
- Cancel on the item table's bar puts back the change that started the build.
- Couriers with fewer animations than the donkey keep their own models.

## 2.21.0

### Mods by author, and a catalog that remembers

The toolbar has a new "Author" dropdown: pick someone and the list shows only the mods they made,
with how many each author has beside their name.

The catalog now remembers how you left it: the sort, the author, the "Installed" and "Favorites"
chips and the search stay as they were when you open another category, and after a restart. An
author with nothing in a category is set aside there instead of leaving it empty. A search no
longer disappears when you pick a category: it narrows that category instead, and "All categories"
shows what it finds everywhere.

### Your look on everyone playing your hero

A new switch in Settings, under "Item builder": "My look on everyone playing that hero". With it on,
every player of a hero you built, ally or enemy, is drawn in your look on your screen: your picks,
the plain items where you picked nothing, and nothing of their own store items. Only you see it.

It holds for arcanas too. Another player's Planetfall is drawn with your Earthshaker's body and
items, and with an arcana of your own on, hovering any set in the loadout shows your look instead
of that set.

### A set is the whole hero

Putting a set on now switches off that hero's other picks, an arcana in the hero base included, so
the hero wears the set and nothing else. The picks that went off stay in My mods, ready to go back
on.

### Personas at their full size

The game draws a persona worn this way at the plain hero's size, so the Acolyte of the Lost Arts
came out about three quarters of Valve's. The persona's items are now made as big as its body, so a
persona compiled at full size wears them at full size too. The bigger bodies for the Acolyte,
Conduit of the Blueheart, the Disciple's Path, Legion Commander's persona and the Toy Butcher arrive
from hero-base-fixes by themselves once this version is in.

### Chinese

Catalog titles added this week read as phrases instead of word by word, and the auto-pick guide is
in Chinese.

Thanks to J0nathan550 for the item builder and the catalog, and to F21HGG for the Chinese.

## 2.20.0

### Presets switch the looks too

Applying a preset now does to the looks from the game what it already did to mods: the ones in the
preset go on, and every other look goes off. Before, a preset only added its looks, so switching
from a build of a hundred items to one of twenty left you with all hundred and twenty, and the
first hero stayed dressed. Nothing is deleted: the looks that went off stay in My mods, ready to go
back on.

The Presets screen marks the preset you applied last. "Applied" means what is on is exactly that
preset; "Changed" means something was switched on or off since.

A courier picked after a preset was saved now goes off when that preset is applied. Save it into
the preset to keep it.

### Couriers in unsafe mode

A courier picked with safe mode off is now the courier itself. Before, the game drew the donkey with
the courier's particles on it, so a Baby Roshan was a donkey that glowed. Collector's Baby Roshan
2018 wears its silver.

### The fixed hero models are signed

The arcanas, personas and immortals that J0nathan550 compiled again by hand now come from
[hero-base-fixes](https://github.com/dota2modmanager/hero-base-fixes) in the project's own
organization, and the app checks a signature on them before it downloads anything. Nobody can
change what reaches you by pushing to that repository without the signing key.

### Fixed

- Closing the app a few seconds after switching a look on or off could leave the game with the old
  item table, so a look that was off on screen was still on in the game. The app now finishes
  writing before it quits, for up to 30 seconds.
- The master switch at the bottom right turned off could flip back on at the next start, and the
  looks stayed in the game. With it off, every row in My mods, looks included, is now drawn off.
- An app closed while it was writing the game's pak could leave about 190 MB beside it for good.
  It is now cleaned up at the next start.
- The status bar said "Dota 2 connected", which read as the game being open. It says "Dota 2
  found", because that is what it checks.

Thanks to J0nathan550 for all of the above.

## 2.19.0

### Support the project

From the third launch, a window asks for two things, both free: a star on GitHub, and a few
words about the app somewhere people talk about Dota mods. It says why each one helps. Stars bring
developers who add features and fix the app. Being better known gets us free code signing from
SignPath, so Windows stops warning about an "unknown publisher".

"Remind me later" puts it away for a week, three times at most. "Already done" or either button
in it closes it for good. Settings has a "How to support the project" button that opens it
any time.

### Settings

- The About block is regrouped: the support button first, then the version with "What's new"
  and "Source code", then the credits in one table, then the licence.

### Fixed

- A mod with several looks shows the downloads of all its looks together. Before, Tidehunter's
  arcana showed 12 instead of 778.

## 2.18.0

### How many people took a mod

A catalog card shows how many times people installed that mod through the app, and the toolbar can
sort by it: pick "Most downloaded first". The numbers come from the D2PFX counter.

Each install you make adds one to that mod's count. The app sends only the mod's name and look, with
no account, no install ID and nothing about your computer. If you would rather not be counted,
turn off "Count my downloads" in Settings, under Catalog. The counts stay on the cards either way.
When the counter is down, the cards show no number and installs work as before.

### Items and heroes

- Under Faceless Void's arcana, Bracers of Aeons, Jewel of Aeons and the Claszian Apostasy Belt
  wear the refit Valve made for the arcana's body. Before, they came out broken. Drow Ranger's
  Dread Retribution bow shows again under her arcana, at its full size.
- Items you pick keep their model even when another pick swaps the stock model on the same slot.
- Personas get their own default items every time. Before, an assembly sometimes dressed a persona
  in the base model's items.

### Catalog and window

- Long lists draw a page at a time while you scroll, so a category with six hundred heroes opens
  without the wait.
- The help menu opens over the catalog toolbar instead of under it.
- In the blood theme, the streaks run down once and stay. The floor stains no longer turn darker
  where they overlap.

## 2.17.0

### The night begins again

The pumpkin has forgotten everyone who opened it, and the site has forgotten them too. Start from the
first knock. This time the night ends with a key made for you alone, and the key opens something
nobody else has.

What it opens stays with the install that earned it. A copy from a friend will not run.

### Items and heroes

- The item builder dresses heroes in personas. With a persona picked, the builder stops offering
  that hero's other looks.
- New base models: Axe's immortal, Drow Ranger without the cape that clashed with some cosmetics,
  and Faceless Void's second style with its own textures and immortal attachments.
- Summons that belong to an item's hero, like Invoker's Infernus forge spirits, come out of the
  builder ready for a match on Valve's servers, with their animations numbered the way the server
  plays them. Before, they only kept their look in hero demo.
- With the Dota 2 Workshop Tools installed, the app compiles the resources of mods outside safe mode
  with resourcecompiler.exe. Your hero no longer comes back from a reconnect covered in errors.
  Settings shows the compiler, checks it, and on Linux sets it up under Wine.

### Catalog

- A new Parts category.
- The app draws its own dropdowns in the toolbar and in Settings, and the search field shows when
  it has focus.
- Chinese: the catalog's guides are translated, and cosmetics use Valve's own Chinese names.

### Under the hood

- Electron 45, with the security fixes it and the other dependencies brought.

## 2.16.0

### The Halloween update

Something has carved its way into the app, and dota2modmanager.com has a new secret of its own.
Nobody is going to tell you where. Eight heroes know the way.

### The site

- A warning about copies of this app that go around under other names, some of them paid or
  asking for a login, with a page on how to tell the real one: dota2modmanager.com/docs/copies/.
- On a phone, the comparison table on the front page no longer squeezes each row's name into a
  quarter of its card, and the download menu no longer opens past the edge of the screen.
- Link previews show each mod's picture at its real size.

## 2.15.0

### A link to one mod

A link like `d2mm://mod/heroes/Tidehunter%20Arcana/Style%20II` now opens that mod's window in the
catalog, on the style it names, from whichever tab you are on. Like a preset link, it installs
nothing. If the app was closed, the link starts it and the window opens as soon as the catalog has
loaded. "Open in Mod Manager" on a mod's page at dota2modmanager.com opens it this way.

### Terrorblade's arcana keeps your colour

The colour you pick for Terrorblade's arcana in Catalog → Tools now holds when the item builder puts
the arcana on as well. Before, the builder's copy went back to Reflection's Shade wherever the game
read that one. A purple or green arcana is now that colour all over: most of its particles used to
keep the red they were made with. Thanks to J0nathan550.

### All of Recently added

The catalog's front page showed twelve recently added mods and no way to the rest. Show all in that
strip now opens every one of them as a grid, newest first, with the usual sort and the installed and
starred filters. Thanks to solanafl1pper for asking.

### Fixed

- On Linux, item pictures and hero portraits load again. The app downloaded the Windows build of
  Source2Viewer, which Linux refuses to run, and every picture failed quietly. It now downloads the
  Linux build. Thanks to J0nathan550.
- On Linux, the app's own icon shows in the dock and the app menu beside its window.
- An item the builder puts in a slot whose stock item has no model of its own (Earthshaker's head,
  for one) now says it shows only until you reconnect to a match: after a reconnect the game draws
  ERROR in its place. The builder's other picks keep their models after a reconnect, where some of
  them used to fall back to the plain hero. Thanks to J0nathan550.

### The site

dota2modmanager.com is rebuilt around the catalog. Every mod has a page of its own, with its picture
in a chat's link preview, and so do heroes and the people who make the mods. The catalog searches,
filters and goes through all the mods a page at a time, and the mods you collect there open in the
app as one preset. The search in the header finds mods, heroes by their nicknames too, and authors.
The guides show the app itself, and What's new lists every release.

## 2.14.0

### Presets keep your looks

A preset now remembers the item builder's picks and the free looks that were on when you saved it,
such as weather, a courier or a HUD. Applying it puts each look back in its slot. Slots the preset
does not name keep what they have, so a courier you picked later stays on. The preset's card counts
the looks and shows their pictures, and a preset you share as a file or a link carries them too.
Presets saved before this update keep no looks and leave yours as they are. Looks only work with
safe mode off, and the app tells you when you apply one while it is on. Thanks to J0nathan550 for
asking.

### No more black window at start

With a lot of items picked, the first start after an update could leave the window black until the
app had built them all again. The app now opens the window at once and builds the items behind it,
in short steps, so the window keeps drawing. Play waits until the build is done. The catalog also
no longer waits for the list of free looks before it shows. Thanks to J0nathan550 for the report.

### Fixed

- In Chinese, catalog titles with Search Bar or Top Bar no longer say "staff", and Planetfall,
  Pandora the Packwyrm and Shroomy have their official Chinese names. Thanks to F21HGG.

## 2.13.0

### Broken arcanas fixed

J0nathan550 compiled the arcanas that broke in the item builder again by hand, and the builder now
puts on his fixed versions: Razor runs facing forward, Pudge's back is whole, Juggernaut has all his
runs and attacks. That covers Crystal Maiden, Drow Ranger, Earthshaker, Juggernaut, Legion
Commander, Pudge, Razor, Rubick, Skywrath Mage, Spectre's second style, Terrorblade and Windranger,
and their Has bugs and Broken marks are gone. For Crystal Maiden and Rubick the fix covers the
first style; their other styles build from the game's files as before.

The app downloads a fixed arcana the first time you put it on and keeps it. Until the download
finishes, the arcana goes on from the game's files, and the fixed one replaces it on its own. Any
other item you pick for one of the arcana's slots still wins that slot. Terrorblade's arcana in
Catalog → Tools builds from the fixed version too, in the colour you choose.

### Io is checked

Io's items, its arcana Benevolent Companion included, have been played through the builder and
work, so they no longer say Not checked.

### The item builder keeps up

Putting an item on now takes about a quarter of a second, however many you already have on. Before,
every item built all the others again: the thirtieth took twelve seconds and froze the window. The
app stays responsive while it builds, a longer build shows its progress on the bar at the bottom,
and Play waits for the build to finish before it starts the game. A friend's preset with items in
it builds once, not once per item.

Settings → About now credits J0nathan550 for the arcanas. Thank you, J0nathan550.

## 2.12.0

### Arcanas in the item builder

With safe mode off, Cosmetics → Items now offers every hero's arcana along with the rest of their
items. An item that comes in several styles lets you pick the style, and the builder brings its
sounds and voice lines, the hero's portrait, minimap icon and ability icons with it. A few arcanas
are not right yet. Their card says Has bugs or Broken, and before you put one on the window tells
you what goes wrong: Razor walks facing backwards, for example. Io is in the builder for the first
time, its arcana included, and its items say Not checked until somebody has played them.

Items you already picked are built again once after this update, and after any later update that
changes how they are built, so a fix reaches them without picking them again. Thanks to J0nathan550,
who wrote this and played every arcana through it.

### The app in Simplified Chinese

Choose 简体中文 on the first start or in Settings. Hero and item names come from your own game's
Chinese text, and the catalog searches in Chinese and by the original names. Anything new shows in
English until it is translated. Thanks to F21HGG.

### A proxy for downloads

Settings → Download cache now has a field for an HTTP or HTTPS proxy. Test it, save it, and the
catalog, mods and tools download through it; leave it empty to connect directly. The installed
app's own updates still connect directly. When a download fails on the network, the error now
suggests a proxy or a VPN. Thanks to ezvacss.

### A screen reader hears more

A message that pops up, such as a mod installed or an error, is now read out, inside a mod's window
too, and the reader is told which section and which category are open.

### Fixed

- In My mods, a mod whose picture does not load keeps its row the right shape.
- The grey captions, such as the category under a card's name, are a little brighter, so they stay
  readable over the lighter part of the background.
- The style dots on a card sit a pixel further apart, so each one is easier to hit.
- The installed app can no longer be run as plain Node.js or have a debugger attached, and it loads
  only its own code.

## 2.11.0

### A crash no longer leaves half a mod behind

Installing a mod writes several files into the game, and the app now notes each step before it
takes it. If the app closes in the middle, from Task Manager, a Windows update or a power cut, the
next start either finishes the change or takes it back. You get the mod whole or not at all, and
My mods agrees with the game folder.

The app also saves your library and settings in one step. A save cut short used to leave My mods
empty, with your mods listed as somebody else's files. A write that failed halfway, on a full disk
for example, could leave the mod it replaced renamed to .mmtx; the app now puts it back.

### The keyboard reaches everything

The name on a catalog card is now a button: Tab to it and press Enter to open the mod. Install it
from there, and remove it in My mods, without touching the mouse. A window takes the focus when it
opens, Tab stays inside it, and closing it brings you back to where you were. Screen readers now
hear names for the sort, hero and language lists, and stop reading icons out as words like
check_circle.

### The window can only ask for what its buttons do

The app checks every request from its window: where it came from and what it carries. The page can
no longer change the game folder or your Discord account, and the Folder button of a tool opens
only a tool the app installed.

### Each release is tried as an update first

Before a release goes out, CI installs the previous one, gives it a mod and a favourite, installs
the new one over it and checks that both are still there.

## 2.10.0

### Terrorblade's arcana in any colour

Catalog → Tools now opens with Terrorblade's arcana. Point at a colour and the arcana's picture
takes it before anything is built. Install the whole arcana puts it in My mods. The app builds it
from your own game files: the model, the horns, the glow and the ability icons, so you see the
arcana without owning it. If you own it, Own the arcana? Colour only recolours yours.

The kill effect and the arcana's sounds come with the item itself, so the mod has neither. The mod
loads before the catalog's hero mods, so an arcana mod from there does not cover your colour. If a
Dota update changes the files it is built from, the app builds it again in the same colour. To
pick another colour later, use Recolour in its menu in My mods.

### Catalog mods say when a new version is out

When an author replaces a mod in the catalog, My mods marks yours as a new version and offers
Update all. An update keeps the mod's place in the load order, and keeps it on or off as it was.

### The pre-patch mark comes off from the menu

If a mod marked pre-patch works fine for you, remove the mark from its menu in My mods.

## 2.9.0

### Mods load again after Dota's 7 October update

With safe mode off, Dota's 7 October update could stop the mods in your language folder from
loading. Weather and items kept working, the rest did not.

To let mods change items, the app adds its own folder to the list of places Dota reads, and it
copies that list from Dota's own file. The update renamed one line in Dota's file. The copy the
app had written before the update kept the old name, and the game skipped your language folder.

The app now compares its copy with Dota's file at every start and while it is open, and writes it
again when they differ. Opening this version is enough. With safe mode on, nothing broke.

### My mods names the mods a Dota update reached

A mod replaces some of Dota's files with its own copies. When an update changes one of those files,
the mod keeps putting its old copy back, and sometimes a HUD or a screen breaks.

From this version on, the app notes which of Dota's files your mods replace. After the next Dota
update, a mod whose files the update changed or removed gets a pre-patch mark in My mods, and the
banner about the update names it. If something in the game looks off after a patch, start with
those mods. The mark goes away once the mod's author updates it and you install the new version.

### What's new keeps paragraphs apart

This window ran a section's second paragraph into the first, as you could see in the 2.8.0
notes. Each paragraph now stands on its own.

## 2.8.0

Everything the four 2.8.0 betas brought, now for everybody.

### Items: a hero's default items in the look of any of its wearables

Cosmetics → Items lists every hero. Open one, pick a slot and choose any of that hero's
wearables: the default item in that slot takes its look. Only you see it, and no mod file
changes. You can add particle effects on top, one or several: fire, lightnings, frostbloom, snow,
bubbles, sand storm and ghost. Frostbloom and snow do not hold on every model.

Nothing reaches the game until you press Equip. Each item you put on is a row in My mods with its
effects named, and turns off like any mod. A hero's window opens with Sets: Equip the whole set
puts every piece on at once, each as its own row. A piece the builder leaves alone, such as an
arcana, stays in the window, dimmed, with the reason.

### Heroes opens on a grid of heroes

Heroes in the catalog used to be 463 mod cards in one run. It now opens on one tile per hero,
with the hero's portrait, how many mods it has and whether you have one installed. Press a hero
to see its mods. The switch in the toolbar brings the list back.

### The window moves

Every screen was redrawn on new foundations, and things now move to where they go instead of
jumping there. In the catalog the highlight slides to the category you pick, and a mod window
opens out of its card. In My mods a mod you move up or down the load order slides to its new
place, a removed mod folds away, and a pack's contents open instead of popping in. A switched-off
mod is dimmed, so you can see at a glance what the game will load. If Windows is set to show fewer
animations, the app keeps still.

### Shaders, trees and river load first

Slots 02-29 now belong to shaders, trees, river, hero effects, ranged attacks, hero items and
optimization, and every other mod starts at 30. Before, moving a hero mod above a shader could
trade their slots. Moving and dragging now keep a mod inside its own part. If your order comes
from an earlier version, the app lays it out once at start, while Dota is closed: it keeps your
order inside each part and tells you the order changed.

### The anti-cheat notice says what to do

When Dota cannot check the game before matchmaking, it shows a Valve Anti-Cheat window saying your
machine could not be verified, and with mods installed that reads like a ban on the way. Usually
the cause is a damaged install or a Steam that needs a restart. The app now replaces the text of
that window with the steps that fix it: verify the game files in Steam, restart Steam, and turn
mods off with the Mods switch. The text follows the language the game shows, in all 28 of them.

It lives in one file of the app's own, pak64 in the language folder. It is not a mod: My mods does
not list it, the Mods switch leaves it on, and uninstalling the app removes it. If one of your mods
sat in slot 64, it moves to the next free slot.

### Whole-map terrains built for an older map

Some catalog terrains, the TI and Dota+ ones among them, replace the whole map, so each carries
Valve's map as it was on the day it was built. After Valve updates the map, such a terrain can
remove trees, cost frames and get matchmaking refused. The catalog and My mods now mark these
terrains "old map". When the game's map changes, the app switches an old one off once and tells
you. If you turn it back on, it stays on until the next map update.

### 18+ mods stay hidden until you say yes

The catalog marks five mods 18+: explicit hero models. The app asks once whether you are 18 and
want them shown. Until you say yes, they are hidden from the catalog, the search, Recently added
and Favorites. Settings → Catalog has a switch to change the answer. Mods you already installed
stay in My mods as they are.

### Every author of a mod

A mod's window credits everybody the catalog names on it: its authors, the people who reworked it
and the people who sent it in, each linked to their page. Before, it named the first author, and
the other two links opened a page that does not exist.

### Fixes

- Checking the game's files in Steam while the app was open turned your mods off until a restart.
  The app now notices the check and puts its patch back.
- Moving a mod in the load order while Dota or an antivirus held one of its files could leave the
  mod split between two slots, and swapping two mods in that moment could delete one of them. A
  move now happens whole or not at all.
- A settings file saved with a byte order mark, as Notepad saves it, lost every setting on the
  next start, the game path included. It now loads.
- On a first start with no internet and nothing cached, presets could not be listed, shared or
  applied. They work now.
- Next to Minify, My mods showed a yellow warning that contradicted itself even when nothing was
  wrong, and could name the folder "dota_null". It now names the folder the game reads, and warns
  only when your mods are the ones not loading.
- When the wiki answered with a server error for a cosmetic's picture, the app took that for "no
  picture" and showed none for a week. It asks again next time now.
- On a short window, such as a 1366x768 laptop at 125%, the safe mode window cut off its title and
  both buttons. It fits now.
- After switching to English, the sign-in button and the mods switch stayed in Russian until a
  restart.
- A tab pressed right after switching screens could do nothing, and a search typed on another
  screen opened the home screen with no results.
- The download bar stayed on screen after Source 2 Viewer finished downloading.
- A preview paused in its first second started playing anyway. It stays paused.
- Applying a preset with a mod the catalog lists without a file no longer tries to download a file
  called "undefined".
- The support report you send from Settings now says whether download mirrors are failing, which
  tools are installed, and whether item-table changes wait for a rebuild.

### Thanks

h6rd wrote the item builder, and develops it further with TheFleece. Thanks to the testers who ran
the four betas.

## 2.8.0-beta.4

A fourth beta for the testers on the list. Everything in it, and in the betas before it, reaches
everybody with 2.8.0.

### The window moves

Every screen was redrawn on new foundations, and things now move to where they go instead of
jumping there:

- In the catalog, the highlight slides to the category you pick. A chip or a filter slides the
  cards that stay into their new places and fades the rest. A mod window opens out of its card.
- In My mods, a mod you move up or down the load order slides to its new place, passing over its
  neighbour. A mod you remove, or that the search leaves out, folds away and the rows below close
  the gap. A pack's contents open and close instead of popping in.
- A deleted preset folds away, a preset's contents open to their height, and a setting you change
  swaps its value in place.

A drag in My mods drops without an extra animation. If Windows is set to show fewer animations,
the app keeps still. A switched-off mod in My mods is now dimmed, so you can see at a glance what
the game will load.

Apart from the motion, nothing should look different. If something does, tell us in Discord.

### Fixes

- Moving a mod in the load order while Dota or an antivirus held one of its files could leave the
  mod split between two slots, where neither the game nor My mods could find it. Swapping two mods
  in that moment could delete one of them. A move now happens whole or not at all.
- On a first start with no internet and nothing cached, presets could not be listed, shared or
  applied. They work now.
- On a short window, such as a 1366x768 laptop at 125%, the safe mode window cut off its title and
  both buttons. It fits now.
- When Minify builds into the same folder as the app, the My mods banner could name that folder
  "dota_null". It names the right one.
- A preview paused in its first second started playing anyway. It stays paused.
- The support report you send from Settings now says whether download mirrors are failing, which
  tools are installed, and whether item-table changes wait for a rebuild. Those parts were missing
  or showed an error.
- Applying a preset with a mod the catalog lists without a file no longer tries to download a file
  called "undefined".
- When a failed change cannot put a file back, usually because Dota holds it open, the app writes
  that to its log, so a support report shows it.

## 2.8.0-beta.3

A third beta for the testers on the list. Everything in it, and in the two betas before it,
reaches everybody with 2.8.0.

### 18+ mods stay hidden until you say yes

The catalog marks five mods 18+: explicit hero models. The app now asks once whether you are 18
and want them shown. Until you say yes, they are hidden from the catalog, the search, Recently
added and Favorites. Settings → Catalog has a switch to change the answer. Mods you already
installed stay in My mods as they are.

### Fixes

- A settings file saved with a byte order mark, as Notepad saves it, lost every setting on the
  next start, the game path included. It now loads.

## 2.8.0-beta.2

A second beta for the testers on the list. Everything in it, and in 2.8.0-beta.1, reaches
everybody with 2.8.0.

### The anti-cheat notice says what to do

When Dota cannot check the game before matchmaking, it shows a Valve Anti-Cheat window saying your
machine could not be verified, and with mods installed that reads like a ban on the way. Usually
the cause is a damaged install or a Steam that needs a restart. The app now replaces the text of
that window with the steps that fix it: verify the game files in Steam, restart Steam, and turn
mods off with the Mods switch. The text follows the language the game shows, in all 28 of them.

It lives in one file of the app's own, pak64 in the language folder. It is not a mod: My mods does
not list it, the Mods switch leaves it on, and uninstalling the app removes it. If one of your mods
sat in slot 64, it moves to the next free slot.

### Whole-map terrains built for an older map

Some catalog terrains, the TI and Dota+ ones among them, replace the whole map, so each carries
Valve's map as it was on the day it was built. After Valve updates the map, such a terrain can
remove trees, cost frames and get matchmaking refused. The catalog and My mods now mark these
terrains "old map". When the game's map changes, the app switches an old one off once and tells
you. If you turn it back on, it stays on until the next map update.

## 2.8.0-beta.1

A beta for the testers on the list. Everything in it reaches everybody with 2.8.0.

### Items: a hero's default items in the look of any of its wearables

Cosmetics → Items lists every hero. Open one, pick a slot and choose any of that hero's
wearables: the default item in that slot takes its look. Only you see it, and no mod file
changes. You can add particle effects on top, one or several: fire, lightnings, frostbloom, snow,
bubbles, sand storm and ghost. Frostbloom and snow do not hold on every model.

Nothing reaches the game until you press Equip. The bar along the bottom of the window shows what
goes on, and its button reads Equip, Save effects or Back to default. Each item you put on is a
row in My mods with its effects named, and turns off like any mod.

### Whole sets in one press

A hero's window opens with Sets. Choose a set to see its pieces by slot, and Equip the whole set
puts them all on at once, each as its own row in My mods. A set comes without effects: open a
piece to add them. A piece the builder leaves alone, such as an arcana, stays in the window,
dimmed, with the reason.

### Heroes opens on a grid of heroes

Heroes in the catalog used to be 463 mod cards in one run. It now opens on one tile per hero,
with the hero's portrait, how many mods it has and whether you have one installed. Press a hero
to see its mods. The switch in the toolbar brings the list back.

### Shaders, trees and river load first

Slots 02-29 now belong to shaders, trees, river, hero effects, ranged attacks, hero items and
optimization, and every other mod starts at 30. Before, moving a hero mod above a shader could
trade their slots. Moving and dragging now keep a mod inside its own part, and a mod you import
and then link to the catalog moves to the part its category belongs in. If your order comes from
an earlier version, the app lays it out once at start, while Dota is closed: it keeps your order
inside each part and tells you the order changed.

### Every author of a mod

A mod's window credits everybody the catalog names on it: its authors, the people who reworked
it and the people who sent it in, each linked to their page. Before, it named the first author,
and the other two links opened a page that does not exist.

### Fixes

- Checking the game's files in Steam while the app was open turned your mods off until a
  restart. The app now notices the check and puts its patch back.
- A tab pressed right after switching screens could do nothing, and a search typed on another
  screen opened the home screen with no results.
- After switching to English, the sign-in button and the mods switch stayed in Russian until a
  restart.
- The download bar stayed on screen after Source 2 Viewer finished downloading, and froze where a
  failed download stopped.
- Next to Minify, My mods showed a yellow warning that contradicted itself even when nothing was
  wrong. It now names the folder the game reads, and warns only when your mods are the ones not
  loading.

### Thanks

h6rd wrote the item builder, and develops it further with TheFleece.

## 2.7.1

### The project moved to github.com/dota2modmanager

The repository now belongs to an organization with two maintainers, and every change is read by
the one who did not write it before it ships. This version looks for updates and for the
project's notices at the new address, and its GitHub link goes there too. Older versions keep
working: GitHub forwards the old address, so there is nothing for you to do.

The Download button in your Discord status now opens dota2modmanager.com instead of the old page
on GitHub.

### Your Windows user name stays out of the diagnostic report

The report listed the folders it looked at by their full path, and a path inside your home folder
carries your Windows user name. That part is now written as `%USERPROFILE%` (`~` on Linux), so
a report you paste into Discord shows the folder and not who you are.

### Electron 44.4.3

The engine the app runs on moves from 44.3.0 to 44.4.3, with the fixes Electron shipped in
between.

### Thanks

Omkar Nikam wrote the diagnostic report change. It is the second pull request he has sent here.

## 2.7.0

### A beta channel, for the people who asked to be first

A few accounts now get builds before everybody else. If yours is one of them, Settings has a
switch under Discord; if it is not, there is nothing there and nothing to miss. Signing out of
Discord gives up the beta with it.

The list is held in a signed file the app reads on its own, so being added or taken off it does
not wait for an update, and it holds a fingerprint of a Discord account rather than the account.

Staged rollout was dropped here for a good reason: an urgent fix has to reach everybody at once.
This is the other half of that argument, a few people who know they are running what has not been
released yet.

### The Download button works again in the portable build

A portable copy that found an update answered "no update" when you pressed Download, and has
done since 2.3.0. It read which version to fetch once at start-up, before any check had run, so
the answer was always empty. Installed copies replace themselves and were never affected.

### Fonts and cursors stop coming back after you remove them

Since 2.0.0 the app put back any font or cursor that Steam's file check had replaced, and it
decided what to put back by comparing files. A mod that ships some of Valve's files unchanged
looked identical at once: one install logged the same cursor set as "restored after verify" 29
times in August, and removing such a mod could leave its files behind as if they were the game's.

Every font and cursor the app writes is now recorded by its hash. A file holding what the app
wrote is the app's file, and it is no longer mistaken for the game's. A copy installed before this
reports the old way once more, and putting it back writes the record.

### A cosmetic pick, called what it actually is

The window and the site used to say "free cosmetics". That was never quite true, and it hid the
part worth knowing: the app takes the standard item your account already has and draws it with the
look of another one, in its own copy of the game's item table. Nothing is bought, nothing enters
your inventory, and only you see it. Every text now says that instead.

### Every release is scanned, and the result is published

Two false positives reached people before anybody here knew there was something to answer. Each
release is now looked up on VirusTotal by the checksum it already carries, and the verdict goes
into the release notes as a table with a link for every file, whatever it says.

### Smaller things

- The app can be told about another place to download mods from without shipping an update, which
  matters on the day GitHub is unreachable.
- A damaged VPK tree or archive is refused in this app's own words rather than crashing or
  reaching you in a library's.
- A language folder that has to be created is created in one step, so a slow disk cannot leave it
  half made.

## 2.6.12

### A technical release

Nothing in the window looks or behaves differently. This one is about how a release reaches you.
The machinery below was built this week, and it should be tried on a release nobody is waiting for
rather than on an urgent fix.

### A release is installed and used before anybody can get it

Until now CI built the installer and published it in the same breath. Two releases in September
went out with installing broken: every check was green, because nothing had ever pressed the
button.

A release is now created as a draft, which no installed copy can update to. CI takes the installer
and the AppImage from that draft, installs them, and clicks through the app: install a mod, switch
it off, restart, switch it on, remove it, checking the game folder on disk after every step. Only
when both pass does the release become public, for everybody at once.

### Every file of a release can be checked

Each release now carries `SHA256SUMS`, the SHA-256 of every file on it, and a signature for that
list made by the release workflow itself. If you want to be sure the installer you downloaded is
the one this repository built, with the GitHub CLI:

```
gh attestation verify Dota-2-Mod-Manager-Setup.exe --repo TheFleece/dota2-mod-manager
```

Beside it is a list of what the app ships inside it. The README and SECURITY.md show the other ways
to check a download.

### Notices in the app expire on their own

The app can put a dated notice in front of you, and until now one stayed until somebody remembered
to take it down. The thank-you for hanta's video was meant to run for a week in August and was
still on screen in the middle of September. A notice now carries the last day it is shown, and that
one is gone.

### One less pointless request at every start

The app asked GitHub for a settings file that was never published, got a 404 and carried on with
what was built into it. It no longer asks.

## 2.6.11

### Built on Electron 44

The app moves from Electron 43 to 44, and with it to a newer Chromium carrying the last month of
security fixes. Nothing in the window should look or behave differently. Before this went out, a
catalog mod was installed through the window on 44 and landed on disk the same way it did on 43.

### The zip library, updated for a security advisory

adm-zip, which the app uses to read mod archives, had an advisory: when it unpacks an archive onto
disk, it follows links already sitting in that folder, so a crafted archive could write a file
outside it. This app never lets adm-zip unpack onto disk. It reads each file into memory, checks
its path and size, and writes it itself, so no mod you installed could have used the hole. The
fixed version is in anyway, together with a newer YAML reader for the update check.

## 2.6.10

### Matchmaking works again after a Dota update

With mods on, a Dota update could leave the game refusing to queue. Nothing in the app looked
wrong: it reported the patch on, signed and in order.

Dota ships a list of hashes for the files it checks, and it ships a new one with every build.
This app adds one line to that list for the file it edits. What it got wrong was where it read
the rest of the list from: a copy it had saved the first time you turned mods on, which on one
machine was six weeks and a dozen Dota patches old. So after an update it put that old list back,
the client compared its own current binaries against hashes from weeks earlier, and refused to
queue.

It now writes the list the installed build shipped, plus its one line. The saved copy is not read
any more.

**If queueing is still refused after this update:** the old list may still be sitting in your game
folder, and nothing this app does can know what the right one was. Steam, Dota 2, Properties,
Installed Files, Verify integrity of game files puts it back, and takes a minute. The next Dota
patch replaces it too.

### A preset brings back the mods it names

Applying a preset whose mods were no longer installed switched every other mod off, switched on
only the members still there, and said "Preset applied". The card above the button already said
how many of its mods were missing; the button just never did anything about it.

Now the mods the catalog still has are installed first, and then the preset is applied. A mod of
your own that is not on this computer cannot be fetched from anywhere, so the app names it instead
of leaving it out without a word.

## 2.6.9

### Safe mode can be switched off on Linux

It could not before. Pressing the switch answered `dota.signatures not found` and stopped there,
which meant no mod could be loaded by the game at all on Linux.

The file it was looking for does not exist there. On Windows the client keeps a list of hashes in
`bin/win64/dota.signatures` and checks the files it loads against it, so this app has to write its
own line into that list. Valve's Linux build ships `bin/linuxsteamrt64/` with the client, forty
shared libraries and no list at all, and the app treated that as a broken installation rather than
as a different one.

Nothing about it needs signing on Linux, so the patch is simply written and that is the whole job.
The switch also stops showing a warning dot for a list that was never there, and the app stops
re-applying a patch it thought had failed.

Reported with a photograph of the folder, which is what made it obvious.

### Updates have a second source on Linux too

They were supposed to since 2.6.5, and for Linux they never did: the mirror was filled before the
Linux build existed, so it carried the Windows files and nothing else. Four releases went out that
way. Both Linux files are on it now, and a release that leaves any of the six behind fails loudly
instead of quietly.

## 2.6.8

### A preset someone shared with you finishes

Opening a shared preset file installed everything in it, wrote it to your library, and then
stopped one line short of switching the mods on. Nothing said so: the window went on waiting for
an answer that had already failed. The same file split that broke Install in 2.6.5 broke this,
in the same way, and nobody had reported it because reaching it needs a preset file from another
player.

### An action that fails says so

Any failure in the process behind the window used to leave the button it belongs to stuck on
"Installing...", with the reason written only to a log file. That is how a plain error looked
like a hang for two releases. The button now comes back and the reason is on screen.

## 2.6.7

### Installing a mod works again

It did not in 2.6.5 or 2.6.6. Pressing Install did nothing at all: the button sat on
"Installing…", no progress, no error, and nothing was ever written. Every mod, everybody.

The handler behind that button checks one thing before it starts - whether installing has been
switched off from our side, which it never has been. When the process code was split into files
on 6 September, that check moved to one file and the function it calls stayed in another. It
threw on the first line, before anything was downloaded, and the window went on waiting for an
answer that was never coming.

Nothing was damaged by it. No file was written, no mod half-installed. The button was lying
about being busy.

The check now lives in one place that both files are handed, and the tests here register every
one of these handlers for real and call it, instead of reading the files as text and finding
the names all present.

## 2.6.6

### Mods that would not install now install

2.6.5 started checking every archive against the checksum its author publishes, and refused
anything that did not match. Two things then went wrong on the same day, and between them they
took mods away from people who had done nothing.

One mirror was serving old copies. The job that fills it skipped any file already there under
the same name, so a mod its author had replaced kept its old bytes for as long as the name
stayed the same. Twenty-four of them, one since August. Anybody who cannot reach GitHub is
served from that mirror first, got the old file, and the check said no.

And the check said no was the end of it. A download stopped at the first mirror that disagreed,
while three others holding the current file were never asked. That is now the other way round: a
wrong checksum costs that mirror its turn and the next one is asked. All twenty-four mirrored
copies have been replaced as well.

The list itself can also be wrong. It is rebuilt by a bot, and on 10 September it named a hash
for one mod that no copy of that file has ever had - so that mod was refused for everybody,
whatever their connection. When nothing matches, the app now takes what the catalog's own host
serves rather than refusing a mod over a list that has not caught up. What a mirror hands over
still has to match: none of them can give you bytes that GitHub did not.

The app's own updates and the toolchain behind item icons are held to their checksums exactly as
before. Those are pinned here, and a mismatch there is the thing being guarded against.

### And it says so in your own language

A refused download used to report itself as `checksum mismatch for Some Mod.zip`, in English, in
the middle of a Russian interface. It now says the file does not match what the mod's author
published and to try later.

## 2.6.5

### The app keeps working when GitHub does not

Everything here has come from GitHub: the catalog, the mods, the previews, the updates. On
17 August GitHub was down for three hours and none of it worked, and for a good part of the
userbase it is not reachable on an ordinary day either. Every one of those now has a second
place to come from.

The mods themselves: a quarter of the catalog had never reached the copy this app falls back
to. Five categories are stored differently from the rest and the job that fills it walked past
them, so 313 mods (item effects, hero items, creeps, denies and towers) were installable only
while GitHub answered. They are all there now.

The previews: those were fetched straight from GitHub, so a catalog full of empty squares was
what anybody blocked from it saw. A picture that does not arrive is fetched again from the
copy, and if that fails too the tile says so instead of leaving a grey rectangle.

Updates: the app checked GitHub Releases and nothing else. It now falls back to our own copy,
both for the installed build and for the portable one, and goes back to GitHub as soon as it
answers. The manifest and the file it describes always come from the same place, so nothing
can hand over one version's checksum with another version's build.

And the icon toolchain, the 50 MB download behind item pictures for free cosmetics, has a copy
as well.

### It tells you what went wrong

Opening the app with no connection, before it had cached anything, used to put this where the
catalog should be:

    Could not load the catalog: fetch failed

That is Node's phrase for being unable to open a socket, printed at a person. There is now a
screen that says there is no connection, that the mods already installed keep working, and
that the catalog will be back when the connection is. A server that answers badly gets a
different message, because telling somebody to check a connection that works sends them to fix
nothing.

### The catalog is signed, and mods are checked against what its author published

The catalog is read through public proxies for anybody who cannot reach GitHub directly, and
until now nothing proved the list came from its author rather than from whoever was carrying
it. It carries his signature now, and this app refuses a catalog that does not verify.

Mod archives are checked the same way. They used to be trusted the first time they arrived and
compared against that first copy afterwards, which catches a substitution on every download
except the one that matters. The catalog now publishes a checksum for every archive and each
download is measured against it before anything reaches your game folder.

### The window opens at a size your screen has room for

On a 1366x768 laptop, and on any screen with Windows scaling at 125% or 150%, the app asked
for a window bigger than the desktop and got it. The part hanging off the bottom held the
launch bar and the end of every list, and nothing about it looked broken: the list scrolled,
and the rows it scrolled to were past the edge of the screen. Restarting did not help, because
the size was asked for again rather than remembered.

### A crash on some Windows setups

The watcher that notices a Dota update could take the whole app down with it, without an error
and without anything in the log. It happens when the path to your game is a short 8.3 name or
reaches the folder through a junction, which is the sort of thing a moved Steam library leaves
behind. Found by running the tests on Windows for the first time.

### Smaller things

- English users saw a catalog category called "Sound" that should have read "Audio". Thirteen
  translation keys were written twice and two of the pairs disagreed; the duplicates are gone
  and the build now fails if another one appears.
- A preset you share is wrapped in a page that hands it to the app, and that page lived on
  GitHub Pages, so the link would not open for anybody who cannot reach GitHub. New links point
  at dota2modmanager.com. Links you have already sent keep working.
- The site no longer runs an animation on phones that could make Safari give up on the tab
  after a few seconds of scrolling, and it loads pictures sized for the screen showing them.
- The Library said Minify was being left `pak65-67 and pak99` for a release after pak99
  stopped being reserved. It reserves 65 to 67, which is what it now says; a pak99 already on
  disk is still recognised as Minify's and left where it is.

## 2.6.4

### Mods reach the folder the game reads again, if you run the new Minify

Minify v1.14rc7 puts a command of its own in front of Dota in Steam's launch options, so that
pressing Play patches first. Storing that escapes the quotes around its path, and this app read
launch options up to the first quote and stopped there. It lost the `-language` sitting behind
it, concluded nothing was set, and went back to installing into the folder named by the voice
setting - which Dota does not mount while that option is there. Your mods were on disk, switched
on, in a folder nothing reads.

Launch options now parse the way Steam writes them. If your mods went quiet after Minify
updated, they come back on the next start of this app, and nothing has to be installed again.

### When Dota will not start, the Library says why

That same Minify setting is "Run patches upon launch if required", and it is on by default. It
can swallow a launch: if its patch decides your launch options need fixing, it closes Steam and
waits for it, and your launch goes down with Steam. This app is nowhere in that sequence, since
Play here opens the same `steam://` link the Play button in Steam does. It is the window you
have open when nothing happens, though, so it now tells you the wrapper is set, whose setting it
is, and where to switch it off.

### pak99 is back in circulation

Minify merged its English localization into pak66, so it will not write pak99 again and this app
can hand that slot out. A pak99 already sitting in your folder is still read as Minify's and
left alone.

### Colours changed once, then never again

Turn animations off in Windows and the mascot in the title bar worked on the first click of a
session and ignored every click after it. The spin now ends on a clock rather than on an
animation that never runs.

### Deleting mods no longer looks like deleting your presets

Clear out the Mods tab and every preset read "0 mods" above the words "empty (everything will be
switched off)". Nothing had gone: a preset remembers mods rather than installations, which is
what lets a build outlive a reinstall, and the card counted only the ones it could find on disk.
A preset now shows everything in it, with the mods you do not have drawn as outlines.

## 2.6.3

### The interface no longer needs the internet to draw itself

Every icon in the app is a glyph in a font, and that font was fetched from Google at startup
along with the two typefaces. When it did not arrive - no connection yet, a slow or blocked
network, a cache emptied by an update - each icon fell back to the word behind it, and the
window filled up with `campaign`, `shield` and `play_arrow` where the pictures should be.

The fonts now sit inside the app and are read from disk. Nothing about drawing the window
touches the network any more, and the window's content policy no longer permits it to.

## 2.6.2

### Updating no longer asks whether to delete your mods

2.6.1 shipped an uninstaller that asks what to take along with the app - the mods in the game
folder, the app's own data. It was supposed to appear when somebody removes the program. It
appeared during updates as well, with the boxes already ticked, because an update replaces a
version by running the old uninstaller and nothing checked for that.

Nothing was deleted unless the window was confirmed, and cancelling it left everything alone.
But being asked to delete your mods while merely updating is not something anybody should have
to read carefully, and I am sorry for the fright.

Updates are silent again. The questions appear only when the program is being removed from
Windows, and nothing destructive is ticked in advance any more: deleting mods and app data are
now yours to choose, not the app's to assume. Putting the game's own files back stays on by
default, because a game left carrying an edit with the app that undoes it gone is the one
outcome that cannot be fixed afterwards.

## 2.6.1

### Mods now go where the game is actually looking

A `-language` in Steam's launch options outranks the language setting inside Dota. The app did
not know that, so on a machine with one set it did the worst possible thing: it wrote the voice
language back on every start, lost every time, and left your mods in a folder the game never
opens - while telling you everything was fine. Nothing was broken and nothing was lost; the
mods were simply somewhere nothing reads.

It follows the launch option now. If it names a language Dota knows, that folder is where mods
go, and mods already installed move themselves there on the next start. Remove the option later
and they move back on their own. Nothing changes for anyone without one.

This is also what makes running alongside Minify work rather than merely be described: Minify
is what puts the option there, so following it means both sets of mods end up in the one folder
the game reads.

### Everything the app said about Minify, corrected

A machine running the current Minify showed three notices at once that contradicted each other
and the game. All of it was wrong, and all of it is fixed.

Minify records the language you asked it for and the folder it writes to separately - ask for
English and it notes "english" while building into `dota_dutch` - and the app was reading the
wrong one, so it named a folder that exists nowhere and concluded that neither program's mods
were loading while Minify's plainly were. It also offered a button to move Minify's mods into
its own folder, had no wording at all for "the game is reading neither of us", and suggested
setting Minify to Russian, which for anyone whose game is not in Russian would have hardcoded
it there.

`pak99` joins `pak65` to `pak67` as slots the app will not use: that is where Minify writes its
English fix, and 99 was the last slot this app hands out, so a large library would have reached
it first.

### Smaller things

The Library no longer lists `dota_mods` - the app's own folder for free cosmetics - as if it
were a language. A language folder that already exists is left as it is instead of being given
a `gameinfo.gi` it never needed. And moving mods between folders skips anything another program
owns, whichever folder it is pointed at.

## 2.6.0

### Turning safe mode off now explains itself

It used to be one line of file names, and nobody read it. It is a proper window now: what the
app does today - drops its .vpk into a folder Dota already reads, touching nothing of the game -
and what it will do instead, with both files it edits named and what lands in each. Copies of
both are kept before the first write, so switching back puts them back byte for byte with
nothing left behind. Dota wipes that edit with every update and the app writes it back on its
own, which the window now says too. And the sentence that actually decides it: editing game
files counts as unsafe in Dota modding, no ban for it in 8+ years, no guarantees from us.

### Switching tabs, and importing a pile of mods

Opening a tab rebuilt the whole screen from nothing. Coming back to Heroes meant 513 cards
built again and about 90ms of frozen window, every time. Screens are kept now: around 30ms, and
it no longer grows with the size of the category. Each screen also remembers where it was
scrolled to, instead of inheriting the last one's position.

Importing a batch never let go of the app while it worked, so Windows put "not responding" on
the title bar for the several minutes a big pack takes. It hands control back between mods now,
and the bar counts them: "Reading mods 31 / 60" instead of one width until it is over.

### Removing mods

Deleting the file was never the slow part - it takes about two milliseconds. The wait was the
item table being rebuilt afterwards, and a selection paid for it once per mod. It is rebuilt
once for the whole batch now, and the rebuild itself went from 2.6 seconds to under half a
second. Twenty mods removed in about six tenths of a second, where the same twenty were close
to a minute.

### Presets keep what you saved

A preset used to hold the mods it named only as long as they stayed installed: delete one and
it was cut out of every preset, and reinstalling did not bring it back. Presets now remember
what a mod is rather than which copy of it was on the machine, so deleting one leaves the build
alone and installing it again anywhere fills the gap on its own. The card says how many of its
mods are not installed right now.

Free cosmetics are no longer part of a preset. A pick is not a mod - it owns no file and only
exists while safe mode is off - and folding the two together is why applying a build used to
strip whatever courier or weather you had chosen.

### Item pictures come from your own game

The cosmetics picker used to match items against a wiki: rate limited, wrong when two items are
named alike, and nothing at all offline. Almost every picture is already in the game in a form
that needs no decoding, so it now comes from there - correct for your build, instantly, with
nothing downloaded. The few that are stored compressed still fall back as before.

### Alongside Minify

[Minify](https://github.com/Egezenn/dota2-minify) loads mods the way this app does: by naming a
language folder, of which Dota mounts exactly one. So the app now reads Minify's own
configuration, works out which of the two the game is actually set to read, and says so -
including the case where its folder is not one the game reads at all, which is nothing to do
with us.

It also stays out of its way: the pak slots Minify writes are never used, the "disable all
mods" switch no longer renames its files, and its output is not offered in My mods as something
to adopt or delete. Its files are recognised by the marker it packs into what it builds, and
this app leaves a `dota2modmanager.json` naming its own, so either side can tell whose a file
is. Nothing of Minify is moved, renamed or deleted.

Where the two genuinely cannot both win, the app asks: Dota reads one map archive, so a terrain
and a Minify map mod are the same file. Installing one replaces the other, and you now hear
about it first.

### A launch option that overrules everything

Older guides hand out `-language something` freely. While it is there Dota takes both language
settings from it and mounts the folder it names, whatever this app does. The Library says so
now, and where to remove it.

## 2.5.1

### A skin that borrows from another hero comes in whole

The app reads which heroes a mod dresses from the models it carries, and two things fooled it.
A persona lives in a folder of its own - `models/heroes/antimage_female` is Anti-Mage's Wei,
`invoker_kid` is Invoker's Acolyte - so a pack that dresses one hero looked like a pack that
dressed two. And skins hang props from other heroes on themselves: a Clinkz set carries a
Phoenix immortal on its bow, a Sven one wears Disruptor's back piece. That one model counted as
a second hero.

An import that reads as two to four heroes cuts itself into a mod each, so both cases arrived as
two half mods: the bow in one, the hero in the other, each under a name that was half right.

A persona now reads as the hero it belongs to, along with the folder names Dota kept from before
a rename - bard, lanaya, drow, gyro, tuskarr and the rest - and a hero carrying under a quarter
of the leading hero's models reads as lent rather than dressed. Naming and cutting ask the same
question now, so a mod that comes in under the right name also comes in whole. Over 75 mods cut
out of one Skinchanger pack, the number that split themselves goes from three to none.

### The piece an item points at instead of shipping

A mod can point a default slot at one of Valve's own models and still be the author's work: he
repaints that item by shipping its textures, and his entry only ever names the model. Tinker's
Deep Sea Robot back is exactly that, and the import threw the entry away because the mod carries
nothing of the model it names, so the back never appeared on the hero at all.

Such an entry is now recognised by the item folder the mod's own textures sit in.

### Thanks

hanta made a walkthrough of the manager. His channel has a line in About now, beside the version
and the licence.

## 2.5.0

### The day GitHub is down is no longer your problem

On 17 August GitHub was out for three hours. Everything this app reads lives there: the
catalog, the mod archives, the file that recognises mods you installed by hand. The mirrors it
already had are all proxies standing in front of GitHub, so they went down with it. The window
opened, the catalog was empty, and nothing could be installed.

There are two more places to look now, and neither is GitHub. The catalog and its data are
copied onto the app's own site every time that site is built. All 915 mod archives sit in
object storage behind `cdn.dota2modmanager.com`, refreshed nightly. GitHub is still asked
first, because it is the source; the others answer when it cannot.

### A catalog that fails to update no longer disappears

If the app could not fetch a fresh catalog, it used to show you nothing, even with a perfectly
good copy already on your disk from an hour before. Now it shows the one it has and says so in
a line at the top. An old list of mods beats an empty window.

## 2.4.0

### It runs on Linux now

The release carries an AppImage. Make it executable, run it, and that is the whole installation.

Dota's Linux build keeps its mods in the same folders as the Windows one, so nothing about how
mods work changes. What had to learn a second platform is everything around them. The app finds
Steam where your distribution keeps it rather than in the Windows registry: the `~/.steam`
symlink, the XDG folder, the flatpak home, and both spellings of the steamapps directory, which
Windows forgives and Linux does not. It knows the game is running by asking for the process
instead of running a Windows tool. And it tells your desktop that it owns `d2mm://` links, so a
preset somebody sends you opens the app the same way it does everywhere else.

Being straight about how new this is: every change is built and started against a throwaway game
tree on Linux by our own CI, and somebody ran this build on a real desktop before it shipped.
That is a week of Linux against a year of Windows. If something looks wrong, the issue tracker is
the place, and it will be fixed faster than it was found.

### Small things

A Shadow Shaman mod whose folder is spelled `shadowshaman` said it was for "Shadowshaman". It
says Shadow Shaman.

## 2.3.0

### A portable build, for people who would rather not install anything

The release now carries a second file, `Dota-2-Mod-Manager-Portable.exe`. It runs from wherever
you put it, including a stick, and writes nothing into your system.

Portable here means the data comes with it. Your settings, your mod library and the download
cache go into a folder next to the exe, so the same stick on another machine comes up with
everything you already had. If that folder cannot be written to, which is what happens if you
drop it in Program Files, it falls back to the usual place and keeps working.

The one thing it cannot do is replace its own exe. So instead of updating in place it fetches
the new build, puts it beside the old one and tells you it is there. Nothing on your disk gets
rewritten, and the installer version updates itself exactly as before.

### Mods can no longer be installed where there is no game

Somebody moved his Steam library from C to F. Steam left the empty folder tree behind, as it
does. The app checked whether a folder named `dota` existed, decided it had found the game, and
installed forty-three mods into the leftovers. All forty-three were listed as installed. None of
them were anywhere the game could see.

The check is now for Valve's own files, not for a folder name, and it runs in three places: at
startup, where a path that stopped being an install gets replaced by the real one automatically;
in the folder picker; and before a download starts, so a mod with nowhere to go no longer costs
you 300 MB first.

If Dota cannot be found at all, the app says so and installs nothing. It always meant to. The
warning simply never appeared, because the old check called those leftovers a game.

### Small things

The release page could not be updated for a few minutes after 2.2.0 went out, which also left
its own update manifest split across two pages. Both are fixed, and the release now checks
itself before it is called done.

There is a `SECURITY.md` and a `security.txt` now, so anybody who finds a hole has a private
way to report it instead of a public issue.

## 2.2.0

Mostly work you will not see. Update anyway.

### The app trusts the catalog less than it used to

Mods, previews and guides come from a repository this app does not own, and when GitHub is
blocked they arrive through public proxies instead. That path used to be treated as friendly.
It is not, and this release stops treating it that way.

Guide text now passes through a fixed list of allowed tags, so a guide carries words and links
and nothing else. The window refuses to navigate away from its own page. A file name that
arrives with a catalog entry is used as a name and can no longer become a path. The one program
the app downloads and runs, the Source 2 reader, may now only come from that project's own
releases, and the file pinning its version is fetched from GitHub with no proxy in between.

The interface looks the same. Everything above is in the commit history if you want the detail.

### A current browser engine underneath

The app draws its window with the same engine a browser uses, and this one had been left ten
major versions behind, which means two years of published fixes it never received. It now runs
Electron 43, and the installer that ships it was rebuilt from scratch to check nothing broke on
the way.

### Mods follow the speech your game is set to

Dota mounts the folder named after your audio language, and the app used to answer that by
writing "russian" into your game for everyone. Korean speech now puts mods in `dota_koreana`,
Chinese in `dota_schinese`, Russian where it always went. Nothing is asked and nothing about
your game is changed.

English is the one language Valve mounts no folder for, so those mods go to `dota_russian` and
you hear no difference: Steam decides what gets downloaded, Dota decides what gets mounted, and
a folder with no voice pack in it serves mods while the speech keeps coming from the game's own
files. The English-voices switch is gone with it. Set English in Steam, which is where that
belongs.

### The program says who wrote it

A `NOTICE` file, a line in Settings under About, and two additional terms allowed by section 7
of the GPL: keep the credit, and give your version its own name. The licence is unchanged and
the app stays free software. Fork it, sell it, gut it. Say whose it was.

## 2.1.0

Everything here came from what people said after 2.0.

### Drag a mod to where it should load

The arrows moved a mod one slot per press, so getting a mod to load before
thirty others took thirty presses. Rows now have a grab handle. The list rearranges under the
pointer as you move it, the other rows slide out of the way, and it scrolls itself when you
near the top or bottom. Nothing is written to the game folder until you let go.

### Every mod shows its file

A row now prints its own file, named exactly as your mods folder names it, and carrying the
`.off` suffix when the mod is switched off. There was no other way to tell which of forty pak
files belonged to which mod.

### A preset looks like what it holds

A preset used to be its mod names joined by dots, which at eighty mods is a paragraph nobody
reads. It now leads with the covers of the mods in it and a line of counts by category, with
the full list one click away and grouped. A preset of eighty looks the same as a preset of ten.

### The window behaves like a window

Text no longer selects when you drag across a list, and pictures no longer pick up and follow
the mouse. Both used to happen while scrolling, and the second one ended with the app offering
to import the picture you had just dragged off its own card. Text fields still select, and so
does the file name on a mod row, which is the one string there worth copying.

The help menu no longer slides behind the mods when the page scrolls, and it closes when you
scroll away from it.

### The app says where it lives

The help menu now has the site next to the wiki and Discord, in the language the window is
speaking. Nothing in the program mentioned it before.

### A support report that says what is wrong

Same button, same file, same place to send it. Inside, the archive now opens with a one-screen
summary that starts with the verdict: if nothing is wrong it says so, and if something is, it
is named in plain words - the game is not patched, mods are going to a folder the game does
not mount, downloads are failing, the drive is nearly full. A second, full report next to it
carries everything for whoever is going to dig: the whole mod list in load order, the open
windows, the errors the interface reported, the updater and the config.

It also collects more: the two game files our patch edits, Dota's own console log if you have
ever run with `-condebug`, and listings of the app's own folders.

### Fixed

- The pill that says a mod is overruled had its icon sitting crooked next to its own text.
- "How many mods are overruled" was blank in every support report ever sent: the report asked
  for something that does not exist and quietly wrote nothing.
- Update errors were thrown away entirely, which is unhelpful when the report is that it never
  updates. They are still silent for you, and now recorded for a support report.

## 2.0.0

The whole app, rebuilt. Six tabs became four, the catalog was redrawn, and most of the
questions the app used to ask you it now answers itself.

### Four sections instead of six

Catalog, My mods, Presets, Settings. Guides moved inside the mod they explain: open a mod and
the guide is there, on the same card. Tools became what they always were, a category of the
catalog, so they sit in the rail with everything else.

### The catalog, redrawn

- Five columns instead of four, and a card that leads with the picture. Tags say what a mod
  changes; which item slot it fills is a dropdown, because that is one answer rather than a
  set. Both are translated now.
- A mod with several looks shows them as coloured buttons with their names on, and you can
  flip between them on the card itself without opening anything.
- An installed mod wears a green frame you can see from across the grid.
- Heroes is grouped hero by hero, A to Z, and scrolls four times faster than it did.
- Opening a mod takes a third of a second and comes out of the card you clicked.
- Counts are gone from the rail, the tiles and the headings. They were catalog statistics, and
  you came here to install a mod.

### An install list

Click the plus on a card to put a mod aside, keep browsing, then install everything at once.
The list has its own search, so a list eighty mods long is still a list you can work with.
That was the most asked-for thing in Discord: people were installing eighty mods one at a
time.

### It wears the hero you pick

Eight palettes from the catalog's own art, and a little animated mascot next to the logo that
switches between them. Click it and the whole window follows.

### My mods is a list again

A row is a picture, a name, a category and a switch. Everything rarer lives under the right
mouse button: rename, remove, open the folder, change the load order. The order is always
available, not only when something looks wrong.

### Sharing a setup is one button

One Share button opens one sheet: the link is already made and the file is next to it. It
says what each of the two carries, so nobody sends a link expecting it to include a mod that
is not in the catalog.

### It stopped asking about languages

The app no longer touches Dota's text language, keeps the voices Russian by itself, and puts
mods where the game actually looks for them. If your mods were stranded in another folder from
an older version, they move over on the first start. English voices are a single switch in
Settings, and turning them on leaves every mod in place.

### It survives a Dota patch

The app notices a game update when it lands rather than at the next start, and puts back what
the patch wiped. While Dota is running it does not write to the game folder at all: it says so
and waits for you to close the game.

### All of the change, or none of it

Installing, importing, switching and deleting now write to the game folder as one transaction.
If anything fails halfway, everything goes back to how it was, including the files that were
displaced to make room.

### Downloads that finish

Several mirrors instead of one, a download that resumes where it stopped, and a checksum on
what arrives. A half-finished file in the cache is re-fetched instead of installed.

### It puts back what Steam's file check takes away

Verifying game files in Steam removes the patch, the item table, the voice setup, fonts and
cursors. The app notices and restores all of it without asking.

### It reads the game rather than guessing

- Item pictures come from Dota's own files, so anything Valve adds appears without an app
  update and without downloading a 48 MB wiki dump.
- A mod that came with no picture gets one out of itself, from the art the author packed
  inside it.
- The app asks the game which items a mod replaces and who wears them, so a mod is named by
  what it actually does. A "bundle for 8 heroes" turned out to be one hero.
- A mod whose files are supplied by another mod is marked covered, and the app tells you which
  one the game is loading. It decides that by comparing the files themselves, so two mods that
  happen to carry the same stock file are not accused of fighting.
- A folder of loose game files can be turned into a mod, and a mod can be unpacked back into a
  folder. Drag a folder onto the window and it just works.

### Fixed

- **Favouriting a mod could stop installs from working.** Saving any setting made the app
  forget it had found Dota, so the catalog claimed the game was not installed and every
  install refused until you restarted. Present since 1.15.0.
- An archive can no longer lie about its size to make the app unpack a bomb, and a file inside
  an archive can no longer be written outside the folder it was meant for. That applied to any
  archive the app accepts, including a preset somebody sends you.
- Chips on a card stay on one line instead of pushing the card's own layout apart.
- After moving between screens, cards and buttons could stop responding. The app now waits for
  a screen to exist before wiring it up.
- My mods no longer breaks when there are files in the mods folder that the app did not put
  there.

## 1.15.0

### You decide which mod loads first

Dota mounts mod files in order, and the first copy of a shared file is the one you see. The
app used to work out who covered whom by comparing what every mod ships, then offer to swap
the two. It got that wrong far too often: two mods that happen to carry the same stock
texture are not fighting over anything, and a badge telling you a working mod is "covered"
helps nobody.

All of that is gone. The Library lists mods in the order the game loads them, and every row
has arrows. Move a mod up and its version of any shared file wins. No warning before an
install, no badge to decode, no button promising to sort it out for you.

### A file you put in the mods folder yourself is a mod

Such a file used to sit at the bottom of the Library as a row reading `pak90_dir.vpk`, with
an empty square where a picture goes and nothing you could do about it.

- The app reads the file and names it after what is inside, next to the portrait of the hero
  it turned out to be for.
- **Adopt** takes in any mod file now, not only the ones the catalog recognises. A file
  nobody has a name for joins your library as an import.
- A file byte-identical to a mod you already have is marked as a copy, so you can delete it
  instead of keeping two rows for one mod.
- Data volumes (`pak90_000.vpk`) belong to their index. They no longer show up as separate
  rows you cannot name or act on, and deleting the mod takes them with it.

### Sets, arcanas and item mods arrive with a name and a picture

The app knew where Dota keeps hero models and missed where it keeps cosmetic items:
`models/items/<hero>`, `materials/models/heroes` and the econ particle folders. A set or an
arcana therefore came out with no hero, no name, no category and no picture. All of those
read correctly now, down to which slots the set covers.

It also treated every spelling of a hero folder as a separate hero, so a single-hero skin
could claim to be a bundle of three and offer to split into parts that make no sense.
`crystalmaiden` and `crystal_maiden` are one hero again, and so are `nyx` and
`nerubian_assassin`.

### Presets

- A preset link used to vanish the moment your build held one mod of your own, with nothing
  said about why. It now carries the catalog mods and names what it had to leave behind, so
  you know to send the file for those.
- Mods arriving inside a shared preset get what a file you drag in gets: a name from their
  content, their item blocks lifted out, a split when one file holds several heroes.
- **Update** overwrites a preset with whatever is enabled right now, and the pencil renames
  it. Retyping the name exactly used to be the only way, and a typo quietly left you with a
  second preset.
- Drop a `.d2mm` anywhere in the window and it opens in Presets. Drop a `.vpk` anywhere and
  it imports. The tab you happen to be standing on no longer decides.

### Fixes

- Safe mode left Dota asking you to verify your files, with matchmaking refusing to start:
  the opposite of what safe mode is for. Switching it on puts back the one game file the app
  edits, and the app rebuilt that file one tab character shorter than the copy Dota ships.
  It still loaded, so nothing looked broken, but it no longer matched the signature Dota
  checks it against. The app now rebuilds the file exactly, verifies it against Dota's own
  signature list before writing it, and repairs a bad copy it saved earlier. When it cannot,
  it says so and points you at Steam's file check rather than leaving you to guess.
- Sharing a preset counted nine mods you had installed from the catalog as your own: it
  packed them into the file whole and left them out of the link. Five catalog sections list
  their mods in groups (creeps, towers, hero items, item effects, creep deny) and the app
  read only the ungrouped ones. A build that came out at 111 MB is half a megabyte now.
- Switching a mod off, or turning everything off with the master switch, cost imported mods
  their name, their content tag and their picture until you switched them back on. The app
  looked for a mod's file under its plain name, and a switched-off mod is renamed on disk.

## 1.14.3

### Fixes

- After Dota updated, safe mode left the game asking you to verify your files, and
  matchmaking would not start. Turning safe mode on rebuilds Dota's list of file
  signatures, and the app rebuilt it from a copy saved before the update: the list then
  described the older build instead of the files on your disk. Turning safe mode back on
  reapplied that same old copy, which is why only Steam's file check cleared it. The app
  now refreshes its copy whenever the game updates, and changes nothing in the list but
  its own line.

## 1.14.2

### Fixes

- A mod exported for someone else, or shared inside a preset, carried its models but not
  the item-schema blocks that give it effects and icons: the same blocks the app lifts on
  install and keeps on the record. It now carries a compact copy of them, read back the
  same way on the other side.
- Adopting a mod file another tool had already dropped into the mods folder skipped that
  same step: it became a library record, but its item blocks stayed unread and its effects
  never showed up.

## 1.14.1

### More cosmetics with a picture, fewer library rows with none

- Not every cosmetic's picture is filed under the name the game uses: some (couriers with
  their own wiki page, mostly) are illustrated with a plain screenshot under some other name
  entirely. The app now asks the wiki's exact page for its picture directly, instead of only
  ever guessing a file name.
- A "Loading Screen" or "Versus Screen" cosmetic with no picture of its own now falls back to
  its outfit's picture, for when the outfit has one and that exact screen doesn't.
- An imported mod recognised as skinning one hero shows that hero's own portrait instead of
  an empty box in the Library. An unmatched cursor set or an unsplit multi-hero import get a
  stand-in picture too, instead of nothing.

## 1.14.0

### A support report, one file instead of a round of screenshots

Settings has an **Export report** button now. It writes a single .zip: Dota's path and
language settings, the app's own settings, the installed mods, the patch state, a listing of
the mod folder's files, and the app's recent log. Send that instead of a screenshot and a
copy of your settings.json.

- The app now keeps a small log of its own on disk outside of testing too, so a crash you
  can't explain still leaves something to look at.
- Your Discord name is the only personal detail in the report, if you're signed in - no id,
  no picture, and the sign-in token was never saved to begin with.

### Fixes

- The three HUDs 1.13.0 said the wiki had no picture for now have one: Liquipedia keeps
  pictures for a few dozen looks Fandom never got, `Battle Pass 2022 HUD` among them, and
  the app asks it once Fandom has come up with nothing at all.

## 1.13.0

- **What's new, in the app.** The app updates itself in the background, so you used to be
  handed a new version with no idea what moved. Now it shows the changes once after an
  update, and Settings has a button to read them again.
- A shared preset link now opens a page that shows the whole build with pictures before
  anyone is asked to install anything.
- The catalog has a **Favorites** filter, the one the cosmetics already had. It shows what
  you starred without leaving the category.

### Fixes

- Cosmetics the wiki files under another spelling stayed blank tiles: the game writes
  `Aghanim's Labryinth 2021 HUD`, and it calls two HUDs a `Hud Skin` where the wiki does
  not. The app now asks the wiki which file it keeps such a look under. Three HUDs stay
  blank because the wiki has no picture for them at all.
- A mod whose preview is a video showed an empty box in the Library. You get its first
  frame, and a mod installed without a picture borrows the catalog's.
- Installing a pack dropped the picture of any mod that comes in several styles.

## 1.12.0

### Mods that share files now stack instead of fighting

Install a hero set and a separate item mod for the same hero, and both stay on. The one on
top supplies the files they share, so item mods from the catalog can be worn over a set.

- The Library says who is on top and who is covered, and a **Move up** button swaps the two.
- A fresh install goes on top of whatever it overlaps.
- The old warning claimed only one mod of the pair would load and told you to switch the
  other off. That was wrong.

### Fixes

- Mods shipped as several VPK volumes kept the packer's own file names for the data
  archives, which left half the mod under a name the game never mounts. Every volume now
  moves to the app's slot together with its index. This is what put files with a leading
  `!` in the mods folder.
- Deleting a cosmetic left the green "installed" badge on its catalog card until the next
  restart.
- Cosmetic pictures could go missing for a week: one refused request to the wiki was
  remembered as "no such picture". Only a real 404 counts now, and requests go out in small
  batches. Names the wiki spells its own way (`Mega-Kills: Axe`, apostrophes) are found too.

### Cosmetics work like the rest of the app

- Favorites and search show them, in a section of their own.
- Clicking one opens its page instead of installing it on the spot.
- The Library gives them a select-all, a count and a disable-all of their own, and the bulk
  bar takes them.

## 1.11.0

- Ctrl + wheel now looks at what the cursor is over: the title bar, the status bar and the
  category rail resize themselves, everything else scales the content.
- Every scale lives in Settings: one slider for all of it, plus a per-part block for the
  content and the three panels.
- The tab strip scrolls and swipes, so no tab is out of reach at a large scale.
- Packs export as a single .vpk file.
- Fixed: the panel grips did not drag at all, and scaling with the wheel shuddered.

## 1.10.0

- Set Dota's own text and voice language from the app.
- Mods follow the game's audio language folder after Dota's 2026-07-24 update, which stopped
  mounting made-up language folders.

## 1.9.1

- Fixed the Discord status icon and the master mods switch.

## 1.9.0

- Discord Rich Presence: your friends see the app while it is open.
- Privacy policy and terms pages.

## 1.8.1

- Sign-in moved to the title bar, and copying a preset link no longer opens a dialog.

## 1.8.0

- Share a preset as a `.d2mm` file or as a link, and sign in with Discord to put your name
  on the builds you share.
- Multi-volume imports fold into one VPK on the way in.
- Conflict detection stopped counting the filler assets every mod carries, so it only warns
  about real overlaps.
