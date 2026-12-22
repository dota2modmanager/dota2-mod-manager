//! Operators that change a particle's attributes as it lives. Where the file leaves a parameter out,
//! the game's default stands.

use std::collections::HashSet;
use std::f64::consts::PI;

use super::born::ZERO;
use super::init;
use super::math::{bias, ease, hash, lerp, part, perlin, perlin3, remap, saturate, v3, Quat, ONE, UP, V3};
use super::state::{field, Particle, Scope};
use super::value::{degrees, Def, Number};

/// What runs over a system's particles each step. A constraint says whether it moved any.
pub type Op = Box<dyn FnMut(&mut Vec<Particle>, &mut Scope) -> bool>;

/// An operator that looks at one particle at a time.
pub fn each(mut f: impl FnMut(&mut Particle, &Scope) + 'static) -> Op {
    Box::new(move |ps, s| {
        ps.iter_mut().for_each(|p| f(p, s));
        false
    })
}

/// A number of a file in the units the field is kept in.
pub fn kept(f: u8, value: f64) -> f64 {
    if field::is_angle(f) {
        value.to_radians()
    } else {
        value
    }
}

fn is_alpha(f: u8) -> bool {
    matches!(f, field::ALPHA | field::ALPHA2)
}
/// A remap's output, no more than whole when it is an alpha.
fn bound(f: u8, value: f64) -> f64 {
    if is_alpha(f) {
        saturate(value)
    } else {
        value
    }
}
fn pair(d: Def, a: &str, b: &str, or: f64) -> (f64, f64) {
    (d.num(a, 0.0), d.num(b, or))
}
fn span(a: f64, b: f64) -> f64 {
    if a == b {
        1.0
    } else {
        b - a
    }
}
/// How far from one point to another a particle is: by distance, or along the line.
fn between(at: V3, a: V3, b: V3, radial: bool) -> f64 {
    if radial {
        return at.far(a) / a.far(b).max(1e-6);
    }
    let way = b - a;
    if way.squared() < 1e-5 {
        0.0
    } else {
        way.dot(at - a) / way.squared()
    }
}
/// A particle's own number between two, the same all its life.
fn own(p: &Particle, (a, b): (f64, f64), salt: i64) -> f64 {
    lerp(a, b, hash(p.born, salt))
}

