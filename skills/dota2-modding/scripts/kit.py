# Modelling in the game's own units from a script: simple solids, one baked texture, a GLB that
# `modkit mesh` puts into a slot. Import it in a script that Blender runs:
#   blender -b --factory-startup --python my_model.py
#       import sys; sys.path.insert(0, "<this folder>"); import kit
#       red = kit.paint("red", (0.5, 0.01, 0.02), metal=0.2, rough=0.35)
#       kit.box((90, 0, 110), (110, 60, 90), red, bevel=6, bone="Root_0")
#       kit.finish("work/tractor.glb")
# Axes and units are the game's: x forward, y to the hero's left, z up, a hero is 120-250 high.
# `bone` is the bone a piece hangs on. A name the hero does not have makes a bone that stands still
# on the ground under the hero (wheels, a pedestal).
import math
import bpy, bmesh
from mathutils import Euler, Matrix, Vector

UNIT = 0.0254
TO_BLENDER = Matrix(((0, UNIT, 0, 0), (-UNIT, 0, 0, 0), (0, 0, UNIT, 0), (0, 0, 0, 1)))
_paints, _pieces = {}, []
_joints, _points = {}, []

bpy.ops.wm.read_factory_settings(use_empty=True)


# ---- paint ----

def paint(name, color, metal=0.0, rough=0.6, glow=0.0, grain=0.12, wear=0.35, bump=0.0, scale=0.25, image=None, frame=None,
          relief=None, cell=6.0, deep=0.6):
    """A surface: color is linear RGB. glow 0-1 shines by itself. grain: how blotchy the colour is;
    wear: how much lighter the edges are (bare metal, rubbed cloth); bump: depth of a fine relief,
    scale its pattern's density. image with frame (plane "xz"/"yz"/"xy", a0, b0, a1, b1): a picture
    laid flat over that rectangle of game units, for art no solid can carry.
    relief: a pattern pressed into the surface, `cell` game units across and `deep` 0-1 in both the
    light and the colour: "cracks" (old bone, stone, dry skin), "hammered" (forged plate), "etched"
    (flowing engraved lines), "weave" (cloth), "scales". It is what makes a plain solid read as a thing."""
    m = bpy.data.materials.new(name)
    _paints[m.name] = dict(color=color, metal=metal, rough=rough, glow=glow, grain=grain, wear=wear, bump=bump,
                           scale=scale, image=image, frame=frame, relief=relief, cell=cell, deep=deep)
    return m.name


# ---- solids ----

def _add(bm, mat, bone, smooth=40, name="piece"):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me); bm.free()
    for p in me.polygons: p.use_smooth = True
    me.set_sharp_from_angle(angle=math.radians(smooth))
    o = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(o)
    me.materials.append(bpy.data.materials[mat])
    o["bone"] = bone if isinstance(bone, str) else ""
    o["weights"] = "" if isinstance(bone, str) else repr(bone)
    _pieces.append(o)
    return o


def _place(bm, at, rot):
    m = Matrix.Translation(Vector(at)) @ Euler([math.radians(a) for a in rot]).to_matrix().to_4x4()
    bmesh.ops.transform(bm, matrix=m, verts=bm.verts)


def _bevel(bm, width, steps=2, angle=35):
    if width <= 0: return
    edges = [e for e in bm.edges if len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(angle)]
    bmesh.ops.bevel(bm, geom=edges, offset=width, segments=steps, profile=0.6, affect='EDGES', clamp_overlap=True)


def box(at, size, mat, bevel=1.0, rot=(0, 0, 0), bone="", taper=(1, 1), steps=2):
    """taper: how wide the top is beside the bottom, along x and y."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    for v in bm.verts:
        k = (taper[0], taper[1]) if v.co.z > 0 else (1, 1)
        v.co = Vector((v.co.x * size[0] * k[0], v.co.y * size[1] * k[1], v.co.z * size[2]))
    _bevel(bm, bevel, steps)
    _place(bm, at, rot)
    return _add(bm, mat, bone)


def plate(outline, plane, near, far, mat, bevel=0.5, bone="", steps=1, thin=None):
    """A flat shape cut out of a board: outline [(a, b)...] in "xz", "xy" or "yz", from near to far
    along the third axis. The way to a blade, a stock, a wing, anything a picture shows from its
    side. thin=(a0, b0, a1, b1): the board tapers to an edge towards that line's second point."""
    put = {"xz": lambda a, b, c: (a, c, b), "xy": lambda a, b, c: (a, b, c), "yz": lambda a, b, c: (c, a, b)}[plane]
    bm = bmesh.new()
    rows = [[bm.verts.new(put(a, b, c)) for a, b in outline] for c in (near, far)]
    n = len(outline)
    for r in rows: bm.faces.new(r)
    for i in range(n): bm.faces.new((rows[0][i], rows[0][(i + 1) % n], rows[1][(i + 1) % n], rows[1][i]))
    _bevel(bm, bevel, steps, 25)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
    return _add(bm, mat, bone)


