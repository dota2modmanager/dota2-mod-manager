"""New motion made in Blender: Axe raises his free fist and pumps it in the middle of his idle.

    modkit open models/heroes/axe/axe.vmdl_c --clips --out work/src
    blender -b --factory-startup --python flex.py -- work/src/models/heroes/axe/axe.glb work/flex.glb
    modkit animate models/heroes/axe/axe.vmdl work/flex.json --out work/mod

with work/flex.json: { "clips": { "idle": { "glb": "flex.glb", "action": "flex" } } }

The new action starts from Valve's own idle, frame by frame, and bends bones over it, so he still
breathes and ends where the loop begins. Bones turn here about the hero's axes: x is his left,
-y his front, z up."""
import math, os, sys

import bpy
from mathutils import Quaternion

source, out = sys.argv[sys.argv.index("--") + 1:][:2]
bpy.context.scene.render.fps = 30     # Dota's; the importer puts keys at the scene's rate
bpy.ops.import_scene.gltf(filepath=os.path.abspath(source))
scene, hero = bpy.context.scene, next(o for o in bpy.data.objects if o.type == "ARMATURE")
old = bpy.data.actions["idle"]
first, last = map(round, old.frame_range)


def play(action):
    hero.animation_data_create()
    for t in hero.animation_data.nla_tracks: t.mute = True
    hero.animation_data.action = action
    if action.slots: hero.animation_data.action_slot = action.slots[0]


play(old)
poses = []
for f in range(first, last + 1):
    scene.frame_set(f)
    poses.append({b.name: b.matrix_basis.copy() for b in hero.pose.bones})
new = bpy.data.actions.new("flex")
play(new) if new.slots else setattr(hero.animation_data, "action", new)


def ease(f, start, full, leave, end):
    """0 before the start, 1 from `full` to `leave`, 0 after the end."""
    up, down = (f - start) / (full - start), (end - f) / (end - leave)
    k = max(0.0, min(1.0, up, down))
    return k * k * (3 - 2 * k)


def bend(name, axis, degrees):
    """Turns the bone, and all that hangs on it, about an axis of the hero."""
    b = hero.pose.bones[name]
    bpy.context.view_layer.update()
    m, at = b.matrix.copy(), b.matrix.translation.copy()
    turn = Quaternion(axis, math.radians(degrees)).to_matrix().to_4x4()
    m.translation = (0, 0, 0)
    m = turn @ m
    m.translation = at
    b.matrix = m


long = last - first
for i, pose in enumerate(poses):
    scene.frame_set(first + i)
    for b in hero.pose.bones: b.matrix_basis = pose[b.name]
    k = ease(i, long * 0.15, long * 0.3, long * 0.75, long * 0.9)
    pump = k * math.sin(i / 30 * 2 * math.pi * 1.5)
    if k > 0:
        bend("spine2", (1, 0, 0), -8 * k)
        bend("bicep_L", (0, 1, 0), -62 * k)
        bend("elbow_L", (0, 1, 0), (-135 - 16 * pump) * k)
        bend("head", (1, 0, 0), 10 * pump)
    for b in hero.pose.bones:
        b.rotation_mode = "QUATERNION"
        b.keyframe_insert("rotation_quaternion"); b.keyframe_insert("location"); b.keyframe_insert("scale")
# the one new action alone: seventy of Valve's would be written for nothing
for a in list(bpy.data.actions):
    if a != hero.animation_data.action: bpy.data.actions.remove(a)
bpy.ops.export_scene.gltf(filepath=os.path.abspath(out), export_animation_mode="ACTIONS")
print("MADE", out, len(poses), "frames")
