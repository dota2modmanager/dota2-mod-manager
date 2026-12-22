//! Where particles are born: balls, rings, paths, the points of a snapshot, the hero's hitboxes.

use super::init::Init;
use super::math::{bias, hash, lerp, part, saturate, v3, Quat, FORWARD, ONE, UP, V3};
use super::state::{field, Hold, HitBox, Particle, Scope};
use super::value::{along, Def, Number, Path, Vector};

pub const ZERO: V3 = V3 { x: 0.0, y: 0.0, z: 0.0 };

pub fn sphere(d: Def, point: i32) -> Init {
    let (r0, r1) = (d.number("m_fRadiusMin", 0.0), d.number("m_fRadiusMax", 0.0));
    let (v0, v1) = (d.number("m_fSpeedMin", 0.0), d.number("m_fSpeedMax", 0.0));
    let power = d.num("m_fSpeedRandExp", 1.0);
    let low = d.vector("m_LocalCoordinateSystemSpeedMin", ZERO);
    let high = d.vector("m_LocalCoordinateSystemSpeedMax", ZERO);
    let (abs, lean) = (d.vec("m_vecDistanceBiasAbs", ZERO), d.vector("m_vecDistanceBias", ONE));
    let local = d.flag("m_bLocalCoords", false);
    Box::new(move |p, s| {
        let c = s.point(point);
        let (way, far) = s.in_ball();
        let way = V3::of(|i| if abs.at(i) != 0.0 { way.at(i).abs() } else { way.at(i) });
        let way = (way * lean.get(p, s)).unit();
        let way = if local { c.turn.turn(way) } else { way };
        p.now.pos = c.at + way * lerp(r0.get(p, s), r1.get(p, s), far);
        let speed = lerp(v0.get(p, s), v1.get(p, s), s.random().powf(power));
        p.velocity = way * speed + c.turn.turn(s.in_box(low.get(p, s), high.get(p, s)));
    })
}

/// A ring flat in the world, unless it is given a transform.
pub fn ring(d: Def, point: i32) -> Init {
    let (radius, thick) = (d.number("m_flInitialRadius", 0.0), d.number("m_flThickness", 0.0));
    let per = d.number("m_flParticlesPerOrbit", -1.0);
    let (v0, v1) = (d.number("m_flInitialSpeedMin", 0.0), d.number("m_flInitialSpeedMax", 0.0));
    let even = d.flag("m_bEvenDistribution", false);
    let turns = ["m_flRoll", "m_flPitch", "m_flYaw"].map(|k| d.number(k, 0.0));
    let (turned, flat) = (d.get("m_TransformInput").is_some(), d.flag("m_bXYVelocityOnly", true));
    let mut orbit = 0.0;
    Box::new(move |p, s| {
        let per = per.get(p, s);
        let per = if per == -1.0 { s.node().max as f64 } else { per }.max(1.0);
        let at = if even {
            orbit = (orbit + 1.0) % per;
            orbit / per
        } else {
            s.random()
        };
        let (sin, cos) = (at * std::f64::consts::TAU).sin_cos();
        let v = v3(cos, sin, 0.0) * radius.get(p, s) + s.in_ball().0 * thick.get(p, s);
        let [x, y, z] = [0, 1, 2].map(|i| turns[i].get(p, s).to_radians());
        let v = Quat::about(FORWARD, x).then(Quat::about(v3(0.0, 1.0, 0.0), y)).then(Quat::about(UP, z)).turn(v);
        let c = s.point(point);
        p.now.pos = if turned { c.out(v) } else { c.at + v };
        let mut way = p.now.pos - c.at;
        if flat {
            way.z = 0.0;
        }
        p.velocity += way.unit() * s.between(v0.get(p, s), v1.get(p, s));
    })
}

