//! Operators that move particles: with control points, bones and paths, by forces, within limits.

use super::born::ZERO;
use super::init::GROUND;
use super::math::{curl, hash, lerp, part, saturate, value_vector, worley, Quat, ONE, UP, V3};
use super::op::{each, Op};
use super::state::{field, Hold, Particle, Scope};
use super::value::{along, Def, Number, Path};

/// Those born in this step have moved with their point for part of it.
fn share(p: &Particle, dt: f64) -> f64 {
    if dt > 0.0 {
        p.age.min(dt) / dt
    } else {
        1.0
    }
}
/// How firmly a particle still holds on, let go over a part of its life.
fn grip(d: Def) -> impl Fn(&Particle) -> f64 {
    let (from, till) = (d.num("m_flLifeTimeFadeStart", 0.0), d.num("m_flLifeTimeFadeEnd", 0.0));
    move |p| if till > from { 1.0 - saturate(part(p.part(), from, till)) } else { 1.0 }
}

pub fn read(d: Def) -> Option<Op> {
    let plain = d.int("m_nControlPointNumber", 0);
    Some(match d.class() {
        "C_OP_PositionLock" => position_lock(d),
        "C_OP_SnapshotSkinToBones" | "C_OP_SnapshotRigidSkinToBones" => {
            let rigid = d.class() == "C_OP_SnapshotRigidSkinToBones";
            let normals = d.flag("m_bTransformNormals", false);
            let grip = grip(d);
            each(move |p, s| {
                let Hold::Snapshot(snapshot, i) = &p.hold else { return };
                let to = s.on_snapshot_with(snapshot, *i, plain, rigid);
                let normal = normals.then(|| s.on_snapshot_normal(snapshot, *i, plain, rigid)).flatten();
                p.shift((to - p.now.pos) * grip(p));
                if let Some(n) = normal {
                    p.now.put(field::NORMAL, n);
                }
            })
        }
        "C_OP_LockToBone" => {
            let grip = grip(d);
            each(move |p, s| {
                if let Hold::Bone(bone, at) = p.hold {
                    p.shift((s.world.body.out(bone, at) - p.now.pos) * grip(p));
                }
            })
        }
        // a particle without a place of its own in the point's space has the one it was born at
        "C_OP_MovementRigidAttachToCP" => {
            let (by, part) = (d.int("m_nScaleControlPoint", -1), d.int("m_nScaleCPField", 0));
            let local = d.flag("m_bOffsetLocal", true);
            each(move |p, s| {
                let k = match part {
                    _ if by < 0 => 1.0,
                    0..=2 => s.point(by).at.at(part as usize),
                    _ => 0.0,
                };
                let at = *p.rigid.get_or_insert(p.now.prev) * k;
                let c = s.point(plain);
                p.now.prev = p.now.pos;
                p.now.pos = if local { c.out(at) } else { c.at + at };
            })
        }
        "C_OP_SetToCP" => {
            let (off, local) = (d.vec("m_vecOffset", ZERO), d.flag("m_bOffsetLocal", false));
            each(move |p, s| {
                let c = s.point(plain);
                p.put_at(if local { c.out(off) } else { c.at + off });
            })
        }
        "C_OP_PinParticleToCP" => {
            let off = d.vector("m_vecOffset", ZERO);
            let (local, which) = (d.flag("m_bOffsetLocal", false), d.text("m_nParticleSelection").to_string());
            let (number, torn) = (d.number("m_nParticleNumber", 0.0), d.text("m_nPinBreakType").to_string());
            let reach = d.number("m_flBreakDistance", 0.0);
            // the particle that has torn itself off, which stays off
            let mut off_pin = None;
            Box::new(move |ps, s| {
                let Some(last) = ps.len().checked_sub(1) else { return false };
                let i = match which.as_str() {
                    "PARTICLE_SELECTION_LAST" => last,
                    "PARTICLE_SELECTION_NUMBER" => (number.system(s).max(0.0) as usize).min(last),
                    _ => 0,
                };
                if off_pin == Some(ps[i].born) {
                    return false;
                }
                let (c, off) = (s.point(plain), off.get(&ps[i], s));
                let from = match torn.as_str() {
                    "PARTICLE_PIN_DISTANCE_NEIGHBOR" if i < last => Some(ps[i + 1].now.pos),
                    "PARTICLE_PIN_DISTANCE_NEIGHBOR" if i > 0 => Some(ps[i - 1].now.pos),
                    "PARTICLE_PIN_DISTANCE_FIRST" => Some(ps[0].now.pos),
                    "PARTICLE_PIN_DISTANCE_LAST" => Some(ps[last].now.pos),
                    "PARTICLE_PIN_DISTANCE_CP" => Some(c.at),
                    _ => None,
                };
                if from.is_some_and(|at| at.far(ps[i].now.pos) > reach.get(&ps[i], s)) {
                    off_pin = Some(ps[i].born);
                    return false;
                }
                ps[i].put_at(if local { c.out(off) } else { c.at + off });
                false
            })
        }
        "C_OP_MovementPlaceOnGround" => {
            let off = d.number("m_flOffset", 0.0);
            each(move |p, s| {
                let up = GROUND + off.get(p, s) - p.now.pos.z;
                p.shift(UP * up);
            })
        }
        "C_OP_MaxVelocity" => {
            let max = d.num("m_flMaxVelocity", 0.0);
            each(move |p, s| {
                let step = p.now.pos - p.now.prev;
                let speed = step.length() / s.dt;
                if max > 0.0 && s.dt > 0.0 && speed > max {
                    p.now.prev = p.now.pos - step * (max / speed);
                }
            })
        }
        "C_OP_DampenToCP" => {
            let (range, scale) = (d.num("m_flRange", 100.0), d.num("m_flScale", 1.0));
            each(move |p, s| {
                let far = p.now.pos.far(s.point(plain).at);
                if far <= range {
                    let k = lerp(1.0, 1.0 - scale, 1.0 - far / range.max(1e-6));
                    p.now.prev = p.now.pos - (p.now.pos - p.now.prev) * k;
                }
            })
        }
        // one that leaves the ball comes back in on its far side
        "C_OP_MovementLoopInsideSphere" => {
            let (point, far) = (d.int("m_nCP", 0), d.num("m_flDistance", 100.0));
            let scale = d.vec("m_vecScale", ONE);
            each(move |p, s| {
                let v = (p.now.pos - s.point(point).at) * scale;
                if far > 0.0 && v.length() > far {
                    p.shift(v.unit() * (-2.0 * far));
                }
            })
        }
        "C_OP_MovementRotateParticleAroundAxis" => {
            let (axis, rate) = (d.vec("m_vecRotAxis", UP).unit(), d.number("m_flRotRate", 180.0));
            let (point, local) = (d.point("m_TransformInput", "m_nCP"), d.flag("m_bLocalSpace", false));
            each(move |p, s| {
                let c = s.point(point);
                let axis = if local { c.turn.turn(axis) } else { axis };
                let by = Quat::about(axis, rate.system(s).to_radians() * s.dt * s.strength);
                p.now.pos = c.at + by.turn(p.now.pos - c.at);
                p.now.prev = c.at + by.turn(p.now.prev - c.at);
            })
        }
        "C_OP_MaintainSequentialPath" => {
            let (path, loops) = (Path::read(d), d.flag("m_bLoop", true));
            let count = d.num("m_flNumToAssign", 100.0).max(1.0);
            Box::new(move |ps, s| {
                let points = path.between(s, path.start, path.end);
                for (i, p) in ps.iter_mut().enumerate() {
                    let whole = if loops { count } else { count - 1.0 };
                    let t = p.along.unwrap_or(if count > 1.0 { (i as f64 % count) / whole } else { 0.0 });
                    p.put_at(along(points, t));
                }
                false
            })
        }
        "C_OP_LockToSavedSequentialPath" | "C_OP_LockToSavedSequentialPathV2" => saved_path(d),
        "C_OP_PlanarConstraint" => {
            let (at, normal) = (d.vec("m_PointOnPlane", ZERO), d.vec("m_PlaneNormal", UP).unit());
            let global = d.flag("m_bGlobalOrigin", false);
            constraint(move |p, s| {
                let o = if global { at } else { at + s.point(plain).at };
                let below = (p.now.pos - o).dot(normal);
                if below >= 0.0 {
                    return false;
                }
                p.now.pos += normal * -below;
                p.now.prev += normal * -(p.now.prev - o).dot(normal).min(0.0);
                true
            })
        }
        "C_OP_ConstrainDistance" => {
            let (low, high) = (d.number("m_fMinDistance", 0.0), d.number("m_fMaxDistance", 100.0));
            let (point, off) = (d.point("m_TransformInput", "m_nControlPointNumber"), d.vector("m_CenterOffset", ZERO));
            let global = d.flag("m_bGlobalCenter", false);
            constraint(move |p, s| {
                let off = off.system(s);
                let c = if global { off } else { s.point(point).out(off) };
                let (low, high) = (low.system(s), high.system(s));
                let v = p.now.pos - c;
                let far = v.length();
                // a negative maximum is none
                let to = if far < low { low } else { high };
                if far == 0.0 || (far >= low && (high < 0.0 || far <= high)) {
                    return false;
                }
                p.now.pos = c + v * (to / far);
                true
            })
        }
        // the world is the ground under the hero: particles stop at it, or bounce
        "C_OP_WorldTraceConstraint" => {
            let radius = d.number(
                if d.get("m_flCollisionRadius").is_some() { "m_flCollisionRadius" } else { "m_flRadiusScale" },
                0.0,
            );
            let (bounce, slide) = (d.number("m_flBounceAmount", 0.0), d.number("m_flSlideAmount", 0.0));
            let kills = d.flag("m_bKillonContact", false);
            constraint(move |p, s| {
                let floor = GROUND + radius.get(p, s);
                if p.now.pos.z >= floor {
                    return false;
                }
                if kills {
                    // one that began under the ground never meets it
                    p.dead = p.now.prev.z >= floor;
                    return false;
                }
                let (fell, k) = (p.now.pos.z - p.now.prev.z, slide.get(p, s));
                p.now.pos.z = floor;
                p.now.prev.z = floor + fell * bounce.get(p, s);
                p.now.prev.x = lerp(p.now.pos.x, p.now.prev.x, k);
                p.now.prev.y = lerp(p.now.pos.y, p.now.prev.y, k);
                true
            })
        }
        "C_OP_RopeSpringConstraint" => rope_spring(d),
        "C_OP_ConstrainDistanceToPath" => {
            let (path, far) = (Path::read(d), d.num("m_fMinDistance", 0.0));
            let (from, till) = (d.num("m_flMaxDistance0", 100.0), d.num("m_flMaxDistance1", -1.0));
            let middle = d.num("m_flMaxDistanceMid", -1.0);
            let (travel, f) = (d.num("m_flTravelTime", 10.0), d.field("m_nManualTField", field::PREVIOUS));
            constraint(move |p, s| {
                let t = saturate(if field::is_vector(f) { p.age / travel.max(1e-6) } else { p.now.number(f) });
                let c = along(path.between(s, path.start, path.end), t);
                let till = if till < 0.0 { from } else { till };
                let middle = if middle < 0.0 { (from + till) / 2.0 } else { middle };
                let most = if t < 0.5 { lerp(from, middle, t * 2.0) } else { lerp(middle, till, t * 2.0 - 1.0) };
                let v = p.now.pos - c;
                let now = v.length();
                if now == 0.0 || (now >= far && now <= most) {
                    return false;
                }
                p.now.pos = c + v * (if now < far { far } else { most } / now);
                true
            })
        }
        _ => return None,
    })
}

