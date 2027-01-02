"""An item's icon out of its model, lit and laid on a grey plate as Valve's are:

    blender -b --factory-startup --python icon.py -- weapon.glb out.png [--size 256x170] [--turn 0]
            [--tilt 12] [--roll 0] [--glow 255,140,30] [--fill 0.9] [--plate no]
            [--ground 20,30,60] [--share 0.6,1]

Several models of one hero go in one picture: body.glb,head.glb,staff.glb. `share` frames only that part of
the height (0.6,1 is the head and the chest, for a portrait), `ground` is a lit backdrop of that colour,
for portraits and ability icons, which have no plate. `turn` goes round the model (0 is a hero's face), `tilt` looks down on it, `roll` lays a long weapon across the corner.
Put the picture at panorama/images/econ/heroes/<hero>/<slot>.png in the source folder."""
import math, os, sys

import bpy
from mathutils import Matrix, Vector

args = sys.argv[sys.argv.index("--") + 1:]
args[1] = os.path.abspath(args[1])     # Blender takes a bare name for the root of the disk
opt = {args[i][2:]: args[i + 1] for i in range(2, len(args), 2)}
width, height = map(int, opt.get("size", "256x170").split("x"))
get = lambda k, d: float(opt.get(k, d))

bpy.ops.wm.read_factory_settings(use_empty=True)
for f in args[0].split(","):
    bpy.ops.import_scene.gltf(filepath=os.path.abspath(f))
scene = bpy.context.scene
deps = bpy.context.evaluated_depsgraph_get()
points = []
for o in scene.objects:
    if o.type == "MESH" and o.visible_get():
        e = o.evaluated_get(deps)
        points += [e.matrix_world @ v.co for v in e.data.vertices]

if "share" in opt:
    low, high = (float(x) for x in opt["share"].split(","))
    bottom, top = min(p.z for p in points), max(p.z for p in points)
    points = [p for p in points if low <= (p.z - bottom) / (top - bottom) <= high]

a, t = math.radians(get("turn", 0) - 90), math.radians(get("tilt", 12))
back = Vector((math.cos(t) * math.cos(a), math.cos(t) * math.sin(a), math.sin(t)))     # from the model to the eye
turned = back.to_track_quat("Z", "Y").to_matrix() @ Matrix.Rotation(math.radians(-get("roll", 0)), 3, "Z")
flat = [turned.transposed() @ p for p in points]
low = [min(p[i] for p in flat) for i in range(3)]
high = [max(p[i] for p in flat) for i in range(3)]
mid = turned @ Vector([(l + h) / 2 for l, h in zip(low, high)])
size = max((high[0] - low[0]) / width, (high[1] - low[1]) / height) / get("fill", 0.9)
deep = max(high[i] - low[i] for i in range(3))

cam = bpy.data.objects.new("eye", bpy.data.cameras.new("eye"))
cam.data.type, cam.data.ortho_scale = "ORTHO", size * max(width, height)
cam.data.clip_start, cam.data.clip_end = deep * 0.01, deep * 9
cam.matrix_world = Matrix.Translation(mid + back * deep * 3) @ turned.to_4x4()
scene.collection.objects.link(cam)
scene.camera = cam


def light(x, y, z, strength, color, soft=0.4):
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.color, sun.data.angle = strength, color, soft
    sun.matrix_world = (turned @ Vector((x, y, z)).normalized()).to_track_quat("Z", "Y").to_matrix().to_4x4()
    scene.collection.objects.link(sun)


light(-0.5, 0.8, 1.0, 4.5, (1, 0.96, 0.9))         # the key, from the upper left
light(0.9, 0.5, -0.5, 6.0, (0.75, 0.85, 1.0))      # a cold edge behind the right side
light(-0.9, -0.5, -0.4, 3.0, (1, 0.75, 0.5))       # a warm one under the left
world = bpy.data.worlds.new("w")
scene.world = world
world.use_nodes = True
world.node_tree.nodes["Background"].inputs[0].default_value = (0.32, 0.36, 0.45, 1)
world.node_tree.nodes["Background"].inputs[1].default_value = 0.9
scene.render.engine = "CYCLES"
scene.cycles.samples, scene.cycles.use_denoising = 48, True
scene.view_settings.view_transform = "Standard"
scene.render.film_transparent = True
scene.render.resolution_x, scene.render.resolution_y = width * 2, height * 2
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format, scene.render.image_settings.color_mode = "PNG", "RGBA"
scene.render.filepath = args[1]
bpy.ops.render.render(write_still=True)

import numpy as np
img = bpy.data.images.load(args[1])
px = np.array(img.pixels[:], dtype=np.float32).reshape(height * 2, width * 2, 4)
px = px.reshape(height, 2, width, 2, 4).mean((1, 3))


def over(top, color, solid):
    """The picture laid over a colour of that solidity."""
    a = top[..., 3:4]
    whole = a + solid * (1 - a)
    return np.concatenate([(top[..., :3] * a + color * solid * (1 - a)) / np.maximum(whole, 1e-4), whole], -1)


if "glow" in opt:       # light behind the thing, in the mod's colour
    far = np.pad(px[..., 3], 1)[1:-1, 1:-1].copy()
    for _ in range(220):
        p = np.pad(far, 1, mode="edge")
        far = (p[:-2, 1:-1] + p[2:, 1:-1] + p[1:-1, :-2] + p[1:-1, 2:]) / 4
    color = np.array([int(c) / 255 for c in opt["glow"].split(",")], dtype=np.float32)
    px = over(px, color, far[..., None] * 0.8)
if "ground" in opt:
    y, x = np.mgrid[-1:1:height * 1j, -1:1:width * 1j]
    lit = np.clip(1.5 - 1.1 * np.hypot(x, y * 1.1), 0.12, 1.5)[..., None]
    px = over(px, np.clip(lit * [int(c) / 255 for c in opt["ground"].split(",")], 0, 1), 1.0)
elif opt.get("plate") != "no":
    up = np.linspace(0, 1, height)[:, None, None]       # Blender's rows go from the bottom
    gray = np.where(up < 0.5, 0.56 - 0.5 * up, 0.31 - 0.1 * (up - 0.5)) * np.ones((1, width, 3))
    gray[:3], gray[-3:], gray[:, :3], gray[:, -3:] = 0.42, 0.36, 0.4, 0.4
    px = over(px, gray, 1.0)
out = bpy.data.images.new("icon", width, height, alpha=True)
out.pixels = px.ravel().tolist()
out.filepath_raw, out.file_format = args[1], "PNG"
out.save()
