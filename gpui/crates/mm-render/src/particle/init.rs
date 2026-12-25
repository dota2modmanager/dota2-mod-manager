//! Initializers: what a particle is given when it is born. Where the file leaves a parameter out,
//! the game's default stands.

use super::born::{
    at_height, epitrochoid, from_snapshot, on_grid, on_model, on_snapshot, ring, scalar_to_vector, sequential_path,
    set_hitbox_to_closest, set_hitbox_to_model, sphere, velocity_from_hitbox, velocity_from_point, ZERO,
};
use super::math::{hash, lerp, perlin, perlin3, remap, saturate, v3, value_noise, Quat, FORWARD, ONE, UP, V3};
use super::op;
use super::state::{field, GAME_STEP, Particle, Scope};
use super::value::{along, Def, Method, Number, Path};

pub type Init = Box<dyn FnMut(&mut Particle, &mut Scope)>;

/// The ground under the hero is the plane of its origin.
pub const GROUND: f64 = 0.0;

/// The attributes an initializer writes: below behaviour version 6 the first to write one wins.
pub fn writes(d: Def) -> Vec<u8> {
    use field::*;
    let out = |or| d.field("m_nFieldOutput", or);
    match d.class() {
        "C_INIT_InitFloat" | "C_INIT_InitFloatCollection" => vec![d.field("m_nOutputField", RADIUS)],
        "C_INIT_InitVec" => vec![d.field("m_nOutputField", COLOR)],
        "C_INIT_RandomColor"
        | "C_INIT_ColorLitPerParticle" => vec![out(COLOR)],
        "C_INIT_RemapCPtoVector" | "C_INIT_RemapTransformToVector" => vec![out(POSITION)],
        "C_INIT_RandomSequence" => vec![SEQUENCE],
        "C_INIT_RandomNamedModelSequence" => vec![out(SEQUENCE)],
        "C_INIT_RandomNamedModelMeshGroup" => vec![],
        "C_INIT_RemapParticleCountToNamedModelSequenceScalar" => vec![out(SEQUENCE)],
        "C_INIT_RandomYawFlip" => vec![YAW],
        "C_INIT_InitialVelocityNoise"
        | "C_INIT_VelocityFromCP"
        | "C_INIT_VelocityRadialRandom"
        | "C_INIT_InitialVelocityFromHitbox" => vec![PREVIOUS],
        "C_INIT_SetHitboxToModel" | "C_INIT_SetHitboxToClosest" => vec![ON_HITBOX],
        "C_INIT_LifespanFromVelocity" => vec![LIFE],
        "C_INIT_MoveBetweenPoints" => vec![PREVIOUS, LIFE],
        "C_INIT_NormalAlignToCP" => vec![NORMAL],
        "C_INIT_RemapParticleCountToScalar" | "C_INIT_DistanceToCPInit" | "C_INIT_CreationNoise" => vec![out(RADIUS)],
        "C_INIT_RemapNamedModelMeshGroupToScalar" => vec![out(RADIUS)],
        "C_INIT_InheritFromParentParticles" => vec![out(RADIUS)],
        "C_INIT_RemapCPOrientationToRotations" => vec![ROLL, YAW, PITCH],
        "C_INIT_InitFromCPSnapshot" => match d.field("m_nAttributeToWrite", POSITION) {
            POSITION => vec![POSITION, PREVIOUS],
            other => vec![other],
        },
        "C_INIT_CreateSequentialPath" | "C_INIT_CreateSequentialPathV2" | "C_INIT_CreateAlongPath" => {
            vec![POSITION, PREVIOUS, ON_HITBOX]
        }
        "C_INIT_GlobalScale" => vec![POSITION, PREVIOUS, RADIUS, ON_HITBOX],
        "C_INIT_CreateFromCPs" => vec![POSITION, PREVIOUS, LIFE],
        "C_INIT_SequenceLifeTime" => vec![LIFE],
        "C_INIT_SetAttributeToScalarExpression" => vec![d.field("m_nOutputField", RADIUS)],
        "C_INIT_SetVectorAttributeToVectorExpression" => vec![d.field("m_nOutputField", NORMAL)],
        "C_INIT_Orient2DRelToCP" => vec![out(ROLL)],
        "C_INIT_RemapInitialDirectionToCPToVector" | "C_INIT_RemapInitialDirectionToTransformToVector" => {
            vec![out(POSITION)]
        }
        "C_INIT_VelocityFromNormal" => vec![PREVIOUS],
        "C_INIT_AgeNoise" => vec![CREATED],
        "C_INIT_RemapScalarToVector" => vec![out(POSITION), PREVIOUS],
        "C_INIT_RandomVectorComponent" => vec![out(POSITION)],
        "C_INIT_RemapInitialCPDirectionToRotation" | "C_INIT_RemapInitialTransformDirectionToRotation" => vec![out(YAW)],
        "C_INIT_RemapTransformOrientationToRotations" if d.flag("m_bWriteNormal", false) => vec![NORMAL],
        "C_INIT_RemapTransformOrientationToRotations" => vec![ROLL, YAW, PITCH],
        "C_INIT_InitFromParentKilled" => vec![d.field("m_nAttributeToCopy", POSITION)],
        _ => vec![POSITION, PREVIOUS],
    }
}

