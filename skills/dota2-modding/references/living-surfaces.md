# Surfaces that move, parts that turn

Lava that creeps over armour, electricity under the skin, a veined glow, rings that spin. None of it needs a clip
of its own or Valve's compiler.

## A picture that flows over the model

The material draws a second picture, the **detail**, over the colour map and moves it by a formula of the game's
clock. Four things decide how it looks:

| What | Where | Advice |
|---|---|---|
| The picture that flows | `g_tDetail` | Thin bright veins on black, and it has to tile: a seam runs over the hero otherwise |
| Where it shows | red of `g_tMasks1` | Cracks, edges, runes. Over the whole body it hides the shape |
| How strong | `g_flDetailBlendFactor` | 0.3 to 1. Valve goes to 4 for lightning |
| How large | `g_vDetailTexCoordScale` | 2,2 or 3,3 for fine veins, 0.6 for broad clouds on a blade |

The formula cannot be written with `modkit`, and `modkit material` does not list it. It comes along when you copy a
material that has one, so **choose the game's material by its motion** and change the rest:

| Material (under `materials/models/heroes/`) | How it moves, in pictures a second |
|---|---|
| `shadow_fiend/wings_color` | slow drift, 0.10 and 0.02 |
| `shadow_fiend/arms_inferno_color` | the same way, twice as fast |
| `shadow_fiend/wings_arcana_color`, `invoker_kid/invoker_trainer_dragon` | along v, 0.2 |
| `enigma/enigma` | slantwise 0.07 and -0.19, and its strength pulses |
| `invoker_kid/invoker_sprite_exort` | fast along u, 0.7: a flame |
| `invoker_kid/invoker_sprite_wex` | stands still and flickers |
| `storm_spirit/storm_spirit_base` | electricity: 0.3, its direction sways, its strength trembles |

```
modkit material materials/models/heroes/shadow_fiend/arms_inferno_color.vmat --as materials/mine/veins.vmat \
  --texture g_tColor=materials/mine/armour.vtex --texture g_tMasks1=materials/mine/armour_masks.vtex \
  --texture g_tDetail=materials/mine/veins_flow.vtex --set g_vDetail1ColorTint=1,0.12,0.1,0 \
  --set g_flDetailBlendFactor=0.9 --out work/mod
```

Give your model that material with `mesh --material`, or a model of the game with `repoint`.

- **Replace every picture of the donor's**, its normal map and `g_tMasks2` too. They are painted for another model.
- **`g_tMasks1` holds four masks.** Green, blue and alpha are diffuse warp, metal and self-illumination: a picture that is
  white all over makes the model glow and turn to metal.
- **Some donors have no `g_vDetail1ColorTint`**, and `modkit` says so. Put the colour into the picture.
- **What a formula drives, `--set` does not change:** the strength of `enigma`, `invoker_sprite_wex` and
  `storm_spirit_base`. For a steady glow take another donor.
- **Look at the switches.** With `F_ALPHA_TEST = 1` the material cuts holes by its translucency. Without
  `F_USE_STATUS_EFFECTS_PROXY` stuns and ultimates do not tint that part.
- **Slow reads as rich.** 0.05 to 0.2 on armour. Faster is for flames and lightning.
- **A hero who has this already** needs only a new mask: Storm Spirit's electricity went into our own patterns on his skin by
  replacing `g_tMasks1`. Keep the alpha where his eyes are, or they go dark.

A still picture from `modkit look` does not show motion. Judge the speed in the game.

## Shine without motion

Shimmer as he turns comes from light, not from a formula: `F_SPECULAR_CUBE_MAP` with metal in the mask, a tight highlight
(`g_flSpecularExponent` 32) and a cold rim (`g_flRimLightScale` 1 to 3). Dark armour needs these most: without them
it is a black hole on the map. Metal in the mask with no cube map is black ([recolor.md](recolor.md)).

## Parts that turn by themselves

- **Find a bone of the body that carries little**, and that the clips move, not the cloth: a ring of drums hung on one
  bone and turned in each clip, orbiting shards on the bones of wings nobody saw, a floating head on the head's bone.
- **Turn it in every clip**, with `"*"` and `spin` ([animations.md](animations.md)). A clip you forget stops the ring.
- **Two parts that turn apart need two bones.**
- **Make it part of the blow.** A ring that spins the same while he stands and hits looks glued on. Keep the swing plain,
  though: rings that flew off and came back were asked out.

## Effects that go with it

- **Same colour, same places.** Embers or sparks where the veins glow, born on the model (`C_OP_LockToBone`), few and small.
- **Bands that flow:** `ribbon(..., scroll=220)` in `fx.py` moves the picture along the trail. Soft ends, two
  ribbons at different speeds, one of them backwards: that is fire or lightning instead of a stripe.
- **Shape by pictures.** A tongue of flame, a swirl and a rune drawn as soft pictures gave a wall of fire and a
  tornado. Models in the same place were refused ([hero-skins.md](hero-skins.md)).
- **Red in an ultimate** is a status effect with a colour warp (`modkit warp`, [recolor.md](recolor.md)), and it needs the
  proxy switches in each material he wears.