pub fn velocity_from_point(d: Def) -> Init {
    // older files name the control point, and one to take it from, in place of a vector
    let legacy = d.get("m_velocityInput").is_none();
    let (point, from) = (d.int("m_nControlPoint", 0), d.int("m_nControlPointCompare", -1));
    let input = d.vector("m_velocityInput", ZERO);
    let turned = match d.inner("m_transformInput") {
        Some(t) if t.text("m_nType") != "PT_TYPE_INVALID" => Some(t.int("m_nControlPoint", 0)),
        _ => Some(d.int("m_nControlPointLocal", -1)).filter(|&cp| legacy && cp >= 0),
    };
    let (scale, unit) = (d.num("m_flVelocityScale", 1.0), d.flag("m_bDirectionOnly", false));
    Box::new(move |p, s| {
        let mut v = if legacy {
            s.point(point).at - if (0..64).contains(&from) { s.point(from).at } else { ZERO }
        } else {
            input.get(p, s)
        };
        if unit {
            v = v.unit();
        }
        v = v * scale;
        p.velocity += turned.map_or(v, |cp| s.point(cp).turn.turn(v));
    })
}

/// The point of a snapshot a particle is born on.
pub(super) fn pick_at(
    p: &Particle,
    s: &Scope,
    point: i32,
    random: bool,
    seed: i32,
    start: i32,
    increment: f64,
) -> Option<(std::rc::Rc<super::state::Snapshot>, usize)> {
    let snapshot = s.snapshot(point).filter(|s| !s.points.is_empty())?;
    let count = snapshot.points.len();
    let i = if random {
        let u = if seed >= 0 { hash(p.born, i64::from(seed)) } else { s.random() };
        (u * count as f64) as usize
    } else {
        let pos = f64::from(start) + p.born as f64 * increment;
        if pos.is_finite() { pos.floor().rem_euclid(count as f64) as usize } else { 0 }
    };
    Some((snapshot, i.min(count - 1)))
}

fn pick(p: &Particle, s: &Scope, point: i32, random: bool) -> Option<(std::rc::Rc<super::state::Snapshot>, usize)> {
    pick_at(p, s, point, random, -1, 0, 1.0)
}

pub fn on_snapshot(d: Def) -> Init {
    let (point, random) = (d.int("m_nSnapshotControlPointNumber", 1), d.flag("m_bRandom", false));
    let skin_cp = d.int("m_nControlPointNumber", point);
    let (seed, start, increment) =
        (d.int("m_nRandomSeed", -1), d.int("m_nSnapShotStartPoint", 0), d.num("m_flIncrement", 1.0));
    let (rigid, set_normal) = (d.flag("m_bRigid", false), d.flag("m_bSetNormal", false));
    let (color, alpha, radius) =
        (d.flag("m_bCopyColor", false), d.flag("m_bCopyAlpha", false), d.flag("m_bSetRadius", false));
    let (vmin, vmax) = (d.num("m_flMinNormalVelocity", 0.0), d.num("m_flMaxNormalVelocity", 0.0));
    let ignore_dt = d.flag("m_bIgnoreDt", false);
    let has_normal_vel = vmin != 0.0 || vmax != 0.0;
    Box::new(move |p, s| {
        let Some((snapshot, i)) = pick_at(p, s, point, random, seed, start, increment) else {
            p.dead = true;
            return;
        };
        p.put_at(s.on_snapshot_with(&snapshot, i, skin_cp, rigid));
        let at = &snapshot.points[i];
        at.color.filter(|_| color).into_iter().for_each(|v| p.now.put(field::COLOR, v));
        at.alpha.filter(|_| alpha).into_iter().for_each(|v| p.now.set(field::ALPHA, v));
        at.radius.filter(|_| radius).into_iter().for_each(|v| p.now.set(field::RADIUS, v));
        if set_normal || has_normal_vel {
            if let Some(n) = s.on_snapshot_normal(&snapshot, i, skin_cp, rigid) {
                if set_normal {
                    p.now.put(field::NORMAL, n);
                }
                if has_normal_vel {
                    let mut speed = s.between(vmin, vmax);
                    // match C_INIT_VelocityRadialRandom.m_bIgnoreDelta so trails with m_bIgnoreDT keep unit length
                    let step = if s.node().before > 0.0 { s.node().before } else { s.dt };
                    if ignore_dt && step > 0.0 {
                        speed /= step;
                    }
                    p.velocity += n * speed;
                }
            }
        }
        p.hold = Hold::Snapshot(snapshot, i);
    })
}

