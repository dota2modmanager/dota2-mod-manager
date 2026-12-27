//! Operators that move particles: with control points, bones and paths, by forces, within limits.

use super::born::{pick_at, OnModel, ZERO};
use super::init::GROUND;
use super::math::{curl, hash, lerp, part, saturate, value_vector, worley, Place, Quat, ONE, UP, V3};
use super::op::{each, Op};
use super::state::{field, through, Hold, Particle, Scope};
use super::value::{along, Def, Number, Path};

/// Those born in this step have moved with their point for part of it.
fn share(p: &Particle, dt: f64) -> f64 {
    if dt > 0.0 {
        p.age.min(dt) / dt
    } else {
        1.0
    }
}
/// How firmly a particle still holds on: let go between two ages, and free after that. A snapshot's
/// point has them as parts of its life, and by default holds on for the whole of it, however long
/// past its end it stays; a bone's has them in seconds.
fn grip(d: Def) -> impl Fn(&Particle) -> f64 {
    let skin = d.class().contains("Skin");
    let or = if skin { 1.0 } else { 0.0 };
    let (from, till) = (d.num("m_flLifeTimeFadeStart", or), d.num("m_flLifeTimeFadeEnd", or));
    let always = skin && from >= 1.0;
    move |p| match if skin { p.part() } else { p.age } {
        _ if always => 1.0,
        age if till > 0.0 && age >= till => 0.0,
        age if till > from => 1.0 - saturate(part(age, from, till)),
        _ => 1.0,
    }
}

