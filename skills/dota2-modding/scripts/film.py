"""Pictures into a .webm the game plays: a hover video, a menu background. Blender brings the encoder.

    modkit look x.vpk --hero axe --clip loadout --frames 120 --size 512x512 --out work/frames
    blender -b --factory-startup --python film.py -- work/frames work/src/panorama/videos/heroes/npc_dota_hero_axe.webm 256x256

Frames are taken in the order of their names at 30 a second. Without a size they keep their own."""
import os, sys

import bpy

folder, out, *size = sys.argv[sys.argv.index("--") + 1:]
names = sorted(f for f in os.listdir(folder) if f.lower().endswith(".png"))
if not names: sys.exit(f"no .png in {folder}")
scene = bpy.context.scene
first = bpy.data.images.load(os.path.abspath(os.path.join(folder, names[0])))
w, h = map(int, size[0].split("x")) if size else first.size

strips = scene.sequence_editor_create().strips
strip = strips.new_image("film", os.path.abspath(os.path.join(folder, names[0])), 1, 1, fit_method="ORIGINAL")
for n in names[1:]: strip.elements.append(n)
strip.frame_final_duration = len(names)
# the strip keeps the frames' own size: it is brought to the film's, covering all of it
fit = max(w / first.size[0], h / first.size[1])
strip.transform.scale_x = strip.transform.scale_y = fit
# the pictures as they are, with no film look over them
scene.view_settings.view_transform = "Standard"
scene.sequencer_colorspace_settings.name = "sRGB"

r = scene.render
r.resolution_x, r.resolution_y, r.resolution_percentage, r.fps = w, h, 100, 30
scene.frame_start, scene.frame_end = 1, len(names)
if hasattr(r.image_settings, "media_type"): r.image_settings.media_type = "VIDEO"   # Blender 5
r.image_settings.file_format = "FFMPEG"
r.ffmpeg.format, r.ffmpeg.codec = "WEBM", "WEBM"     # VP9
r.ffmpeg.constant_rate_factor, r.ffmpeg.gopsize = "HIGH", 30
r.ffmpeg.audio_codec = "NONE"
r.use_file_extension = False
r.filepath = os.path.abspath(out)
os.makedirs(os.path.dirname(r.filepath), exist_ok=True)
bpy.ops.render.render(animation=True, scene=scene.name)
print(f"{out}: {len(names)} frames, {len(names) / 30:.1f} s, {os.path.getsize(r.filepath) // 1024} KB")
