"""Which bones each model's meshes hang on, and which materials they wear.

    blender -b --python scripts/bone_use.py -- model.glb other.fbx ...

Run it on every default model of a hero before replacing one: the second weapon of a pair may be
part of another slot's model, weighted to the other wrist. Run it on your built models too: the
material names show whether the new vmat reached them.
"""
import sys

import bpy

for path in sys.argv[sys.argv.index("--") + 1:]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if path.lower().endswith(".fbx"):
        bpy.ops.import_scene.fbx(filepath=path)
    else:
        bpy.ops.import_scene.gltf(filepath=path)
    print("==", path)
    for obj in bpy.data.objects:
        # the glTF importer adds an icosphere to draw bones with
        if obj.type != "MESH" or obj.name.startswith("Icosphere"):
            continue
        names = [g.name for g in obj.vertex_groups]
        count, loose = {}, 0
        for v in obj.data.vertices:
            weighted = [g for g in v.groups if g.weight > 0]
            if not weighted:
                loose += 1
                continue
            bone = names[max(weighted, key=lambda g: g.weight).group]
            count[bone] = count.get(bone, 0) + 1
        print("  ", obj.name, "materials:", ", ".join(m.name for m in obj.data.materials if m))
        for bone, n in sorted(count.items(), key=lambda x: -x[1]):
            print("      %6d  %s" % (n, bone))
        if loose:
            print("      %6d  (no weight)" % loose)