/// How many frames each sequence of the sheet the system draws with has.
pub type Sheet = std::rc::Rc<Vec<f64>>;

pub fn read(d: Def, sheet: &Sheet) -> Option<Init> {
    let point = || d.point("m_TransformInput", "m_nControlPointNumber");
    let plain = d.int("m_nControlPointNumber", 0);
    let out = |or| d.field("m_nFieldOutput", or);
    Some(match d.class() {
        "C_INIT_InitFloat" => {
            let (out, method) = (d.field("m_nOutputField", field::RADIUS), d.method());
            let (value, strength) = (d.number("m_InputValue", 0.0), d.number("m_InputStrength", 1.0));
            let radians = field::is_angle(out) && !method.scales();
            Box::new(move |p, s| {
                let mut v = value.get(p, s);
                if radians {
                    v = v.to_radians();
                }
                let to = method.number(p, out, v, 0.0);
                let k = strength.get(p, s);
                p.now.set(out, lerp(p.now.number(out), to, k));
            })
        }
        "C_INIT_InitFloatCollection" => {
            let (out, value) = (d.field("m_nOutputField", field::RADIUS), d.number("m_InputValue", 0.0));
            Box::new(move |p, s| p.now.set(out, value.system(s)))
        }
        "C_INIT_InitVec" => {
            let (out, method) = (d.field("m_nOutputField", field::COLOR), d.method());
            let (value, unit) = (d.vector("m_InputValue", ZERO), d.flag("m_bNormalizedOutput", false));
            Box::new(move |p, s| {
                let v = method.vector(p, out, value.get(p, s), s.dt);
                let v = if unit { v.unit() } else { v };
                // where a rigid particle was is said from itself: the game has it at zero until its point
                // is put on the model (`C_OP_SnapshotRigidSkinToBones`)
                let itself = out == field::PREVIOUS && p.from_itself && method == Method::Set;
                p.now.put(out, if itself { p.now.pos + v } else { v });
            })
        }
        "C_INIT_RandomColor" | "C_INIT_ColorLitPerParticle" => {
            let (a, b, out) = (d.color("m_ColorMin"), d.color("m_ColorMax"), out(field::COLOR));
            Box::new(move |p, s| p.now.put(out, a.lerp(b, s.random())))
        }
        "C_INIT_CreateWithinSphere" => sphere(d, point()),
        "C_INIT_CreateWithinSphereTransform" => sphere(d, d.point("m_TransformInput", "")),
        "C_INIT_CreateWithinBox" => {
            let (a, b) = (d.vector("m_vecMin", ZERO), d.vector("m_vecMax", ZERO));
            let local = d.flag("m_bLocalSpace", false);
            Box::new(move |p, s| {
                let at = s.in_box(a.get(p, s), b.get(p, s));
                let c = s.point(plain);
                p.put_at(c.at + if local { c.turn.turn(at) } else { at });
            })
        }
        "C_INIT_InitialVelocityNoise" => {
            let (low, high) = (d.vector("m_vecOutputMin", ZERO), d.vector("m_vecOutputMax", ONE));
            let (time, space) = (d.number("m_flNoiseScale", 1.0), d.number("m_flNoiseScaleLoc", 0.01));
            let (offset, local, point) = (d.number("m_flOffset", 0.0), d.flag("m_bLocalSpace", false), point());
            let (abs, invert) = (d.vec("m_vecAbsVal", ZERO), d.vec("m_vecAbsValInv", ZERO));
            let each_step = d.flag("m_bIgnoreDt", false);
            Box::new(move |p, s| {
                let t = (p.now.created + offset.get(p, s)) * time.get(p, s);
                let n = perlin3(p.now.pos * space.get(p, s) + ONE * t);
                // an axis without its sign is as the noise of one number below
                let n = V3::of(|i| match (abs.at(i) != 0.0, invert.at(i) != 0.0) {
                    (_, true) => 1.0 - n.at(i).abs(),
                    (true, _) => n.at(i).abs(),
                    _ => (n.at(i) + 1.0) / 2.0,
                });
                let mut v = low.get(p, s).mix(high.get(p, s), n);
                if local {
                    v = s.point(point).turn.turn(v);
                }
                // so far in a step and not in a second
                p.velocity += if each_step { v * (1.0 / GAME_STEP) } else { v };
            })
        }
        "C_INIT_RandomSequence" => random_sequence(d, field::SEQUENCE),
        "C_INIT_RandomSecondSequence" => random_sequence(d, field::SEQUENCE2),
        "C_INIT_RandomNamedModelSequence" => {
            let names = string_list(d, "m_names");
            let linear = d.flag("m_bLinear", false);
            Box::new(move |p, s| {
                if let Some(name) = pick_name(&names, p.born, linear, s) {
                    p.seq_name = Some(name);
                    p.seq_start = 0.0;
                    p.seq_remapped = false;
                }
            })
        }
        "C_INIT_RandomNamedModelMeshGroup" => {
            let names = string_list(d, "m_names");
            let linear = d.flag("m_bLinear", false);
            Box::new(move |p, s| {
                if let Some(name) = pick_name(&names, p.born, linear, s) {
                    p.mesh_group = Some(name);
                }
            })
        }
        "C_INIT_RemapNamedModelMeshGroupToScalar" => {
            // The game compares the groups the names stand for, not the names. The stock effects write
            // names their models lack, and all of those stand for every group, so a particle given any
            // of them takes the first number. One given no name lies past the list and takes the last.
            let (out, method) = (out(field::RADIUS), d.method());
            let values: Vec<f64> =
                d.get("m_values").and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(serde_json::Value::as_f64).collect();
            Box::new(move |p, _| {
                if let Some(&v) = if p.mesh_group.is_some() { values.first() } else { values.last() } {
                    let to = method.number(p, out, v, 0.0);
                    p.now.set(out, to);
                }
            })
        }
        "C_INIT_RemapParticleCountToNamedModelSequenceScalar" => {
            let mut range = Range::read(d, ["m_nInputMin", "m_nInputMax"], 1.0);
            if d.get("m_nFieldOutput").is_none() {
                range.out = field::SEQUENCE;
            }
            let min_name = d.text("m_outputMinName").to_string();
            let max_name = d.text("m_outputMaxName").to_string();
            Box::new(move |p, s| {
                let x = p.born as f64;
                let (a, b) = (range.input[0].get(p, s), range.input[1].get(p, s));
                if range.only_within && !(a..=b).contains(&x) {
                    return;
                }
                range.give(p, s, x);
                let picked = if !min_name.is_empty() && !max_name.is_empty() {
                    let t = if a == b { 0.0 } else { saturate((x - a) / (b - a)) };
                    Some(if t < 0.5 { &min_name } else { &max_name })
                } else if !min_name.is_empty() {
                    Some(&min_name)
                } else if !max_name.is_empty() {
                    Some(&max_name)
                } else {
                    None
                };
                if let Some(name) = picked {
                    p.seq_name = Some(name.clone());
                    p.seq_start = 0.0;
                    p.seq_remapped = false;
                }
            })
        }
        "C_INIT_RandomYawFlip" => {
            let percent = d.num("m_flPercent", 0.5);
            Box::new(move |p, s| {
                if s.random() < percent {
                    p.now.yaw += std::f64::consts::PI;
                }
            })
        }
        "C_INIT_RingWave" => ring(d, point()),
        "C_INIT_PositionWarp" => {
            let (a, b) = (d.vector("m_vecWarpMin", ONE), d.vector("m_vecWarpMax", ONE));
            let scale = d.int("m_nScaleControlPointNumber", -1);
            let (time, start) = (d.num("m_flWarpTime", 0.0), d.num("m_flWarpStartTime", 0.0));
            let invert = d.flag("m_bInvertWarp", false);
            // the place before goes the same way, by a scale of its own: a ray's length
            let (before, part) = (d.num("m_flPrevPosScale", 1.0), d.int("m_nRadiusComponent", -1));
            Box::new(move |p, s| {
                let (mut low, mut high) = (a.get(p, s), b.get(p, s));
                if invert {
                    (low, high) = (high, low);
                }
                if scale >= 0 {
                    let k = s.point(scale).at;
                    (low, high) = (low * k, high * k);
                }
                let k = if time == 0.0 {
                    s.in_box(low, high)
                } else {
                    low.lerp(high, saturate((p.now.created - start) / time))
                };
                let c = s.point(plain);
                let step = Some(s.node().before).filter(|b| *b > 0.0).unwrap_or(s.dt);
                let was = p.now.pos - p.velocity * step;
                p.now.pos = c.out(c.inward(p.now.pos) * k);
                p.now.prev = c.out(c.inward(was) * k * before);
                if step > 0.0 {
                    p.velocity = (p.now.pos - p.now.prev) * (1.0 / step);
                }
                if (0..=2).contains(&part) {
                    p.now.radius *= k.at(part as usize);
                }
            })
        }
        "C_INIT_PositionOffset" => {
            let (a, b) = (d.vector("m_OffsetMin", ZERO), d.vector("m_OffsetMax", ZERO));
            let (local, by_radius) = (d.flag("m_bLocalCoords", false), d.flag("m_bProportional", false));
            let point = point();
            Box::new(move |p, s| {
                let mut by = s.in_box(a.get(p, s), b.get(p, s));
                if by_radius {
                    by = by * p.now.radius;
                }
                p.now.pos += if local { s.point(point).turn.turn(by) } else { by };
            })
        }
        "C_INIT_PositionPlaceOnGround" => {
            let off = d.number("m_flOffset", 0.0);
            Box::new(move |p, s| {
                let z = GROUND + off.get(p, s);
                (p.now.pos.z, p.now.prev.z) = (z, z);
            })
        }
        "C_INIT_NormalAlignToCP" => {
            let point = d.point("m_transformInput", "m_nControlPointNumber");
            let axis = match d.text("m_nControlPointAxis") {
                "PARTICLE_CP_AXIS_Y" => v3(0.0, 1.0, 0.0),
                "PARTICLE_CP_AXIS_Z" => UP,
                "PARTICLE_CP_AXIS_NEGATIVE_X" => v3(-1.0, 0.0, 0.0),
                "PARTICLE_CP_AXIS_NEGATIVE_Y" => v3(0.0, -1.0, 0.0),
                "PARTICLE_CP_AXIS_NEGATIVE_Z" => v3(0.0, 0.0, -1.0),
                _ => FORWARD,
            };
            Box::new(move |p, s| p.now.normal = s.point(point).turn.turn(axis))
        }
        "C_INIT_NormalOffset" => {
            let (a, b) = (d.vec("m_OffsetMin", ZERO), d.vec("m_OffsetMax", ZERO));
            let (local, unit) = (d.flag("m_bLocalCoords", false), d.flag("m_bNormalize", false));
            Box::new(move |p, s| {
                let by = s.in_box(a, b);
                p.now.normal += if local { s.point(plain).turn.turn(by) } else { by };
                if unit {
                    p.now.normal = p.now.normal.unit();
                }
            })
        }
        "C_INIT_RemapParticleCountToScalar" => {
            let range = Range::read(d, ["m_nInputMin", "m_nInputMax"], 10.0);
            let invert = d.flag("m_bInvert", false);
            Box::new(move |p, s| {
                if invert {
                    let total = s.node().alive.max(p.index + 1) as f64;
                    range.give_inverted(p, s, p.index as f64, total);
                } else {
                    range.give(p, s, p.born as f64);
                }
            })
        }
        "C_INIT_DistanceToCPInit" => {
            let range = Range::read(d, ["m_flInputMin", "m_flInputMax"], 128.0);
            let from = d.int("m_nStartCP", 0);
            Box::new(move |p, s| range.give(p, s, s.point(from).at.far(p.now.pos)))
        }
        "C_INIT_CreationNoise" => {
            let (out, low, high) = (out(field::RADIUS), d.num("m_flOutputMin", 0.0), d.num("m_flOutputMax", 1.0));
            let (time, space) = (d.num("m_flNoiseScale", 0.1), d.num("m_flNoiseScaleLoc", 0.001));
            let (abs, invert) = (d.flag("m_bAbsVal", false), d.flag("m_bAbsValInv", false));
            let offset = d.num("m_flOffset", 0.0);
            Box::new(move |p, _| {
                let n = perlin(p.now.pos * space + FORWARD * ((p.now.created + offset) * time));
                let n = match (abs, invert) {
                    (_, true) => 1.0 - n.abs(),
                    (true, _) => n.abs(),
                    _ => (n + 1.0) / 2.0,
                };
                let v = lerp(low, high, saturate(n));
                p.now.set(out, if field::is_angle(out) { v.to_radians() } else { v });
            })
        }
        "C_INIT_AgeNoise" => {
            let (abs, invert) = (d.flag("m_bAbsVal", false), d.flag("m_bAbsValInv", false));
            let (low, high) = (d.num("m_flAgeMin", 0.0), d.num("m_flAgeMax", 1.0));
            let (time, space) = (d.num("m_flNoiseScale", 1.0), d.num("m_flNoiseScaleLoc", 1.0));
            let (offset, from) = (d.num("m_flOffset", 0.0), d.vec("m_vecOffsetLoc", ZERO));
            Box::new(move |p, _| {
                let n = value_noise((p.now.pos + from) * space + ONE * ((p.now.created + offset) * time));
                let k = if abs { 1.0 } else { 0.5 };
                let x = if abs { n.abs() } else { n };
                let x = if invert { 1.0 - x } else { x };
                let span = high - low;
                let age = saturate(low + (1.0 - k) * span + k * span * x) * p.now.life;
                p.age += age;
                p.now.created -= age;
            })
        }
        "C_INIT_VelocityRandom" => {
            let (v0, v1) = (d.number("m_fSpeedMin", 0.0), d.number("m_fSpeedMax", 0.0));
            let low = d.vector("m_LocalCoordinateSystemSpeedMin", ZERO);
            let high = d.vector("m_LocalCoordinateSystemSpeedMax", ZERO);
            let point = point();
            Box::new(move |p, s| {
                let along = s.in_box(low.get(p, s), high.get(p, s));
                let speed = s.between(v0.get(p, s), v1.get(p, s));
                p.velocity += s.in_ball().0 * speed + s.point(point).turn.turn(along);
            })
        }
        "C_INIT_VelocityFromCP" => velocity_from_point(d),
        "C_INIT_VelocityRadialRandom" => {
            let scale = d.vector("m_vecLocalCoordinateSystemSpeedScale", ONE);
            let (v0, v1) = (d.number("m_fSpeedMin", 0.0), d.number("m_fSpeedMax", 0.0));
            let each_step = d.flag("m_bIgnoreDelta", false);
            Box::new(move |p, s| {
                let mut speed = s.between(v0.get(p, s), v1.get(p, s));
                if each_step {
                    speed /= GAME_STEP;
                }
                p.velocity += (p.now.pos - s.point(plain).at).unit() * speed * scale.get(p, s);
            })
        }
        "C_INIT_GlobalScale" => {
            let (k, by) = (d.num("m_flScale", 1.0), d.int("m_nScaleControlPointNumber", -1));
            let [radius, position, velocity] =
                ["m_bScaleRadius", "m_bScalePosition", "m_bScaleVelocity"].map(|n| d.flag(n, true));
            Box::new(move |p, s| {
                let k = if by >= 0 { k * s.worth(by).x } else { k };
                if k == 0.0 && by >= 0 {
                    return;
                }
                if radius {
                    p.now.radius *= k;
                }
                if position {
                    let o = s.point(plain).at;
                    p.now.pos = (p.now.pos - o) * k + o;
                }
                if velocity {
                    p.velocity = p.velocity * k;
                }
            })
        }
        "C_INIT_CreateFromParentParticles" => {
            let (scale, sub_frame) = (d.num("m_flVelocityScale", 0.0), d.flag("m_bSubFrame", true));
            let take = move |p: &mut Particle, q: &Particle, s: &Scope| {
                p.now.pos = if sub_frame {
                    let step = s.node().parent.map_or(s.dt, |i| s.world.nodes[i].before);
                    let step = if step > 0.0 { step } else { s.dt };
                    let t = if step > 0.0 { saturate(p.age / step) } else { 0.0 };
                    q.now.pos.lerp(q.now.prev, t)
                } else {
                    q.now.pos
                };
                p.velocity = q.velocity * scale;
            };
            from_parent(
                d.flag("m_bRandomDistribution", false),
                Box::new(take),
                d.num("m_flIncrement", 1.0),
                d.int("m_nRandomSeed", -1),
            )
        }
        "C_INIT_InitFromParentKilled" => {
            let f = d.field("m_nAttributeToCopy", field::POSITION);
            Box::new(move |p, s| {
                let Some(q) = &s.node().source else { return };
                match f {
                    // where it was a step ago is how fast it went
                    field::PREVIOUS => {
                        let before = s.node().parent.map_or(0.0, |i| s.world.nodes[i].before);
                        p.velocity = (q.now.pos - q.now.prev) * if before > 0.0 { 1.0 / before } else { 0.0 };
                    }
                    f if field::is_vector(f) => p.now.put(f, q.now.vector(f)),
                    f => p.now.set(f, q.now.number(f)),
                }
            })
        }
        "C_INIT_InheritFromParentParticles" => inherit(d),
        "C_INIT_InitSkinnedPositionFromCPSnapshot" => on_snapshot(d),
        "C_INIT_InitFromCPSnapshot" => from_snapshot(d),
        "C_INIT_CreateOnModel" => on_model(d),
        "C_INIT_CreateOnModelAtHeight" => at_height(d),
        "C_INIT_SetHitboxToModel" => set_hitbox_to_model(d),
        "C_INIT_SetHitboxToClosest" => set_hitbox_to_closest(d),
        "C_INIT_InitialVelocityFromHitbox" => velocity_from_hitbox(d),
        "C_INIT_CreateOnGrid" => on_grid(d),
        "C_INIT_LifespanFromVelocity" => {
            let max_trace = d.num("m_flMaxTraceLength", 1024.0).max(0.0);
            Box::new(move |p, _| {
                if p.velocity.z < -1e-4 && p.now.pos.z > GROUND {
                    let t = (p.now.pos.z - GROUND) / -p.velocity.z;
                    if p.velocity.length() * t <= max_trace {
                        p.now.life = p.now.life.min(t);
                    }
                }
            })
        }
        "C_INIT_MoveBetweenPoints" => {
            let (s0, s1) = (d.number("m_flSpeedMin", 1.0), d.number("m_flSpeedMax", 1.0));
            let (spread, start_off) = (d.number("m_flEndSpread", 0.0), d.number("m_flStartOffset", 0.0));
            let (end_off, end_cp) = (d.number("m_flEndOffset", 0.0), d.int("m_nEndControlPointNumber", 1));
            Box::new(move |p, s| {
                let target = s.point(end_cp).at + s.in_ball().0 * spread.get(p, s);
                let way = target - p.now.pos;
                let dist = way.length();
                let speed = s.between(s0.get(p, s), s1.get(p, s));
                if dist > 1e-6 && speed > 1e-6 {
                    let dir = way * (1.0 / dist);
                    let so = start_off.get(p, s);
                    let eo = end_off.get(p, s);
                    p.now.pos += dir * so;
                    p.velocity = dir * speed;
                    p.now.life = (dist - so - eo).max(0.0) / speed;
                }
            })
        }
        "C_INIT_PositionOffsetToCP" => {
            let (start, end) = (d.int("m_nControlPointNumberStart", 0), d.int("m_nControlPointNumberEnd", 1));
            Box::new(move |p, s| p.now.pos += s.point(end).at - s.point(start).at)
        }
        "C_INIT_SetRigidAttachment" => {
            let local = d.flag("m_bLocalSpace", true);
            let (from, to) = (d.field("m_nFieldInput", field::POSITION), d.field("m_nFieldOutput", field::PREVIOUS));
            Box::new(move |p, s| {
                let (c, at) = (s.point(plain), p.now.vector(from));
                let at = if local { c.inward(at) } else { at - c.at };
                match to {
                    field::PREVIOUS => p.rigid = Some(at),
                    _ => p.now.put(to, at),
                }
            })
        }
        // the size of what is at a control point: the hero's own scale
        "C_INIT_RadiusFromCPObject" => Box::new(|p, _| p.now.radius = 1.0),
        "C_INIT_InheritVelocity" => Box::new(|_, _| {}),
        "C_INIT_CreateSequentialPath" | "C_INIT_CreateSequentialPathV2" => sequential_path(d),
        "C_INIT_CreateAlongPath" => {
            let path = Path::read(d);
            let (random, save) = (d.flag("m_bUseRandomCPs", false), d.flag("m_bSaveOffset", false));
            let (t, off) = (d.get("m_fT").map(|_| d.number("m_fT", 0.0)), d.number("m_fMaxDistance", 0.0));
            Box::new(move |p, s| {
                let (mut a, mut b) = (path.start, path.end);
                if random {
                    b = a + 1 + (s.random() * f64::from(b - a)) as i32;
                    a = b - 1;
                }
                let t = t.as_ref().map_or_else(|| s.random(), |t| t.get(p, s));
                let r = off.get(p, s);
                p.now.pos = along(path.between(s, a, b), t) + s.in_box(ONE * -r, ONE * r);
                if save {
                    p.now.on_hitbox = v3(t, f64::from(a), f64::from(b));
                }
            })
        }
        "C_INIT_CreateFromCPs" => {
            let (inc, low, high) = (d.int("m_nIncrement", 1), d.int("m_nMinCP", 0), d.int("m_nMaxCP", 0));
            let count = d.number("m_nDynamicCPCount", -1.0);
            Box::new(move |p, s| {
                let high = if s.node().version < 2 { 63 } else { high };
                let given = count.get(p, s) as i32;
                let range = if inc <= 0 || high < low { 1 } else { (high - low) / inc + 1 };
                let i = (p.born % i64::from(if given > 0 { given } else { range })) as i32;
                let at = low + i * inc.max(1);
                let at = if at > high { low + i % range * inc.max(0) } else { at };
                p.now.pos = s.point(at).at;
                p.velocity = ZERO;
            })
        }
        "C_INIT_CreateInEpitrochoid" => epitrochoid(d, point()),
        "C_INIT_CreateSpiralSphere" => {
            // the field was renamed and took an input
            let n = d.number("m_flDensity", d.num("m_nDensity", 1.0));
            let (by_count, r) = (d.flag("m_bUseParticleCount", false), d.number("m_flInitialRadius", 0.0));
            let (v0, v1) = (d.num("m_flInitialSpeedMin", 0.0), d.num("m_flInitialSpeedMax", 0.0));
            Box::new(move |p, s| {
                // points spread evenly over a ball along a golden spiral
                let n = if by_count { s.node().max as f64 } else { n.get(p, s) }.max(1.0);
                let (i, r) = (p.born as f64 % n, r.get(p, s));
                let z = 1.0 - 2.0 * (i + 0.5) / n;
                let flat = (1.0 - z * z).max(0.0).sqrt();
                let (sin, cos) = (std::f64::consts::PI * (1.0 + 5f64.sqrt()) * i).sin_cos();
                let way = v3(flat * cos, flat * sin, z);
                p.put_at(s.point(plain).at + way * r);
                p.velocity += way * s.between(v0, v1);
            })
        }
        "C_INIT_SequenceLifeTime" => {
            let (rate, sheet) = (d.num("m_flFramerate", 30.0), sheet.clone());
            Box::new(move |p, _| {
                if rate != 0.0 && !sheet.is_empty() {
                    let frames = sheet.get(p.now.sequence as usize).copied().unwrap_or(0.0);
                    p.now.life = if frames > 0.0 { frames / rate } else { 1.0 };
                }
            })
        }
        "C_INIT_RemapScalarToVector" => scalar_to_vector(d),
        "C_INIT_RandomVectorComponent" => {
            let (out, part) = (out(field::POSITION), d.int("m_nComponent", 0).clamp(0, 2) as usize);
            let (a, b) = (d.num("m_flMin", 0.0), d.num("m_flMax", 0.0));
            Box::new(move |p, s| p.now.put(out, p.now.vector(out).with(part, s.between(a, b))))
        }
        "C_INIT_RemapInitialCPDirectionToRotation" | "C_INIT_RemapInitialTransformDirectionToRotation" => {
            let (point, out) = (d.point("m_TransformInput", "m_nCP"), out(field::YAW));
            let off = d.num("m_flOffsetRot", 0.0).to_radians();
            let part = d.int("m_nComponent", 1).clamp(0, 2) as usize;
            Box::new(move |p, s| {
                let (c, version) = (s.point(point), s.node().version);
                let f = c.forward();
                let turn = match version {
                    7.. => off - c.turn.euler().at(part),
                    4..=6 => off + f.y.atan2(f.x),
                    _ => off + f.y.atan2(f.x) + std::f64::consts::PI,
                };
                p.now.set(out, turn);
            })
        }
        "C_INIT_RemapCPOrientationToRotations"
        | "C_INIT_RemapTransformOrientationToRotations"
        | "C_INIT_RemapCPtoVector"
        | "C_INIT_RemapTransformToVector"
        | "C_INIT_Orient2DRelToCP"
        | "C_INIT_SetAttributeToScalarExpression"
        | "C_INIT_SetVectorAttributeToVectorExpression" => {
            let mut map = d.map.clone();
            map.insert("_class".into(), d.class().replace("C_INIT_", "C_OP_").into());
            let mut run = op::read(Def { map: &map, reading: d.reading })?;
            let mut one = Vec::with_capacity(1);
            Box::new(move |p, s| {
                one.push(p.clone());
                run(&mut one, s);
                if let Some(done) = one.pop() {
                    *p = done;
                }
            })
        }
        "C_INIT_VelocityFromNormal" => {
            let (slow, fast) = (d.num("m_fSpeedMin", 0.0), d.num("m_fSpeedMax", 0.0));
            Box::new(move |p, s| p.velocity += p.now.normal * s.between(slow, fast))
        }
        "C_INIT_RemapInitialDirectionToCPToVector" | "C_INIT_RemapInitialDirectionToTransformToVector" => {
            let (point, out) = (d.point("m_TransformInput", "m_nCP"), d.field("m_nFieldOutput", field::POSITION));
            let (scale, unit) = (d.num("m_flScale", 1.0), d.flag("m_bNormalize", false));
            // no axis, no turn
            let axis = d.vec("m_vecOffsetAxis", ZERO);
            let by = if axis.squared() > 0.0 { d.num("m_flOffsetRot", 0.0).to_radians() } else { 0.0 };
            let turn = Quat::about(if axis.squared() > 0.0 { axis.unit() } else { UP }, by);
            Box::new(move |p, s| {
                let v = turn.turn(s.point(point).at - p.now.pos);
                p.now.put(out, if unit { v.unit() } else { v } * scale);
            })
        }
        _ => return None,
    })
}