pub fn read(d: Def) -> Option<Op> {
    let plain = d.int("m_nControlPointNumber", 0);
    Some(match d.class() {
        "C_OP_PositionLock" => position_lock(d),
        "C_OP_SnapshotSkinToBones" | "C_OP_SnapshotRigidSkinToBones" => {
            let rigid = d.class() == "C_OP_SnapshotRigidSkinToBones";
            let normals = d.flag("m_bTransformNormals", false);
            let (grip, trail) = (grip(d), d.num("m_flPrevPosScale", 1.0));
            let mut last: std::collections::HashMap<i64, V3> = Default::default();
            let mut faced = Quat::default();
            Box::new(move |ps, s| {
                let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
                let mut seen: std::collections::HashMap<i64, V3> = Default::default();
                for p in ps {
                    let Hold::Snapshot(snapshot, i) = &p.hold else { continue };
                    let to = s.on_snapshot(snapshot, *i, plain);
                    let normal = normals.then(|| s.on_snapshot_normal(snapshot, *i, plain)).flatten();
                    // a rigid one is put where its point is, whatever moved it from there; the other
                    // goes as far as the point went
                    let by = match last.get(&p.born) {
                        _ if rigid => to - p.now.pos,
                        Some(from) => (to - turn.turn(*from)) * (grip(p) * s.strength),
                        None => ZERO,
                    };
                    seen.insert(p.born, to);
                    p.now.pos += by;
                    p.now.prev += by * trail;
                    if let Some(n) = normal {
                        p.now.put(field::NORMAL, n);
                    }
                }
                last = seen;
                false
            })
        }
        "C_OP_NormalLock" => normal_lock(d),
        "C_OP_LockToBone" => lock_to_bone(d),
        "C_OP_MoveToHitbox" => {
            let on = OnModel::read(d);
            let (start, end) = (d.num("m_flLifeTimeLerpStart", 0.0), d.num("m_flLifeTimeLerpEnd", 1.0));
            let (prev_scale, interp) = (d.num("m_flPrevPosScale", 1.0), d.number("m_flInterpolation", 1.0));
            each(move |p, s| {
                if !matches!(p.hold, Hold::Bone(..)) {
                    if let Some((bone, local)) = on.pick(p, s) {
                        p.hold = Hold::Bone(bone, local);
                    }
                }
                let Hold::Bone(bone, local) = p.hold else { return };
                let t = if end > start { saturate(part(p.part(), start, end)) } else { 1.0 };
                let k = saturate(t * interp.get(p, s) * s.strength);
                let delta = (s.world.body.out(bone, local) - p.now.pos) * k;
                p.now.pos += delta;
                p.now.prev += delta * prev_scale;
            })
        }
        "C_OP_ModelDampenMovement" => {
            let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
            let (bound_box, outside) = (d.flag("m_bBoundBox", false), d.flag("m_bOutside", false));
            let (offset, drag) = (d.vector("m_vecPosOffset", ZERO), saturate(d.num("m_fDrag", 0.0).min(0.9999999)));
            each(move |p, s| {
                if s.world.body.hitboxes.get(&set).is_some_and(|b| !b.is_empty())
                    && s.world.body.in_hitboxes(&set, p.now.pos - offset.get(p, s), bound_box) != outside
                {
                    let keeps = ((1.0 - drag).ln() * 30.0 * s.dt).exp();
                    p.now.prev = p.now.pos - (p.now.pos - p.now.prev) * keeps;
                }
            })
        }
        "C_OP_LerpToInitialPosition" => {
            let (interp, scale) = (d.number("m_flInterpolation", 1.0), d.number("m_flScale", 1.0));
            let vec_scale = d.vector("m_vecScale", ONE);
            each(move |p, s| {
                let c = s.point(plain).at;
                let target = c + (p.first.pos - c) * vec_scale.get(p, s) * scale.get(p, s);
                let k = saturate(interp.get(p, s) * s.strength);
                p.shift((target - p.now.pos) * k);
            })
        }
        "C_OP_MovementSkinnedPositionFromCPSnapshot" => {
            let (snap_cp, random) = (d.int("m_nSnapshotControlPointNumber", 1), d.flag("m_bRandom", false));
            let skin_cp = d.int("m_nControlPointNumber", snap_cp);
            let (seed, start, inc) =
                (d.int("m_nRandomSeed", -1), d.int("m_nSnapShotStartPoint", 0), d.num("m_flIncrement", 1.0));
            let set_normal = d.flag("m_bSetNormal", false);
            let (color, alpha, radius) =
                (d.flag("m_bCopyColor", false), d.flag("m_bCopyAlpha", false), d.flag("m_bSetRadius", false));
            each(move |p, s| {
                let held = match &p.hold {
                    Hold::Snapshot(snap, i) if *i < snap.points.len() => Some((snap.clone(), *i)),
                    _ => pick_at(p, s, snap_cp, random, seed, start, inc),
                };
                let Some((snap, i)) = held else { return };
                p.shift(s.on_snapshot(&snap, i, skin_cp) - p.now.pos);
                let pt = &snap.points[i];
                if color {
                    pt.color.into_iter().for_each(|v| p.now.put(field::COLOR, v));
                }
                if alpha {
                    pt.alpha.into_iter().for_each(|v| p.now.set(field::ALPHA, v));
                }
                if radius {
                    pt.radius.into_iter().for_each(|v| p.now.set(field::RADIUS, v));
                }
                if set_normal {
                    if let Some(n) = s.on_snapshot_normal(&snap, i, skin_cp) {
                        p.now.put(field::NORMAL, n);
                    }
                }
                p.hold = Hold::Snapshot(snap, i);
            })
        }
        "C_OP_MovementMoveAlongSkinnedCPSnapshot" => {
            let (snap_cp, t_val) = (d.int("m_nSnapshotControlPointNumber", 1), d.number("m_flTValue", 0.0));
            let set_normal = d.flag("m_bSetNormal", false);
            each(move |p, s| {
                let Some(snap) = s.snapshot(snap_cp).filter(|sn| !sn.points.is_empty()) else { return };
                let last = snap.points.len() - 1;
                let f = saturate(t_val.get(p, s)) * last as f64;
                let i0 = (f.floor() as usize).min(last);
                let i1 = (i0 + 1).min(last);
                let frac = f - i0 as f64;
                let to = s.on_snapshot(&snap, i0, snap_cp).lerp(s.on_snapshot(&snap, i1, snap_cp), frac);
                p.shift(to - p.now.pos);
                if set_normal {
                    if let (Some(a), Some(b)) =
                        (s.on_snapshot_normal(&snap, i0, snap_cp), s.on_snapshot_normal(&snap, i1, snap_cp))
                    {
                        let n = a.lerp(b, frac);
                        if n.squared() > 0.0 {
                            p.now.put(field::NORMAL, n.unit());
                        }
                    }
                }
            })
        }
        "C_OP_VelocityMatchingForce" => {
            let (dir_scale, spd_scale) = (d.num("m_flDirScale", 0.25), d.num("m_flSpdScale", 0.25));
            Box::new(move |ps, s| {
                if ps.len() < 2 || s.dt <= 0.0 {
                    return false;
                }
                let avg = ps.iter().fold(ZERO, |acc, p| acc + (p.now.pos - p.now.prev)) * (1.0 / ps.len() as f64);
                let avg_len = avg.length();
                if avg_len <= 1e-9 {
                    return false;
                }
                let avg_dir = avg * (1.0 / avg_len);
                let (dk, sk) = (saturate(dir_scale * s.strength), saturate(spd_scale * s.strength));
                for p in ps {
                    let step = p.now.pos - p.now.prev;
                    let len = step.length();
                    if len <= 1e-9 {
                        continue;
                    }
                    let dir = (step * (1.0 / len)).lerp(avg_dir, dk);
                    let dir = if dir.squared() > 1e-12 { dir.unit() } else { avg_dir };
                    p.now.prev = p.now.pos - dir * lerp(len, avg_len, sk);
                }
                false
            })
        }
        // a particle without a place of its own in the point's space has the one it was born at
        "C_OP_MovementRigidAttachToCP" => {
            let (by, part) = (d.int("m_nScaleControlPoint", -1), d.int("m_nScaleCPField", 0));
            let local = d.flag("m_bOffsetLocal", true);
            let (from, to) = (d.field("m_nFieldInput", field::PREVIOUS), d.field("m_nFieldOutput", field::POSITION));
            each(move |p, s| {
                let k = match part {
                    _ if by < 0 => 1.0,
                    0..=2 => s.point(by).at.at(part as usize),
                    _ => 0.0,
                };
                let at = match from {
                    field::PREVIOUS => *p.rigid.get_or_insert(p.now.prev),
                    _ => p.now.vector(from),
                } * k;
                let c = s.point(plain);
                // Morphling's blades hold both ends of a ray so: the place, then the one before it
                if to == field::POSITION {
                    p.now.prev = p.now.pos;
                }
                p.now.put(to, if local { c.out(at) } else { c.at + at });
            })
        }
        "C_OP_SetToCP" => {
            let (off, local) = (d.vec("m_vecOffset", ZERO), d.flag("m_bOffsetLocal", false));
            each(move |p, s| {
                let c = s.point(plain);
                p.put_at(if local { c.out(off) } else { c.at + off });
            })
        }
        "C_OP_RemapTransformToVelocity" => {
            let point = d.point("m_TransformInput", "m_nControlPoint");
            each(move |p, s| {
                let vel = s.point(point).at;
                let step = s.node().before;
                let dt = if step > 0.0 { step } else { s.dt };
                if dt > 0.0 {
                    let target = p.now.pos - vel * dt;
                    p.now.prev = p.now.prev.lerp(target, saturate(s.strength));
                }
            })
        }
        "C_OP_PinParticleToCP" => {
            let off = d.vector("m_vecOffset", ZERO);
            let (local, which) = (d.flag("m_bOffsetLocal", true), d.text("m_nParticleSelection").to_string());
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
            let max = d.number("m_flMaxVelocity", 0.0);
            let over_cp = d.int("m_nOverrideCP", -1);
            let over_field = d.int("m_nOverrideCPField", 0).clamp(0, 2) as usize;
            each(move |p, s| {
                let cap = if over_cp >= 0 && s.has_point(over_cp) {
                    s.worth(over_cp).at(over_field)
                } else {
                    max.system(s)
                };
                let step = p.now.pos - p.now.prev;
                let speed = step.length() / s.dt;
                if cap > 0.0 && s.dt > 0.0 && speed > cap {
                    p.now.prev = p.now.pos - step * (cap / speed);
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
            let (point, far) = (d.int("m_nCP", 0), d.num("m_flDistance", 1024.0));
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
            // the plane leans with its control point: an attachment's "up" is often along a bone
            let (global, upright) = (d.flag("m_bGlobalOrigin", false), d.flag("m_bGlobalNormal", false));
            constraint(move |p, s| {
                let c = s.point(plain);
                let o = if global { at } else { at + c.at };
                let normal = if upright { normal } else { c.turn.turn(normal) };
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
        "C_OP_WorldCollideConstraint" => constraint(|p, _| {
            if p.now.pos.z >= GROUND {
                return false;
            }
            p.now.pos.z = GROUND;
            p.now.prev.z = p.now.prev.z.max(GROUND);
            true
        }),
        "C_OP_CollideWithSelf" => {
            let scale = d.number("m_flRadiusScale", 1.0);
            Box::new(move |ps, s| {
                let n = ps.len().min(256);
                let mut moved = false;
                for i in 0..n {
                    let ri = ps[i].now.radius * scale.get(&ps[i], s);
                    for j in (i + 1)..n {
                        let min_d = ri + ps[j].now.radius * scale.get(&ps[j], s);
                        if min_d <= 0.0 {
                            continue;
                        }
                        let v = ps[j].now.pos - ps[i].now.pos;
                        let d = v.length();
                        if d < min_d {
                            let dir = if d > 1e-6 { v * (1.0 / d) } else { UP };
                            let push = dir * ((min_d - d) * 0.5);
                            ps[i].now.pos -= push;
                            ps[j].now.pos += push;
                            moved = true;
                        }
                    }
                }
                moved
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum RotLock {
    None,
    Rotations,
    Normal,
}

/// Carries a particle with its bone and leaves it its own movement, unless it is held rigidly.
fn lock_to_bone(d: Def) -> Op {
    let (grip, rigid, trail) = (grip(d), d.flag("m_bRigid", false), d.num("m_flPrevPosScale", 1.0));
    let mut last_stands = Vec::new();
    let rot_type = match d.text("m_nRotationSetType") {
        "PARTICLE_ROTATION_LOCK_ROTATIONS" => RotLock::Rotations,
        "PARTICLE_ROTATION_LOCK_NORMAL" => RotLock::Normal,
        _ => RotLock::None,
    };
    let rigid_rot = d.flag("m_bRigidRotationLock", false);
    let mut last_turns: std::collections::HashMap<usize, Quat> = Default::default();
    let mut faced = Quat::default();
    Box::new(move |ps, s| {
        let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
        let mut seen: std::collections::HashMap<usize, Quat> = Default::default();
        for p in ps {
            let Hold::Bone(bone, at) = p.hold else { continue };
            let g = grip(p);
            let to = s.world.body.out(bone, at);
            if rigid {
                if g > 0.0 {
                    p.put_at(to);
                }
            } else if let Some(stood) = last_stands.get(bone) {
                let by = (to - turn.turn(through(stood, at))) * (g * s.strength * share(p, s.dt));
                p.now.pos += by;
                p.now.prev += by * trail;
            }
            if rot_type == RotLock::None || g <= 0.0 {
                continue;
            }
            let bone_turn = s.world.body.turn(bone);
            seen.entry(bone).or_insert(bone_turn);
            if rigid_rot {
                match rot_type {
                    RotLock::Rotations => {
                        let e = bone_turn.euler();
                        (p.now.pitch, p.now.yaw, p.now.roll) = (e.x, e.y, e.z);
                    }
                    RotLock::Normal => p.now.put(field::NORMAL, bone_turn.turn(super::math::FORWARD)),
                    RotLock::None => {}
                }
            } else if let Some(&prev) = last_turns.get(&bone) {
                // the stage turns a normal, and leaves the angles be
                let prev = if rot_type == RotLock::Normal { turn.then(prev) } else { prev };
                let delta = bone_turn.then(prev.back());
                match rot_type {
                    RotLock::Rotations => {
                        let cur = Quat::angles(p.now.pitch, p.now.yaw, p.now.roll);
                        let e = delta.then(cur).euler();
                        (p.now.pitch, p.now.yaw, p.now.roll) = (e.x, e.y, e.z);
                    }
                    RotLock::Normal => p.now.put(field::NORMAL, delta.turn(p.now.normal)),
                    RotLock::None => {}
                }
            }
        }
        for (bone, turn) in seen {
            last_turns.insert(bone, turn);
        }
        last_stands.clear();
        last_stands.extend(s.world.body.all_stands().copied());
        false
    })
}

fn position_lock(d: Def) -> Op {
    let (point, turns) = (d.point("m_TransformInput", "m_nControlPointNumber"), d.flag("m_bLockRot", false));
    let from = (d.num("m_flStartTime_min", 1.0), d.num("m_flStartTime_max", 1.0));
    let till = (d.num("m_flEndTime_min", 1.0), d.num("m_flEndTime_max", 1.0));
    let jump = d.num("m_flJumpThreshold", 512.0);
    let mut last = None;
    let mut faced = Quat::default();
    Box::new(move |ps, s| {
        let now = s.point(point);
        let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
        let before = last.replace(now).map_or(now, |b: Place| Place { at: turn.turn(b.at), turn: turn.then(b.turn) });
        if before == now || (jump > 0.0 && before.at.far(now.at) > jump) {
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

/// A particle's normal turns with its control point.
fn normal_lock(d: Def) -> Op {
    let point = d.int("m_nControlPointNumber", 0);
    let (mut last, mut faced) = (None, Quat::default());
    Box::new(move |ps, s| {
        let now = s.point(point).turn;
        let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
        let before = last.replace(now).map_or(now, |b| turn.then(b));
        if before != now {
            let by = now.then(before.back());
            ps.iter_mut().for_each(|p| p.now.normal = p.now.normal.lerp(by.turn(p.now.normal), share(p, s.dt)));
        }
        false
    })
}

/// Particles born along a path keep their place on it as its control points move.
fn saved_path(d: Def) -> Op {
    let (path, pairs) = (Path::read(d), d.flag("m_bCPPairs", false));
    let mut last: std::collections::HashMap<i32, [V3; 3]> = Default::default();
    let mut faced = Quat::default();
    Box::new(move |ps, s| {
        let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
        let mut now: std::collections::HashMap<i32, [V3; 3]> = Default::default();
        for p in ps {
            let saved = p.now.on_hitbox;
            let from = if pairs { saved.y as i32 } else { path.start };
            let points = *now
                .entry(from)
                .or_insert_with(|| path.between(s, from, if pairs { saved.z as i32 } else { path.end }));
            let before = last.get(&from).map_or(points, |l| l.map(|at| turn.turn(at)));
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
            let (point, way) = (d.int("m_nCP", if one { -1 } else { 0 }), d.vector(if one { "m_vForce" } else { "m_vecAccel" }, ZERO));
            let scale = if one { d.number("m_flForceScale", 1.0) } else { Number::fixed(1.0) };
            each(move |p, s| {
                let v = way.get(p, s) * (scale.get(p, s) * s.strength);
                p.force += if point >= 0 { s.point(point).turn.turn(v) } else { v };
            })
        }
        "C_OP_TimeVaryingForce" => {
            let (t0, t1) = (d.num("m_flStartLerpTime", 0.0), d.num("m_flEndLerpTime", 10.0));
            let (f0, f1) = (d.vec("m_StartingForce", ZERO), d.vec("m_EndingForce", ZERO));
            each(move |p, s| p.force += f0.lerp(f1, saturate(part(p.age, t0, t1))) * s.strength)
        }
        "C_OP_ForceBasedOnDistanceToPlane" => {
            let (d0, d1) = (d.num("m_flMinDist", 0.0), d.num("m_flMaxDist", 1.0));
            let (f0, f1) = (d.vec("m_vecForceAtMinDist", ZERO), d.vec("m_vecForceAtMaxDist", ZERO));
            let normal = d.vec("m_vecPlaneNormal", UP);
            let normal = if normal.squared() > 0.0 { normal.unit() } else { UP };
            let (cp, exp) = (d.int("m_nControlPointNumber", 0), d.num("m_flExponent", 1.0).max(0.0));
            each(move |p, s| {
                let dist = (p.now.pos - s.point(cp).at).dot(normal);
                let t = saturate(part(dist, d0, d1)).powf(exp);
                p.force += f0.lerp(f1, t) * s.strength;
            })
        }
        "C_OP_ParentVortices" => {
            let (scale, flip) = (d.num("m_flForceScale", 0.0), d.flag("m_bFlipBasedOnYaw", false));
            let axis = d.vec("m_vecTwistAxis", UP);
            let axis = if axis.squared() > 0.0 { axis.unit() } else { UP };
            each(move |p, s| {
                let Some(parent) = s.node().parent.map(|i| &s.world.nodes[i].particles) else { return };
                for q in parent {
                    let way = p.now.pos - q.now.pos;
                    let r2 = way.squared();
                    if r2 <= 1e-6 {
                        continue;
                    }
                    let radius = q.now.radius.max(1.0);
                    let sign = if flip && q.now.yaw < 0.0 { -1.0 } else { 1.0 };
                    p.force += way.unit().cross(axis) * (scale * sign * s.strength / (1.0 + r2 / (radius * radius)));
                }
            })
        }
        // no wind or gameplay impulses where a hero stands
        "C_OP_ExternalWindForce" | "C_OP_ExternalGameImpulseForce" => Box::new(|_, _| false),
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

    #[test]
    fn a_turn_of_the_stage_moves_a_held_particle_once() {
        let reading = Default::default();
        let map = serde_json::json!({ "_class": "C_OP_PositionLock", "m_bLockRot": true });
        let mut lock = read(Def { map: map.as_object().unwrap(), reading: &reading }).unwrap();
        let mut world = super::super::state::World::new(1);
        world.nodes.push(Default::default());
        let mut ps = vec![Particle::new(Default::default(), 0, 0.0)];
        let (at, held) = (super::super::math::v3(5.0, 0.0, 0.0), super::super::math::v3(10.0, 0.0, 0.0));
        ps[0].put_at(held);
        ps[0].age = 1.0;
        world.points.insert(0, Place { at, ..Place::default() });
        lock(&mut ps, &mut Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 });
        // as Effect::turn_stage does it: the particle, the stage, and then the hero's points
        let q = Quat::about(UP, 1.2);
        ps[0].put_at(q.turn(held));
        world.facing = q.then(world.facing);
        world.points.insert(0, Place { at: q.turn(at), turn: q });
        lock(&mut ps, &mut Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 });
        assert!(ps[0].now.pos.far(q.turn(held)) < 1e-9, "{:?}", ps[0].now.pos);
    }

    #[test]
    fn a_ray_is_held_by_both_its_ends() {
        let reading = Default::default();
        let sheet = Default::default();
        let mut world = super::super::state::World::new(1);
        world.nodes.push(Default::default());
        let mut p = Particle::new(Default::default(), 0, 0.0);
        let (at, end) = (super::super::math::v3(5.0, 0.0, 0.0), super::super::math::v3(-10.0, 0.0, 0.0));
        p.put_at(at);
        // Morphling's blades: out of the point by a scale of its own, then each end in a field of its own
        for map in [
            serde_json::json!({ "_class": "C_INIT_PositionWarp", "m_flPrevPosScale": -2.0 }),
            serde_json::json!({ "_class": "C_INIT_SetRigidAttachment", "m_nFieldOutput": 15 }),
            serde_json::json!({ "_class": "C_INIT_SetRigidAttachment", "m_nFieldInput": 2, "m_nFieldOutput": 17 }),
        ] {
            let mut run = super::super::init::read(Def { map: map.as_object().unwrap(), reading: &reading }, &sheet).unwrap();
            run(&mut p, &mut Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 });
        }
        assert!(p.now.pos.far(at) < 1e-9 && p.now.prev.far(end) < 1e-9, "{:?} {:?}", p.now.pos, p.now.prev);
        let moved = super::super::math::v3(0.0, 100.0, 0.0);
        world.points.insert(0, Place { at: moved, ..Place::default() });
        let mut ps = vec![p];
        for map in [
            serde_json::json!({ "_class": "C_OP_MovementRigidAttachToCP", "m_nFieldInput": 15 }),
            serde_json::json!({ "_class": "C_OP_MovementRigidAttachToCP", "m_nFieldInput": 17, "m_nFieldOutput": 2 }),
        ] {
            let mut run = read(Def { map: map.as_object().unwrap(), reading: &reading }).unwrap();
            run(&mut ps, &mut Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 });
        }
        assert!(ps[0].now.pos.far(at + moved) < 1e-9, "{:?}", ps[0].now.pos);
        assert!(ps[0].now.prev.far(end + moved) < 1e-9, "{:?}", ps[0].now.prev);
    }

    #[test]
    fn a_snapshot_s_point_holds_its_bone_all_its_life() {
        let reading = Default::default();
        let held = |map: serde_json::Value, age: f64, life: f64| {
            let mut p = Particle::new(Default::default(), 0, 0.0);
            (p.age, p.now.life) = (age, life);
            grip(Def { map: map.as_object().unwrap(), reading: &reading })(&p)
        };
        // Shattered Sanity's horns: no fade in the file, and they glow for as long as it is worn
        let plain = serde_json::json!({ "_class": "C_OP_SnapshotRigidSkinToBones" });
        assert_eq!(held(plain.clone(), 8.0, 20.0), 1.0);
        assert_eq!(held(plain, 8.0, 1.0), 1.0);
        let fades = serde_json::json!({
            "_class": "C_OP_SnapshotSkinToBones", "m_flLifeTimeFadeStart": 0.25, "m_flLifeTimeFadeEnd": 0.75 });
        assert_eq!([2.0, 5.0, 8.0].map(|age| held(fades.clone(), age, 10.0)), [1.0, 0.5, 0.0]);
    }

    #[test]
    fn remap_transform_to_velocity_sets_particle_velocity_from_control_point() {
        let reading = Default::default();
        let mut world = super::super::state::World::new(1);
        world.nodes.push(Default::default());
        world.points.insert(1, Place { at: super::super::math::v3(100.0, 200.0, 0.0), ..Place::default() });
        let mut ps = vec![Particle::new(Default::default(), 0, 0.0)];
        let op = serde_json::json!({
            "_class": "C_OP_RemapTransformToVelocity",
            "m_TransformInput": { "m_nControlPoint": 1 }
        });
        let mut run = read(Def { map: op.as_object().unwrap(), reading: &reading }).unwrap();
        run(&mut ps, &mut Scope { world: &mut world, me: 0, dt: 0.1, strength: 1.0 });
        let vel = (ps[0].now.pos - ps[0].now.prev) * 10.0;
        assert!(vel.far(super::super::math::v3(100.0, 200.0, 0.0)) < 1e-6, "{vel:?}");
    }
}
