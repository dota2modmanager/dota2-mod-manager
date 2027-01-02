# Measures a model that `modkit open` wrote as a glb, in the game's units (x forward, y left, z up).
# Blender's own Python runs it, so nothing else has to be installed; python with numpy does too.
#   blender -b --factory-startup --python measure.py -- bones <hero.glb> [clip...]
#       every bone: its parent, where it stands, and how far each clip moves it
#   blender -b --factory-startup --python measure.py -- weights <any.glb>...
#       which bones each mesh hangs on, and its material: finds the file that holds a part
#   blender -b --factory-startup --python measure.py -- hands <hero.glb> <weapon bone> <clip,clip> [<weapon.glb>]
#       where the hands are beside a held thing, in the space the thing's own model is drawn in
#   blender -b --factory-startup --python measure.py -- draw <any.glb> <out.png> [front|left|right|top|three] [texture]
#       a plain picture of it, and the box it fills
import json, struct, sys
import numpy as np

HAND = ('wrist', 'hand', 'index_1', 'index1', 'thumb_1', 'thumb1')


class Glb:
    def __init__(self, path):
        d = open(path, 'rb').read(); n = struct.unpack_from('<I', d, 12)[0]
        self.j, self.b = json.loads(d[20:20 + n]), d[28 + n:]
        self.nodes = self.j['nodes']
        self.parent = {c: i for i, x in enumerate(self.nodes) for c in x.get('children', [])}
        self.clips = {a['name']: a for a in self.j.get('animations', [])}
        self.joints = self.j['skins'][0]['joints'] if self.j.get('skins') else []

    def name(self, i): return self.nodes[i].get('name', str(i))

    def find(self, bone):
        for i in self.joints:
            if self.name(i).lower() == bone.lower(): return i
        sys.exit(f'no bone {bone}: {", ".join(self.name(i) for i in self.joints)}')

    def numbers(self, i):
        a = self.j['accessors'][i]; v = self.j['bufferViews'][a['bufferView']]; w = {'SCALAR': 1, 'VEC3': 3, 'VEC4': 4}[a['type']]
        return np.frombuffer(self.b, '<f4', a['count'] * w, v.get('byteOffset', 0) + a.get('byteOffset', 0)).reshape(-1, w)

    def tracks(self, clip):
        if clip not in self.clips: sys.exit(f'no clip {clip}: {", ".join(self.clips)}')
        a = self.clips[clip]
        return {(c['target']['node'], c['target']['path']): [self.numbers(a['samplers'][c['sampler']][k]) for k in ('input', 'output')] for c in a['channels']}

    def pose(self, tracks=None, at=0.0):
        """Each node's matrix in the model's space; at is 0..1 of the clip."""
        tracks = tracks or {}; done = {}
        end = max((t[0][-1][0] for t in tracks.values()), default=0)

        def own(i, path, rest):
            t = tracks.get((i, path))
            return self.nodes[i].get(path, rest) if t is None else t[1][np.abs(t[0][:, 0] - at * end).argmin()]

        def world(i):
            if i not in done:
                x, y, z, w = own(i, 'rotation', (0, 0, 0, 1)); m = np.eye(4)
                m[:3, :3] = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                                      [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                                      [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]) * np.array(own(i, 'scale', (1, 1, 1)))
                m[:3, 3] = own(i, 'translation', (0, 0, 0))
                done[i] = (world(self.parent[i]) if i in self.parent else np.eye(4)) @ m
            return done[i]
        return {i: world(i) for i in range(len(self.nodes))}


def game(p): return np.round(np.array([p[2], p[0], p[1]]) / 0.0254, 1)


def bones(path, *clips):
    g = Glb(path); rest = g.pose()
    if not clips: print('clips:', ', '.join(g.clips) or 'none in this glb')
    moved = {c: [g.pose(t, k / 8) for k in range(9)] for c in clips for t in [g.tracks(c)]}
    for i in g.joints:
        up = g.name(g.parent[i]) if g.parent.get(i) in g.joints else '-'
        line = f'{g.name(i):24} < {up:24} {game(rest[i][:3, 3])}'
        for c, poses in moved.items():
            v = np.array([game(p[i][:3, 3]) for p in poses])
            line += f'  {c}: mean {v.mean(0).round()} swing {(v.max(0) - v.min(0)).round()}'
        print(line)