/// A number remapped from a range into an attribute.
struct Range {
    input: [Number; 2],
    output: [Number; 2],
    out: u8,
    only_within: bool,
    method: Method,
}

impl Range {
    fn read(d: Def, [a, b]: [&str; 2], to: f64) -> Range {
        Range {
            input: [d.number(a, 0.0), d.number(b, to)],
            output: [d.number("m_flOutputMin", 0.0), d.number("m_flOutputMax", 1.0)],
            out: d.field("m_nFieldOutput", field::RADIUS),
            only_within: d.flag("m_bActiveRange", false),
            method: d.method(),
        }
    }
    fn give(&self, p: &mut Particle, s: &Scope, x: f64) {
        let [a, b] = [0, 1].map(|i| self.input[i].get(p, s));
        if self.only_within && !(a..=b).contains(&x) {
            return;
        }
        let v = remap(x, a, b, self.output[0].get(p, s), self.output[1].get(p, s));
        p.now.set(self.out, self.method.number(p, self.out, v, s.dt));
    }
    fn give_inverted(&self, p: &mut Particle, s: &Scope, x: f64, total: f64) {
        let [a, b] = [0, 1].map(|i| self.input[i].get(p, s));
        let (a, b) = (total - 1.0 - b, total - 1.0 - a);
        if self.only_within && !(a.min(b)..=a.max(b)).contains(&x) {
            return;
        }
        let v = remap(x, a, b, self.output[0].get(p, s), self.output[1].get(p, s));
        p.now.set(self.out, self.method.number(p, self.out, v, s.dt));
    }
}

