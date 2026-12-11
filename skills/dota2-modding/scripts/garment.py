"""Two helpers for clothes you build yourself, run inside Blender.

    blender -b set.blend --python scripts/garment.py -- <object> [width] [swell]

paints a trim on the cloth along the selected edges (the open edges when none are selected):
vertices within `width` of them are swelled along their normals by up to `swell` and marked in a
colour attribute "trim" (white at the edge, black outside the band), to bake into the texture. The
trim is the cloth itself, so it cannot come off in a pose or a simulation. Sizes are in the
object's units. The result is saved as <name>_trim.blend.

park_uvs(obj) is for new geometry that will be baked into an atlas next to old parts: a new UV
layer lays every face over the whole 0..1 square, so sampling the old texture through it gives
speckles. Parked far outside, the painter can tell new faces apart and give them a flat colour.
"""
import sys

import bpy
from mathutils.geometry import intersect_point_line

PARKED = 7.5


def park_uvs(obj, layer=None):
    """Moves every UV of the object (of `layer`, or the active one) to (PARKED, PARKED)."""
    uv = obj.data.uv_layers.get(layer) if layer else obj.data.uv_layers.active
    if uv is None:
        uv = obj.data.uv_layers.new(name=layer or "UVMap")
    for d in uv.data:
        d.uv = (PARKED, PARKED)


def trim_segments(obj):
    """The selected edges, or the open ones, as pairs of points."""
    me = obj.data
    edges = [e for e in me.edges if e.select]
    # a freshly made or imported mesh has everything selected: that is no choice
    if not edges or len(edges) == len(me.edges):
        faces = {}
        for p in me.polygons:
            for key in p.edge_keys:
                faces[key] = faces.get(key, 0) + 1
        edges = [e for e in me.edges if faces.get(e.key, 0) == 1]
    return [(me.vertices[e.vertices[0]].co.copy(), me.vertices[e.vertices[1]].co.copy()) for e in edges]


def _distance(p, a, b):
    q, t = intersect_point_line(p, a, b)
    return (p - (a if t < 0 else b if t > 1 else q)).length


def trim(obj, width, swell):
    """Swells and marks the band; returns how many vertices are in it."""
    me = obj.data
    segments = trim_segments(obj)
    if not segments:
        raise ValueError("no edges to trim: select some, the mesh has no open edge")
    me.update()
    moves = []
    for v in me.vertices:
        d = min(_distance(v.co, a, b) for a, b in segments)
        k = max(0.0, 1.0 - (d / width) ** 2)
        moves.append((v.normal.copy() * (swell * k), k))
    colour = me.color_attributes.get("trim") or me.color_attributes.new("trim", "FLOAT_COLOR", "POINT")
    for v, (move, k) in zip(me.vertices, moves):
        v.co += move
        colour.data[v.index].color = (k, k, k, 1.0)
    return sum(1 for _, k in moves if k > 0)


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if not args:
        sys.exit(__doc__)
    obj = bpy.data.objects[args[0]]
    width = float(args[1]) if len(args) > 1 else 0.05
    swell = float(args[2]) if len(args) > 2 else width * 0.4
    n = trim(obj, width, swell)
    out = bpy.data.filepath[:-len(".blend")] + "_trim.blend"
    bpy.ops.wm.save_as_mainfile(filepath=out)
    print("trim: %d vertices, saved %s" % (n, out))
