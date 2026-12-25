//! Particles that melt into one another: the green slime of Rubick's staff. Every particle adds to a
//! field round it, and a mesh is drawn where the field is as strong as it has to be. The game finds that
//! mesh on the GPU, in its `implicit_surface` shader; there are few such particles, so it is done here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::assembly::{instance, still, Assembly, BONES, FRAME, INSTANCES};
use crate::flock::Filled;
use crate::model::{Field, IndexBuffer, Mesh, MeshDraw, VertexBuffer};
use crate::particle::math::{v3, V3};
use crate::particle::state::{Particle, Scope};
use crate::particle::value::{Def, Number, Strength};
use crate::scene::{Binding, Resource};
use crate::Result;

/// The most triangles of one system, and how many a particle has room for.
const MOST: usize = 4096;
const EACH: usize = 96;
/// The bytes of a corner of the mesh: its place and its normal.
const CORNER: usize = 24;
/// DXGI's three floats.
const FLOATS: u32 = 6;
/// The finest grid, in steps to the radius of a particle's field: the game's own files keep to 2.
const FINEST: f64 = 16.0;

pub struct Blob {
    material: String,
    strength: Strength,
    /// The step of the grid, how far a particle's field reaches, and how large one alone looks.
    step: Number,
    reach: Number,
    radius: Number,
    /// The control point whose three numbers multiply those.
    scale: Option<i32>,
    spot: Option<Spot>,
}

struct Spot {
    draw: usize,
    corners: usize,
    indices: usize,
    /// How many triangles there may be, and as many corners.
    room: usize,
}

impl Blob {
    /// Why its particles are not drawn here, if they are not.
    pub fn read(d: &Def) -> std::result::Result<Blob, &'static str> {
        let material = d.text("m_hMaterial");
        if material.is_empty() {
            return Err("blobs without a material");
        }
        Ok(Blob {
            material: material.into(),
            strength: Strength::read(*d),
            step: d.number("m_cubeWidth", 1.0),
            reach: d.number("m_cutoffRadius", 3.3),
            radius: d.number("m_renderRadius", 1.3),
            scale: Some(d.int("m_nScaleCP", -1)).filter(|&point| point >= 0),
            spot: None,
        })
    }

    /// Gives it a draw in the scene, with nothing in it yet.
    pub(crate) fn assemble(&mut self, a: &mut Assembly, room: usize) -> Result<()> {
        let room = (room * EACH).clamp(EACH, MOST);
        let (mesh, part) = empty(room);
        // the mesh is made where the particles are, so its one bone does not move it
        let unmoved = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let rows = still().into_iter().chain([unmoved]).flatten();
        let bones = a.buffer(rows.flat_map(f32::to_le_bytes).collect());
        let one = instance(u32::MAX, 0, &mesh);
        let instances = a.buffer(one.into_iter().flat_map(u32::to_le_bytes).collect());
        let mut common = a.common.clone();
        common.retain(|b| b.set != FRAME || (b.binding != BONES && b.binding != INSTANCES));
        for (binding, buffer) in [(BONES, bones), (INSTANCES, instances)] {
            common.push(Binding { set: FRAME, binding, resource: Resource::Storage(buffer) });
        }
        let draw = a.scene.draws.len();
        a.draw(&mesh, &part, &self.material, common, &[0])?;
        let Some(made) = a.scene.draws.get_mut(draw) else { return Ok(()) };
        made.instances = 0;
        self.spot = Some(Spot { draw, corners: made.streams[0].buffer, indices: made.index_buffer, room });
        Ok(())
    }

    /// Hands over the mesh round the particles as they are now.
    pub fn fill(&self, ps: &[Particle], s: &Scope, give: &mut dyn FnMut(Filled) -> Result<()>) -> Result<()> {
        let Some(spot) = &self.spot else { return Ok(()) };
        let scale = self.scale.map_or(v3(1.0, 1.0, 1.0), |point| s.worth(point));
        let field = Melt {
            step: self.step.system(s) * scale.x,
            reach: self.reach.system(s) * scale.y,
            radius: self.radius.system(s) * scale.z,
        };
        let at: Vec<V3> = ps.iter().map(|p| p.now.pos).filter(|at| at.length().is_finite()).collect();
        let shown = self.strength.now(s) > 0.0;
        let (corners, mut indices) = if shown { field.mesh(&at, spot.room) } else { Default::default() };
        let count = u32::from(!indices.is_empty());
        if count > 0 {
            // what is left of the draw are triangles of no size
            indices.resize(spot.room * 3, 0);
        }
        let corners: Vec<u8> = corners
            .iter()
            .flat_map(|(at, normal)| [at.x, at.y, at.z, normal.x, normal.y, normal.z])
            .flat_map(|v| (v as f32).to_le_bytes())
            .collect();
        let indices: Vec<u8> = indices.into_iter().flat_map(u16::to_le_bytes).collect();
        give(Filled {
            draws: spot.draw..spot.draw + 1,
            count,
            buffers: vec![(spot.corners, &corners), (spot.indices, &indices)],
        })
    }
}