fn constraint(f: impl Fn(&mut Particle, &Scope) -> bool + 'static) -> Op {
    Box::new(move |ps, s| {
        let mut moved = false;
        for p in ps {
            moved |= f(p, s);
        }
        moved
    })
}

fn position_lock(d: Def) -> Op {
    let (point, turns) = (d.point("m_TransformInput", "m_nControlPointNumber"), d.flag("m_bLockRot", false));
    let from = (d.num("m_flStartTime_min", 1.0), d.num("m_flStartTime_max", 1.0));
    let till = (d.num("m_flEndTime_min", 1.0), d.num("m_flEndTime_max", 1.0));
    let mut last = None;
    Box::new(move |ps, s| {
        let now = s.point(point);
        let before = last.replace(now).unwrap_or(now);
        if before == now {
            return false;
        }
        for p in ps {
            let mut k = s.strength * share(p, s.dt);
            if from.0 < 1.0 {
                let a = lerp(from.0, from.1, hash(p.born, 21));
                let b = lerp(till.0, till.1, hash(p.born, 22));
                if p.part() > a {
                    k *= 1.0 - saturate(part(p.part(), a, b));
                }
            }
            if turns {
                p.now.pos = p.now.pos.lerp(now.out(before.inward(p.now.pos)), k);
                p.now.prev = p.now.prev.lerp(now.out(before.inward(p.now.prev)), k);
            } else {
                p.shift((now.at - before.at) * k);
            }
        }
        false
    })
}