/// An attribute out of a snapshot: the place of one of its points, or what else that point has.
pub fn from_snapshot(d: Def) -> Init {
    let (point, random) = (d.int("m_nControlPointNumber", 0), d.flag("m_bRandom", false));
    let (to, local) = (d.field("m_nAttributeToWrite", field::POSITION), d.int("m_nLocalSpaceCP", 0));
    let from = d.field("m_nAttributeToRead", to);
    Box::new(move |p, s| {
        let held = match &p.hold {
            Hold::Snapshot(snapshot, i) if to != field::POSITION => Some((snapshot.clone(), *i)),
            _ => pick(p, s, point, random),
        };
        let Some((snapshot, i)) = held else { return };
        let at = &snapshot.points[i];
        match from {
            field::POSITION | field::PREVIOUS => {
                let at = if local >= 0 && !snapshot.is_skinned() {
                    s.point(local).out(at.at)
                } else {
                    s.on_snapshot(&snapshot, i, point)
                };
                if to == field::POSITION {
                    p.put_at(at);
                    p.hold = Hold::Snapshot(snapshot, i);
                } else {
                    p.now.put(to, at);
                }
            }
            field::COLOR => at.color.into_iter().for_each(|v| p.now.put(to, v)),
            field::NORMAL => at.normal.into_iter().for_each(|v| p.now.put(to, v)),
            field::RADIUS => at.radius.into_iter().for_each(|v| p.now.set(to, v)),
            field::ALPHA => at.alpha.into_iter().for_each(|v| p.now.set(to, v)),
            _ => {}
        }
    })
}

/// A point in a box of the hitbox set it names, else on a joint, lifted to a height.
pub fn at_height(d: Def) -> Init {
    let point = d.int("m_nHeightCP", 1);
    let (height, scale) = (d.number("m_flDesiredHeight", 0.0), d.vector("m_vecHitBoxScale", ONE));
    let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
    let lift = d.flag("m_bForceZ", false);
    Box::new(move |p, s| {
        let body = &s.world.body;
        let pick = |count: usize| ((s.random() * count as f64) as usize).min(count.saturating_sub(1));
        let boxes = body.hitboxes.get(&set).filter(|b| !b.is_empty());
        let mut at = if let Some(b) = boxes.map(|b| &b[pick(b.len())]) {
            let half = (b.max - b.min) * 0.5 * scale.get(p, s);
            let at = (b.min + b.max) * 0.5 + s.in_box(-half, half);
            body.bone(&b.bone).map_or(at, |bone| body.out(bone, at))
        } else {
            let Some(&bone) = body.joints.get(pick(body.joints.len())) else { return };
            body.out(bone, ZERO)
        };
        if lift {
            at.z = s.point(point).at.z + height.get(p, s);
        }
        p.put_at(at);
    })
}

/// One particle after another along a path, or along each pair of the control points it goes by.
pub fn sequential_path(d: Def) -> Init {
    let path = Path::read(d);
    let (off, count) = (d.number("m_fMaxDistance", 0.0), d.number("m_flNumToAssign", 100.0));
    let (loops, save) = (d.flag("m_bLoop", true), d.flag("m_bSaveOffset", false));
    let (a, b) = (path.start, path.end);
    let way = if b >= a { 1 } else { -1 };
    let pairs = d.flag("m_bCPPairs", false) && (b - a).abs() > 1;
    let span = if pairs { f64::from((b - a).abs()) } else { 1.0 };
    let (mut t, mut step, mut last) = (0.0f64, 0.0f64, f64::NAN);
    Box::new(move |p, s| {
        let n = count.system(s);
        if n != last {
            last = n;
            step = if n > 1.0 { span / (n - 1.0) } else { 0.0 };
        }
        let distinct = !(pairs && loops) || s.point(a).at.far(s.point(b).at) > 0.001;
        let (mut u, mut from, mut to) = (t, a, b);
        if pairs {
            from = a + u as i32 * way;
            to = from + way;
            u = u.fract();
            if way * (to - b) >= 1 {
                (from, to, u) = (b - way, b, 1.0);
            }
        }
        let r = off.get(p, s);
        p.put_at(along(path.between(s, from, to), u) + s.in_box(ONE * -r, ONE * r));
        p.along = Some(u);
        if save {
            p.now.on_hitbox = v3(u, f64::from(from), f64::from(to));
        }
        let before = t;
        t += step;
        if step > 0.0 && (t - span).abs() < 1e-5 {
            t = span;
        } else if step > 0.0 && t.abs() < 1e-5 {
            t = 0.0;
        }
        if t > span || t < 0.0 {
            let over = if step <= 0.0 { -t } else { t - span };
            if loops {
                t = if distinct && before == span { 0.0 } else { over };
            } else {
                t = if step >= 0.0 { span - over } else { over };
                step = -step;
            }
        }
    })
}

