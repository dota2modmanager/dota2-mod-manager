//! Cloth and whatever hangs from a model, swung the way the game swings it.
//!
//! The `PHYS` block of a `.vmdl_c` holds nodes (points tied to bones) and the rules between them:
//! rods that keep two nodes within some distance, ropes that turn the bones of a chain along it,
//! capsules a cape may not enter. The game moves the nodes 60 times a second: each goes on as it went,
//! falls, is drawn to where the animation has it, then the rules put it right. The bones follow.
//!
//! Left out, as few models have them: bends, hinges, twists, triangles, the pressure inside
//! a closed cloth, wind, and the solids marked for a painted part of the cloth. Of 2,396 cloths in the
//! game 33 end up with a rod stretched by more than half, most of them by a unit or two.

use mm_core::kv3::{self, Block, Node};
use mm_core::{ntro, resource};

use crate::animation::Stand;
use crate::model::{floats, items, number, text, whole, Bone};
use crate::pose::{joined, rows, undone, Rows, STILL};

pub const STEP: f32 = 1.0 / 60.0;

/// How high over the stage's floor the loadout's ground is for cloth, as measured in the game.
const GROUND: f32 = 4.0;

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}

fn by(a: V, s: f32) -> V {
    a.map(|v| v * s)
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: V) -> Option<V> {
    let l = length(a);
    (l > 1e-6).then(|| by(a, 1.0 / l))
}

fn place(r: &Rows) -> V {
    [r[3], r[7], r[11]]
}

fn column(r: &Rows, i: usize) -> V {
    [r[i], r[4 + i], r[8 + i]]
}

fn placed(mut r: Rows, at: V) -> Rows {
    (r[3], r[7], r[11]) = (at[0], at[1], at[2]);
    r
}

fn columns(x: V, y: V, z: V) -> Rows {
    [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0]
}

/// A point of a bone's space, in the model's.
fn out_of(r: &Rows, p: V) -> V {
    add(place(r), turned(r, p))
}

fn turned(r: &Rows, p: V) -> V {
    std::array::from_fn(|i| r[i * 4] * p[0] + r[i * 4 + 1] * p[1] + r[i * 4 + 2] * p[2])
}

/// The shortest turn that takes the direction of `a` to that of `b`.
fn swing(a: V, b: V) -> Rows {
    let (Some(a), Some(b)) = (unit(a), unit(b)) else { return STILL };
    let half = match unit(add(a, b)) {
        Some(h) => h,
        // right round: about anything square to it
        None => return rows_of(any_square(a), 0.0),
    };
    rows_of(cross(a, half), dot(a, half))
}

fn rows_of(axis: V, w: f32) -> Rows {
    rows(&Stand { position: [0.0; 3], rotation: [axis[0], axis[1], axis[2], w], scale: 1.0 })
}

fn any_square(a: V) -> V {
    let other = if a[0].abs() < 0.7 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(a, other)).unwrap_or([0.0, 0.0, 1.0])
}

#[derive(Debug, Clone, Copy, Default)]
struct Rod {
    nodes: [usize; 2],
    least: f32,
    most: f32,
    /// How much of the correction the first node takes.
    weight: f32,
    relax: f32,
}

/// How a node moves by itself.
#[derive(Debug, Clone, Copy, Default)]
struct Pull {
    damping: f32,
    /// Towards the animation: one adds speed, the other moves the node and takes speed away.
    force: f32,
    vertex: f32,
    gravity: f32,
    /// The two are a part of the way to the animation and a part of the speed to lose instead, and
    /// work between the rules.
    spring: bool,
}

#[derive(Debug, Clone)]
struct Stray {
    goal: usize,
    node: usize,
    most: f32,
    relax: f32,
}

/// Something solid on a bone: a ball, or two with everything between them.
#[derive(Debug, Clone)]
struct Solid {
    node: usize,
    mask: u32,
    ends: [[f32; 4]; 2],
}

#[derive(Debug, Clone)]
struct Slab {
    node: usize,
    mask: u32,
    frame: Rows,
    size: V,
}

/// The nodes that lie on the ground when they reach it.
#[derive(Debug, Clone)]
struct Ground {
    nodes: Vec<usize>,
    above: f32,
    /// How much of its speed a node keeps there.
    slip: f32,
}

#[derive(Debug, Clone)]
struct Basis {
    node: usize,
    x: [usize; 2],
    y: [usize; 2],
    adjust: Rows,
}

/// A bone's place in another: `by` from `parent`.
#[derive(Debug, Clone)]
struct Offset {
    parent: usize,
    child: usize,
    by: V,
    /// How much of the child's own place stays.
    keep: f32,
}

#[derive(Debug, Clone)]
struct Fit {
    node: usize,
    bone: Rows,
    centre: V,
    weights: Vec<(usize, f32)>,
}