pub fn read(d: Def) -> Option<Op> {
    let out = |or| d.field("m_nFieldOutput", or);
    Some(match d.class() {
        "C_OP_Decay" => {
            if d.flag("m_bRopeDecay", false) {
                Box::new(|ps, _| {
                    let expired: Vec<bool> = ps.iter().map(|p| p.age > p.now.life).collect();
                    let len = expired.len();
                    for i in 0..len {
                        let prev_gone = i == 0 || expired[i - 1];
                        let next_gone = i + 1 == len || expired[i + 1];
                        if expired[i] && prev_gone && next_gone {
                            ps[i].dead = true;
                        }
                    }
                    false
                })
            } else {
                each(|p, _| p.dead |= p.age > p.now.life)
            }
        }
        "C_OP_RadiusDecay" => {
            let min = d.num("m_flMinRadius", 1.0);
            each(move |p, _| p.dead |= p.now.radius < min)
        }
        "C_OP_AlphaDecay" => {
            let min = d.num("m_flMinAlpha", 0.0);
            each(move |p, _| p.dead |= p.now.alpha <= min && p.age > 0.0)
        }
        "C_OP_DecayMaintainCount" => {
            let (count, snap) = (d.num("m_nParticlesToMaintain", 100.0), d.int("m_nSnapshotControlPoint", -1));
            let (scale, newest) = (d.number("m_flScale", 1.0), d.flag("m_bKillNewest", false));
            Box::new(move |ps, s| {
                let base = if snap >= 0 {
                    s.snapshot(snap).map_or(count, |sn| sn.points.len() as f64)
                } else {
                    count
                };
                let target = base * scale.system(s);
                let keep = if target.is_finite() { target.max(0.0).round() as usize } else { 0 };
                let alive = ps.iter().filter(|p| !p.dead).count();
                let mut drop = alive.saturating_sub(keep);
                if drop == 0 {
                    return false;
                }
                if newest {
                    for p in ps.iter_mut().rev().filter(|p| !p.dead) {
                        p.dead = true;
                        drop -= 1;
                        if drop == 0 {
                            break;
                        }
                    }
                } else {
                    for p in ps.iter_mut().filter(|p| !p.dead) {
                        p.dead = true;
                        drop -= 1;
                        if drop == 0 {
                            break;
                        }
                    }
                }
                false
            })
        }
        "C_OP_FadeInSimple" => {
            let (time, out) = (d.num("m_flFadeInTime", 0.25), out(field::ALPHA));
            each(move |p, _| {
                // one that outlives its life has faded in whole
                let x = p.part().min(1.0);
                if time > 0.0 && x <= time {
                    p.now.set(out, x / time * p.first.alpha);
                }
            })
        }
        "C_OP_FadeOutSimple" => {
            let (time, out) = (d.num("m_flFadeOutTime", 0.25), out(field::ALPHA));
            each(move |p, _| {
                let left = 1.0 - p.part();
                if time > 0.0 && left <= time {
                    p.now.set(out, left / time * p.first.alpha);
                }
            })
        }
        "C_OP_FadeIn" => {
            let (times, by_life) =
                (times(d, "m_flFadeInTimeMin", "m_flFadeInTimeMax"), d.flag("m_bProportional", true));
            each(move |p, _| {
                let time = own(p, times, 93);
                let x = if by_life { p.part() } else { p.age };
                if x < time {
                    p.now.alpha = x / time * p.first.alpha;
                }
            })
        }
        "C_OP_FadeOut" => {
            let times = times(d, "m_flFadeOutTimeMin", "m_flFadeOutTimeMax");
            let (by_life, eased) = (d.flag("m_bProportional", true), d.flag("m_bEaseInAndOut", true));
            let lean = d.num("m_flFadeBias", 0.5);
            each(move |p, _| {
                let time = own(p, times, 91);
                let left = if by_life { 1.0 - p.part() } else { p.now.life - p.age };
                if time > 0.0 && left <= time {
                    let k = saturate(left / time);
                    p.now.alpha = p.first.alpha * if eased { ease(k) } else { bias(k, lean) };
                }
            })
        }
        "C_OP_FadeAndKill" => {
            let [a, b] = [("m_flStartFadeInTime", 0.0), ("m_flEndFadeInTime", 0.5)].map(|(k, or)| d.num(k, or));
            let [c, e] = [("m_flStartFadeOutTime", 0.5), ("m_flEndFadeOutTime", 1.0)].map(|(k, or)| d.num(k, or));
            let (from, to) = (d.num("m_flStartAlpha", 1.0), d.num("m_flEndAlpha", 0.0));
            each(move |p, _| {
                let t = p.part();
                if t >= 1.0 {
                    p.dead = true;
                } else if t < b && b > a {
                    p.now.alpha = p.first.alpha * remap(t, a, b, from, 1.0);
                } else if t > c && e > c {
                    p.now.alpha = p.first.alpha * remap(t, c, e, 1.0, to);
                }
            })
        }
        "C_OP_InterpolateRadius" => {
            let (from, to) = pair(d, "m_flStartTime", "m_flEndTime", 1.0);
            let (a, b) = (d.number("m_flStartScale", 1.0), d.number("m_flEndScale", 1.0));
            let (eased, lean) = (d.flag("m_bEaseInAndOut", false), d.num("m_flBias", 0.5));
            each(move |p, s| {
                let t = p.part();
                if to <= from || p.now.life <= 0.0 || t < from || t > to + s.dt / p.now.life {
                    return;
                }
                let k = saturate(part(t, from, to));
                let k = match (eased, lean) {
                    (true, _) => ease(k),
                    (_, 0.5 | 0.0) => k,
                    _ => bias(k, lean),
                };
                let (a, b) = (a.get(p, s), b.get(p, s));
                p.now.radius = p.first.radius * lerp(a, b, saturate(k));
            })
        }
        "C_OP_ColorInterpolate" => {
            let (to, out, eased) = (d.color("m_ColorFade"), out(field::COLOR), d.flag("m_bEaseInOut", true));
            let (from, till) = pair(d, "m_flFadeStartTime", "m_flFadeEndTime", 1.0);
            each(move |p, s| {
                let t = p.part();
                if t < from || t > till {
                    return;
                }
                let k = saturate(part(t, from, till));
                let k = if eased { ease(k) } else { k };
                p.now.put(out, p.first.color.lerp(to, k * s.strength));
            })
        }
        "C_OP_ColorInterpolateRandom" => {
            let (a, b) = (d.color("m_ColorFadeMin"), d.color("m_ColorFadeMax"));
            let (from, till) = pair(d, "m_flFadeStartTime", "m_flFadeEndTime", 1.0);
            let (out, eased) = (out(field::COLOR), d.flag("m_bEaseInOut", true));
            each(move |p, _| {
                if from == till {
                    return;
                }
                // eased, each channel is drawn apart
                let draw = |salt| hash(p.born, if eased { salt } else { 103 });
                let to = a.mix(b, v3(draw(103), draw(107), draw(109)));
                let k = saturate(part(p.part(), from, till));
                p.now.put(out, p.first.vector(out).lerp(to, if eased { ease(k) } else { k }));
            })
        }
        "C_OP_VectorNoise" => {
            let (low, high) = (d.vec("m_vecOutputMin", ZERO), d.vec("m_vecOutputMax", ONE));
            let (scale, time) = (d.num("m_fl4NoiseScale", 0.1), d.num("m_flNoiseAnimationTimeScale", 0.0));
            let (out, adds) = (out(field::COLOR), d.flag("m_bAdditive", false));
            each(move |p, s| {
                let n = perlin3(p.now.pos * scale + v3(time * s.node().age, 0.0, 0.0));
                let v = low.mix(high, (n + ONE) * 0.5);
                if adds {
                    push(p, out, v * (s.dt * s.strength));
                } else {
                    p.now.put(out, v);
                }
            })
        }
        "C_OP_Noise" => {
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (scale, time) = (d.num("m_fl4NoiseScale", 0.1), d.num("m_flNoiseAnimationTimeScale", 0.0));
            let (out, adds) = (out(field::RADIUS), d.flag("m_bAdditive", false));
            each(move |p, s| {
                let n = perlin(p.now.pos * scale + v3(time * s.node().age, 0.0, 0.0));
                let v = kept(out, lerp(low, high, saturate((n + 1.0) / 2.0)));
                let now = p.now.number(out);
                p.now.set(out, if adds { now + v * s.dt * s.strength } else { lerp(now, v, s.strength) });
            })
        }
        "C_OP_RampScalarLinear" | "C_OP_RampScalarSpline" => {
            let spline = d.class().ends_with("Spline");
            let (rate, f) = (pair(d, "m_RateMin", "m_RateMax", 0.0), d.field("m_nField", field::RADIUS));
            let ((from, till), clock) = (window(d), clock(d));
            let eases_out = d.flag("m_bEaseOut", false);
            each(move |p, s| {
                let t = p.part();
                let k = match (spline, eases_out) {
                    (false, _) if clock(p) < own(p, from, 11) || clock(p) >= own(p, till, 12) => return,
                    (false, _) => 1.0,
                    (true, true) => 2.0 * (1.0 - t),
                    (true, false) => 2.0 * t,
                };
                let v = p.now.number(f) + own(p, rate, 13) * s.dt * s.strength * k;
                p.now.set(f, bound(f, if f == field::RADIUS { v.max(0.0) } else { v }));
            })
        }
        "C_OP_RampScalarLinearSimple" => {
            let (rate, f) = (d.num("m_Rate", 0.0), d.field("m_nField", field::RADIUS));
            let (from, till) = pair(d, "m_flStartTime", "m_flEndTime", 1.0);
            each(move |p, s| {
                if p.part() > from && p.part() < till {
                    p.now.set(f, p.now.number(f) + rate * s.dt * s.strength);
                }
            })
        }
        "C_OP_RampScalarSplineSimple" => {
            let (rate, f) = (d.num("m_Rate", 0.0), d.field("m_nField", field::RADIUS));
            let (from, till) = pair(d, "m_flStartTime", "m_flEndTime", 1.0);
            let eases_out = d.flag("m_bEaseOut", false);
            each(move |p, s| {
                let t = p.part();
                if t < from || t >= till {
                    return;
                }
                let u = if from >= 0.0 && till > from && till < 1e6 { saturate(part(t, from, till)) } else { saturate(t) };
                let k = if eases_out { 2.0 * (1.0 - u) } else { 2.0 * u };
                let v = p.now.number(f) + rate * s.dt * s.strength * k;
                p.now.set(f, bound(f, if f == field::RADIUS { v.max(0.0) } else { v }));
            })
        }
        "C_OP_SpinUpdate" => each(|p, s| p.now.roll += p.now.roll_speed * s.dt * s.strength),
        "C_OP_Spin" => {
            let [rate, min] = ["m_nSpinRateDegrees", "m_nSpinRateMinDegrees"].map(|k| d.num(k, 0.0).to_radians());
            let stop = d.num("m_fSpinRateStopTime", 0.0);
            each(move |p, s| {
                let rate = if stop > 0.0 { min.max(rate * (1.0 - saturate(p.age / stop))) } else { rate };
                p.now.roll += rate * s.dt * s.strength;
            })
        }
        "C_OP_SpinYaw" => {
            let rate = d.num("m_nSpinRateDegrees", 0.0).to_radians();
            each(move |p, s| p.now.yaw += rate * s.dt * s.strength)
        }
        "C_OP_OscillateVector" | "C_OP_OscillateVectorSimple" => oscillate_vector(d),
        "C_OP_OscillateScalar" => {
            let (rate, pace) = (pair(d, "m_RateMin", "m_RateMax", 0.0), {
                (d.num("m_FrequencyMin", 1.0), d.num("m_FrequencyMax", 1.0))
            });
            let (f, by_life) = (d.field("m_nField", field::ALPHA), d.flag("m_bProportional", true));
            let (times, plus) = (d.num("m_flOscMult", 2.0), d.num("m_flOscAdd", 0.5));
            let ((from, till), clock) = (window(d), clock(d));
            each(move |p, s| {
                let t = p.part();
                if clock(p) < own(p, from, 51) || clock(p) > own(p, till, 52) {
                    return;
                }
                let pace = own(p, pace, 53);
                let at = if by_life { t * pace * times + plus } else { pace * (times * s.node().age + plus) };
                let by = own(p, rate, 54) * s.strength * s.dt * (std::f64::consts::PI * at).sin();
                p.now.set(f, bound(f, p.now.number(f) + by));
            })
        }
        "C_OP_OscillateScalarSimple" => {
            let (rate, pace) = (d.num("m_Rate", 0.0), d.num("m_Frequency", 1.0));
            let f = d.field("m_nField", field::ALPHA);
            let (times, plus) = (d.num("m_flOscMult", 2.0), d.num("m_flOscAdd", 0.5));
            each(move |p, s| {
                let at = pace * (times * s.node().age + plus);
                let by = rate * s.dt * s.strength * (std::f64::consts::PI * at).sin();
                p.now.set(f, bound(f, p.now.number(f) + by));
            })
        }
        "C_OP_SetFloat" => {
            let (value, out) = (d.number("m_InputValue", 0.0), d.field("m_nOutputField", field::RADIUS));
            let (method, k) = (d.method(), d.number("m_Lerp", 1.0));
            each(move |p, s| {
                let v = value.get(p, s);
                let v = method.number(p, out, if method.scales() { v } else { kept(out, v) }, s.dt);
                p.now.set(out, lerp(p.now.number(out), v, k.get(p, s)));
            })
        }
        "C_OP_SetFloatCollection" => {
            let (value, out) = (d.number("m_InputValue", 0.0), d.field("m_nOutputField", field::RADIUS));
            let (method, k) = (d.method(), d.number("m_Lerp", 1.0));
            Box::new(move |ps, s| {
                let raw = value.system(s);
                let base = if method.scales() { raw } else { kept(out, raw) };
                for p in ps {
                    let v = method.number(p, out, base, s.dt);
                    p.now.set(out, lerp(p.now.number(out), v, k.get(p, s)));
                }
                false
            })
        }
        "C_OP_SetVec" => {
            let (value, out) = (d.vector("m_InputValue", ZERO), d.field("m_nOutputField", field::COLOR));
            let (method, k) = (d.method(), d.number("m_Lerp", 1.0));
            each(move |p, s| {
                let v = method.vector(p, out, value.get(p, s), s.dt);
                let k = (k.get(p, s) * s.strength.min(1.0)).min(1.0);
                p.now.put(out, p.now.vector(out).lerp(v, k));
            })
        }
        "C_OP_LerpScalar" => {
            let (to, out) = (d.number("m_flOutput", 1.0), out(field::RADIUS));
            let (from, till) = pair(d, "m_flStartTime", "m_flEndTime", 1.0);
            each(move |p, s| {
                if p.part() >= from {
                    let v = kept(out, to.get(p, s));
                    p.now.set(out, lerp(p.first.number(out), v, saturate(part(p.part(), from, till))));
                }
            })
        }
        "C_OP_LerpVector" => {
            let (to, out, method) = (d.vec("m_vecOutput", ZERO), out(field::POSITION), d.method());
            let (from, till) = pair(d, "m_flStartTime", "m_flEndTime", 1.0);
            each(move |p, s| {
                let v = method.vector(p, out, to, s.dt);
                let start = if method.from_first() { p.first } else { p.now }.vector(out);
                p.now.put(out, start.lerp(v, saturate(part(p.part(), from, till)) * s.strength));
            })
        }
        "C_OP_LerpToOtherAttribute" => {
            let (from, out) = (d.field("m_nFieldInput", field::POSITION), out(field::POSITION));
            let k = d.number("m_flInterpolation", 1.0);
            each(move |p, s| {
                let k = saturate(k.get(p, s) * s.strength);
                match (field::is_vector(from), field::is_vector(out)) {
                    (true, true) => p.now.put(out, p.now.vector(out).lerp(p.now.vector(from), k)),
                    (false, false) => p.now.set(out, lerp(p.now.number(out), p.now.number(from), k)),
                    _ => {}
                }
            })
        }
        "C_OP_ClampScalar" => {
            let (low, high) = (d.number("m_flOutputMin", 0.0), d.number("m_flOutputMax", 1.0));
            let out = out(field::RADIUS);
            each(move |p, s| {
                let v = p.now.number(out).max(low.get(p, s)).min(high.get(p, s));
                p.now.set(out, v);
            })
        }
        "C_OP_ClampVector" => {
            let (low, high) = (d.vector("m_vecOutputMin", ZERO), d.vector("m_vecOutputMax", ONE));
            let out = out(field::POSITION);
            each(move |p, s| {
                let (a, b, cur) = (low.get(p, s), high.get(p, s), p.now.vector(out));
                // not clamp: that panics on a file's NaN
                p.now.put(out, V3::of(|i| cur.at(i).max(a.at(i).min(b.at(i))).min(a.at(i).max(b.at(i)))));
            })
        }
        "C_OP_CycleScalar" => cycle(d),
        "C_OP_NormalizeVector" => {
            let (out, scale) = (out(field::POSITION), d.num("m_flScale", 1.0));
            // a tiny z first: a vector of no length points up
            each(move |p, _| {
                let v = p.now.vector(out) + UP * f64::from(f32::EPSILON);
                p.now.put(out, v.unit() * scale);
            })
        }
        "C_OP_RotateVector" => {
            let (a, b) = (d.vec("m_vecRotAxisMin", UP), d.vec("m_vecRotAxisMax", UP));
            let rates = (d.num("m_flRotRateMin", 180.0), d.num("m_flRotRateMax", 180.0));
            let (out, unit) = (out(field::NORMAL), d.flag("m_bNormalize", false));
            each(move |p, s| {
                let axis = a.lerp(b, hash(p.born, 61)).unit();
                let by = own(p, rates, 62).to_radians() * s.dt * s.strength;
                let v = Quat::about(axis, by).turn(p.now.vector(out));
                p.now.put(out, if unit { v.unit() } else { v });
            })
        }
        "C_OP_RemapVelocityToVector" => {
            let (out, scale) = (out(field::POSITION), d.num("m_flScale", 1.0));
            let unit = d.flag("m_bNormalize", false);
            each(move |p, s| {
                let v = p.now.pos - p.now.prev;
                if matches!(out, field::POSITION | field::PREVIOUS) {
                } else if !unit {
                    p.now.put(out, v * (scale / s.node().before.max(1e-20)));
                } else if v.squared() > 0.0 {
                    p.now.put(out, v.unit() * scale);
                }
            })
        }
        "C_OP_SetFloatAttributeToVectorExpression" => {
            let (a, b) = (d.vector("m_vInput1", ZERO), d.vector("m_vInput2", ZERO));
            let (out, how) = (d.field("m_nOutputField", field::FLOAT), d.text("m_nExpression").to_string());
            each(move |p, s| {
                let (a, b) = (a.get(p, s), b.get(p, s));
                let v = match how.as_str() {
                    "VECTOR_FLOAT_EXPRESSION_DISTANCE" => a.far(b),
                    "VECTOR_FLOAT_EXPRESSION_DOTPRODUCT" => a.dot(b),
                    _ => a.length(),
                };
                p.now.set(out, v);
            })
        }
        "C_OP_SetAttributeToScalarExpression" => scalar_expression(d),
        "C_OP_SetVectorAttributeToVectorExpression" => {
            let (a, b) = (d.vector("m_vInput1", ZERO), d.vector("m_vInput2", ZERO));
            let (out, how) = (d.field("m_nOutputField", field::NORMAL), d.text("m_nExpression").to_string());
            let (method, unit) = (d.method(), d.flag("m_bNormalizedOutput", false));
            let k = d.number("m_flLerp", 0.0);
            each(move |p, s| {
                let v = expression(&how, a.get(p, s), b.get(p, s), || k.get(p, s));
                let v = if unit { v.unit() } else { v };
                let v = method.vector(p, out, v, s.dt);
                p.now.put(out, p.now.vector(out).lerp(v, s.strength.min(1.0)));
            })
        }
        "C_OP_RemapScalar" => {
            let (from, out) = (d.field("m_nFieldInput", field::ALPHA), out(field::RADIUS));
            let (a, b) = pair(d, "m_flInputMin", "m_flInputMax", 1.0);
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (low, high, old) = (bound(out, low), bound(out, high), d.flag("m_bOldCode", false));
            each(move |p, s| {
                let x = p.now.number(from);
                // the current code clamps the input into the range, the old one how far through it is
                let v = if a == b {
                    if x >= b {
                        high
                    } else {
                        low
                    }
                } else if old {
                    remap(x, a, b, low, high)
                } else {
                    low + (high - low) * (x.min(b).max(a) - a) / (b - a)
                };
                p.now.set(out, lerp(p.now.number(out), v, s.strength.min(1.0)));
            })
        }
        "C_OP_RemapParticleCountToScalar" => {
            let (a, b) = (d.number("m_nInputMin", 0.0), d.number("m_nInputMax", 1.0));
            let (low, high) = (d.number("m_flOutputMin", 0.0), d.number("m_flOutputMax", 1.0));
            let (out, method, within) = (out(field::RADIUS), d.method(), d.flag("m_bActiveRange", false));
            Box::new(move |ps, s| {
                let (a, b) = (a.system(s).trunc(), b.system(s).trunc());
                let (low, high) = (bound(out, low.system(s)), bound(out, high.system(s)));
                for (i, p) in ps.iter_mut().enumerate() {
                    let i = i as f64;
                    if !within || (i >= a && i < b) {
                        let v = method.number(p, out, remap(i, a, b, low, high), s.dt);
                        p.now.set(out, lerp(p.now.number(out), v, s.strength));
                    }
                }
                false
            })
        }
        "C_OP_DifferencePreviousParticle" => {
            let (from, out) = (d.field("m_nFieldInput", field::RADIUS), out(field::RADIUS));
            let (a, b) = pair(d, "m_flInputMin", "m_flInputMax", 1.0);
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (method, within) = (d.method(), d.flag("m_bActiveRange", false));
            Box::new(move |ps, s| {
                let mut last = None;
                for p in ps.iter_mut() {
                    if let Some(last) = last {
                        let x = p.now.number(from) - last;
                        if !within || (a..=b).contains(&x) {
                            p.now.set(out, method.number(p, out, remap(x, a, b, low, high), s.dt));
                        }
                    }
                    last = Some(p.now.number(from));
                }
                false
            })
        }
        "C_OP_DistanceToCP" | "C_OP_DistanceToTransform" => distance(d),
        "C_OP_DistanceBetweenTransforms" | "C_OP_DistanceBetweenCPs" => {
            let (a, b) = if d.class() == "C_OP_DistanceBetweenCPs" {
                (d.int("m_nStartCP", 0), d.int("m_nEndCP", 1))
            } else {
                (d.point("m_TransformStart", ""), d.point("m_TransformEnd", ""))
            };
            let input = [d.number("m_flInputMin", 0.0), d.number("m_flInputMax", 128.0)];
            let output = [d.number("m_flOutputMin", 0.0), d.number("m_flOutputMax", 1.0)];
            let (out, method) = (out(field::RADIUS), d.method());
            each(move |p, s| {
                let far = s.point(a).at.far(s.point(b).at);
                let ([i0, i1], [o0, o1]) = (both(&input, p, s), both(&output, p, s));
                let v = lerp(bound(out, o0), bound(out, o1), saturate((far - i0) / span(i0, i1)));
                let v = method.number(p, out, v, s.dt);
                p.now.set(out, lerp(p.now.number(out), v, s.strength));
            })
        }
        "C_OP_PercentageBetweenCPs"
        | "C_OP_PercentageBetweenCPsVector"
        | "C_OP_PercentageBetweenTransforms"
        | "C_OP_PercentageBetweenTransformsVector" => percentage(d),
        "C_OP_RemapCPtoScalar" => {
            let (point, part) = (d.int("m_nCPInput", 0), d.int("m_nField", 0).clamp(0, 2) as usize);
            let (a, b) = pair(d, "m_flInputMin", "m_flInputMax", 1.0);
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (from, till) = (d.num("m_flStartTime", -1.0), d.num("m_flEndTime", -1.0));
            let (out, method) = (out(field::RADIUS), d.method());
            each(move |p, s| {
                if from >= 0.0 && till > from && !(from..=till).contains(&p.part()) {
                    return;
                }
                let v = kept(out, remap(s.point(point).at.at(part), a, b, low, high));
                p.now.set(out, method.number(p, out, v, s.dt));
            })
        }
        "C_OP_RemapCPtoVector" | "C_OP_RemapTransformToVector" => {
            let (point, out, method) = (d.point("m_TransformInput", "m_nCPInput"), out(field::POSITION), d.method());
            let (a, b) = (d.vec("m_vInputMin", ZERO), d.vec("m_vInputMax", ZERO));
            let (low, high) = (d.vec("m_vOutputMin", ZERO), d.vec("m_vOutputMax", ZERO));
            let local = d
                .inner("m_LocalSpaceTransform")
                .filter(|t| {
                    let kind = t.text("m_nType");
                    kind != "PT_TYPE_INVALID" && (!kind.is_empty() || t.get("m_nControlPoint").is_some())
                })
                .map(|t| t.int("m_nControlPoint", 0));
            each(move |p, s| {
                let x = s.point(point).at;
                let (lo, hi) = match local {
                    Some(cp) => {
                        let q = s.point(cp).turn;
                        (q.turn(low), q.turn(high))
                    }
                    None => (low, high),
                };
                let v = V3::of(|i| remap(x.at(i), a.at(i), b.at(i), lo.at(i), hi.at(i)));
                let v = method.vector(p, out, v, s.dt);
                p.now.put(out, p.now.vector(out).lerp(v, s.strength.min(1.0)));
            })
        }
        "C_OP_RemapControlPointDirectionToVector" => {
            let (point, out) = (d.int("m_nControlPointNumber", 0), out(field::POSITION));
            let scale = d.num("m_flScale", 1.0);
            each(move |p, s| p.now.put(out, s.point(point).forward() * scale))
        }
        "C_OP_RemapDirectionToCPToVector" => {
            let (point, out) = (d.int("m_nCP", 0), out(field::NORMAL));
            let (scale, unit) = (d.num("m_flScale", 1.0), d.flag("m_bNormalize", false));
            each(move |p, s| {
                let v = s.point(point).at - p.now.pos;
                p.now.put(out, if unit { v.unit() } else { v } * scale);
            })
        }
        "C_OP_RemapCPOrientationToRotations" => {
            let (point, by) = (d.point("m_TransformInput", "m_nCP"), degrees(d.vec("m_vecRotation", ZERO)));
            each(move |p, s| face(p, s.point(point).turn.then(by).euler()))
        }
        "C_OP_RemapTransformOrientationToRotations" => {
            let (point, by) = (d.point("m_TransformInput", ""), d.vec("m_vecRotation", ZERO));
            let (whole, normal) = (d.flag("m_bUseQuat", false), d.flag("m_bWriteNormal", false));
            each(move |p, s| {
                let turn = s.point(point).turn;
                let angles = if whole {
                    degrees(v3(by.y, by.z, by.x)).then(turn).euler()
                } else {
                    Quat::facing(turn.turn(v3(1.0, 0.0, 0.0))).euler().with(2, 0.0) + by.map(f64::to_radians)
                };
                if normal {
                    p.now.normal = Quat::angles(angles.x, angles.y, angles.z).turn(v3(1.0, 0.0, 0.0));
                } else {
                    face(p, angles);
                }
            })
        }
        "C_OP_RemapTransformOrientationToYaw" | "C_OP_RemapCPOrientationToYaw" => {
            let (point, out) = (d.point_or("m_TransformInput", "m_nCP", 1), out(field::YAW));
            let off = d.num("m_flRotOffset", 0.0).to_radians() + std::f64::consts::PI;
            let k = d.num("m_flSpinStrength", 1.0);
            each(move |p, s| {
                let f = s.point(point).forward();
                let now = p.now.number(out);
                p.now.set(out, now + (f.y.atan2(f.x) + off - now) * s.strength * k);
            })
        }
        "C_OP_RemapCPVelocityToVector" => {
            let (point, out) = (d.int("m_nControlPoint", 0), out(field::NORMAL));
            let (scale, unit) = (d.num("m_flScale", 1.0), d.flag("m_bNormalize", false));
            each(move |p, s| {
                let v = s.world.velocities.get(&point).copied().unwrap_or(ZERO);
                if !unit {
                    p.now.put(out, v * scale);
                } else if v.squared() > 0.0 {
                    p.now.put(out, v.unit() * scale);
                }
            })
        }
        "C_OP_CalculateVectorAttribute" => calc_vector(d),
        "C_OP_RemapCrossProductOfTwoVectorsToVector" => {
            let (a, b) = (d.vector("m_InputVec1", ZERO), d.vector("m_InputVec2", ZERO));
            let (out, unit) = (out(field::NORMAL), d.flag("m_bNormalize", true));
            each(move |p, s| {
                let v = a.get(p, s).cross(b.get(p, s));
                p.now.put(out, if unit && v.squared() > 0.0 { v.unit() } else { v });
            })
        }
        "C_OP_PointVectorAtNextParticle" => {
            let (out, interp) = (out(field::NORMAL), d.number("m_flInterpolation", 1.0));
            Box::new(move |ps, s| {
                if ps.len() < 2 {
                    return false;
                }
                let positions: Vec<V3> = ps.iter().map(|p| p.now.pos).collect();
                for (i, p) in ps.iter_mut().enumerate() {
                    let dir = if i + 1 < positions.len() {
                        positions[i + 1] - positions[i]
                    } else {
                        positions[i] - positions[i - 1]
                    };
                    if dir.squared() > 0.0 {
                        let k = saturate(interp.get(p, s) * s.strength);
                        p.now.put(out, p.now.vector(out).lerp(dir.unit(), k));
                    }
                }
                false
            })
        }
        "C_OP_ControlpointLight" => cp_light(d),
        "C_OP_RemapNamedModelSequenceOnceTimed" => {
            let names = |key: &str| -> Vec<String> {
                d.get(key)
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            };
            let (ins, outs) = (names("m_inNames"), names("m_outNames"));
            let (at, prop) = (d.num("m_flRemapTime", 0.0), d.flag("m_bProportional", false));
            each(move |p, _| {
                if p.seq_remapped || (if prop { p.part() } else { p.age }) < at {
                    return;
                }
                if let Some(cur) = p.seq_name.as_deref() {
                    if let Some(k) = ins.iter().position(|n| n.eq_ignore_ascii_case(cur)) {
                        if let Some(next) = outs.get(k) {
                            p.seq_name = Some(next.clone());
                            p.seq_start = p.age;
                        }
                    }
                }
                p.seq_remapped = true;
            })
        }
        "C_OP_RemapScalarOnceTimed" => {
            let (from, out) = (d.field("m_nFieldInput", field::RADIUS), out(field::RADIUS));
            let (a, b) = pair(d, "m_flInputMin", "m_flInputMax", 1.0);
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (at, prop) = (d.num("m_flRemapTime", 0.0), d.flag("m_bProportional", false));
            let mut done: HashSet<i64> = HashSet::new();
            each(move |p, _| {
                if (if prop { p.part() } else { p.age }) < at || !done.insert(p.born) {
                    return;
                }
                let v = bound(out, remap(p.now.number(from), a, b, low, high));
                p.now.set(out, v);
            })
        }
        // the way it goes, as a turn
        "C_OP_OrientTo2dDirection" => {
            let (out, off) = (out(field::ROLL), d.num("m_flRotOffset", 0.0).to_radians());
            let k = d.num("m_flSpinStrength", 1.0);
            each(move |p, _| {
                let v = p.now.pos - p.now.prev;
                if v.x != 0.0 || v.y != 0.0 {
                    let now = p.now.number(out);
                    let by = (v.y.atan2(v.x) + off - now + PI).rem_euclid(2.0 * PI) - PI;
                    p.now.set(out, now + by * k);
                }
            })
        }
        "C_OP_ColorAdjustHSL" => {
            let [hue, satur, light] =
                ["m_flHueAdjust", "m_flSaturationAdjust", "m_flLightnessAdjust"].map(|k| d.number(k, 0.0));
            each(move |p, s| {
                let c = hsl(p.first.color);
                let c = v3(c.x + hue.get(p, s), c.y + satur.get(p, s), c.z + light.get(p, s));
                p.now.color = rgb(c.x, saturate(c.y), saturate(c.z));
            })
        }
        "C_OP_Orient2DRelToCP" => {
            let (point, out) = (d.int("m_nCP", 0), out(field::ROLL));
            let (off, k) = (d.num("m_flRotOffset", 0.0).to_radians(), d.num("m_flSpinStrength", 1.0));
            each(move |p, s| {
                let v = s.point(point).at - p.now.pos;
                p.now.set(out, lerp(p.now.number(out), v.y.atan2(v.x) + off, k));
            })
        }
        "C_OP_InheritFromParentParticles" | "C_OP_InheritFromParentParticlesV2" => init::inherit_op(d),
        "C_OP_DistanceCull" => {
            let (point, far) = (d.int("m_nControlPointNumber", 0), d.num("m_flDistance", 0.0));
            let (off, inside) = (d.vec("m_vecPointOffset", ZERO), d.flag("m_bCullInside", false));
            each(move |p, s| p.dead |= (p.now.pos.far(s.point(point).at + off) > far) != inside)
        }
        "C_OP_PlaneCull" => {
            let (point, way) = (d.int("m_nPlaneControlPoint", 0), d.vector("m_vecPlaneDirection", UP));
            let (off, local) = (d.num("m_flPlaneOffset", 0.0), d.flag("m_bLocalSpace", false));
            each(move |p, s| {
                let (c, n) = (s.point(point), way.system(s));
                let n = if local { c.turn.turn(n) } else { n }.unit();
                p.dead |= n.dot(p.now.pos - (c.at - n * off)) < 0.0;
            })
        }
        "C_OP_ModelCull" => {
            let set = Some(d.text("m_HitboxSetName")).filter(|n| !n.is_empty()).unwrap_or("default").to_lowercase();
            let (bound_box, outside) = (d.flag("m_bBoundBox", false), d.flag("m_bCullOutside", false));
            each(move |p, s| {
                if s.world.body.hitboxes.get(&set).is_some_and(|b| !b.is_empty()) {
                    p.dead |= s.world.body.in_hitboxes(&set, p.now.pos, bound_box) != outside;
                }
            })
        }
        "C_OP_EndCapDecay" => each(|p, s| {
            let over = s.node().ended.map(|at| s.node().age - at);
            p.dead |= over.is_some_and(|t| p.now.life <= t);
        }),
        "C_OP_EndCapTimedDecay" => {
            let time = d.num("m_flDecayTime", 0.0);
            each(move |p, s| p.dead |= s.node().ended.is_some_and(|at| s.node().age - at >= time))
        }
        "C_OP_LerpEndCapScalar" => {
            let (out, to, time) = (out(field::RADIUS), d.num("m_flOutput", 1.0), d.num("m_flLerpTime", 1.0));
            each(move |p, s| {
                let Some(at) = s.node().ended else { return };
                let k = if time > 0.0 { saturate((s.node().age - at) / time) } else { 1.0 };
                let from = *p.capped.get_or_insert(p.now.number(out));
                p.now.set(out, lerp(from, to, k));
            })
        }
        "C_OP_LerpEndCapVector" => {
            let (out, to, time) = (out(field::POSITION), d.vec("m_vecOutput", ZERO), d.num("m_flLerpTime", 1.0));
            let mut start = None;
            Box::new(move |ps, s| {
                if s.node().ended.is_none() {
                    return false;
                }
                let age = s.node().age;
                if start.is_none() {
                    ps.iter_mut().for_each(|p| p.first.put(out, p.now.vector(out)));
                }
                let t = (age - *start.get_or_insert(age)) / time.max(1e-7);
                if t <= 1.0 {
                    ps.iter_mut().for_each(|p| p.now.put(out, p.first.vector(out).lerp(to, t * s.strength)));
                }
                false
            })
        }
        "C_OP_ReinitializeScalarEndCap" => {
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let out = out(field::RADIUS);
            once_ended(move |i, _, p, s| {
                let _ = i;
                let v = bound(out, s.between(low, high));
                p.now.set(out, lerp(p.now.number(out), v, s.strength));
            })
        }
        "C_OP_RemapParticleCountOnScalarEndCap" => {
            let (a, b) = (d.int("m_nInputMin", 0), d.int("m_nInputMax", 1));
            let (low, high) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
            let (out, method, back) = (out(field::RADIUS), d.method(), d.flag("m_bBackwards", false));
            let (low, high) = (bound(out, low), bound(out, high));
            once_ended(move |i, n, p, s| {
                let (i, n) = (i as i32, n as i32);
                let from = if back { n - b - 1 } else { a }.clamp(0, n);
                let to = if back { n - a } else { b }.clamp(0, n);
                if i < from || i >= to {
                    return;
                }
                let k = part(f64::from(i), f64::from(from), f64::from(if back { to - 1 } else { to }));
                let v = if back { lerp(high, low, saturate(k)) } else { lerp(low, high, saturate(k)) };
                let v = method.number(p, out, v, s.dt);
                p.now.set(out, lerp(p.now.number(out), v, s.strength));
            })
        }
        // screen/occlusion visibility and snapshot-only normal locks have no effect on a standing hero preview
        "C_OP_NormalLock"
        | "C_OP_RemapSpeed"
        | "C_OP_DecayOffscreen"
        | "C_OP_RemapVisibilityScalar"
        | "C_OP_RemapCPVisibilityToScalar" => Box::new(|_, _| false),
        _ => return None,
    })
}