fn string_list(d: Def, key: &str) -> Vec<String> {
    d.get(key)
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

fn pick_name(names: &[String], born: i64, linear: bool, s: &Scope) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let idx = if linear {
        born.rem_euclid(names.len() as i64) as usize
    } else {
        ((s.random() * names.len() as f64) as usize).min(names.len() - 1)
    };
    Some(names[idx].clone())
}

fn random_sequence(d: Def, out: u8) -> Init {
    let (a, b) = (d.num("m_nSequenceMin", 0.0), d.num("m_nSequenceMax", 0.0));
    let shuffle = d.flag("m_bShuffle", false);
    let mut bag: Vec<i64> = Vec::new();
    Box::new(move |p, s| {
        let v = if b > a {
            let (lo, hi) = (a.trunc() as i64, b.trunc() as i64);
            let span = hi.saturating_sub(lo).saturating_add(1);
            if shuffle && (1..=1024).contains(&span) {
                if bag.is_empty() {
                    bag.extend(lo..=hi);
                    for i in (1..bag.len()).rev() {
                        let j = ((s.random() * (i + 1) as f64) as usize).min(i);
                        bag.swap(i, j);
                    }
                }
                bag.pop().unwrap_or(lo) as f64
            } else {
                (a + (s.random() * (b - a + 1.0)).floor()).min(b)
            }
        } else {
            a
        };
        p.now.set(out, v);
    })
}