/// What a model's file says of its cloth.
#[derive(Debug, Clone, Default)]
pub struct Cloth {
    /// The model's bone of each node.
    bones: Vec<Option<usize>>,
    /// Where the nodes were as the cloth was made.
    made: Vec<V>,
    /// The first so many follow the animation and nothing else.
    fixed: usize,
    /// Of those, the first so many do not even turn.
    locked: usize,
    damped: bool,
    attracted: bool,
    pulls: Vec<Pull>,
    rounds: usize,
    /// In how many of the last rounds the springs pull.
    spring_rounds: usize,
    /// Four rods at once: each of the four sees the nodes as they were before any of them.
    rods: Vec<Vec<Rod>>,
    strays: Vec<Stray>,
    radii: Vec<f32>,
    masks: Vec<u32>,
    solids: Vec<Solid>,
    slabs: Vec<Slab>,
    follows: Vec<(usize, usize, f32)>,
    /// Bones of the animation that hang from a bone the cloth turns, each after what it hangs from:
    /// the slug in Bex's cauldron, and its tentacles.
    hung: Vec<(usize, usize)>,
    offsets: Vec<Offset>,
    soft: Vec<Offset>,
    beside: Vec<(usize, usize)>,
    grounds: Vec<Ground>,
    at_goal: Vec<usize>,
    bases: Vec<Basis>,
    ropes: Vec<(Vec<usize>, f32)>,
    free: Vec<usize>,
    reverse: Vec<Offset>,
    fits: Vec<Fit>,
    on_parent: Vec<Offset>,
}

/// Where the nodes of a cloth are, and where they were a step before.
#[derive(Debug, Clone, Default)]
pub struct Swing {
    now: Vec<V>,
    before: Vec<V>,
    /// The nodes before the last step as they were drawn, to show a moment between two steps.
    shown: Vec<V>,
    /// Where they were the step before `shown`.
    older: Vec<V>,
}

struct Reader<'a> {
    kv: &'a Block,
    fe: &'a Node,
    nodes: usize,
}

impl Reader<'_> {
    fn list(&self, name: &str) -> &[Node] {
        items(self.fe.get(name))
    }

    fn count(&self, name: &str) -> usize {
        whole(self.kv, self.fe.get(name)).unwrap_or(0)
    }

    fn float(&self, node: &Node, name: &str) -> f32 {
        number(self.kv, node.get(name)).unwrap_or(0.0) as f32
    }

    fn numbers(&self, name: &str) -> Vec<f32> {
        self.list(name).iter().map(|n| self.kv.number_of(n).unwrap_or(0.0) as f32).collect()
    }

    fn many<const N: usize>(&self, node: &Node, name: &str) -> Option<[f32; N]> {
        floats(self.kv, node.get(name))
    }

    /// A node by its number, if there is such a node.
    fn node(&self, node: Option<&Node>) -> Option<usize> {
        whole(self.kv, node).filter(|n| *n < self.nodes)
    }

    fn named(&self, node: &Node, name: &str) -> Option<usize> {
        self.node(node.get(name))
    }

    fn nodes(&self, name: &str) -> Vec<usize> {
        self.list(name).iter().filter_map(|n| self.node(Some(n))).collect()
    }

    fn read<T>(&self, name: &str, one: impl Fn(&Node) -> Option<T>) -> Vec<T> {
        self.list(name).iter().filter_map(one).collect()
    }

    fn offsets(&self, name: &str, parent: &str, child: &str, keep: Option<&str>) -> Vec<Offset> {
        self.read(name, |o| {
            Some(Offset {
                parent: self.named(o, parent)?,
                child: self.named(o, child)?,
                by: self.many(o, "vOffset")?,
                keep: keep.map_or(0.0, |k| self.float(o, k)),
            })
        })
    }

    fn rods(&self) -> Vec<Vec<Rod>> {
        let mut all = self.read("m_SimdRods", |r| {
            let side = |i: usize| items(items(r.get("nNode")).get(i));
            let part = |name: &str| self.many::<4>(r, name);
            let (most, least) = (part("f4MaxDist")?, part("f4MinDist")?);
            let (weight, relax) = (part("f4Weight0")?, part("f4RelaxationFactor")?);
            let rod = |i: usize| {
                let nodes = [self.node(side(0).get(i))?, self.node(side(1).get(i))?];
                Some(Rod { nodes, least: least[i], most: most[i], weight: weight[i], relax: relax[i] })
            };
            Some((0..4).filter_map(rod).collect())
        });
        if all.is_empty() {
            all = self.read("m_Rods", |r| {
                let nodes = items(r.get("nNode"));
                Some(vec![Rod {
                    nodes: [self.node(nodes.first())?, self.node(nodes.get(1))?],
                    least: self.float(r, "flMinDist"),
                    most: self.float(r, "flMaxDist"),
                    weight: self.float(r, "flWeight0"),
                    relax: self.float(r, "flRelaxationFactor"),
                }])
            });
        }
        // a stiff four-cornered piece is as good as rods between all its corners. The lock on Slark's
        // helmet hangs by one and no rod; Bex's cauldron has rods too, but only this piece ties its top to
        // the handle
        let free = self.numbers("m_NodeInvMasses");
        let pieces = self.read("m_Quads", |q| {
            let nodes: Vec<usize> = items(q.get("nNode")).iter().map(|n| self.node(Some(n))).collect::<Option<_>>()?;
            let shape: Vec<[f32; 4]> =
                items(q.get("vShape")).iter().map(|v| floats(self.kv, Some(v))).collect::<Option<_>>()?;
            Some(stiff(nodes.try_into().ok()?, &shape.try_into().ok()?, &free))
        });
        // the rods of one list are worked out together, and these share nodes
        all.extend(pieces.into_iter().flatten().map(|rod| vec![rod]));
        all
    }

    /// The list starts with where each rope ends in it.
    fn ropes(&self) -> Vec<Vec<usize>> {
        let all: Vec<usize> = self.list("m_Ropes").iter().map(|n| whole(self.kv, Some(n)).unwrap_or(0)).collect();
        let count = self.count("m_nRopeCount");
        let mut start = count;
        let mut out = vec![];
        for end in all.iter().take(count) {
            let rope = all.get(start..*end).unwrap_or(&[]);
            if rope.len() > 1 && rope.iter().all(|n| *n < self.nodes) {
                out.push(rope.to_vec());
            }
            start = *end;
        }
        out
    }

    fn fits(&self) -> Vec<Fit> {
        let weights = self.read("m_FitWeights", |w| Some((self.named(w, "nNode")?, self.float(w, "flWeight"))));
        let mut start = 0;
        let mut out = vec![];
        for f in self.list("m_FitMatrices") {
            let end = whole(self.kv, f.get("nEnd")).unwrap_or(start);
            let own = weights.get(start..end).unwrap_or(&[]).to_vec();
            start = end;
            let (node, bone) = (self.named(f, "nNode"), self.many(f, "bone"));
            if let (Some(node), Some(bone), Some(centre)) = (node, bone, self.many(f, "vCenter")) {
                out.push(Fit { node, bone: rows(&stand(bone)), centre, weights: own });
            }
        }
        out
    }
}