fn both(range: &[Number; 2], p: &Particle, s: &Scope) -> [f64; 2] {
    [range[0].get(p, s), range[1].get(p, s)]
}
fn times(d: Def, a: &str, b: &str) -> (f64, f64) {
    (d.num(a, 0.25), d.num(b, 0.25))
}
/// The random start and end of the part of a life an operator works in.
fn window(d: Def) -> ((f64, f64), (f64, f64)) {
    let from = pair(d, "m_flStartTime_min", "m_flStartTime_max", 0.0);
    (from, (d.num("m_flEndTime_min", 1.0), d.num("m_flEndTime_max", 1.0)))
}
/// What that start and end are of: a part of the life, or seconds.
fn clock(d: Def) -> fn(&Particle) -> f64 {
    if d.flag("m_bProportionalOp", true) {
        Particle::part
    } else {
        |p| p.age
    }
}
fn push(p: &mut Particle, f: u8, by: V3) {
    p.now.put(f, p.now.vector(f) + by);
    if f == field::POSITION {
        p.now.prev += by;
    }
}
fn face(p: &mut Particle, angles: V3) {
    (p.now.pitch, p.now.yaw, p.now.roll) = (angles.x, angles.y, angles.z);
}
/// Once for each particle, as the effect stops: its place among them, how many there are.
fn once_ended(f: impl Fn(usize, usize, &mut Particle, &Scope) + 'static) -> Op {
    let mut done = false;
    Box::new(move |ps, s| {
        if !done && s.node().ended.is_some() {
            done = true;
            let n = ps.len();
            ps.iter_mut().enumerate().for_each(|(i, p)| f(i, n, p, s));
        }
        false
    })
}