/// Particles born along a path keep their place on it as its control points move.
fn saved_path(d: Def) -> Op {
    let (path, pairs) = (Path::read(d), d.flag("m_bCPPairs", false));
    let mut last: std::collections::HashMap<i32, [V3; 3]> = Default::default();
    Box::new(move |ps, s| {
        let mut now: std::collections::HashMap<i32, [V3; 3]> = Default::default();
        for p in ps {
            let saved = p.now.on_hitbox;
            let from = if pairs { saved.y as i32 } else { path.start };
            let points = *now
                .entry(from)
                .or_insert_with(|| path.between(s, from, if pairs { saved.z as i32 } else { path.end }));
            let before = *last.get(&from).unwrap_or(&points);
            p.shift((along(points, saved.x) - along(before, saved.x)) * share(p, s.dt));
        }
        last = now;
        false
    })
}

/// A soft spring between one particle and the next. Those with no force scale are pinned.
fn rope_spring(d: Def) -> Op {
    let (rest, first) = (d.number("m_flRestLength", 1.0), d.number("m_flInitialRestingLength", -1.0));
    let (low, high) = (d.number("m_flMinDistance", 0.9), d.number("m_flMaxDistance", 1.1));
    let pull = d.num("m_flAdjustmentScale", 15.0);
    let mut born = None;
    Box::new(move |ps, s| {
        if ps.len() < 2 || s.dt > 0.1 {
            return true;
        }
        let mut length = first.system(s);
        if length < 0.0 {
            let chain = || ps.windows(2).map(|p| p[0].now.prev.far(p[1].now.prev)).sum::<f64>() / ps.len() as f64;
            length = *born.get_or_insert_with(chain);
        }
        length *= rest.system(s);
        let (low, high) = (low.system(s) * length, high.system(s) * length);
        for i in 1..ps.len() {
            let v = ps[i].now.pos - ps[i - 1].now.pos;
            let now = v.length();
            if now >= low && now <= high {
                continue;
            }
            let fix = v * ((if now > high { high } else { low } - now) / now.max(1e-6) * s.dt * pull);
            let pinned = |p: &Particle| p.now.force_scale == 0.0;
            let (a, b) = match (pinned(&ps[i - 1]), pinned(&ps[i])) {
                (true, true) => (0.0, 0.0),
                (true, false) => (0.0, 1.0),
                (false, true) => (-1.0, 0.0),
                (false, false) => (-0.5, 0.5),
            };
            ps[i - 1].now.pos += fix * a;
            ps[i].now.pos += fix * b;
        }
        true
    })
}

