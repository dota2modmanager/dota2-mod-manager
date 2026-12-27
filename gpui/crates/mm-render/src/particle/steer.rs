//! Operators that set control points, of the system and of its children, and start children over.

use super::born::ZERO;
use super::math::{bias, hash, lerp, part, remap, saturate, v3, Place, Quat, UP, V3};
use super::op::{expression, scalar, Op};
use super::state::{field, Scope};
use super::value::{degrees, Def};

/// `lock` is the control point the system's particles turn with, if they are locked to one.
pub fn read(d: Def, lock: Option<i32>) -> Option<Op> {
    // the one class whose group is not the first unless it says so
    let group = d.int("m_nChildGroupID", i32::from(d.class() == "C_OP_RepeatedTriggerChildGroup"));
    let orient = d.flag("m_bSetOrientation", false);
    let head = d.int("m_nHeadLocation", 0);
    let world = d.flag("m_bUseWorldLocation", false);
    Some(match d.class() {
        "C_OP_SetSingleControlPointPosition" => {
            // the newer form names the point it is from; from none, the offset is where the point goes
            let from = d.inner("m_transformInput");
            let none = from.is_some_and(|t| t.text("m_nType") == "PT_TYPE_INVALID");
            let head = from.filter(|_| !none).map_or(head, |t| t.int("m_nControlPoint", 0));
            let (point, at) = (d.int("m_nCP1", 1), d.vector("m_vecCP1Pos", v3(128.0, 0.0, 0.0)));
            let (once, world) = (d.flag("m_bSetOnce", false), world || none);
            let mut done = false;
            run(move |s| {
                if !(once && done) {
                    done = true;
                    // turned with the point, as particles.dll does it
                    let c = if world { Place::default() } else { s.point(head) };
                    let at = c.out(at.system(s));
                    s.move_point(point, at);
                }
            })
        }
        "C_OP_SetControlPointPositions" => {
            let or = [v3(128.0, 0.0, 0.0), v3(0.0, 128.0, 0.0), v3(-128.0, 0.0, 0.0), v3(0.0, -128.0, 0.0)];
            let mut i = 0;
            let points = or.map(|or| {
                i += 1;
                (d.int(&format!("m_nCP{i}"), i), d.vec(&format!("m_vecCP{i}Pos"), or))
            });
            let once = d.flag("m_bSetOnce", false);
            let mut done = false;
            run(move |s| {
                if !(once && done) {
                    done = true;
                    let c = if world { Place::default() } else { s.point(head) };
                    points.into_iter().for_each(|(point, at)| s.move_point(point, c.out(at)));
                }
            })
        }
        "C_OP_SetControlPointOrientation" => {
            let point = d.int("m_nCP", 1);
            let (rot_a, rot_b) = (d.vec("m_vecRotation", ZERO), d.vec("m_vecRotationB", ZERO));
            let (randomize, once) = (d.flag("m_bRandomize", false), d.flag("m_bSetOnce", false));
            let mut done = false;
            run(move |s| {
                if (once && done) || s.turned_by_parent(point) {
                    return;
                }
                done = true;
                let euler = if randomize { s.in_box(rot_a, rot_b) } else { rot_a };
                let turn = degrees(euler);
                let turn = if world { turn } else { s.point(head).turn.then(turn) };
                s.turn_point(point, turn);
            })
        }
        "C_OP_SetControlPointRotation" => {
            let (axis, rate) = (d.vector("m_vecRotAxis", UP), d.number("m_flRotRate", 180.0));
            let (point, local) = (d.int("m_nCP", 0), d.int("m_nLocalCP", -1));
            run(move |s| {
                let v = axis.system(s);
                let axis = if v.x == 0.0 { UP } else { v.unit() };
                let axis = if local > -1 { s.point(local).turn.turn(axis) } else { axis };
                let by = Quat::about(axis, rate.system(s).to_radians() * s.dt);
                s.turn_point(point, s.point(point).turn.then(by).unit());
            })
        }
        // the ground of a stage is level, so the point faces straight up
        "C_OP_SetCPOrientationToGroundNormal" => {
            let point = d.int("m_nOutputCP", 1);
            run(move |s| s.turn_point(point, Quat::facing(UP)))
        }
        "C_OP_SetRandomControlPointPosition" => {
            let (point, orient) = (d.int("m_nCP1", 1), d.flag("m_bOrient", false));
            let (low, high) = (d.vec("m_vecCPMinPos", ZERO), d.vec("m_vecCPMaxPos", ZERO));
            let (rate, k) = (d.number("m_flReRandomRate", -1.0), d.number("m_flInterpolation", 1.0));
            let mut now: Option<(V3, f64)> = None;
            run(move |s| {
                let (rate, age) = (rate.system(s), s.node().age);
                let k = if now.is_some() { k.system(s) } else { 1.0 };
                let (at, next) = now
                    .filter(|n| age < n.1)
                    .unwrap_or_else(|| (s.in_box(low, high), if rate < 0.0 { f64::INFINITY } else { age + rate }));
                now = Some((at, next));
                let to = if world { at } else { s.point(head).out(at) };
                s.set_point(point, s.point(point).at.lerp(to, k));
                if orient {
                    s.turn_point(point, Quat::facing(s.point(head).forward()));
                }
            })
        }
        "C_OP_SetControlPointFromObjectScale" => {
            let point = d.int("m_nCPOutput", 1);
            run(move |s| {
                let k = s.world.body.scale();
                s.move_point(point, v3(k, k, k));
            })
        }
        "C_OP_SetParentControlPointsToChildCP" => {
            let (to, from) = (d.int("m_nChildControlPoint", 0), d.int("m_nFirstSourcePoint", 0));
            let count = d.int("m_nNumControlPoints", 1).max(0) as usize;
            run(move |s| {
                for (i, child) in s.children(group).into_iter().take(count).enumerate() {
                    let c = s.point(from + i as i32);
                    s.give_child(child, to, c.at, orient.then_some(c.turn), true);
                }
            })
        }
        // the first so many children get a control point, each at a particle of its own. The others keep
        // theirs: the second layer of Enchantress's butterfly stays on it
        "C_OP_SetPerChildControlPoint" => {
            let (first, count) = (d.int("m_nFirstControlPoint", 0), d.int("m_nNumControlPoints", 1).max(0) as usize);
            let by_count = d.flag("m_bNumBasedOnParticleCount", false);
            let (from, by) = (d.number("m_nFirstSourcePoint", 0.0), d.number("m_nParticleIncrement", 1.0));
            Box::new(move |ps, s| {
                let (from, by) = (from.system(s).max(0.0) as usize, by.system(s).max(0.0) as usize);
                let count = if by_count { ps.len() } else { count };
                for (i, child) in s.children(group).into_iter().take(count).enumerate() {
                    let Some(p) = ps.get(from + i * by) else { break };
                    let turn = || lock.map_or_else(|| Quat::facing(p.now.normal), |point| s.point(point).turn);
                    let turn = orient.then(turn);
                    s.give_child(child, first, p.now.pos, turn, false);
                }
                false
            })
        }
        "C_OP_SetPerChildControlPointFromAttribute" => {
            let (first, src) = (d.int("m_nFirstControlPoint", 0), d.int("m_nFirstSourcePoint", 0).max(0) as usize);
            let (by_count, attr) =
                (d.flag("m_bNumBasedOnParticleCount", false), d.field("m_nAttributeToRead", field::POSITION));
            let cp_field = d.int("m_nCPField", 0).clamp(0, 2) as usize;
            Box::new(move |ps, s| {
                if ps.is_empty() {
                    return false;
                }
                let children = s.children(group);
                let count = if by_count { children.len().min(ps.len()) } else { children.len() };
                for (i, child) in children.into_iter().take(count).enumerate() {
                    let p = &ps[(src + i) % ps.len()];
                    let val = if field::is_vector(attr) {
                        p.now.vector(attr)
                    } else {
                        let cur = s.world.nodes[child].own.get(&first).map_or(ZERO, |c| c.at);
                        cur.with(cp_field, p.now.number(attr))
                    };
                    s.give_child(child, first, val, None, false);
                }
                false
            })
        }
        "C_OP_SetChildControlPoints" => {
            let (first, from) = (d.int("m_nFirstControlPoint", 0), d.int("m_nFirstSourcePoint", 0));
            let count = d.int("m_nNumControlPoints", 1);
            let mode = d.text("m_nOrientationMode");
            let use_normal = mode == "PARTICLE_ORIENTATION_ALIGN_TO_PARTICLE_NORMAL"
                || mode == "PARTICLE_ORIENTATION_NORMAL";
            Box::new(move |ps, s| {
                for child in s.children(group) {
                    for i in 0..count {
                        let Some(p) = ps.get((from + i) as usize) else { break };
                        let vel = p.now.pos - p.now.prev;
                        let dir = if !use_normal && vel.squared() > 1e-8 { vel } else { p.now.normal };
                        let turn = orient.then(|| Quat::facing(dir));
                        s.give_child(child, first + i, p.now.pos, turn, false);
                    }
                }
                false
            })
        }
        "C_OP_SetControlPointsToParticle" => {
            let (first, from) = (d.int("m_nFirstControlPoint", 0), d.int("m_nFirstSourcePoint", 0));
            let count = d.int("m_nNumControlPoints", 1).max(0);
            let mode = d.text("m_nOrientationMode");
            let use_normal = mode == "PARTICLE_ORIENTATION_ALIGN_TO_PARTICLE_NORMAL"
                || mode == "PARTICLE_ORIENTATION_NORMAL";
            Box::new(move |ps, s| {
                for i in 0..count {
                    let Some(idx) = from.checked_add(i).and_then(|n| usize::try_from(n).ok()) else { continue };
                    let Some(cp) = first.checked_add(i) else { break };
                    let Some(p) = ps.get(idx) else { break };
                    s.move_point(cp, p.now.pos);
                    if orient {
                        let vel = p.now.pos - p.now.prev;
                        let dir = if !use_normal && vel.squared() > 1e-8 { vel } else { p.now.normal };
                        s.turn_point(cp, Quat::facing(dir));
                    }
                }
                false
            })
        }
        "C_OP_SetControlPointsToModelParticles" => {
            let (first, from) = (d.int("m_nFirstControlPoint", 0), d.int("m_nFirstSourcePoint", 0));
            let count = d.int("m_nNumControlPoints", 1).max(0);
            let (attach, skin) = (d.flag("m_bAttachment", false), d.flag("m_bSkin", false));
            let name = Some(d.text("m_AttachmentName").to_lowercase()).filter(|n| attach && !n.is_empty());
            Box::new(move |ps, s| {
                let sampler = (name.is_some() || skin).then(|| s.node().model_sampler.clone()).flatten();
                for i in 0..count {
                    let Some(idx) = from.checked_add(i).and_then(|n| usize::try_from(n).ok()) else { continue };
                    let Some(cp) = first.checked_add(i) else { break };
                    let Some(p) = ps.get(idx) else { break };
                    let sampled = sampler.as_ref().map(|f| f(p, s, name.as_deref(), skin));
                    if let Some(at) = sampled.as_ref().and_then(|m| m.place) {
                        s.move_point(cp, at.at);
                        s.turn_point(cp, at.turn);
                    } else {
                        s.move_point(cp, p.now.pos);
                        if orient {
                            s.turn_point(cp, Quat::facing(p.now.normal));
                        }
                    }
                    if let Some(body) = sampled.and_then(|m| m.body) {
                        s.world.cp_bodies.insert(cp, body);
                    }
                }
                false
            })
        }
        "C_OP_SetControlPointToCenter" => {
            let (point, off) = (d.int("m_nCP1", 1), d.vec("m_vecCP1Pos", ZERO));
            Box::new(move |ps, s| {
                if !ps.is_empty() {
                    let sum = ps.iter().fold(ZERO, |sum, p| sum + p.now.pos);
                    s.move_point(point, sum * (1.0 / ps.len() as f64) + off);
                }
                false
            })
        }
        "C_OP_RemapAverageScalarValuetoCP" => {
            let (f, point) = (d.field("m_nField", field::RADIUS), d.int("m_nOutControlPointNumber", 1));
            let (range, part) = (Range::read(d, 1.0), d.int("m_nOutVectorField", 0));
            Box::new(move |ps, s| {
                let sum: f64 = ps.iter().map(|p| p.now.number(f)).sum();
                give(s, point, part, range.of(sum / ps.len().max(1) as f64));
                false
            })
        }
        "C_OP_RemapVectortoCP" => {
            let (f, point) = (d.field("m_nFieldInput", field::POSITION), d.int("m_nOutControlPointNumber", -1));
            let number = d.int("m_nParticleNumber", 0).max(0) as usize;
            Box::new(move |ps, s| {
                if let Some(p) = ps.get(number).filter(|_| point >= 0) {
                    s.move_point(point, p.now.vector(f));
                }
                false
            })
        }
        // how fast a control point moves
        "C_OP_RemapSpeedtoCP" => {
            let (from, to) = (d.int("m_nInControlPointNumber", 0), d.int("m_nOutControlPointNumber", -1));
            let (range, part) = (Range::read(d, 1.0), d.int("m_nField", 0));
            let change = d.flag("m_bUseDeltaV", false);
            let mut last: Option<(V3, V3)> = None;
            let mut faced = Quat::default();
            run(move |s| {
                if to < 0 || s.dt <= 0.0 {
                    return;
                }
                let at = s.point(from).at;
                let turn = s.world.turned_since(std::mem::replace(&mut faced, s.world.facing));
                let last_now = last.map(|(at, v)| (turn.turn(at), turn.turn(v)));
                let v = last_now.map_or(ZERO, |l| (at - l.0) * (1.0 / s.dt));
                let speed = if change { v.far(last_now.map_or(ZERO, |l| l.1)) } else { v.length() };
                last = Some((at, v));
                give(s, to, part, range.of(speed));
            })
        }
        "C_OP_DistanceBetweenCPsToCP" => {
            let (a, b, to) = (d.int("m_nStartCP", 0), d.int("m_nEndCP", 1), d.int("m_nOutputCP", 2));
            let (range, part) = (Range::read(d, 128.0), d.int("m_nOutputCPField", 0).clamp(0, 2));
            run(move |s| give(s, to, part, range.of(s.point(a).at.far(s.point(b).at))))
        }
        "C_OP_RemapCPtoCP" => {
            let (from, to) = (d.int("m_nInputControlPoint", 0), d.int("m_nOutputControlPoint", 0));
            let (in_f, out_f) = (d.int("m_nInputField", 0).clamp(0, 2) as usize, d.int("m_nOutputField", 0));
            let range = Range::read(d, 1.0);
            run(move |s| {
                let src = if from == 0 { s.point(0).at } else { s.worth(from) };
                give(s, to, out_f, range.of(src.at(in_f)));
            })
        }
        "C_OP_SetCPOrientationToDirection" => {
            let (from, to) = (d.int("m_nInputControlPoint", 0), d.int("m_nOutputControlPoint", 0));
            run(move |s| {
                let vel = s.world.velocities.get(&from).copied().unwrap_or(ZERO);
                if vel.squared() > 1e-9 {
                    s.turn_point(to, Quat::facing(vel.unit()));
                }
            })
        }
        "C_OP_SetControlPointPositionToRandomActiveCP" => {
            // a game has 64 points at most; a file may ask for a range without end
            let [lo, hi] = ["m_nHeadLocationMin", "m_nHeadLocationMax"].map(|k| d.int(k, 0).clamp(0, 63));
            let out_cp = d.int("m_nCP1", 1);
            let rate = d.number("m_flResetRate", 0.0);
            let mut next = f64::NEG_INFINITY;
            run(move |s| {
                let age = s.node().age;
                if age < next {
                    return;
                }
                let (a, b) = (lo.min(hi), lo.max(hi));
                let active: Vec<i32> = (a..=b).filter(|&cp| s.has_point(cp)).collect();
                let chosen = if !active.is_empty() {
                    active[((s.random() * active.len() as f64) as usize).min(active.len() - 1)]
                } else {
                    let span = (b - a + 1).max(1);
                    a + ((s.random() * f64::from(span)) as i32).min(span - 1)
                };
                s.move_point(out_cp, s.point(chosen).at);
                let step = rate.system(s);
                next = if step > 0.0 { age + step } else { f64::INFINITY };
            })
        }
        "C_OP_CPOffsetToPercentageBetweenCPs" => {
            let (a, b) = (d.int("m_nStartCP", 0), d.int("m_nEndCP", 1));
            let (off_cp, in_cp) = (d.int("m_nOffsetCP", 2), d.int("m_nInputCP", 3));
            let out_cp = d.int("m_nOuputCP", d.int("m_nOutputCP", 4));
            let (i0, i1, lean) = (d.num("m_flInputMin", 0.0), d.num("m_flInputMax", 1.0), d.num("m_flInputBias", 0.5));
            let (radial, scale_off, off) =
                (d.flag("m_bRadialCheck", true), d.flag("m_bScaleOffset", false), d.vec("m_vecOffset", ZERO));
            run(move |s| {
                let (pa, pb, pi) = (s.point(a).at, s.point(b).at, s.point(in_cp).at);
                let dist = pa.far(pb);
                let raw = if radial {
                    pi.far(pa) / dist.max(1e-6)
                } else {
                    let way = pb - pa;
                    if way.squared() < 1e-5 { 0.0 } else { way.dot(pi - pa) / way.squared() }
                };
                let mut t = saturate(part(raw, i0, i1));
                if lean > 0.0 && lean < 1.0 && lean != 0.5 {
                    t = bias(t, lean);
                }
                let scale = if scale_off { dist } else { 1.0 };
                s.move_point(out_cp, s.point(off_cp).at + off * (t * scale));
            })
        }
        "C_OP_SetControlPointToVectorExpression" => {
            let (a, b) = (d.vector("m_vInput1", ZERO), d.vector("m_vInput2", ZERO));
            let (to, k) = (d.int("m_nOutputCP", 2), d.number("m_flLerp", 0.0));
            let how = d.text("m_nExpression").to_string();
            run(move |s| s.set_point(to, expression(&how, a.system(s), b.system(s), || k.system(s))))
        }
        "C_OP_SetControlPointFieldToScalarExpression" => {
            let (a, b) = (d.number("m_flInput1", 0.0), d.number("m_flInput2", 0.0));
            let (to, part) = (d.int("m_nOutputCP", 2), d.int("m_nOutVectorField", 0));
            let how = d.text("m_nExpression").to_string();
            run(move |s| give(s, to, part, scalar(&how, a.system(s), b.system(s))))
        }
        // a control point looks at another, or away from it
        "C_OP_SetCPOrientationToPointAtCP" => {
            let (at, point) = (d.int("m_nInputCP", 1), d.int("m_nOutputCP", 0));
            let (flat, away) = (d.flag("m_b2DOrientation", false), d.flag("m_bPointAway", false));
            run(move |s| {
                let way = s.point(at).at - s.point(point).at;
                let way = if flat { way.with(2, 0.0) } else { way } * if away { -1.0 } else { 1.0 };
                if way.squared() > 1e-9 {
                    s.turn_point(point, Quat::facing(way.unit()));
                }
            })
        }
        "C_OP_RampCPLinearRandom" => {
            let point = d.int("m_nOutControlPointNumber", 1);
            let (low, high) = (d.vec("m_vecRateMin", ZERO), d.vec("m_vecRateMax", ZERO));
            run(move |s| {
                let seed = s.node().seed;
                let rate = V3::of(|i| lerp(low.at(i), high.at(i), hash(seed, 211 + i as i64)));
                s.set_point(point, s.worth(point) + rate * s.dt);
            })
        }
        // the gem's colour as a shift from the default one: hue as a turn, the others as ratios less one
        "C_OP_HSVShiftToCP" => {
            let (color, gem) = (d.int("m_nColorCP", 60), d.int("m_nColorGemEnableCP", 61));
            let (to, or) = (d.int("m_nOutputCP", 62), hsv(d.color("m_DefaultHSVColor")));
            run(move |s| {
                if s.worth(gem).x <= 0.0 {
                    return s.set_point(to, ZERO);
                }
                let c = hsv(s.worth(color) * (1.0 / 255.0));
                let turn = if or.y > 0.0 && or.z > 0.0 { ((c.x - or.x) / 360.0).rem_euclid(1.0) } else { 0.0 };
                let ratio = |a: f64, b: f64| if b > 0.0 { a / b - 1.0 } else { 0.0 };
                s.set_point(to, v3(turn, ratio(c.y, or.y), ratio(c.z, or.z)));
            })
        }
        // one of a group of children plays again, every so often: any of those that are over, so one
        // whose emitter never ends plays once
        "C_OP_RepeatedTriggerChildGroup" => {
            let [every, rest, size] =
                ["m_flClusterRefireTime", "m_flClusterCooldown", "m_flClusterSize"].map(|key| d.number(key, 0.0));
            let limit = d.flag("m_bLimitChildCount", false);
            // when the next one plays, how many the cluster has played, and after how many it rests
            let (mut next, mut played, mut most) = (f64::MIN, 0, None);
            run(move |s| {
                let mut free = s.children(group);
                for &child in &free {
                    let over = s.world.over(child);
                    s.world.nodes[child].waits |= over;
                }
                let most = most.get_or_insert_with(|| size.system(s) as i64);
                let age = s.node().age;
                if age < next {
                    return;
                }
                free.retain(|&child| s.world.nodes[child].waits);
                if limit {
                    free.truncate(s.node().alive);
                }
                if !free.is_empty() {
                    s.world.play(free[(s.random() * free.len() as f64) as usize]);
                    played += 1;
                }
                next = age + every.system(s);
                // the game rests after one more than the size says
                if played > *most {
                    next += rest.system(s);
                    (played, *most) = (0, size.system(s) as i64);
                }
            })
        }
        // the system, or a group of its children, plays again after a random time
        "C_OP_RestartAfterDuration" => {
            let (a, b) = (d.num("m_flDurationMin", 0.0), d.num("m_flDurationMax", 1.0));
            let (by, part) = (d.int("m_nCP", -1), d.int("m_nCPField", 0));
            let only_children = d.flag("m_bOnlyChildren", false);
            let mut next: Option<(f64, f64)> = None;
            run(move |s| {
                let k = if by < 0 || part < 0 { 1.0 } else { s.point(by).at.at(part.min(2) as usize) };
                let age = s.node().age;
                if !only_children {
                    let at = s.node().restart_at.unwrap_or_else(|| age + s.between(a, b) * k);
                    s.world.nodes[s.me].restart_at = Some(at);
                    return;
                }
                let (from, time) = *next.get_or_insert((age, s.between(a, b)));
                if age > from + time * k {
                    for child in s.children(group) {
                        let node = &mut s.world.nodes[child];
                        node.restart_at = Some(node.age);
                    }
                    next = Some((age, s.between(a, b)));
                }
            })
        }
        "C_OP_StopAfterCPDuration" => {
            let (time, now) = (d.number("m_flDuration", 1.0), d.flag("m_bDestroyImmediately", false));
            let last_act = d.flag("m_bPlayEndCap", true);
            Box::new(move |ps, s| {
                if s.node().since() >= time.system(s) {
                    s.world.stop(s.me, last_act);
                    ps.iter_mut().for_each(|p| p.dead |= now);
                }
                false
            })
        }
        // children stay on, and editor stubs / world raycasts / player entity CPs do not apply in preview
        "C_OP_EnableChildrenFromParentParticleCount"
        | "C_OP_SelectivelyEnableChildren"
        | "C_OP_ForceControlPointStub"
        | "C_OP_SetControlPointToImpactPoint"
        | "C_OP_SetControlPointToPlayer" => run(|_| {}),
        _ => return None,
    })
}