/// The eight numbers of a transform: position, scale, turn.
/// Rods between all corners of a piece, each as long as the piece is made; `free` is how easy each node
/// is to move, 0 for one that does not.
fn stiff(nodes: [usize; 4], shape: &[[f32; 4]; 4], free: &[f32]) -> Vec<Rod> {
    let ease = |i: usize| free.get(nodes[i]).copied().unwrap_or(0.0);
    let pairs = (0..4).flat_map(|i| (i + 1..4).map(move |j| (i, j)));
    let moving = pairs.filter(|&(i, j)| nodes[i] != nodes[j] && ease(i) + ease(j) > 0.0);
    let rod = |(i, j): (usize, usize)| {
        let long = length(std::array::from_fn(|k| shape[i][k] - shape[j][k]));
        Rod { nodes: [nodes[i], nodes[j]], least: long, most: long, weight: ease(i) / (ease(i) + ease(j)), relax: 1.0 }
    };
    moving.map(rod).collect()
}

fn stand(v: [f32; 8]) -> Stand {
    Stand { position: [v[0], v[1], v[2]], scale: v[3], rotation: [v[4], v[5], v[6], v[7]] }
}

impl Cloth {
    /// The cloth of a compiled model whose skeleton is `bones`; None for a model without any.
    pub fn read(file: &[u8], bones: &[Bone]) -> Result<Option<Cloth>, String> {
        let blocks = resource::blocks(file).map_err(|e| e.to_string())?;
        if !blocks.iter().any(|b| b.name == "PHYS") {
            return Ok(None);
        }
        let data = resource::data(file, "PHYS", 0).map_err(|e| e.to_string())?;
        let kv = kv3::read(data).map_err(|e| format!("cloth: {e}"))?;
        Ok(Self::from_tree(&kv, bones))
    }

    /// The cloth of a standalone `.vphys_c` file (KV3 or NTRO).
    pub fn read_file(file: &[u8], bones: &[Bone]) -> Result<Option<Cloth>, String> {
        let kv = ntro::read_data(file).map_err(|e| format!("cloth: {e}"))?;
        Ok(Self::from_tree(&kv, bones))
    }