type Take = Box<dyn Fn(&mut Particle, &Particle, &Scope)>;

/// Picks an index into the parent's live particles.
fn pick_parent(p: &Particle, s: &Scope, len: usize, random: bool, step: f64, seed: i32) -> usize {
    let i = if random {
        let u = if seed >= 0 { hash(p.born, i64::from(seed)) } else { s.random() };
        (u * len as f64) as usize
    } else {
        let pos = p.born as f64 * step;
        if pos.is_finite() { pos.floor().rem_euclid(len as f64) as usize } else { 0 }
    };
    i.min(len - 1)
}

/// Something of one of the parent's particles.
fn from_parent(random: bool, take: Take, step: f64, seed: i32) -> Init {
    Box::new(move |p, s| {
        let Some(parent) = s.node().parent.map(|i| &s.world.nodes[i].particles).filter(|l| !l.is_empty()) else {
            return;
        };
        let i = pick_parent(p, s, parent.len(), random, step, seed);
        if let Some(q) = parent.get(i).cloned() {
            p.parent_born.get_or_insert(q.born);
            take(p, &q, s);
        }
    })
}

fn copy_inherited(p: &mut Particle, q: &Particle, f: u8, scale: f64, k: f64) {
    if field::is_vector(f) {
        let target: V3 = q.now.vector(f) * if f == field::POSITION { 1.0 } else { scale };
        let next = if k < 1.0 { p.now.vector(f).lerp(target, k) } else { target };
        p.now.put(f, next);
    } else {
        let target = q.now.number(f) * scale;
        let next = if k < 1.0 { lerp(p.now.number(f), target, k) } else { target };
        p.now.set(f, next);
    }
}