fn oscillate_vector(d: Def) -> Op {
    let simple = d.class().ends_with("Simple");
    let out = d.field("m_nField", field::POSITION);
    let [r0, r1] = if simple { ["m_Rate"; 2] } else { ["m_RateMin", "m_RateMax"] }.map(|k| d.vec(k, ZERO));
    let [f0, f1] =
        if simple { ["m_Frequency"; 2] } else { ["m_FrequencyMin", "m_FrequencyMax"] }.map(|k| d.vec(k, ONE));
    let (times, plus) = (d.number("m_flOscMult", 2.0), d.number("m_flOscAdd", 0.5));
    let by_life = !simple && d.flag("m_bProportional", true);
    let offsets = d.flag("m_bOffset", false) && out == field::POSITION;
    let ((from, till), clock) = (window(d), clock(d));
    each(move |p, s| {
        if !simple && (clock(p) < own(p, from, 51) || clock(p) > own(p, till, 52)) {
            return;
        }
        let (times, plus) = (times.get(p, s), plus.get(p, s));
        let by = V3::of(|i| {
            let rate = own(p, (r0.at(i), r1.at(i)), 30 + i as i64);
            let pace = own(p, (f0.at(i), f1.at(i)), 40 + i as i64);
            let at = if by_life { p.part() * pace * times + plus } else { pace * (times * s.node().age + plus) };
            rate * s.strength * s.dt * (std::f64::consts::PI * at).sin()
        });
        let v = p.now.vector(out) + by;
        p.now.put(out, if out == field::COLOR { v.map(saturate) } else { v });
        if offsets {
            p.now.prev += by;
        }
    })
}