/// An operator that leaves the particles alone.
fn run(mut f: impl FnMut(&mut Scope) + 'static) -> Op {
    Box::new(move |_, s| {
        f(s);
        false
    })
}

struct Range([f64; 4]);

impl Range {
    fn read(d: Def, to: f64) -> Range {
        Range(
            [("m_flInputMin", 0.0), ("m_flInputMax", to), ("m_flOutputMin", 0.0), ("m_flOutputMax", 1.0)]
                .map(|(k, or)| d.num(k, or)),
        )
    }
    fn of(&self, x: f64) -> f64 {
        let [a, b, c, d] = self.0;
        match a == b {
            true if x < a => c,
            true => d,
            false => remap(x, a, b, c, d),
        }
    }
}

/// One part of a control point's value.
fn give(s: &mut Scope, point: i32, part: i32, value: f64) {
    if let 0..=2 = part {
        s.set_point(point, s.point(point).at.with(part as usize, value));
    }
}

/// Hue in degrees, saturation and value.
fn hsv(c: V3) -> V3 {
    let max = c.x.max(c.y).max(c.z);
    let range = max - c.x.min(c.y).min(c.z);
    if range <= 0.0 {
        return v3(0.0, 0.0, max);
    }
    let hue = if c.x == max {
        (c.y - c.z) / range
    } else if c.y == max {
        (c.z - c.x) / range + 2.0
    } else {
        (c.x - c.y) / range + 4.0
    };
    v3((hue * 60.0).rem_euclid(360.0), range / max, max)
}