def blade(spine, edge, thick, mat, bone="", plane="xz", at=0.0):
    """A sharpened sheet between two curves with as many points: thick at the spine, nothing at the
    edge. A scythe, a wing's feather, a fin, a claw."""
    put = {"xz": lambda a, b, c: (a, c, b), "xy": lambda a, b, c: (a, b, c), "yz": lambda a, b, c: (c, a, b)}[plane]
    bm = bmesh.new()
    rows = []
    for k, ((a, b), (c, d)) in enumerate(zip(spine, edge)):
        t = thick[k] if isinstance(thick, (list, tuple)) else thick
        mid = (a + (c - a) * .35, b + (d - b) * .35)
        rows.append([bm.verts.new(put(a, b, at - t * .35)), bm.verts.new(put(a, b, at + t * .35)), bm.verts.new(put(*mid, at + t * .5)),
                     bm.verts.new(put(c, d, at)), bm.verts.new(put(*mid, at - t * .5))])
    for p, q in zip(rows, rows[1:]):
        for i in range(5): bm.faces.new((p[i], p[(i + 1) % 5], q[(i + 1) % 5], q[i]))
    bm.faces.new(rows[0]); bm.faces.new(rows[-1])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.01)
    return _add(bm, mat, bone, smooth=30)


def tube(path, radius, mat, sides=16, bone="", flat=1.0, smooth=50, closed=False):
    """A round bar along points; radius is one number or one per point. flat < 1 squashes it in y."""
    pts = [Vector(p) for p in path]
    rad = radius if isinstance(radius, (list, tuple)) else [radius] * len(pts)
    bm = bmesh.new()
    rings, side = [], None
    for i, p in enumerate(pts):
        a, b = (pts[i - 1], pts[(i + 1) % len(pts)]) if closed else (pts[max(i - 1, 0)], pts[min(i + 1, len(pts) - 1)])
        d = (b - a).normalized()
        if side is None: side = d.orthogonal().normalized()
        side = (side - d * side.dot(d)).normalized()
        up = d.cross(side)
        ring = []
        for k in range(sides):
            t = math.tau * k / sides
            v = (side * math.cos(t) + up * math.sin(t)) * rad[i]
            ring.append(bm.verts.new(p + Vector((v.x, v.y * flat, v.z))))
        rings.append(ring)
    pairs = list(zip(rings, rings[1:])) + ([(rings[-1], rings[0])] if closed else [])
    for p, q in pairs:
        for k in range(sides): bm.faces.new((p[k], p[(k + 1) % sides], q[(k + 1) % sides], q[k]))
    if not closed:
        bm.faces.new(rings[0]); bm.faces.new(rings[-1])
    return _add(bm, mat, bone, smooth)


def lathe(profile, at, axis, mat, sides=32, bone="", smooth=35):
    """A turned shape: profile [(radius, along the axis)...] spun about "x", "y" or "z" at a point.
    Give the profile back to its start to close a ring (a tyre)."""
    turn = {"x": lambda a, b, c: (c, a, b), "y": lambda a, b, c: (b, c, a), "z": lambda a, b, c: (a, b, c)}[axis]
    bm = bmesh.new()
    ring = profile[0] == profile[-1]
    rows = [[bm.verts.new(turn(r * math.cos(math.tau * k / sides), r * math.sin(math.tau * k / sides), h)) for k in range(sides)]
            for r, h in (profile[:-1] if ring else profile)]
    for p, q in list(zip(rows, rows[1:])) + ([(rows[-1], rows[0])] if ring else []):
        for k in range(sides): bm.faces.new((p[k], p[(k + 1) % sides], q[(k + 1) % sides], q[k]))
    if not ring:
        for r, (rad, _) in ((rows[0], profile[0]), (rows[-1], profile[-1])):
            if rad > 0.05: bm.faces.new(r)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.005)
    _place(bm, at, (0, 0, 0))
    return _add(bm, mat, bone, smooth)


def ball(at, size, mat, rot=(0, 0, 0), bone="", detail=3):
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=detail, radius=0.5)
    for v in bm.verts: v.co = Vector((v.co.x * size[0], v.co.y * size[1], v.co.z * size[2]))
    _place(bm, at, rot)
    return _add(bm, mat, bone, smooth=180)