/// A mesh with room for so many triangles and as many corners.
fn empty(room: usize) -> (Mesh, MeshDraw) {
    let field = |semantic: &str, offset| Field { semantic: semantic.into(), index: 0, dxgi: FLOATS, offset };
    let corners = VertexBuffer {
        stride: CORNER as u32,
        count: room,
        data: vec![0; room * CORNER],
        fields: vec![field("POSITION", 0), field("NORMAL", 12)],
    };
    let draw = MeshDraw {
        material: String::new(),
        vertex_buffers: vec![(0, 0)],
        index_buffer: 0,
        first_index: 0,
        index_count: room as u32 * 3,
        base_vertex: 0,
        tint: [1.0; 3],
        alpha: 1.0,
    };
    let index_buffers = vec![IndexBuffer { width: 2, data: vec![0; room * 6] }];
    (Mesh { vertex_buffers: vec![corners], index_buffers, ..Mesh::default() }, draw)
}

type Node = [i32; 3];
type Corner = (V3, V3);

struct Melt {
    step: f64,
    reach: f64,
    radius: f64,
}

impl Melt {
    /// What a particle so far away, squared, adds to the field: a quarter at its middle, nothing at
    /// the end of its reach.
    fn adds(&self, squared: f64) -> f64 {
        let reach = self.reach * self.reach;
        if squared > reach { 0.0 } else { (0.5 - squared / (2.0 * reach)).powi(2) }
    }

    fn place(&self, node: Node) -> V3 {
        V3::of(|i| f64::from(node[i]) * self.step)
    }

    /// Its corners with their normals, and its triangles, no more than `room` of either.
    fn mesh(&self, particles: &[V3], room: usize) -> (Vec<Corner>, Vec<u16>) {
        let (mut corners, mut indices) = (Vec::new(), Vec::new());
        // as the game does: a field this short or a blob this small is not drawn
        let radius = self.radius.min(self.reach * 0.999);
        let sound = self.step.is_finite() && self.reach.is_finite() && self.step > 0.0;
        if !sound || self.reach < 0.01 || radius < 0.01 || self.reach / self.step > FINEST {
            return (corners, indices);
        }
        let enough = self.adds(radius * radius);
        let mut field: HashMap<Node, f64> = HashMap::new();
        for p in particles {
            let [from, to] = [-self.reach, self.reach].map(|r| [p.x, p.y, p.z].map(|v| (v + r) / self.step));
            let span = |i: usize| from[i].ceil() as i32..=to[i].floor() as i32;
            for x in span(0) {
                for y in span(1) {
                    for z in span(2) {
                        let node = [x, y, z];
                        *field.entry(node).or_default() += self.adds((self.place(node) - *p).squared());
                    }
                }
            }
        }
        let strength = |node: &Node| field.get(node).copied().unwrap_or(0.0) - enough;
        let cells: BTreeSet<Node> = field
            .keys()
            .filter(|node| strength(node) > 0.0)
            .flat_map(|n| (0..8).map(|c| [0, 1, 2].map(|i| n[i] - (c >> i & 1))))
            .collect();

        let mut known: BTreeMap<[Node; 2], u16> = BTreeMap::new();
        for cell in cells {
            let node = |corner: usize| [0, 1, 2].map(|i| cell[i] + (corner >> i & 1) as i32);
            for ring in rings(|corner| strength(&node(corner)) > 0.0) {
                if corners.len() + ring.len() > room || indices.len() / 3 + ring.len() - 2 > room {
                    return (corners, indices);
                }
                let ring: Vec<u16> = ring
                    .into_iter()
                    .map(|[a, b]| {
                        let (a, b) = (node(a), node(b));
                        *known.entry([a, b]).or_insert_with(|| {
                            let (low, high) = (strength(&a), strength(&b));
                            let at = self.place(a).lerp(self.place(b), low / (low - high));
                            corners.push((at, self.outward(at, particles)));
                            (corners.len() - 1) as u16
                        })
                    })
                    .collect();
                indices.extend((1..ring.len() - 1).flat_map(|i| [ring[0], ring[i], ring[i + 1]]));
            }
        }
        (corners, indices)
    }

