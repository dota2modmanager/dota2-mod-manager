# Wards, couriers, creatures and the map

Not everything is a hero's set. The rule is the same, a mod replaces files, but these have their own
traps.

## Wards

- The observer and the sentry share one model; the sentry wears another material group. The game
  looks the group up by the `skin` value in `npc_units`, so the group is **named `1`**, as in the
  default ward and every ward item. Under any other name the sentry looks like the observer.
- Parts only one of the two should show are hidden in that group's materials.

## Couriers

The default courier is four models: `donkey`, `donkey_wings`, `donkey_dire` and `donkey_dire_wings`.
Replace all four, or the courier changes back with the side or in flight. Take the order of its
animations from the game model's `m_localSequenceNameArray`, which includes hidden ones
(`@donkey_run`), not from `m_localS1SeqDescArray`.

## Creatures

`modkit clips` works for heroes. For a creature's model (Roshan, creeps) check yourself that your
build keeps the game's sequence names, order, activities and weight masks; the doctor reports
numbers that differ.

## The map

- **A themed map that ships with the game is a layer over `maps/dota.vpk`**, not a whole map: it has
  no navigation grid, height data or world physics. Built from the layer alone, heroes cannot walk
  and the camera drifts. Start from the full `dota.vpk` and put the themed files over it.
- The map goes to `game/dota_<language>/maps/dota.vpk`. Check where an import put it: if it became a
  numbered `pakNN`, copy it there by hand.
- Lights and effects placed on the map are entities in `*.vents_c`. Read and write their KV3 with
  `mm-cli kv3-tree` and `kv3-put`; the number types 17 and 18 are the doubles 0 and 1, not integers.
- **One tint and one tiling per ground texture**, in every material that uses it, or a straight seam
  runs where two materials meet.
- Damaged towers are their own models (`props_structures/default/<side>_tower002_dest_lvl1` and
  `lvl2`). A tower's attack stages are a single frame in the game's clip: to animate them, add
  frames.
- A decompiled map prop lists `bindpose` last and writes `_endState`; fix the order and names, or
  the doctor reports the sequence numbers.
- Never compile one addon twice at once: the dependency checksums break.

## Pictures and size

- A mod's cover in Dota 2 Mod Manager is a picture from `panorama/images/econ/` inside the VPK.
  `resourcecompiler -r` builds it from a stylesheet that names it as a `background-image`.
- A texture whose side is not a power of two crashes `resourcecompiler` (`GenerateMips`) and leaves
  the old `.vmat_c` in the addon. Delete compiled files before rebuilding.