def loft(sections, mat, bone="", smooth=50, ends=True, thick=1.0):
    """Skin over outlines with as many points each, in order: a hood, a helmet, a torso plate. Without
    ends it is an open sleeve, its wall `thick`: the game draws no back of a sheet."""
    bm = bmesh.new()
    rows = [[bm.verts.new(p) for p in s] for s in sections]
    n = len(rows[0])
    for p, q in zip(rows, rows[1:]):
        for k in range(n): bm.faces.new((p[k], p[(k + 1) % n], q[(k + 1) % n], q[k]))
    if ends:
        bm.faces.new(rows[0]); bm.faces.new(rows[-1])
    else:
        bm.normal_update(); c = sum((v.co for v in bm.verts), Vector()) / len(bm.verts)
        out = sum((f.calc_center_median() - c).dot(f.normal) for f in bm.faces) > 0
        bmesh.ops.solidify(bm, geom=bm.faces, thickness=thick if out else -thick)
    return _add(bm, mat, bone, smooth)


# ---- changes ----

def cut(piece, *tools):
    """Each tool's shape taken out of the piece (slots in a grille, a muzzle)."""
    for t in tools:
        m = piece.modifiers.new("cut", 'BOOLEAN'); m.object = t; m.operation = 'DIFFERENCE'; m.solver = 'EXACT'
    bpy.context.view_layer.update()
    me = bpy.data.meshes.new_from_object(piece.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    piece.modifiers.clear(); piece.data = me
    for t in tools:
        _pieces.remove(t); bpy.data.objects.remove(t)
    return piece


def mirror(*pieces, bones=(("_L", "_R"), ("_l", "_r"))):
    """Copies on the other side of the hero (y to -y), a left bone's copy on the right one."""
    out = []
    for o in pieces:
        bm = bmesh.new(); bm.from_mesh(o.data)
        for v in bm.verts: v.co.y = -v.co.y
        bmesh.ops.reverse_faces(bm, faces=bm.faces)
        me = bpy.data.meshes.new(o.name); bm.to_mesh(me); bm.free()
        for m in o.data.materials: me.materials.append(m)
        c = bpy.data.objects.new(o.name, me); bpy.context.scene.collection.objects.link(c)
        for key in ("bone", "weights"):
            s = o[key]
            for a, b in bones: s = s.replace(a, "\0").replace(b, a).replace("\0", b)
            c[key] = s
        _pieces.append(c); out.append(c)
    return out


def pieces(bone=None):
    """What is made so far, or what of it hangs on a bone."""
    return [o for o in _pieces if bone is None or o["bone"] == bone]


def bend(piece, move):
    """Each point where move(x, y, z) says."""
    for v in piece.data.vertices: v.co = Vector(move(*v.co))
    piece.data.update()
    return piece


def load(glb, mat=None, bone=""):
    """Every mesh of a GLB (`modkit open` of the game's, or a model with a licence) as pieces in the
    game's units, its weights kept; with mat its materials go and it bakes with the rest."""
    had = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=glb)
    new, out = [o for o in bpy.data.objects if o not in had], []
    bpy.context.view_layer.update()
    back = TO_BLENDER.inverted()
    for o in new:
        if o.type != 'MESH' or not o.data.polygons or o.name.startswith("Icosphere"): continue
        me = o.data.copy(); me.transform(back @ o.matrix_world)
        c = bpy.data.objects.new(o.name, me); bpy.context.scene.collection.objects.link(c)
        for g in o.vertex_groups:                       # a mesh's copy brings its groups in newer Blenders
            if g.name not in c.vertex_groups: c.vertex_groups.new(name=g.name)
        if bone: c.vertex_groups.clear()
        if mat:
            me.materials.clear(); me.materials.append(bpy.data.materials[mat])
            for p in me.polygons: p.material_index = 0
        c["bone"], c["weights"] = bone, ""
        _pieces.append(c); out.append(c)
    for o in new: bpy.data.objects.remove(o)
    return out


_turn = None


def turn(move):
    """Said before finish: the finished model laid as move(x, y, z) says, a turn or a shift and not a
    mirror. A weapon is easier to draw standing straight than the way its slot holds it."""
    global _turn
    _turn = move


def joints(glb):
    """Where each bone of a model stands, by name, in the game's units: what a piece is built along."""
    had = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=glb)
    new, back, out = [o for o in bpy.data.objects if o not in had], TO_BLENDER.inverted(), {}
    bpy.context.view_layer.update()
    for o in new:
        if o.type == 'ARMATURE':
            for b in o.data.bones: out[b.name] = tuple(back @ (o.matrix_world @ b.head_local))
    for o in new: bpy.data.objects.remove(o)
    return out