pub fn epitrochoid(d: Def, point: i32) -> Init {
    let (c1, c2) = (d.int("m_nComponent1", 0), d.int("m_nComponent2", 1));
    let (density, off) = (d.number("m_flParticleDensity", 0.1), d.number("m_flOffset", 4.0));
    let (r1, r2) = (d.number("m_flRadius1", 40.0), d.number("m_flRadius2", 24.0));
    let [by_count, local, existing] =
        ["m_bUseCount", "m_bUseLocalCoords", "m_bOffsetExistingPos"].map(|k| d.flag(k, false));
    Box::new(move |p, s| {
        let (big, small, off) = (r1.get(p, s), r2.get(p, s), off.get(p, s));
        let small = if small == 0.0 { 1.0 } else { small };
        let u = if by_count {
            p.born as f64 * density.get(p, s)
        } else {
            s.random() * std::f64::consts::TAU * small.abs().max(1.0)
        };
        let whole = big + small;
        let mut v = ZERO;
        if let 0..=2 = c1 {
            v = v.with(c1 as usize, whole * u.cos() - off * (whole / small * u).cos());
        }
        if let 0..=2 = c2 {
            v = v.with(c2 as usize, whole * u.sin() - off * (whole / small * u).sin());
        }
        let c = s.point(point);
        let v = if local { c.turn.turn(v) } else { v };
        p.put_at(v + if existing { p.now.pos } else { c.at });
    })
}

pub fn scalar_to_vector(d: Def) -> Init {
    let (from, out) = (d.field("m_nFieldInput", field::CREATED), d.field("m_nFieldOutput", field::POSITION));
    let (i0, i1) = (d.num("m_flInputMin", 0.0), d.num("m_flInputMax", 1.0));
    let (o0, o1) = (d.vec("m_vecOutputMin", ZERO), d.vec("m_vecOutputMax", ONE));
    let (start, end) = (d.num("m_flStartTime", -1.0), d.num("m_flEndTime", -1.0));
    let (point, local) = (d.int("m_nControlPointNumber", 0), d.flag("m_bLocalCoords", true));
    let (method, lean) = (d.method(), d.num("m_flRemapBias", 0.5));
    Box::new(move |p, s| {
        let timed = start >= 0.0 && end >= 0.0;
        if !field::is_vector(out) || (timed && !(start..=end).contains(&p.now.created)) {
            return;
        }
        let mut x = saturate(part(p.now.number(from), i0, i1));
        if lean != 0.5 && lean > 0.0 {
            x = bias(x, lean);
        }
        let v = o0.lerp(o1, x);
        // places are measured from the control point, directions turn with it
        let v = match out {
            field::POSITION | field::PREVIOUS | field::ON_HITBOX if local => s.point(point).out(v),
            field::NORMAL | field::SCRATCH | field::SCRATCH2 if local => s.point(point).turn.turn(v),
            _ => v,
        };
        p.now.put(out, method.vector(p, out, v, s.dt));
    })
}

/// Which places of a model particles are put on, the way the game picks them.
pub(super) struct OnModel {
    set: String,
    scale: Vector,
    shell: Number,
    /// of several tries the one farthest this way is taken
    bias: V3,
    local: bool,
    tries: usize,
    point: i32,
    bones: bool,
    desired: Number,
    by_volume: bool,
    even: bool,
    /// a model without the set is one box, as large as it is
    whole: bool,
}

/// The digits of a whole number behind the point, in a base: points that fill a box evenly.
fn halton(mut i: i64, base: i64) -> f64 {
    let (mut part, mut sum) = (1.0, 0.0);
    while i > 0 {
        part /= base as f64;
        sum += part * (i % base) as f64;
        i /= base;
    }
    sum
}