/// The movement operator, which the forces run from.
pub struct Movement {
    gravity: super::value::Vector,
    drag: Number,
}

impl Movement {
    pub fn read(d: Def) -> Option<Movement> {
        (d.class() == "C_OP_BasicMovement")
            .then(|| Movement { gravity: d.vector("m_Gravity", ZERO), drag: d.number("m_fDrag", 0.0) })
    }
    pub fn run(&self, ps: &mut [Particle], s: &Scope) {
        let (dt, before) = (s.dt, s.node().before);
        let gravity = self.gravity.system(s);
        let drag = saturate(self.drag.system(s).min(0.9999999));
        let mut keeps = ((1.0 - drag).ln() * 30.0 * dt).exp();
        if before > 0.0 {
            keeps *= dt / before;
        }
        for p in ps {
            let step = (gravity + p.force) * (dt * dt * p.now.force_scale) + (p.now.pos - p.now.prev) * keeps;
            p.velocity = step * (1.0 / dt);
            p.force = ZERO;
            p.now.prev = p.now.pos;
            p.now.pos += step;
        }
    }
}

/// What pushes particles: it adds to the force the movement operator turns into a step.
pub fn force(d: Def) -> Option<Op> {
    Some(match d.class() {
        "C_OP_AttractToControlPoint" => {
            let point = d.point("m_TransformInput", "m_nControlPointNumber");
            let (amount, min) = (d.number("m_fForceAmount", 100.0), d.number("m_fForceAmountMin", 0.0));
            let (least, power) = (d.flag("m_bApplyMinForce", false), d.num("m_fFalloffPower", 2.0));
            // the game raises to quarters and drops the rest: Enigma's stones rise for that, at 0.175
            let power = (power * 4.0).trunc() / 4.0;
            let near = d.number("m_fMinimumDistance", 0.0);
            let scale = d.vec("m_vecComponentScale", ONE);
            each(move |p, s| {
                let way = s.point(point).at - p.now.pos;
                let far = way.length();
                if far < near.get(p, s).max(1e-6) {
                    return;
                }
                let amount = amount.get(p, s);
                let amount = if least { amount.max(min.get(p, s)) } else { amount };
                p.force += way * scale * (amount * s.strength / far.powf(power) / far);
            })
        }
        "C_OP_RandomForce" => {
            let (a, b) = (d.vec("m_MinForce", ZERO), d.vec("m_MaxForce", ZERO));
            each(move |p, s| p.force += s.in_box(a, b) * s.strength)
        }
        "C_OP_TwistAroundAxis" => {
            let (amount, axis) = (d.num("m_fForceAmount", 0.0), d.vec("m_TwistAxis", UP));
            let (point, local) = (d.int("m_nControlPointNumber", 0), d.flag("m_bLocalSpace", false));
            each(move |p, s| {
                let c = s.point(if s.node().version >= 3 { point } else { 0 });
                let axis = if local { c.turn.turn(axis) } else { axis };
                let axis = if axis.squared() > 0.0 { axis.unit() } else { UP };
                let way = p.now.pos - c.at;
                if way.squared() > 1e-12 && (1.0 - way.unit().dot(axis)).abs() > 1e-6 {
                    p.force += way.unit().cross(axis) * (amount * s.strength);
                }
            })
        }
        "C_OP_CurlNoiseForce" => {
            let curls = d.flag("m_useCurl", false);
            let how = Some(d.text("m_nNoiseType")).filter(|t| !t.is_empty()).map(str::to_string);
            let (often, scale) = (d.vector("m_vecNoiseFreq", ONE * 0.02), d.vector("m_vecNoiseScale", ONE * 1000.0));
            let (off, rate) = (d.vector("m_vecOffset", ZERO), d.vector("m_vecOffsetRate", ZERO));
            let (seed, jitter) = (d.number("m_flWorleySeed", 0.0), d.number("m_flWorleyJitter", 0.875));
            each(move |p, s| {
                let at = off.get(p, s) + rate.get(p, s) * s.node().age + p.now.pos * often.get(p, s);
                let n = match how.as_deref() {
                    Some("PARTICLE_DIR_NOISE_CURL") => curl(at),
                    None if curls => curl(at),
                    Some("PARTICLE_DIR_NOISE_WORLEY_BASIC") => worley(at, jitter.get(p, s), seed.get(p, s)),
                    _ => value_vector(at),
                };
                p.force += n * scale.get(p, s) * s.strength;
            })
        }
        "C_OP_TurbulenceForce" => {
            let octaves = [(1.0, 1.0), (0.0, 0.5), (0.0, 0.25), (0.0, 0.125)];
            let mut at = 0;
            let octaves = octaves.map(|(scale, amount)| {
                at += 1;
                (
                    d.num(&format!("m_flNoiseCoordScale{}", at - 1), scale),
                    d.vec(&format!("m_vecNoiseAmount{}", at - 1), ONE * amount),
                )
            });
            each(move |p, _| {
                for (scale, amount) in octaves {
                    p.force += value_vector(p.now.pos * scale) * amount;
                }
            })
        }
        "C_OP_LocalAccelerationForce" | "C_OP_PerParticleForce" => {
            let one = d.class() == "C_OP_PerParticleForce";
            let (point, way) = (d.int("m_nCP", -1), d.vector(if one { "m_vForce" } else { "m_vecAccel" }, ZERO));
            let scale = if one { d.number("m_flForceScale", 1.0) } else { Number::fixed(1.0) };
            each(move |p, s| {
                let v = way.get(p, s) * (scale.get(p, s) * s.strength);
                p.force += if point >= 0 { s.point(point).turn.turn(v) } else { v };
            })
        }
        // no wind where a hero stands
        "C_OP_ExternalWindForce" => Box::new(|_, _| false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_falls_gathers_speed_whatever_the_step() {
        let map = serde_json::json!({ "_class": "C_OP_BasicMovement", "m_Gravity": [0, 0, -100] });
        let reading = Default::default();
        let d = Def { map: map.as_object().unwrap(), reading: &reading };
        let fall = Movement::read(d).unwrap();
        let mut world = super::super::state::World::new(1);
        world.nodes.push(Default::default());
        let mut ps = vec![Particle::new(Default::default(), 0, 0.0)];
        for i in 0..100 {
            let dt = if i % 2 == 0 { 0.005 } else { 0.015 };
            fall.run(&mut ps, &Scope { world: &mut world, me: 0, dt, strength: 1.0 });
            world.nodes[0].before = dt;
        }
        assert!((ps[0].now.pos.z + 50.0).abs() < 1.0, "{:?}", ps[0].now.pos);
        assert!((ps[0].velocity.z + 100.0).abs() < 2.0, "{:?}", ps[0].velocity);
    }
}