def cover(glb, where, out, mat, thick=0.0):
    """The part of a body (a `modkit open` glb) where(x, y, z) is true for, pushed out by `out`: armour
    and cloth that fit, and bend with the body by its own weights. thick closes the sheet's rim."""
    o = load(glb)[0]
    bm = bmesh.new(); bm.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.02)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if not where(*f.calc_center_median())], context='FACES')
    bm.normal_update()
    for v, n in [(v, v.normal.copy()) for v in bm.verts]: v.co += n * out
    if thick: bmesh.ops.solidify(bm, geom=bm.faces, thickness=thick)
    o.data.materials.clear(); o.data.materials.append(bpy.data.materials[mat])
    for f in bm.faces: f.material_index, f.smooth = 0, True
    bm.to_mesh(o.data); bm.free(); o.data.set_sharp_from_angle(angle=math.radians(50))
    return o


def stand_in(light, *fine):
    """`light` goes into the game, painted from the `fine` pieces drawn in the same place: a feather of
    thirty triangles with the shaft and the barbs of one of three hundred."""
    for o in fine: _pieces.remove(o)
    bpy.ops.object.select_all(action='DESELECT')
    for o in fine: o.select_set(True)
    bpy.context.view_layer.objects.active = fine[0]
    if len(fine) > 1: bpy.ops.object.join()
    fine[0].hide_render = True; light["high"] = fine[0].name
    return light


def reset():
    """Ready for the next model in the same script; the paints stay."""
    global _turn
    _turn = None; _pieces.clear(); _joints.clear(); _points.clear()
    for o in list(bpy.data.objects): bpy.data.objects.remove(o)


# ---- the texture and the file ----