impl OnModel {
    pub fn read(d: Def) -> OnModel {
        let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
        let bias = d.vec("m_vecDirectionBias", ZERO);
        let tries = d.int("m_nForceInModel", 1).clamp(1, 64) as usize;
        OnModel {
            set: if d.flag("m_bUseMesh", false) { super::state::MESH_SET.into() } else { set },
            scale: d.vector("m_vecHitBoxScale", ONE),
            shell: d.number("m_flShellSize", 1.0),
            local: d.flag("m_bLocalCoords", false),
            tries: if bias == ZERO { tries } else { tries.max(5) },
            bias,
            point: d.point("m_modelInput", "m_nControlPointNumber"),
            bones: d.flag("m_bUseBones", false),
            desired: d.number("m_nDesiredHitbox", -1.0),
            by_volume: d.flag("m_bScaleToVolume", false),
            even: d.flag("m_bEvenDistribution", false),
            whole: d.flag("m_bShouldHitboxesFallbackToRenderBounds", true),
        }
    }

    /// A bone and a place in its space; None where the model has nothing of the kind.
    pub fn pick(&self, p: &Particle, s: &Scope) -> Option<(usize, V3)> {
        let body = &s.world.body;
        if self.bones {
            let i = (s.random() * body.joints.len() as f64) as usize;
            return Some((*body.joints.get(i)?, ZERO));
        }
        let boxes = body.hitboxes.get(&self.set).map_or(&[][..], Vec::as_slice);
        let (bone, min, max) = match self.choose(boxes, p, s) {
            Some(b) => (body.bone(&b.bone)?, b.min, b.max),
            None => body.whole.filter(|_| self.whole && boxes.is_empty())?,
        };
        let scale = self.scale.get(p, s);
        let high = (scale + ONE) * 0.5;
        let low = ONE - high;
        let shell = self.shell.get(p, s);
        let place = |i: usize| {
            let part = if self.even {
                let n = p.born * self.tries as i64 + i as i64 + 1;
                low.mix(high, v3(halton(n, 2), halton(n, 3), halton(n, 5)))
            } else {
                s.in_box(low, high)
            };
            let part = if shell == 1.0 {
                part
            } else {
                let axis = ((s.random() * 3.0) as usize).min(2);
                let depth = s.between(0.0, shell * scale.at(axis) * 0.5);
                let side = if s.random() < 0.5 { low.at(axis) + depth } else { high.at(axis) - depth };
                V3::of(|k| if k == axis { side } else { part.at(k) })
            };
            let at = min.mix(max, part);
            if boxes.is_empty() { body.held_bone(bone, at) } else { at }
        };
        let point = s.point(self.point);
        let way = if self.local { point.turn.turn(self.bias) } else { self.bias };
        let all = (0..self.tries).map(place);
        let far = |at: &V3| way.dot(body.out(bone, *at) - point.at);
        let best = if self.bias == ZERO { all.fold(None, |_, at| Some(at)) } else { all.max_by(|a, b| far(a).total_cmp(&far(b))) };
        Some((bone, best?))
    }

    fn choose<'a>(&self, boxes: &'a [HitBox], p: &Particle, s: &Scope) -> Option<&'a HitBox> {
        let wanted = self.desired.get(p, s);
        if wanted >= 0.0 {
            return boxes.get(wanted as usize);
        }
        if !self.by_volume {
            return boxes.get((s.random() * boxes.len() as f64) as usize);
        }
        let volume = |b: &HitBox| {
            let size = b.max - b.min;
            (size.x * size.y * size.z).abs()
        };
        let mut left = s.random() * boxes.iter().map(volume).sum::<f64>();
        boxes.iter().find(|b| {
            left -= volume(b);
            left <= 0.0
        })
    }
}

/// Born in the boxes of the model, or at the control point where it has none.
pub fn on_model(d: Def) -> Init {
    let on = OnModel::read(d);
    Box::new(move |p, s| match on.pick(p, s) {
        Some((bone, local)) => {
            p.hold = Hold::Bone(bone, local);
            p.put_at(s.world.body.out(bone, local));
        }
        None => p.put_at(s.point(on.point).at),
    })
}

pub fn set_hitbox_to_model(d: Def) -> Init {
    let on = OnModel::read(d);
    Box::new(move |p, s| {
        if let Some((bone, local)) = on.pick(p, s) {
            p.hold = Hold::Bone(bone, local);
        }
    })
}