/// A triangle wave: start, end, start; not repeating, start to end once and held.
fn cycle(d: Def) -> Op {
    let (out, method) = (d.field("m_nDestField", field::ALPHA), d.method());
    let (a, b) = pair(d, "m_flStartValue", "m_flEndValue", 1.0);
    let (time, once) = (d.num("m_flCycleTime", 1.0), d.flag("m_bDoNotRepeatCycle", false));
    let together = d.flag("m_bSynchronizeParticles", false);
    let (point, low, high) = (d.int("m_nCPScale", -1), d.int("m_nCPFieldMin", 0), d.int("m_nCPFieldMax", 0));
    let rate = if once { 0.5 } else { 1.0 } / time.max(1e-7);
    each(move |p, s| {
        let scale = |part: i32| match part {
            _ if point < 0 => 1.0,
            0..=2 => s.point(point).at.at(part as usize),
            i32::MIN..0 => 1.0,
            _ => 0.0,
        };
        let age = if together { s.node().age } else { p.age };
        let at = (if once { age.min(time) } else { age } * rate).rem_euclid(1.0);
        let v = lerp(a * scale(low), b * scale(high), 2.0 * at.min(1.0 - at));
        let v = method.number(p, out, v, s.dt);
        p.now.set(out, lerp(p.now.number(out), v, s.strength));
    })
}