    /// Away from the particles near, the nearer the more.
    fn outward(&self, at: V3, particles: &[V3]) -> V3 {
        let away = |p: &V3| (at - *p) * self.adds((at - *p).squared());
        particles.iter().map(away).fold(V3::default(), |sum, v| sum + v).unit()
    }
}

/// Where a surface cuts the edges of a cube: rings of edges, each by its two corners, the lower
/// first, counterclockwise as seen from outside of it. A corner's number has a bit for each axis.
fn rings(inside: impl Fn(usize) -> bool) -> Vec<Vec<[usize; 2]>> {
    let mut next: BTreeMap<[usize; 2], [usize; 2]> = BTreeMap::new();
    for axis in 0..3 {
        let (b, c) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
        for far in [false, true] {
            // round the face, counterclockwise from outside of the cube
            let face = if far { [0, b, b | c, c].map(|v| v | 1 << axis) } else { [0, c, b | c, b] };
            let edge = |i: usize| {
                let (p, q) = (face[i % 4], face[(i + 1) % 4]);
                [p.min(q), p.max(q)]
            };
            for i in 0..4 {
                // the surface goes round each run of corners inside, so two faces that meet agree
                if inside(face[i]) || !inside(face[(i + 1) % 4]) {
                    continue;
                }
                let leaves = (i + 1..i + 4).find(|&j| !inside(face[(j + 1) % 4])).unwrap_or(i + 3);
                next.insert(edge(i), edge(leaves));
            }
        }
    }
    let mut out = Vec::new();
    while let Some((first, mut at)) = next.pop_first() {
        let mut ring = vec![first];
        while at != first {
            ring.push(at);
            let Some(on) = next.remove(&at) else { break };
            at = on;
        }
        out.push(ring);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every edge of a closed mesh is walked once each way.
    fn closed(indices: &[u16]) -> bool {
        let mut walked = BTreeSet::new();
        let edges = indices.chunks(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
        edges.for_each(|e| assert!(walked.insert(e), "{e:?} twice"));
        !walked.is_empty() && walked.iter().all(|&(a, b)| walked.contains(&(b, a)))
    }

    #[test]
    fn every_way_to_cut_a_cube_gives_whole_rings() {
        for case in 1..255usize {
            let inside = |corner: usize| case >> corner & 1 == 1;
            let rings = rings(inside);
            let cut = (0..8).flat_map(|c| [1, 2, 4].map(|b| (c, c | b))).filter(|&(a, b)| a != b);
            let cut = cut.filter(|&(a, b)| inside(a) != inside(b)).count();
            assert_eq!(rings.iter().map(Vec::len).sum::<usize>(), cut, "{case}");
            assert!(rings.iter().all(|r| r.len() >= 3), "{case}");
        }
    }

    #[test]
    fn one_particle_is_a_ball_and_two_near_melt() {
        let melt = Melt { step: 0.8, reach: 8.0, radius: 4.0 };
        let (corners, indices) = melt.mesh(&[v3(1.1, 2.2, 3.3)], MOST);
        assert!(closed(&indices));
        for (at, normal) in &corners {
            let out = *at - v3(1.1, 2.2, 3.3);
            assert!((out.length() - 4.0).abs() < 0.1, "{}", out.length());
            assert!(normal.dot(out.unit()) > 0.999);
        }
        for t in indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| corners[usize::from(i)]);
            assert!((b.0 - a.0).cross(c.0 - a.0).dot(a.1) >= 0.0);
        }
        // apart by more than both are wide, and yet one body
        let (corners, indices) = melt.mesh(&[v3(0.0, 0.0, 0.0), v3(8.2, 0.0, 0.0)], MOST);
        assert!(closed(&indices));
        assert!(corners.iter().any(|(at, _)| (at.x - 4.1).abs() < 0.5));
    }

    #[test]
    fn nothing_is_drawn_without_a_size_and_never_more_than_fits() {
        let at = [v3(0.0, 0.0, 0.0)];
        assert!(Melt { step: 4.0, reach: 0.0, radius: 4.0 }.mesh(&at, MOST).1.is_empty());
        assert!(Melt { step: 0.0, reach: 8.0, radius: 4.0 }.mesh(&at, MOST).1.is_empty());
        let (corners, indices) = Melt { step: 1.0, reach: 8.0, radius: 4.0 }.mesh(&at, 50);
        assert!(corners.len() <= 50 && indices.len() <= 150 && !indices.is_empty());
    }
}