def _nodes(name, what, low, high):
    """The paint as light, for one picture of the texture."""
    s, m = _paints[name], bpy.data.materials[name]
    m.use_nodes = True
    t = m.node_tree; t.nodes.clear(); N, L = t.nodes.new, t.links.new
    out = N('ShaderNodeOutputMaterial')
    geo, grain = N('ShaderNodeNewGeometry'), N('ShaderNodeTexNoise')
    L(geo.outputs['Position'], grain.inputs['Vector']); grain.inputs['Scale'].default_value = s["scale"]; grain.inputs['Detail'].default_value = 5

    def math_(op, a, b=None, clamp=False):
        n = N('ShaderNodeMath'); n.operation = op; n.use_clamp = clamp
        for i, v in enumerate((a, b)):
            if v is None: continue
            if isinstance(v, (int, float)): n.inputs[i].default_value = v
            else: L(v, n.inputs[i])
        return n.outputs[0]

    def pressed():
        """The pattern's height, 0 in its lines and 1 between them."""
        kind, size = s["relief"], 1 / s["cell"]
        if kind in ("cracks", "hammered", "scales"):
            warp, v = N('ShaderNodeVectorMath'), N('ShaderNodeTexVoronoi')      # the cells bent by noise: nature draws no straight ones
            far = N('ShaderNodeTexNoise'); far.inputs['Scale'].default_value = size * 1.6; L(geo.outputs['Position'], far.inputs['Vector'])
            warp.operation = 'MULTIPLY_ADD'; L(far.outputs['Color'], warp.inputs[0]); warp.inputs[1].default_value = [s["cell"] * (1.3 if kind == "cracks" else 0.2)] * 3
            L(geo.outputs['Position'], warp.inputs[2]); L(warp.outputs[0], v.inputs['Vector']); v.inputs['Scale'].default_value = size
            if kind == "hammered": return math_('SUBTRACT', 1, math_('MULTIPLY', v.outputs['Distance'], 0.9), True)
            v.feature = 'DISTANCE_TO_EDGE'
            return math_('MULTIPLY', v.outputs['Distance'], 14 if kind == "cracks" else 4, True)
        if kind == "etched":
            far = N('ShaderNodeTexNoise'); far.inputs['Scale'].default_value = size * 0.5; far.inputs['Detail'].default_value = 0; L(geo.outputs['Position'], far.inputs['Vector'])
            saw = math_('ABSOLUTE', math_('SUBTRACT', math_('FRACT', math_('MULTIPLY', far.outputs[0], 7)), 0.5))
            return math_('MULTIPLY', math_('SUBTRACT', 0.5, saw), 7, True)
        sep_, rows = N('ShaderNodeSeparateXYZ'), []                            # weave
        L(geo.outputs['Position'], sep_.inputs[0])
        for a, b in ((0, 2), (1, 2)):
            rows.append(math_('ABSOLUTE', math_('SINE', math_('MULTIPLY', math_('ADD', sep_.outputs[a], sep_.outputs[b]), 3.14159 * size))))
        return math_('ADD', 0.3, math_('MULTIPLY', rows[0], rows[1]), True)

    if what == "normal":
        b = N('ShaderNodeBsdfDiffuse'); bump = N('ShaderNodeBump'); r = N('ShaderNodeBevel')
        r.samples, r.inputs['Radius'].default_value = 8, (high - low) * 0.006
        bump.inputs['Strength'].default_value = min(s["bump"], 1); bump.inputs['Distance'].default_value = (high - low) * 0.01
        L(grain.outputs[0], bump.inputs['Height']); L(r.outputs[0], bump.inputs['Normal']); L(bump.outputs[0], b.inputs['Normal'])
        if s["relief"]:
            cut_ = N('ShaderNodeBump'); cut_.inputs['Strength'].default_value = s["deep"]; cut_.inputs['Distance'].default_value = s["cell"] * 0.25
            L(pressed(), cut_.inputs['Height']); L(bump.outputs[0], cut_.inputs['Normal']); L(cut_.outputs[0], b.inputs['Normal'])
        L(b.outputs[0], out.inputs[0])
        return
    e = N('ShaderNodeEmission'); L(e.outputs[0], out.inputs[0])
    if what == "surface":
        c = N('ShaderNodeCombineColor')
        L(math_('ADD', s["rough"], math_('MULTIPLY', math_('SUBTRACT', grain.outputs[0], 0.5), s["grain"] * 2), True), c.inputs[1])
        c.inputs[2].default_value = s["metal"]; L(c.outputs[0], e.inputs[0])
        return
    if s["image"]:
        plane, a0, b0, a1, b1 = s["frame"]
        sep, uv, img = N('ShaderNodeSeparateXYZ'), N('ShaderNodeCombineXYZ'), N('ShaderNodeTexImage')
        L(geo.outputs['Position'], sep.inputs[0]); img.image = bpy.data.images.load(s["image"], check_existing=True); img.extension = 'EXTEND'
        for i, (ax, lo, hi) in enumerate(((plane[0], a0, a1), (plane[1], b0, b1))):
            L(math_('DIVIDE', math_('SUBTRACT', sep.outputs["xyz".index(ax)], lo), hi - lo), uv.inputs[i])
        L(uv.outputs[0], img.inputs['Vector']); base = img.outputs[0]
    else:
        rgb = N('ShaderNodeRGB'); rgb.outputs[0].default_value = (*s["color"][:3], 1); base = rgb.outputs[0]
    if what == "glow":
        L(base, e.inputs[0]); e.inputs[1].default_value = s["glow"]
        return
    # painted the way the game's heroes are: dark where surfaces meet, darker to the ground, light edges
    ao = N('ShaderNodeAmbientOcclusion'); ao.samples = 12; ao.inputs['Distance'].default_value = (high - low) * 0.12
    sep = N('ShaderNodeSeparateXYZ'); L(geo.outputs['Position'], sep.inputs[0])
    height = math_('DIVIDE', math_('SUBTRACT', sep.outputs[2], low), max(high - low, 1), True)
    shade = math_('ADD', 0.35, math_('MULTIPLY', ao.outputs['AO'], 0.65))
    shade = math_('MULTIPLY', shade, math_('ADD', 0.78, math_('MULTIPLY', height, 0.3)))
    shade = math_('MULTIPLY', shade, math_('ADD', 1 - s["grain"], math_('MULTIPLY', grain.outputs[0], s["grain"] * 2)))
    if s["relief"]: shade = math_('MULTIPLY', shade, math_('ADD', 1 - s["deep"] * 0.75, math_('MULTIPLY', pressed(), s["deep"] * 0.9)))
    if s["glow"]: shade = math_('MAXIMUM', shade, s["glow"])
    bev = N('ShaderNodeBevel'); bev.samples = 8; bev.inputs['Radius'].default_value = (high - low) * 0.008
    dot = N('ShaderNodeVectorMath'); dot.operation = 'DOT_PRODUCT'; L(bev.outputs[0], dot.inputs[0]); L(geo.outputs['Normal'], dot.inputs[1])
    edge = math_('MULTIPLY', math_('SUBTRACT', 1, dot.outputs['Value'], True), 6 * s["wear"], True)
    edge = math_('MULTIPLY', edge, math_('SUBTRACT', ao.outputs['AO'], 0.35, True), True)
    mul = N('ShaderNodeVectorMath'); mul.operation = 'SCALE'; L(base, mul.inputs[0]); L(math_('ADD', shade, math_('MULTIPLY', edge, 1.6)), mul.inputs['Scale'])
    lift = N('ShaderNodeVectorMath'); lift.operation = 'ADD'; L(mul.outputs[0], lift.inputs[0]); g = N('ShaderNodeCombineXYZ')
    for i in range(3): L(math_('MULTIPLY', edge, 0.06), g.inputs[i])
    L(g.outputs[0], lift.inputs[1]); L(lift.outputs[0], e.inputs[0])


