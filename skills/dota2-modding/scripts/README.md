# Helper scripts

Each says how to run it in its first lines. Blender scripts run with `blender -b --factory-startup --python
<script> -- <args>`.

| Script | Runs in | Does |
|---|---|---|
| `kit.py` | Blender | models in the game's units from a script, painted and baked into one texture ([custom-models.md](../references/custom-models.md)) |
| `sculpt.py` | Blender | solids that melt into one another, armour grown out of the hero's body, baked into a light mesh ([sculpting.md](../references/sculpting.md)) |
| `measure.py` | Blender, or Python with numpy | where bones stand and move, which bones each part hangs on, where hands hold a weapon, a plain picture of a glb |
| `icon.py` | Blender | item icons, ability icons and portraits out of your models ([ui-pictures.md](../references/ui-pictures.md)) |
| `film.py` | Blender | a `.webm` out of pictures: hover video, menu background ([ui-pictures.md](../references/ui-pictures.md)) |
| `fx.py` | Python | particle effects of your own ([effects.md](../references/effects.md)) |
| `synth.py` | Python with numpy | sounds from numbers ([sounds.md](../references/sounds.md)) |
| `voice.py` | Blender | a hero's voice lines said by another throat ([sounds.md](../references/sounds.md)) |
| `font.py` | Python | letters changed or drawn into a font ([cursors-fonts.md](../references/cursors-fonts.md)) |
| `uv_cut.py` | Blender, then Python | hides part of a body through its translucency map |