    /// Embedded cloth first, else the first external `.vphys_c` named in `m_refPhysicsData`.
    pub fn read_with(
        file: &[u8],
        bones: &[Bone],
        read: impl Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Option<Cloth>, String> {
        if let Some(cloth) = Self::read(file, bones)? {
            return Ok(Some(cloth));
        }
        let data = ntro::read_data(file).map_err(|e| format!("cloth: {e}"))?;
        for path in items(data.root.get("m_refPhysicsData")).iter().map(|n| text(Some(n))).filter(|s| !s.is_empty()) {
            let Some(bytes) = read(&format!("{path}_c")) else { continue };
            if let Some(cloth) = Self::read_file(&bytes, bones)? {
                return Ok(Some(cloth));
            }
        }
        Ok(None)
    }

    fn from_tree(kv: &Block, bones: &[Bone]) -> Option<Cloth> {
        let fe = kv.root.get("m_pFeModel")?;
        let names: Vec<String> = items(fe.get("m_CtrlName")).iter().map(|n| text(Some(n))).collect();
        let r = Reader { kv, fe, nodes: names.len() };
        let made = r.read("m_InitPose", |p| floats(kv, Some(p)).map(|v| rows(&stand(v))));
        let fixed = r.count("m_nStaticNodes");
        let moving = r.count("m_nNodeCount").min(names.len());
        if made.len() < names.len() || fixed >= moving {
            return None;
        }
        let flags = r.count("m_nDynamicNodeFlags");
        let sprung: Vec<usize> = r.read("m_GoalDampedSpringIntegrators", |n| whole(kv, Some(n)));
        let spring = |i: usize| {
            let own = i.saturating_sub(fixed);
            flags & 0x80 != 0 && (sprung.is_empty() || sprung.get(own / 32).is_some_and(|w| w >> (own % 32) & 1 != 0))
        };
        let pull = |(i, n): (usize, &Node)| Pull {
            damping: r.float(n, "flPointDamping"),
            force: r.float(n, "flAnimationForceAttraction"),
            vertex: r.float(n, "flAnimationVertexAttraction"),
            gravity: r.float(n, "flGravity"),
            spring: spring(i),
        };
        let pulls: Vec<Pull> = r.list("m_NodeIntegrator").iter().enumerate().map(pull).collect();
        // the marked ones hold a painted part of the cloth, and mostly from inside
        let plain = |s: &Node| whole(kv, s.get("nFlags")).unwrap_or(0) == 0;
        let solid = |s: &Node, ends| {
            plain(s).then_some(())?;
            Some(Solid { node: r.named(s, "nNode")?, mask: whole(kv, s.get("nCollisionMask"))? as u32, ends })
        };
        let mut solids = r.read("m_TaperedCapsuleRigids", |s| {
            let ends = items(s.get("vSphere"));
            solid(s, [floats(kv, ends.first())?, floats(kv, ends.get(1))?])
        });
        solids.extend(r.read("m_SphereRigids", |s| r.many(s, "vSphere").and_then(|b| solid(s, [b; 2]))));
        let signed = |rope: Vec<usize>| {
            // a chain whose bones point back along it
            let along: f32 =
                rope.windows(2).map(|w| dot(column(&made[w[0]], 0), sub(place(&made[w[1]]), place(&made[w[0]])))).sum();
            (rope, if along < 0.0 { -1.0 } else { 1.0 })
        };
        let find = |name: &String| bones.iter().position(|b| b.name.eq_ignore_ascii_case(name));
        let mut cloth = Cloth {
            bones: names.iter().map(find).collect(),
            made: made.iter().map(place).collect(),
            fixed,
            locked: r.count("m_nRotLockStaticNodes"),
            damped: flags & 0x100 != 0,
            attracted: flags & 0x600 != 0,
            pulls: (0..moving).map(|i| pulls.get(i).copied().unwrap_or_default()).collect(),
            rounds: (r.count("m_nExtraIterations") + 1).min(16),
            spring_rounds: r.count("m_nExtraGoalIterations") + 1,
            rods: r.rods(),
            strays: r.read("m_AnimStrayRadii", |s| {
                let nodes = items(s.get("nNode"));
                Some(Stray {
                    goal: r.node(nodes.first())?,
                    node: r.node(nodes.get(1))?,
                    most: r.float(s, "flMaxDist"),
                    relax: r.float(s, "flRelaxationFactor"),
                })
            }),
            radii: r.numbers("m_NodeCollisionRadii"),
            masks: r.numbers("m_TreeCollisionMasks").into_iter().map(|m| m as u32).collect(),
            solids,
            slabs: r.read("m_BoxRigids", |s| {
                plain(s).then_some(())?;
                Some(Slab {
                    node: r.named(s, "nNode")?,
                    mask: whole(kv, s.get("nCollisionMask"))? as u32,
                    frame: rows(&stand(r.many(s, "tmFrame2")?)),
                    size: r.many(s, "vSize")?,
                })
            }),
            follows: r.read("m_FollowNodes", |f| {
                Some((r.named(f, "nParentNode")?, r.named(f, "nChildNode")?, r.float(f, "flWeight")))
            }),
            hung: r.read("m_DynKinLinks", |l| Some((r.named(l, "m_nParent")?, r.named(l, "m_nChild")?))),
            offsets: r.offsets("m_CtrlOffsets", "nCtrlParent", "nCtrlChild", None),
            soft: r.offsets("m_CtrlSoftOffsets", "nCtrlParent", "nCtrlChild", Some("flAlpha")),
            beside: r.read("m_CtrlOsOffsets", |o| Some((r.named(o, "nCtrlParent")?, r.named(o, "nCtrlChild")?))),
            grounds: r.read("m_WorldCollisionParams", |w| {
                let end = |name: &str| whole(kv, w.get(name));
                let nodes = r.nodes("m_WorldCollisionNodes");
                Some(Ground {
                    nodes: nodes.get(end("nListBegin")?..end("nListEnd")?)?.to_vec(),
                    above: number(kv, fe.get("m_flAddWorldCollisionRadius")).unwrap_or(0.0) as f32,
                    slip: r.float(w, "flWorldFriction") * (1.0 - r.float(w, "flGroundFriction")),
                })
            }),
            at_goal: r.nodes("m_LockToGoal"),
            bases: r
                .read("m_NodeBases", |b| {
                    let turn: [f32; 4] = r.many(b, "qAdjust")?;
                    Some(Basis {
                        node: r.named(b, "nNode")?,
                        x: [r.named(b, "nNodeX0")?, r.named(b, "nNodeX1")?],
                        y: [r.named(b, "nNodeY0")?, r.named(b, "nNodeY1")?],
                        adjust: rows_of([turn[0], turn[1], turn[2]], turn[3]),
                    })
                })
                .into_iter()
                .skip(r.count("m_nNodeBaseJiggleboneDependsCount"))
                .collect(),
            ropes: r.ropes().into_iter().map(signed).collect(),
            free: r.nodes("m_FreeNodes"),
            reverse: r.offsets("m_ReverseOffsets", "nTargetNode", "nBoneCtrl", None),
            fits: r.fits(),
            on_parent: r.offsets("m_LockToParent", "nCtrlParent", "nCtrlChild", None),
        };
        cloth.hold_adrift();
        Some(cloth)
    }

    /// Nodes that nothing ties to the skeleton would fall for ever: they stay with the animation.
    fn hold_adrift(&mut self) {
        let mut held: Vec<bool> = (0..self.made.len()).map(|i| i < self.fixed || i >= self.pulls.len()).collect();
        for (i, pull) in self.pulls.iter().enumerate() {
            let drawn = if pull.spring { pull.force > 0.0 } else { self.attracted && pull.force + pull.vertex > 0.0 };
            held[i] |= drawn || pull.gravity == 0.0;
        }
        self.at_goal.iter().for_each(|i| held[*i] = true);
        self.strays.iter().for_each(|s| held[s.node] = true);
        loop {
            let mut more = false;
            for rod in self.rods.iter().flatten().filter(|r| r.relax > 0.0) {
                let [a, b] = rod.nodes;
                more |= held[a] != held[b];
                held[a] |= held[b];
                held[b] = held[a];
            }
            if !more {
                break;
            }
        }
        self.at_goal.extend((0..held.len()).filter(|i| !held[*i]));
    }

    /// Where the animation has each node, what hangs from the cloth going with it: `now` is where the
    /// nodes were last, nothing for a cloth not swung yet.
    fn animated(&self, stands: &[Rows], now: &[V]) -> Vec<Rows> {
        let own = |(i, bone): (usize, &Option<usize>)| {
            bone.and_then(|b| stands.get(b).copied()).unwrap_or_else(|| placed(STILL, self.made[i]))
        };
        let mut out: Vec<Rows> = self.bones.iter().enumerate().map(own).collect();
        if now.len() == out.len() && !self.hung.is_empty() {
            let old = out.clone();
            for &(parent, child) in &self.hung {
                let base = self.bases.iter().find(|b| b.node == parent);
                let held = base.map_or(out[parent], |b| b.stand(now, &out[parent], place(&out[parent])));
                out[child] = joined(&held, &joined(&undone(&old[parent]), &old[child]));
            }
        }
        for o in &self.offsets {
            out[o.child] = placed(out[o.parent], out_of(&out[o.parent], o.by));
        }
        for o in &self.soft {
            let at = out_of(&out[o.parent], o.by);
            let mixed = add(by(place(&out[o.child]), o.keep), by(at, 1.0 - o.keep));
            out[o.child] = placed(out[o.child], mixed);
        }
        for (parent, child) in &self.beside {
            out[*child] = placed(out[*parent], add(place(&out[*parent]), [0.0, -20.0, 0.0]));
        }
        out
    }

    /// The nodes standing still where the animation has them.
    pub fn still(&self, stands: &[Rows]) -> Swing {
        let now: Vec<V> = self.animated(stands, &[]).iter().map(place).collect();
        Swing { before: now.clone(), older: now.clone(), shown: now.clone(), now }
    }

    /// One step, to the moment when the bones stand so. `keep` is how much of its speed a node keeps
    /// besides what the model says.
    pub fn step(&self, swing: &mut Swing, stands: &[Rows], keep: f32) {
        let moved = self.animated(stands, &swing.now);
        let goals: Vec<V> = moved.iter().map(place).collect();
        std::mem::swap(&mut swing.older, &mut swing.shown);
        swing.shown.clone_from(&swing.now);
        let now = &mut swing.now;
        // the pulled ones: as fast as they went, and down
        let mut before = now.clone();
        let mut last = std::mem::take(&mut swing.before);
        now[..self.fixed].copy_from_slice(&goals[..self.fixed]);
        for &(parent, child, weight) in &self.follows {
            let by = by(sub(now[parent], before[parent]), weight);
            before[child] = add(before[child], by);
            last[child] = add(last[child], by);
        }
        for (i, pull) in self.pulls.iter().enumerate().skip(self.fixed) {
            let keep = keep * if self.damped { (1.0 - STEP * pull.damping).max(0.0) } else { 1.0 };
            now[i] = add(before[i], by(sub(before[i], last[i]), keep));
            now[i][2] -= pull.gravity * STEP * STEP;
            if self.attracted && !pull.spring {
                let way = sub(goals[i], now[i]);
                let hold = (pull.vertex * STEP).min(1.0);
                before[i] = add(before[i], by(way, (1.0 - hold) * hold));
                now[i] = add(now[i], by(way, 2.0 * pull.force * STEP + hold));
            }
        }
        now[self.pulls.len()..].copy_from_slice(&goals[self.pulls.len()..]);
        let (solids, slabs) = self.solids(&moved);
        for round in 0..self.rounds {
            for four in &self.rods {
                let put: Vec<(usize, V)> = four.iter().flat_map(|rod| rod.put(now)).collect();
                for (node, at) in put {
                    now[node] = at;
                }
            }
            for s in &self.strays {
                let way = sub(now[s.node], goals[s.goal]);
                let far = length(way);
                if far > s.most && far > 0.0 {
                    now[s.node] = add(now[s.node], by(way, (s.most / far - 1.0) * s.relax));
                }
            }
            self.push_out(now, &solids, &slabs);
            if round + self.spring_rounds < self.rounds {
                continue;
            }
            for (i, pull) in self.pulls.iter().enumerate().skip(self.fixed).filter(|(_, p)| p.spring) {
                let (near, calm) = (pull.force.clamp(0.0, 1.0), pull.vertex.clamp(0.0, 1.0));
                now[i] = add(now[i], by(sub(goals[i], now[i]), near));
                let calm = if near > 0.999 { 1.0 } else { calm };
                before[i] = add(before[i], by(sub(now[i], before[i]), calm));
            }
        }
        for ground in &self.grounds {
            for &i in &ground.nodes {
                if now[i][2] < GROUND + ground.above {
                    now[i][2] = GROUND + ground.above;
                    before[i] = add(by(before[i], ground.slip), by(now[i], 1.0 - ground.slip));
                }
            }
        }
        for &i in &self.at_goal {
            now[i] = goals[i];
        }
        before[..self.fixed].copy_from_slice(&now[..self.fixed]);
        swing.before = before;
        if !now.iter().flatten().all(|v| v.is_finite()) {
            *swing = self.still(stands);
        }
    }

    /// The solid things where the animation has them, in the model's space.
    fn solids(&self, moved: &[Rows]) -> (Vec<Solid>, Vec<Slab>) {
        let ball = |frame: &Rows, b: [f32; 4]| {
            let at = out_of(frame, [b[0], b[1], b[2]]);
            [at[0], at[1], at[2], b[3] * length(column(frame, 0))]
        };
        let solids =
            self.solids.iter().map(|s| Solid { ends: s.ends.map(|b| ball(&moved[s.node], b)), ..s.clone() }).collect();
        let slabs = self.slabs.iter().map(|s| Slab { frame: joined(&moved[s.node], &s.frame), ..s.clone() }).collect();
        (solids, slabs)
    }

    fn push_out(&self, now: &mut [V], solids: &[Solid], slabs: &[Slab]) {
        if solids.is_empty() && slabs.is_empty() {
            return;
        }
        // both lists leave the fixed nodes out
        for (own, at) in now[self.fixed..self.pulls.len()].iter_mut().enumerate() {
            let radius = self.radii.get(own).copied().unwrap_or(0.0);
            let mask = self.masks.get(own).copied().unwrap_or(u32::MAX);
            for s in solids.iter().filter(|s| s.mask & mask != 0) {
                *at = s.outside(*at, radius);
            }
            for s in slabs.iter().filter(|s| s.mask & mask != 0) {
                *at = s.outside(*at, radius);
            }
        }
    }

    /// How much further the worst rod is from what it allows than it was as the cloth was made, as a
    /// part of its length.
    pub fn strain(&self, swing: &Swing) -> f32 {
        let off = |rod: &Rod, p: &[V]| {
            let far = length(sub(p[rod.nodes[1]], p[rod.nodes[0]]));
            (far - rod.most).max(rod.least - far).max(0.0) / rod.most.max(5.0)
        };
        let worse = |rod: &Rod| off(rod, &swing.now) - off(rod, &self.made);
        self.rods.iter().flatten().map(worse).fold(0.0, f32::max)
    }

    /// The bones with the cloth's own put where its nodes are. `part` is how much of the last step
    /// has passed.
    pub fn bones(&self, swing: &Swing, stands: &mut [Rows], bones: &[Bone], part: f32) {
        let nodes = self.nodes(swing, stands, part);
        let old = stands.to_vec();
        let mut own: Vec<Option<Rows>> = vec![None; stands.len()];
        for (node, bone) in self.bones.iter().enumerate().skip(self.fixed) {
            if let Some(b) = bone.filter(|b| *b < own.len()) {
                own[b] = Some(nodes[node]);
            }
        }
        // what hangs from such a bone goes with it
        for (i, bone) in bones.iter().enumerate().take(stands.len()) {
            stands[i] = match (own[i], bone.parent.filter(|p| *p < i)) {
                (Some(at), _) => at,
                (None, Some(p)) if stands[p] != old[p] => joined(&stands[p], &joined(&undone(&old[p]), &old[i])),
                _ => old[i],
            };
        }
    }

    fn nodes(&self, swing: &Swing, stands: &[Rows], part: f32) -> Vec<Rows> {
        let moved = self.animated(stands, &swing.now);
        let at = |i: usize| match i < self.fixed {
            true => place(&moved[i]),
            // the middle of each two steps, not the steps: where rods and the pull disagree a cloth
            // jumps between two places with every step, and a cape was seen to tremble
            false => {
                let ends = add(by(swing.older[i], 1.0 - part), by(swing.now[i], part));
                by(add(swing.shown[i], ends), 0.5)
            }
        };
        let p: Vec<V> = (0..moved.len()).map(at).collect();
        let mut out = moved.clone();
        for b in &self.bases {
            out[b.node] = b.stand(&p, &moved[b.node], p[b.node]);
        }
        for (rope, sign) in &self.ropes {
            let along = |from: usize, way: V| {
                let way = by(way, *sign);
                if length(way) <= 0.03 {
                    moved[from]
                } else {
                    joined(&swing_of(&moved[from], way), &turn_of(&moved[from]))
                }
            };
            for (k, pair) in rope.windows(2).enumerate() {
                let (from, to) = (pair[0], pair[1]);
                if k > 0 || from >= self.locked {
                    out[from] = placed(along(from, sub(p[to], p[from])), p[from]);
                }
            }
            let (first, last) = (rope[0], rope[rope.len() - 1]);
            out[last] = match rope.len() {
                2 => placed(along(last, sub(p[last], p[first])), p[last]),
                n => placed(out[rope[n - 2]], p[last]),
            };
        }
        for &i in &self.free {
            out[i] = placed(moved[i], p[i]);
        }
        for o in &self.reverse {
            out[o.child] = placed(out[o.child], sub(p[o.parent], turned(&out[o.child], o.by)));
        }
        for f in &self.fits {
            if let Some(at) = f.stand(&p, &self.made) {
                out[f.node] = at;
            }
        }
        for &i in &self.at_goal {
            out[i] = placed(out[i], p[i]);
        }
        for o in &self.on_parent {
            out[o.child] = placed(out[o.child], out_of(&out[o.parent], o.by));
        }
        out
    }
}

fn turn_of(r: &Rows) -> Rows {
    placed(*r, [0.0; 3])
}

/// What turns a bone's x axis along `way`.
fn swing_of(bone: &Rows, way: V) -> Rows {
    swing(column(bone, 0), way)
}

impl Rod {
    /// Where its two nodes should go.
    fn put(&self, now: &[V]) -> [(usize, V); 2] {
        let [a, b] = self.nodes;
        let way = sub(now[b], now[a]);
        let far = length(way);
        let off = if far > 1e-6 { (far.max(self.least).min(self.most) / far - 1.0) * self.relax } else { 0.0 };
        [(a, sub(now[a], by(way, self.weight * off))), (b, add(now[b], by(way, (1.0 - self.weight) * off)))]
    }
}

impl Solid {
    /// The nearest place outside for a ball of this radius.
    fn outside(&self, at: V, radius: f32) -> V {
        let [a, b] = self.ends.map(|e| [e[0], e[1], e[2]]);
        let axis = sub(b, a);
        let long = dot(axis, axis);
        let along = if long > 1e-6 { (dot(sub(at, a), axis) / long).clamp(0.0, 1.0) } else { 0.0 };
        let near = add(a, by(axis, along));
        let clear = self.ends[0][3] + (self.ends[1][3] - self.ends[0][3]) * along + radius;
        let way = sub(at, near);
        let far = length(way);
        if far >= clear || far < 1e-6 {
            at
        } else {
            add(near, by(way, clear / far))
        }
    }
}

impl Slab {
    fn outside(&self, at: V, radius: f32) -> V {
        let inside = out_of(&undone(&self.frame), at);
        let grown = self.size.map(|s| s + radius);
        let left: V = std::array::from_fn(|i| grown[i] - inside[i].abs());
        let Some(side) = (0..3).min_by(|a, b| left[*a].total_cmp(&left[*b])).filter(|i| left[*i] > 0.0) else {
            return at;
        };
        let mut out = inside;
        out[side] = grown[side].copysign(inside[side]);
        out_of(&self.frame, out)
    }
}

impl Basis {
    /// The turn two lines between nodes give: y along one, x as near to the other as may be.
    fn turn(&self, p: &[V]) -> Rows {
        let y = unit(sub(p[self.y[1]], p[self.y[0]])).unwrap_or([0.0, 1.0, 0.0]);
        let x = sub(p[self.x[1]], p[self.x[0]]);
        let x = sub(x, by(y, dot(x, y)));
        let x = if length(x) > 0.05 { by(x, 1.0 / length(x)) } else { any_square(y) };
        columns(x, y, cross(x, y))
    }