fn distance(d: Def) -> Op {
    let newer = d.class() == "C_OP_DistanceToTransform";
    let point = if newer { d.point("m_TransformStart", "") } else { d.int("m_nStartCP", 0) };
    let input = [d.number("m_flInputMin", 0.0), d.number("m_flInputMax", 128.0)];
    let output = [d.number("m_flOutputMin", 0.0), d.number("m_flOutputMax", 1.0)];
    let (out, method) = (d.field("m_nFieldOutput", field::RADIUS), d.method());
    let within = newer && d.flag("m_bActiveRange", false);
    let adds = newer && d.flag("m_bAdditive", false);
    let scale = d.vector("m_vecComponentScale", ONE);
    each(move |p, s| {
        let ([i0, i1], [o0, o1]) = (both(&input, p, s), both(&output, p, s));
        let far = ((p.now.pos - s.point(point).at) * scale.get(p, s)).length();
        // the newer one compares squares
        let v = if newer {
            if within && !(i0..=i1).contains(&far) {
                return;
            }
            let (a, b) = (i0 * i0, i1 * i1);
            lerp(bound(out, o0), bound(out, o1), saturate((far * far - a) / span(a, b)))
        } else {
            remap(far, i0, i1, o0, o1)
        };
        let now = p.now.number(out);
        let v = lerp(now, method.number(p, out, v, s.dt), if newer { s.strength } else { 1.0 });
        p.now.set(out, if adds { now + v } else { v });
    })
}