def joint(name, at, parent=""):
    """A bone of your own, standing at `at`: hang pieces on it by name and turn it with modkit animate.
    With a `parent` (a bone of the hero or your own) it goes where that one goes."""
    _joints[name] = (Vector(at), parent)


def attach(name, at, bone=""):
    """A point to start an effect at; `name` begins with attach_ ("attach_exhaust"). Say which bone carries it."""
    _points.append((name, Vector(at), bone))


def _seams(me, lean=0.35, least=24):
    """Cuts a sculpted skin into few large patches: each grows over its neighbours while they face
    roughly its way, and the small ones go to the patch they share the longest border with."""
    import heapq
    bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table(); faces = bm.faces
    patch, mean, size = {}, [], []
    for start in sorted(faces, key=lambda f: -f.calc_area()):
        if start.index in patch: continue
        k = len(mean); mean.append(start.normal * start.calc_area()); size.append(0); todo = [(0, start.index)]
        while todo:
            _, i = heapq.heappop(todo); f = faces[i]
            if i in patch or (size[k] and f.normal.dot(mean[k].normalized()) < lean): continue
            patch[i] = k; mean[k] = mean[k] + f.normal * f.calc_area(); size[k] += 1
            for e in f.edges:
                for g in e.link_faces:
                    if g.index not in patch: heapq.heappush(todo, (1 - g.normal.dot(mean[k].normalized()), g.index))
    for _ in range(4):
        border = {}
        for e in bm.edges:
            if len(e.link_faces) == 2:
                a, b = (patch[f.index] for f in e.link_faces)
                if a != b:
                    for x, y in ((a, b), (b, a)): border.setdefault(x, {}).setdefault(y, 0); border[x][y] += e.calc_length()
        into = {}
        for k, by in border.items():
            if size[k] and size[k] < least:
                to = max(by, key=by.get)
                if into.get(to) is None: into[k] = to; size[to] += size[k]; size[k] = 0
        if not into: break
        for i, k in patch.items():
            while k in into: k = into[k]
            patch[i] = k
    for e in bm.edges: e.seam = len(e.link_faces) == 2 and patch[e.link_faces[0].index] != patch[e.link_faces[1].index]
    bm.to_mesh(me); bm.free()


def preview(out, turns=(0, 55, 180), at=None, tall=None, tilt=7, width=560, height=760):
    """What is made so far, from a few sides, in two seconds and without a texture: look at this, and at
    its outline above all, before finish. at=(x, y, z) and tall=60 show that much of it round a place; tilt=89 looks
    from above."""
    import numpy as np, os
    sc = bpy.context.scene; show = [bpy.data.objects[o["high"]] if "high" in o else o for o in _pieces]
    hidden = {o: o.hide_render for o in sc.objects}
    for o in sc.objects: o.hide_render = o not in show
    for m in bpy.data.materials:
        if m.name in _paints:
            p = _paints[m.name]; m.diffuse_color = (*[min(1, (c * 3) ** 0.6) for c in p["color"][:3]], 1); m.metallic, m.roughness = p["metal"] * 0.5, max(p["rough"], 0.35)
    pts = np.concatenate([np.array([v.co[:] for v in o.data.vertices][::7]) for o in show]); lo, hi = pts.min(0), pts.max(0)
    mid = Vector(at or (lo + hi) / 2); cam = bpy.data.objects.new("eye", bpy.data.cameras.new("eye")); sc.collection.objects.link(cam); sc.camera = cam
    cam.data.type = 'ORTHO'; cam.data.clip_end = 5000; cam.data.ortho_scale = (tall or max(hi[2] - lo[2], max(hi[0] - lo[0], hi[1] - lo[1]) * height / width) * 1.04) * max(width, height) / height
    sc.render.engine = 'BLENDER_WORKBENCH'; d = sc.display.shading; d.light, d.studio_light, d.color_type = 'STUDIO', 'Default', 'MATERIAL'
    d.show_cavity, d.cavity_type, d.show_shadows = True, 'BOTH', True; d.cavity_ridge_factor, d.cavity_valley_factor = 1.5, 1.5
    sc.view_settings.view_transform = 'Standard'; sc.render.resolution_x, sc.render.resolution_y = width, height; row = []
    for i, turn_ in enumerate(turns):
        a, t = math.radians(turn_), math.radians(tilt); eye = Vector((math.cos(a) * math.cos(t), math.sin(a) * math.cos(t), math.sin(t)))
        cam.matrix_world = Matrix.Translation(mid + eye * 2000) @ eye.to_track_quat('Z', 'Y').to_matrix().to_4x4()
        f = os.path.abspath(out) + f".{i}.png"; sc.render.filepath = f; bpy.ops.render.render(write_still=True)
        im = bpy.data.images.load(f); row.append(np.array(im.pixels[:], "f").reshape(height, width, 4)); bpy.data.images.remove(im); os.remove(f)
    im = bpy.data.images.new("row", width * len(row), height); im.pixels = np.concatenate(row, 1).ravel().tolist(); im.filepath_raw = os.path.abspath(out); im.file_format = 'PNG'; im.save()
    bpy.data.objects.remove(cam)
    for o, h in hidden.items(): o.hide_render = h