def weights(*paths):
    kind = {5121: '<u1', 5123: '<u2', 5126: '<f4'}
    for path in paths:
        g = Glb(path); j = g.j; print('==', path)

        def four(i):
            a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; t = np.dtype(kind[a['componentType']])
            return np.ndarray((a['count'], 4), t, g.b, v.get('byteOffset', 0) + a.get('byteOffset', 0), (v.get('byteStride', 4 * t.itemsize), t.itemsize))

        for x in j['nodes']:
            if 'mesh' not in x: continue
            mesh = j['meshes'][x['mesh']]; names = [g.name(i) for i in j['skins'][x['skin']]['joints']] if 'skin' in x else []
            for p in mesh['primitives']:
                mat = j['materials'][p['material']].get('name', '?') if 'material' in p else 'no material'
                print('  ', x.get('name', mesh.get('name', '?')), 'material:', mat)
                if 'JOINTS_0' not in p['attributes'] or not names: print('       not on any bone'); continue
                bone, w = four(p['attributes']['JOINTS_0']), four(p['attributes']['WEIGHTS_0']).astype(float)
                most = bone[np.arange(len(bone)), w.argmax(1)]
                for b, n in sorted(zip(*np.unique(most, return_counts=True)), key=lambda t: -t[1]): print(f'      {n:6}  {names[b]}')


def hands(path, bone, clips, weapon=None):
    g = Glb(path); held = g.find(bone)
    if weapon:
        w = Glb(weapon); bind = w.pose()[w.find(bone)]
    else: bind = g.pose()[held]
    for c in clips.split(','):
        t = g.tracks(c)
        for at in (0, 0.5):
            p = g.pose(t, at); back = bind @ np.linalg.inv(p[held])
            print(c, at, {g.name(i): game((back @ p[i])[:3, 3]).tolist() for i in g.joints if any(h in g.name(i).lower() for h in HAND)})


def draw(path, out, side='three', texture=None):
    import bpy
    from mathutils import Vector
    bpy.ops.wm.read_factory_settings(use_empty=True); had = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path); sc = bpy.context.scene
    shapes = {b.custom_shape for o in bpy.data.objects if o.type == 'ARMATURE' for b in o.pose.bones if b.custom_shape}
    obs = [o for o in bpy.data.objects if o.type == 'MESH' and o not in had and o not in shapes]
    for o in shapes: o.hide_render = True
    pts = [o.matrix_world @ v.co for o in obs for v in o.data.vertices]
    lo, hi = Vector(map(min, zip(*pts))), Vector(map(max, zip(*pts))); mid = (lo + hi) / 2
    cam = bpy.data.objects.new('camera', bpy.data.cameras.new('camera')); sc.collection.objects.link(cam); sc.camera = cam
    cam.data.type = 'ORTHO'; cam.data.ortho_scale = max(hi - lo) * 1.5; cam.data.clip_end = 1000
    way = Vector({'top': (0, 0, 1), 'front': (0, -1, 0), 'left': (1, 0, 0), 'right': (-1, 0, 0), 'three': (.7, -.7, .35)}[side]).normalized()
    cam.location = mid + way * (hi - lo).length * 2; cam.rotation_euler = way.to_track_quat('Z', 'Y').to_euler()
    sc.render.engine = 'BLENDER_WORKBENCH'; s = sc.display.shading
    s.light, s.color_type, s.show_cavity = 'STUDIO', 'TEXTURE' if texture else 'SINGLE', True
    sc.render.resolution_x, sc.render.resolution_y, sc.render.filepath = 1000, 700, __import__('os').path.abspath(out)
    bpy.ops.render.render(write_still=True)
    u = 0.0254
    print('box', [round(n, 1) for n in (-hi.y / u, lo.x / u, lo.z / u)], 'to', [round(n, 1) for n in (-lo.y / u, hi.x / u, hi.z / u)])


if __name__ == '__main__':
    args = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]
    does = {'bones': bones, 'weights': weights, 'hands': hands, 'draw': draw}
    if not args or args[0] not in does: sys.exit('bones, weights, hands or draw: see the first lines of this file')
    does[args[0]](*args[1:])
