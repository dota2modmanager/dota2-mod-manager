# A whole skin for a hero

What we learnt from full sets built for several heroes and judged in the game by the person who asked for
them. Most went through three to nine versions; this page is what the later versions did differently. How to
model is in [sculpting.md](sculpting.md) and [custom-models.md](custom-models.md).

## Before the first model

- **Agree on a picture.** Ask for two or three skins they like and name what these share: the silhouette, how
  many colours, how much burns or glows. "Like this author's" meant new shapes to one person, and a recolour
  was not what they wanted. Offer a few rough sketches on the hero's own body and let them pick.
- **One dark mass, one accent.** The sets people liked have a dark silhouette and a single bright colour that
  the costume, the hands and the spells share.
- **Find the hero's real files.** `modkit look --hero <hero> --out a.png` prints the model the game uses. Shadow
  Fiend's is `models/heroes/shadow_fiend/shadow_fiend.vmdl`; `models/heroes/nevermore` is an old one nobody sees, and
  `modkit model nevermore` still reads that one. His effects do lie under `hero_nevermore`.
- **Build for slots the hero wears.** The game shows a slot's model when a default item names it. A `wings` model
  that no item names never appeared; the wings went into the shoulders' model.
- **List what hangs on which bone** (`scripts/measure.py weights <glb>...`). The second weapon of a pair can be part of
  another slot, a scarf can lie in the shoulders. The slot's name does not tell.

## What gets sent back

| They said | What it was | What passed |
|---|---|---|
| "like plasticine" | smooth shapes in one flat colour each | one 2048 texture with baked shadows, light edges, grain |
| "all angular" | low-poly shards everywhere | smooth convex plates with a chamfer, in rows |
| "what is that behind the back" | a halo ring, a crown that turns, balls in the air | nothing that floats without a reason the eye can see |
| "the cape makes no sense" | strips, stacked panels | one whole cloth with a clean hem |
| "sausages" | separate fingers | one glove, its parts melted together |
| "it lags" | poses that snap from one to the next | eased motion |
| "a mess of confetti" | many bright effects on a small creature | few and dim on couriers, wards and creatures |
| "unfinished" | a hero's set without an effect on the hero | energy in the hands, embers or smoke on the body, one colour |

Paint over Valve's own body does not hide its shape: spikes stay spikes. Change the mesh.

## Hair, beards, faces

- **Start from hair of Valve's.** We sculpted one hero's hair again and again: a cap, ropes, slicked back, long sheets. Each
  was refused, and the hair of one of his own sets, taken as it is, was accepted at once. `modkit sheet models/items/<hero>`
  shows what there is.
- **A beard of your own** is thick carved locks in three layers, built anew. Thin strands bent into place look
  crumpled however long you bend them. Look from the side before you show it.
- **Keep the hero's face** unless they ask for a mask. A helmet without a face was refused.
- **What sits on a face turns with it.** A head can be drawn at another angle than the skeleton holds it (7
  degrees on one hero), and the game turns it back. A moustache placed on the picture in Blender slid off in the game.
  Check on the model opened from the finished VPK.

## Clothes

- **Layers share weights.** Coat, belt and bow that lie on each other take their weights from one surface, or they
  cut through each other in every step. This took one robe from 51 points of skin showing to 13.
- **A skirt hangs on the root,** with little of the thighs: 13% held, 42% threw the hem up to the belt on the run.
- **A belt follows the small of the back,** not the chest: the chest leans over the waist in the idle and pulls it.
- **Ornaments on cloth are laid on it:** count their points off the cloth's surface, give them its weights, tuck the
  upper end under the belt. Flat plates beside it stood in the air as soon as he moved.
- **A trim belongs to the cloth.** Fur or piping as a tube along the edge stands off like a hose. Paint the band by its
  distance to the edge and swell the vertices under it.
- **An ultimate stretches him.** Look at it first when you hunt for skin that comes through, then at the run.
- **Skin cut out under a dress** ([recolor.md](recolor.md)) leaves holes when the player wears another set. Say that the
  mod is for the default items.
- **Turned-out faces are invisible.** A drum without its skin was one flipped sheet. In Blender switch on backface
  culling for the last look.

## Motion

- **Simple attacks.** Leaps, spins and things that fly round him were asked out again. People want a clear
  swing in the new weapon's manner.
- **Read the moment of the hit** and where the projectile leaves from (the attachment point). A kick does not work when
  the bolt comes out of the right wrist.
- **The same pose at each end of a loop,** and no joint that jumps: print the largest turn between two frames and look
  at whatever stands out.
- **A prop shown on the hero page alone** was tried with a folded mesh, turned with the hero and appeared in an
  ability's copies of him. We took it out.

## Effects

- **Hang them on a model you ship or on the hero's ambient effect**, at a point on the right bone.
- **They follow turns too.** `C_OP_PositionLock` holds the place alone; with `m_bLockRot = true` (`lock_turn=True` in
  `fx.py`) they turn with the point. What is born on the body needs `C_OP_LockToBone`.
- **Redo an ability whole.** New layers over Valve's recoloured ones look like two mods. Empty Valve's
  children, keep the top effect that carries flight and control points, and hang yours in it.
- **Flames, smoke and sparks, not models.** A black ball over a blast, a tornado of ribbons and a wall of thorns, all
  built as models, were refused.
- **Projectiles have second files.** One hero shoots another effect once he has souls, and the light on the ground comes
  from the root file's `C_OP_RenderDeferredLight`, which a recolour of the children leaves alone. Look for both.
- **Abilities told apart by colour stay so.** Three orbs in one red are one orb to the player.
- **Nothing of yours where Valve draws the hero's own slot.** Some effects render a slot's model (wings in a
  cast): after you replaced it, your model stands there as well.

## Pictures

- **Icons come last,** from renders of the finished model. Ask whether they want them: some want the skin
  without changed icons, so build two VPKs from the same folder.
- **Portraits are a question of their own.** They were asked out of three sets.
- **The hero page's backdrop** is in `panorama/styles/hero_loadout_background_images.vcss_c`, a rule per hero
  (`.<hero> #HeroLoadoutBackgroundImage`), and the style sheet can move (`@keyframes`). It is one file for every hero:
  two mods that change it overwrite each other, and a patch with a new hero needs it made anew.

## Before you call it done

1. `modkit doctor`. Compare with the same hero's plain model when it reports something you did not touch: some of
   Valve's own taunt clips are reported too.
2. `modkit look` from the front, the side and the back, in idle, run, attack, each cast, death.
3. The game, twice: the hero page and a demo match. They are different tests. Cloth moves only in the match, a
   texture put under Valve's name showed in the match and not on the page, and a picture does not prove an effect.
4. Say which of these you did. A set that is clean in the doctor and in every picture still came back from the game:
   he ran too fast, his wings were missing, his projectile was red.