def finish(out, size=1024, samples=16, name="made", blend=None, reach=None):
    """One mesh, one texture of every paint, the bones, and the GLB. Prints what it made. What sculpt.carve
    made is painted from its dense mesh, `reach` units above and below the light one (by itself: as far as the two lie apart)."""
    import ast, os, time
    t0 = time.time()
    want = os.environ.get("KIT_ONLY", "").split()       # KIT_ONLY="wings staff": bake these files and skip the rest
    if want and os.path.splitext(os.path.basename(out))[0] not in want: return
    names = []
    seen = lambda p: Vector(_turn(*p)) if _turn else Vector(p)
    for o in _pieces:
        ws = ast.literal_eval(o["weights"]) if o["weights"] else ({o["bone"]: 1.0} if o["bone"] else {})
        for b, w in ws.items() if isinstance(ws, dict) else ():
            g = o.vertex_groups.get(b) or o.vertex_groups.new(name=b)
            g.add(range(len(o.data.vertices)), w, 'REPLACE')
        names += [g.name for g in o.vertex_groups if g.name not in names]
    reach = reach or max([0.6] + [o["off"] * 1.3 for o in _pieces if "off" in o])
    dense = []                                          # what the textures are taken from, when a piece was sculpted
    if any("high" in o for o in _pieces):
        for o in _pieces:
            if "high" in o: dense.append(bpy.data.objects[o["high"]])
            else:
                c = o.copy(); c.data = o.data.copy(); bpy.context.scene.collection.objects.link(c); dense.append(c)
        for o in dense: o.hide_render = False
        bpy.ops.object.select_all(action='DESELECT')     # one object: each pixel asks every object it is given
        for o in dense: o.select_set(True)
        bpy.context.view_layer.objects.active = dense[0]; bpy.ops.object.join(); dense = [bpy.context.view_layer.objects.active]
    bpy.ops.object.select_all(action='DESELECT')
    for o in _pieces: o.select_set(True)
    bpy.context.view_layer.objects.active = _pieces[0]
    bpy.ops.object.join()
    ob = bpy.context.view_layer.objects.active; ob.name = ob.data.name = name
    me = ob.data
    while me.uv_layers: me.uv_layers.remove(me.uv_layers[0])
    me.uv_layers.new(name="UVMap")
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.mesh.quads_convert_to_tris()
    if dense:
        bpy.ops.object.mode_set(mode='OBJECT'); _seams(me)
        bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
        bpy.ops.uv.unwrap(method='CONFORMAL', margin=0.002); bpy.ops.uv.select_all(action='SELECT')
        bpy.ops.uv.average_islands_scale(); bpy.ops.uv.pack_islands(margin=0.003, rotate=True)
    else:
        bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.004, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode='OBJECT')
    zs = [v.co.z for v in me.vertices]; low, high = min(zs), max(zs)
    span = max(high - low, max(ob.dimensions) * 0.5); high = low + span
    sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.use_denoising = False
    sc.render.bake.margin = 6
    painted = list(dict.fromkeys(m for o in dense or [ob] for m in o.data.materials if m and m.name in _paints))
    glows = any(_paints[m.name]["glow"] for m in painted)
    pictures, target = {}, painted
    if dense:
        for side in ("camera", "diffuse", "glossy", "shadow", "transmission"): setattr(ob, "visible_" + side, False)
        for o in dense: o.hide_render = False; o.select_set(True)
        ob.select_set(True); bpy.context.view_layer.objects.active = ob; me.shade_smooth()
        target = [bpy.data.materials.new("target")]; target[0].use_nodes = True
        me.materials.clear(); me.materials.append(target[0])
        for p in me.polygons: p.material_index = 0
        sc.render.bake.use_selected_to_active = True
        sc.render.bake.cage_extrusion = reach; sc.render.bake.max_ray_distance = reach * 2.2
    for what in ["color", "surface", "normal"] + (["glow"] if glows else []):
        img = bpy.data.images.new(f"{name}_{what}", size, size, alpha=False)
        if what in ("surface", "normal"): img.colorspace_settings.name = 'Non-Color'
        for m in painted: _nodes(m.name, what, low, high)
        for m in target:
            n = m.node_tree.nodes.new('ShaderNodeTexImage'); n.image = img; m.node_tree.nodes.active = n
        sc.cycles.samples = 4 if what in ("surface", "glow") else samples
        bpy.ops.object.bake(type='NORMAL' if what == "normal" else 'EMIT')
        img.pack(); pictures[what] = img
    sc.render.bake.use_selected_to_active = False
    for o in dense: bpy.data.objects.remove(o)
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; b = t.nodes['Principled BSDF']

    def tex(what):
        n = t.nodes.new('ShaderNodeTexImage'); n.image = pictures[what]; return n.outputs[0]
    t.links.new(tex("color"), b.inputs['Base Color'])
    s = t.nodes.new('ShaderNodeSeparateColor'); t.links.new(tex("surface"), s.inputs[0])
    t.links.new(s.outputs[1], b.inputs['Roughness']); t.links.new(s.outputs[2], b.inputs['Metallic'])
    n = t.nodes.new('ShaderNodeNormalMap'); t.links.new(tex("normal"), n.inputs['Color']); t.links.new(n.outputs[0], b.inputs['Normal'])
    if glows:
        t.links.new(tex("glow"), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1
    me.materials.clear(); me.materials.append(m)
    for p in me.polygons: p.material_index = 0
    # the bones by name alone: modkit mesh puts in where the hero has them
    if _turn:
        o = Vector(_turn(0, 0, 0)); c = [Vector(_turn(*a)) - o for a in ((1, 0, 0), (0, 1, 0), (0, 0, 1))]
        me.transform(Matrix.Translation(o) @ Matrix(c).transposed().to_4x4())
    me.transform(TO_BLENDER); ob.matrix_world = Matrix.Identity(4)
    if names:
        arm = bpy.data.objects.new("bones", bpy.data.armatures.new("bones")); sc.collection.objects.link(arm)
        bpy.ops.object.select_all(action='DESELECT'); arm.select_set(True); bpy.context.view_layer.objects.active = arm
        bpy.ops.object.mode_set(mode='EDIT')
        for b in names + [p for _, p in _joints.values() if p and p not in names]:
            if b in arm.data.edit_bones: continue
            at = TO_BLENDER @ seen(_joints.get(b, ((0, 0, 0), ""))[0])
            e = arm.data.edit_bones.new(b); e.head, e.tail = at, at + Vector((0, 0, 0.1))
        for b, (_, p) in _joints.items():
            if p and b in arm.data.edit_bones: arm.data.edit_bones[b].parent = arm.data.edit_bones[p]
        bpy.ops.object.mode_set(mode='OBJECT')
        mod = ob.modifiers.new("bones", 'ARMATURE'); mod.object = arm; ob.parent = arm
        arm.select_set(True)
        for name, at, bone in _points:
            e = bpy.data.objects.new(name, None); sc.collection.objects.link(e)
            e.parent, e.parent_type, e.parent_bone = arm, 'BONE', bone or names[0]
            bpy.context.view_layer.update()
            e.matrix_world = Matrix.Translation(TO_BLENDER @ seen(at)); e.select_set(True)
    ob.select_set(True)
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    if blend: bpy.ops.wm.save_as_mainfile(filepath=os.path.abspath(blend))
    bpy.ops.export_scene.gltf(filepath=os.path.abspath(out), export_format='GLB', use_selection=True, export_animations=False,
                              export_tangents=False, export_yup=True, export_image_format='AUTO')
    print(f"MADE {out}: {len(me.polygons)} triangles, reach {reach:.1f}, bones {names or ['none: modkit mesh --bone']}, {time.time() - t0:.0f} s")