fn percentage(d: Def) -> Op {
    let older = d.class().contains("CPs");
    let vectors = d.class().ends_with("Vector");
    let or = if vectors { field::COLOR } else { field::RADIUS };
    let (out, method) = (d.field("m_nFieldOutput", or), d.method());
    let (a, b) = if older {
        (d.int("m_nStartCP", 0), d.int("m_nEndCP", 1))
    } else {
        (d.point("m_TransformStart", ""), d.point("m_TransformEnd", ""))
    };
    let (i0, i1) = pair(d, "m_flInputMin", "m_flInputMax", 1.0);
    let (o0, o1) = pair(d, "m_flOutputMin", "m_flOutputMax", 1.0);
    let (v0, v1) = (d.vec("m_vecOutputMin", ZERO), d.vec("m_vecOutputMax", ONE));
    let (within, radial) = (d.flag("m_bActiveRange", false), d.flag("m_bRadialCheck", true));
    each(move |p, s| {
        let x = between(p.now.pos, s.point(a).at, s.point(b).at, radial);
        if within && !(i0..=i1).contains(&x) {
            return;
        }
        let k = saturate((x - i0) / span(i0, i1));
        if vectors {
            p.now.put(out, method.vector(p, out, v0.lerp(v1, k), s.dt));
        } else {
            p.now.set(out, method.number(p, out, lerp(bound(out, o0), bound(out, o1), k), s.dt));
        }
    })
}