    /// The bone turned so, as big as it was, at a place.
    fn stand(&self, p: &[V], was: &Rows, at: V) -> Rows {
        let size = length(column(was, 0));
        placed(joined(&self.turn(p).map(|v| v * size), &self.adjust), at)
    }
}

impl Fit {
    /// The bone moved as its nodes moved from where they were made, all at once.
    fn stand(&self, p: &[V], made: &[V]) -> Option<Rows> {
        let all: f32 = self.weights.iter().map(|w| w.1).sum();
        if all <= 1e-6 {
            return None;
        }
        let centre = by(self.weights.iter().fold([0.0; 3], |c, (n, w)| add(c, by(p[*n], *w))), 1.0 / all);
        let mut spread = [[0.0; 3]; 3];
        for (n, w) in &self.weights {
            let (to, from) = (sub(p[*n], centre), sub(made[*n], self.centre));
            for (row, t) in spread.iter_mut().zip(to) {
                for (cell, f) in row.iter_mut().zip(from) {
                    *cell += w * t * f;
                }
            }
        }
        let turn = nearest_turn(&spread);
        Some(placed(joined(&turn, &turn_of(&self.bone)), add(centre, turned(&turn, place(&self.bone)))))
    }
}

/// The turn closest to what a 3x3 does (Horn): the quaternion that the largest eigenvalue of a 4x4
/// belongs to, found by stepping towards it.
fn nearest_turn(m: &[[f32; 3]; 3]) -> Rows {
    // m takes the made to the moved, Horn's S the other way round
    let s = |a: usize, b: usize| m[b][a];
    let n = [
        [s(0, 0) + s(1, 1) + s(2, 2), s(1, 2) - s(2, 1), s(2, 0) - s(0, 2), s(0, 1) - s(1, 0)],
        [s(1, 2) - s(2, 1), s(0, 0) - s(1, 1) - s(2, 2), s(0, 1) + s(1, 0), s(2, 0) + s(0, 2)],
        [s(2, 0) - s(0, 2), s(0, 1) + s(1, 0), s(1, 1) - s(0, 0) - s(2, 2), s(1, 2) + s(2, 1)],
        [s(0, 1) - s(1, 0), s(2, 0) + s(0, 2), s(1, 2) + s(2, 1), s(2, 2) - s(0, 0) - s(1, 1)],
    ];
    // enough to make every eigenvalue positive
    let lift = n.iter().map(|r| r.iter().map(|v| v.abs()).sum::<f32>()).fold(0.0, f32::max);
    if lift < 1e-9 {
        return STILL;
    }
    let mut q = [1.0f32, 0.01, 0.01, 0.01];
    for _ in 0..40 {
        let next: [f32; 4] = std::array::from_fn(|i| (0..4).map(|k| n[i][k] * q[k]).sum::<f32>() + lift * q[i]);
        let l = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        q = next.map(|v| v / l);
    }
    rows_of([q[1], q[2], q[3]], q[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain of one fixed node and one that hangs a rod of 10 from it.
    fn chain() -> Cloth {
        let pull = Pull { gravity: 360.0, ..Pull::default() };
        Cloth {
            bones: vec![Some(0), Some(1)],
            made: vec![[0.0, 0.0, 50.0], [10.0, 0.0, 50.0]],
            fixed: 1,
            locked: 1,
            pulls: vec![Pull::default(), pull],
            rounds: 4,
            spring_rounds: 1,
            rods: vec![vec![Rod { nodes: [0, 1], least: 0.0, most: 10.0, weight: 0.0, relax: 1.0 }]],
            ropes: vec![(vec![0, 1], 1.0)],
            ..Cloth::default()
        }
    }

    fn skeleton() -> Vec<Bone> {
        let bone =
            |name: &str, parent, position| Bone { name: name.into(), parent, position, rotation: [0.0, 0.0, 0.0, 1.0] };
        vec![
            bone("root", None, [0.0, 0.0, 50.0]),
            bone("link", Some(0), [10.0, 0.0, 0.0]),
            bone("tip", Some(1), [5.0, 0.0, 0.0]),
        ]
    }

    #[test]
    fn a_bone_of_the_animation_goes_with_the_cloth_it_hangs_from() {
        // a bowl the cloth turns, and what sits in it ten to its side
        let made = vec![[0.0, 0.0, 50.0], [10.0, 0.0, 50.0], [5.0, 0.0, 50.0], [0.0, 5.0, 50.0]];
        let base = Basis { node: 0, x: [0, 2], y: [0, 3], adjust: STILL };
        let cloth = Cloth { made: made.clone(), bones: vec![None; 4], hung: vec![(0, 1)], bases: vec![base], ..chain() };
        let near = |a: V, b: V| assert!(length(sub(a, b)) < 1e-3, "{a:?} and not {b:?}");
        near(place(&cloth.animated(&[], &made)[1]), made[1]);
        // the bowl a quarter round
        let round = [made[0], made[1], [0.0, 5.0, 50.0], [-5.0, 0.0, 50.0]];
        near(place(&cloth.animated(&[], &round)[1]), [0.0, 10.0, 50.0]);
    }

    fn hung(cloth: &Cloth) -> Vec<Rows> {
        let bones = skeleton();
        let mut stands = crate::pose::resting(&bones);
        let mut swing = cloth.still(&stands);
        for _ in 0..300 {
            cloth.step(&mut swing, &stands, 0.9);
        }
        cloth.bones(&swing, &mut stands, &bones, 1.0);
        stands
    }

    fn near(a: V, b: V) {
        assert!(length(sub(a, b)) < 0.1, "{a:?} for {b:?}");
    }

    #[test]
    fn a_chain_hangs_down_and_takes_what_is_on_it_along() {
        let stands = hung(&chain());
        near(place(&stands[0]), [0.0, 0.0, 50.0]);
        near(place(&stands[1]), [0.0, 0.0, 40.0]);
        near(place(&stands[2]), [0.0, 0.0, 35.0]);
    }

    #[test]
    fn a_piece_with_no_rods_hangs_by_its_corners() {
        let shape = [[-9.0, 0.0, 0.0, 0.0], [9.0, 0.0, 0.0, 0.0], [9.0, 36.0, 0.0, 0.5], [-9.0, 36.0, 0.0, 0.5]];
        let rods = stiff([0, 1, 2, 3], &shape, &[0.0, 0.0, 0.01, 0.01]);
        assert_eq!(rods.len(), 5, "none between the two that do not move");
        let side = rods.iter().find(|r| r.nodes == [1, 2]).unwrap();
        assert_eq!((side.least, side.most, side.weight), (36.0, 36.0, 0.0));
        assert_eq!(rods.iter().find(|r| r.nodes == [2, 3]).unwrap().weight, 0.5);
    }

    /// Bex's cauldron: rods between its own corners, and only a stiff piece from its top to the handle.
    #[test]
    fn a_stiff_piece_holds_beside_rods() {
        let text = "{ m_NodeInvMasses = [0.0, 0.0, 0.01, 0.01]
            m_Rods = [ { nNode = [2, 3] flMaxDist = 18.0 flMinDist = 18.0 flWeight0 = 0.5 flRelaxationFactor = 1.0 } ]
            m_Quads = [ { nNode = [0, 1, 2, 3] flSlack = 0.0 vShape = [
                [-9.0, 0.0, 0.0, 0.0], [9.0, 0.0, 0.0, 0.0], [9.0, 36.0, 0.0, 0.5], [-9.0, 36.0, 0.0, 0.5] ] } ] }";
        let kv = kv3::read(&mm_core::kv3_text::compile(text).unwrap()).unwrap();
        let rods = Reader { kv: &kv, fe: &kv.root, nodes: 4 }.rods();
        assert_eq!(rods.iter().flatten().count(), 6);
        assert!(rods.iter().flatten().any(|r| r.nodes == [1, 2] && r.most == 36.0));
    }

    #[test]
    fn the_ground_and_solid_things_stop_it() {
        let lying = Cloth { rods: vec![], grounds: vec![Ground { nodes: vec![1], above: 2.0, slip: 0.0 }], ..chain() };
        near(place(&hung(&lying)[1]), [10.0, 0.0, GROUND + 2.0]);
        let ball = Solid { node: 0, mask: 1, ends: [[0.0, 0.0, -10.0, 6.0]; 2] };
        let pushed = Cloth { solids: vec![ball], radii: vec![1.0], masks: vec![1], ..chain() };
        let at = place(&hung(&pushed)[1]);
        assert!(length(sub(at, [0.0, 0.0, 40.0])) > 6.9, "{at:?}");
    }

    #[test]
    fn what_nothing_holds_stays_with_the_animation() {
        let mut loose = Cloth { rods: vec![], ..chain() };
        loose.hold_adrift();
        near(place(&hung(&loose)[1]), [10.0, 0.0, 50.0]);
    }
}