pub fn set_hitbox_to_closest(d: Def) -> Init {
    let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
    let scale = d.vector("m_vecHitBoxScale", ONE);
    let (use_bones, closest_point) = (d.flag("m_bUseBones", false), d.flag("m_bUseClosestPointOnHitbox", false));
    Box::new(move |p, s| {
        let body = &s.world.body;
        let sc = scale.get(p, s);
        let mut best: Option<(f64, usize, V3)> = None;
        if !use_bones {
            if let Some(boxes) = body.hitboxes.get(&set) {
                for b in boxes {
                    let Some(bone) = body.bone(&b.bone) else { continue };
                    let local = body.inward(bone, p.now.pos);
                    let center = (b.min + b.max) * 0.5;
                    let half = (b.max - b.min) * 0.5 * sc;
                    let clamped = V3::of(|i| {
                        let (lo, hi) = (center.at(i) - half.at(i).abs(), center.at(i) + half.at(i).abs());
                        // not clamp: that panics on a file's NaN
                        local.at(i).max(lo).min(hi)
                    });
                    let dist = body.out(bone, clamped).far(p.now.pos);
                    if best.is_none_or(|b| dist < b.0) {
                        best = Some((dist, bone, if closest_point { clamped } else { center }));
                    }
                }
            }
        }
        if best.is_none() {
            for &bone in &body.joints {
                let dist = body.out(bone, ZERO).far(p.now.pos);
                if best.is_none_or(|b| dist < b.0) {
                    best = Some((dist, bone, ZERO));
                }
            }
        }
        if let Some((_, bone, local)) = best {
            p.hold = Hold::Bone(bone, local);
        }
    })
}

pub fn velocity_from_hitbox(d: Def) -> Init {
    let (v0, v1) = (d.num("m_flVelocityMin", 0.0), d.num("m_flVelocityMax", 0.0));
    let cp = d.int("m_nControlPointNumber", 0);
    let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
    let use_bones = d.flag("m_bUseBones", false);
    Box::new(move |p, s| {
        let body = &s.world.body;
        let origin = if let Hold::Bone(bone, _) = p.hold {
            body.out(bone, ZERO)
        } else if !use_bones && body.hitboxes.get(&set).is_some_and(|b| !b.is_empty()) {
            let boxes = &body.hitboxes[&set];
            boxes
                .iter()
                .filter_map(|b| {
                    let bone = body.bone(&b.bone)?;
                    let c = body.out(bone, (b.min + b.max) * 0.5);
                    Some((c.far(p.now.pos), c))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or_else(|| s.point(cp).at, |(_, c)| c)
        } else {
            body.joints
                .iter()
                .map(|&bone| body.out(bone, ZERO))
                .min_by(|a, b| a.far(p.now.pos).total_cmp(&b.far(p.now.pos)))
                .unwrap_or_else(|| s.point(cp).at)
        };
        let way = p.now.pos - origin;
        let dir = if way.squared() > 1e-8 { way.unit() } else { s.in_ball().0 };
        p.velocity += dir * s.between(v0, v1);
    })
}

pub fn on_grid(d: Def) -> Init {
    let counts = ["m_nXCount", "m_nYCount", "m_nZCount"].map(|k| d.number(k, 1.0));
    let spacing = ["m_nXSpacing", "m_nYSpacing", "m_nZSpacing"].map(|k| d.number(k, 0.0));
    let (cp, local, center) =
        (d.int("m_nControlPointNumber", 0), d.flag("m_bLocalSpace", false), d.flag("m_bCenter", true));
    Box::new(move |p, s| {
        let [nx, ny, nz] = [0, 1, 2].map(|i| {
            let v = counts[i].get(p, s);
            if v.is_finite() { (v.round() as i64).clamp(1, 1 << 16) } else { 1 }
        });
        let [sx, sy, sz] = [0, 1, 2].map(|i| spacing[i].get(p, s));
        let total = nx.saturating_mul(ny).saturating_mul(nz).max(1);
        let idx = p.born.rem_euclid(total);
        let (ix, iy, iz) = (idx % nx, (idx / nx) % ny, idx / (nx * ny));
        let mut at = v3(ix as f64 * sx, iy as f64 * sy, iz as f64 * sz);
        if center {
            at -= v3((nx - 1) as f64 * 0.5 * sx, (ny - 1) as f64 * 0.5 * sy, (nz - 1) as f64 * 0.5 * sz);
        }
        let c = s.point(cp);
        p.put_at(if local { c.out(at) } else { c.at + at });
    })
}