/// What two vectors make; `k` is how far from one to the other, where that is asked.
pub fn expression(how: &str, a: V3, b: V3, k: impl FnOnce() -> f64) -> V3 {
    match how.trim_start_matches("VECTOR_EXPRESSION_") {
        "" | "ADD" => a + b,
        "SUBTRACT" => a - b,
        "MUL" => a * b,
        "DIVIDE" => V3::of(|i| if b.at(i) == 0.0 { 0.0 } else { a.at(i) / b.at(i) }),
        "INPUT_1" => a,
        "MIN" => V3::of(|i| a.at(i).min(b.at(i))),
        "MAX" => V3::of(|i| a.at(i).max(b.at(i))),
        "CROSSPRODUCT" => a.cross(b),
        "LERP" => a.lerp(b, k()),
        _ => ZERO,
    }
}

/// What a scalar expression makes of two numbers, the comparisons aside.
pub fn scalar(how: &str, a: f64, b: f64) -> f64 {
    match how.trim_start_matches("SCALAR_EXPRESSION_") {
        "" | "ADD" => a + b,
        "SUBTRACT" => a - b,
        "MUL" => a * b,
        "DIVIDE" if b != 0.0 => a / b,
        "MOD" if b != 0.0 => a % b,
        "INPUT_1" => a,
        "MIN" => a.min(b),
        "MAX" => a.max(b),
        _ => 0.0,
    }
}

fn scalar_expression(d: Def) -> Op {
    let (a, b) = (d.number("m_flInput1", 1.0), d.number("m_flInput2", 0.0));
    let (out, method) = (d.field("m_nOutputField", field::RADIUS), d.method());
    let how = d.text("m_nExpression").trim_start_matches("SCALAR_EXPRESSION_").to_string();
    each(move |p, s| {
        let (a, b) = (a.get(p, s), b.get(p, s));
        let is = |yes: bool| f64::from(u8::from(yes));
        // the strength scales a result, not the 0 or 1 of a comparison
        let v = match how.as_str() {
            "EQUAL" => is(a == b),
            "GT" => is(a > b),
            "LT" => is(a < b),
            other => s.strength * scalar(other, a, b),
        };
        p.now.set(out, method.number(p, out, v, s.dt));
    })
}

fn calc_vector(d: Def) -> Op {
    let start = d.vec("m_vStartValue", ZERO);
    let (f1, s1) = (d.field("m_nFieldInput1", field::POSITION), d.num("m_flInputScale1", 1.0));
    let (f2, s2) = (d.field("m_nFieldInput2", field::POSITION), d.num("m_flInputScale2", 0.0));
    let (cp, cp_off) = d.inner("m_nControlPointInput1").map_or((0, ZERO), |c| {
        let idx = c
            .get("m_controlPointNameString")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(0) as i32;
        (idx, c.vec("m_vOffsetFromControlPoint", ZERO))
    });
    let cp_scale = d.num("m_flControlPointScale1", -1.0);
    let out = d.field("m_nFieldOutput", field::NORMAL);
    each(move |p, s| {
        let v = start + p.now.vector(f1) * s1 + p.now.vector(f2) * s2 + (s.point(cp).at + cp_off) * cp_scale;
        p.now.put(out, if out == field::NORMAL && v.squared() > 0.0 { v.unit() } else { v });
    })
}

fn cp_light(d: Def) -> Op {
    struct Light {
        cp: i32,
        offset: V3,
        color: V3,
        fifty: f64,
        zero: f64,
    }
    let lights: Vec<Light> = (1..=4)
        .filter_map(|i| {
            let (fifty, zero) = (d.num(&format!("m_LightFiftyDist{i}"), 0.0), d.num(&format!("m_LightZeroDist{i}"), 0.0));
            let has_color = d.get(&format!("m_LightColor{i}")).is_some();
            if !has_color || (fifty <= 0.0 && zero <= 0.0) {
                return None;
            }
            Some(Light {
                cp: d.int(&format!("m_nControlPoint{i}"), 0),
                offset: d.vec(&format!("m_vecCPOffset{i}"), ZERO),
                color: d.color(&format!("m_LightColor{i}")),
                fifty,
                zero,
            })
        })
        .collect();
    let (use_normal, hlambert) = (d.flag("m_bUseNormal", false), d.flag("m_bUseHLambert", true));
    let (clamp_lower, scale) = (d.flag("m_bClampLowerRange", false), d.num("m_flScale", 1.0));
    each(move |p, s| {
        if lights.is_empty() {
            return;
        }
        let mut sum = ZERO;
        for l in &lights {
            let to = s.point(l.cp).at + l.offset - p.now.pos;
            let dist = to.length();
            if l.zero > 0.0 && dist >= l.zero {
                continue;
            }
            let mut att = if l.fifty > 0.0 { 1.0 / (1.0 + (dist / l.fifty).powi(2)) } else { 1.0 };
            if l.zero > 0.0 {
                att *= saturate(1.0 - (dist / l.zero).powi(2));
            }
            if use_normal && dist > 1e-6 {
                let ndotl = p.now.normal.unit().dot(to * (1.0 / dist));
                att *= if hlambert { (ndotl * 0.5 + 0.5).powi(2) } else { ndotl.max(0.0) };
            }
            sum += l.color * (att * scale);
        }
        let lit = (p.first.color * sum).map(saturate);
        let next = if clamp_lower { (p.now.color + lit).map(saturate) } else { p.now.color.lerp(lit, s.strength.min(1.0)) };
        p.now.put(field::COLOR, next);
    })
}

/// Hue in degrees, saturation and lightness.
fn hsl(c: V3) -> V3 {
    let (max, min) = (c.x.max(c.y).max(c.z), c.x.min(c.y).min(c.z));
    let (range, light) = (max - min, (max + min) / 2.0);
    if range <= 0.0 {
        return v3(0.0, 0.0, light);
    }
    let hue = if c.x == max {
        (c.y - c.z) / range
    } else if c.y == max {
        (c.z - c.x) / range + 2.0
    } else {
        (c.x - c.y) / range + 4.0
    };
    v3(hue * 60.0, range / (1.0 - (2.0 * light - 1.0).abs()), light)
}
fn rgb(hue: f64, satur: f64, light: f64) -> V3 {
    let reach = satur * light.min(1.0 - light);
    V3::of(|i| {
        let k = ([0.0, 8.0, 4.0][i] + hue / 30.0).rem_euclid(12.0);
        light - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}