pub fn inherit(d: Def) -> Init {
    let (f, scale) = (d.field("m_nFieldOutput", field::RADIUS), d.num("m_flScale", 1.0));
    let take = move |p: &mut Particle, q: &Particle, _: &Scope| copy_inherited(p, q, f, scale, 1.0);
    from_parent(
        d.flag("m_bRandomDistribution", false),
        Box::new(take),
        f64::from(d.int("m_nIncrement", 1)),
        d.int("m_nRandomSeed", -1),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MissingParent {
    DoNothing,
    Kill,
    FindNew,
}

/// Per-frame inheritance from parent particles (`C_OP_InheritFromParentParticles[V2]`).
pub fn inherit_op(d: Def) -> op::Op {
    let (f, scale) = (d.field("m_nFieldOutput", field::RADIUS), d.num("m_flScale", 1.0));
    let (random, step, seed) =
        (d.flag("m_bRandomDistribution", false), f64::from(d.int("m_nIncrement", 1)), d.int("m_nRandomSeed", -1));
    let missing = match d.text("m_nMissingParentBehavior") {
        "MISSING_PARENT_KILL" => MissingParent::Kill,
        "MISSING_PARENT_FIND_NEW" => MissingParent::FindNew,
        _ => MissingParent::DoNothing,
    };
    let interp = d.number("m_flInterpolation", 1.0);
    Box::new(move |ps, s| {
        let Some(parent_idx) = s.node().parent else { return false };
        let has_parents = !s.world.nodes[parent_idx].particles.is_empty();
        for p in ps {
            if !has_parents {
                if missing == MissingParent::Kill {
                    p.dead = true;
                }
                continue;
            }
            let parent = &s.world.nodes[parent_idx].particles;
            let found = match p.parent_born {
                Some(id) => match parent.iter().find(|q| q.born == id) {
                    Some(q) => Some(q),
                    None => match missing {
                        MissingParent::Kill => {
                            p.dead = true;
                            None
                        }
                        MissingParent::FindNew => {
                            let q = &parent[pick_parent(p, s, parent.len(), random, step, seed)];
                            p.parent_born = Some(q.born);
                            Some(q)
                        }
                        MissingParent::DoNothing => None,
                    },
                },
                None => {
                    let q = &parent[pick_parent(p, s, parent.len(), random, step, seed)];
                    p.parent_born = Some(q.born);
                    Some(q)
                }
            };
            if let Some(q) = found.cloned() {
                let k = saturate(interp.get(p, s));
                copy_inherited(p, &q, f, scale, k);
            }
        }
        false
    })
}
