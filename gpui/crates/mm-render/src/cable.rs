//! Particles strung on a tube: spit between teeth, tentacles. The game's `cables` shader bends the
//! tube itself. It takes the points of the string where `hero` has its bones, and a record of 32 bytes
//! for each stretch between two of them.

use crate::assembly::{Assembly, BONES, FRAME, INSTANCES};
use crate::flock::Filled;
use crate::material::{ConstantBlock, Frame};
use crate::model::{Field, IndexBuffer, Mesh, MeshDraw, VertexBuffer};
use crate::particle::card::{shown, tint, Tint, DIMMEST, WHITE};
use crate::particle::math::{v3, V3};
use crate::particle::state::{Particle, Scope};
use crate::particle::value::{Def, Number, Strength, Vector};
use crate::scene::{Binding, Resource};
use crate::Result;

/// Corners round the tube, and steps from one particle to the next.
const ROUND: usize = 12;
const STEPS: usize = 6;
/// More particles of one string than this are not drawn.
const MOST: usize = 256;
/// The bytes of a point and of a stretch.
const POINT: usize = 48;
const STRETCH: usize = 32;
/// DXGI's four floats.
const FLOATS: u32 = 2;

/// Whether `m_flTextureRepeatsPerSegment` counts per segment or over the whole cable.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Repetition {
    Particle,
    Path,
}

/// Texture repeat and UV offset settings read from `C_OP_RenderCables`.
struct Repeats {
    circumference: Number,
    segment: Number,
    mode: Repetition,
    offset_u: Number,
    offset_v: Number,
    normal_offset_u: Number,
    normal_offset_v: Number,
}

impl Repeats {
    fn read(d: &Def) -> Repeats {
        let mode = match d.text("m_nTextureRepetitionMode") {
            "TEXTURE_REPETITION_PATH" => Repetition::Path,
            _ => Repetition::Particle,
        };
        Repeats {
            circumference: d.number("m_flTextureRepeatsCircumference", 1.0),
            segment: d.number("m_flTextureRepeatsPerSegment", 1.0),
            mode,
            offset_u: d.number("m_flColorMapOffsetU", 0.0),
            offset_v: d.number("m_flColorMapOffsetV", 0.0),
            normal_offset_u: d.number("m_flNormalMapOffsetU", 0.0),
            normal_offset_v: d.number("m_flNormalMapOffsetV", 0.0),
        }
    }

    /// What the shader moves and repeats its two pictures by: how far round and how far along they
    /// start, then how often they come round the cable and along one stretch of it.
    fn now(&self, s: &Scope, stretches: u32) -> [(String, [f32; 4]); 2] {
        let along = match self.mode {
            Repetition::Particle => 1.0,
            Repetition::Path => 1.0 / f64::from(stretches.max(1)),
        };
        let repeats = [finite(self.circumference.system(s)), finite(self.segment.system(s) * along)];
        let placed = |u: &Number, v: &Number| [finite(u.system(s)), finite(v.system(s)), repeats[0], repeats[1]];
        [
            ("ColorMapParams".into(), placed(&self.offset_u, &self.offset_v)),
            ("NormalMapParams".into(), placed(&self.normal_offset_u, &self.normal_offset_v)),
        ]
    }
}

fn finite(v: f64) -> f32 {
    if v.is_finite() { v as f32 } else { 0.0 }
}

/// A scalar material variable set on the cable (`m_MaterialFloatVars`).
struct MaterialFloatVar {
    name: String,
    input: Number,
}

impl MaterialFloatVar {
    fn read(d: &Def) -> Vec<MaterialFloatVar> {
        d.get("m_MaterialFloatVars")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let map = v.as_object()?;
                let entry = Def { map, reading: d.reading };
                let name = entry.text("m_strVariable");
                if name.is_empty() {
                    return None;
                }
                Some(MaterialFloatVar { name: name.into(), input: entry.number("m_flInput", 0.0) })
            })
            .collect()
    }
}

pub struct Cable {
    material: String,
    strength: Strength,
    radius: Number,
    alpha: Number,
    color: Vector,
    tint: Tint,
    capped: bool,
    repeats: Repeats,
    vars: Vec<MaterialFloatVar>,
    spot: Option<Spot>,
}

struct Spot {
    draw: usize,
    points: usize,
    stretches: usize,
    constants: Vec<(usize, ConstantBlock)>,
    room: usize,
}

/// One point of the string: where, how thick, and what colour.
#[derive(Clone, Copy)]
struct Knot {
    at: V3,
    wide: f64,
    color: [u8; 4],
}

impl Cable {
    /// Why its particles are not drawn here, if they are not.
    pub fn read(d: &Def) -> std::result::Result<Cable, &'static str> {
        let material = d.text("m_hMaterial");
        if material.is_empty() {
            return Err("a cable without a material");
        }
        Ok(Cable {
            material: material.into(),
            strength: Strength::read(*d),
            radius: d.number("m_flRadiusScale", 1.0),
            alpha: d.number("m_flAlphaScale", 1.0),
            color: d.vector("m_vecColorScale", WHITE),
            tint: tint(d.text("m_nColorBlendType")),
            capped: d.flag("m_bDrawCableCaps", false),
            repeats: Repeats::read(d),
            vars: MaterialFloatVar::read(d),
            spot: None,
        })
    }

    /// Gives it a draw in the scene, with nothing in it yet.
    pub(crate) fn assemble(&mut self, a: &mut Assembly, room: usize) -> Result<()> {
        // a stretch less than the particles, two for the caps, and the one that ends the last colour
        let room = room.clamp(2, MOST) + 2;
        let points = a.buffer(vec![0; (room + 2) * POINT]);
        let stretches = a.buffer(vec![0; room * STRETCH]);
        let mut common = a.common.clone();
        common.retain(|b| b.set != FRAME || (b.binding != BONES && b.binding != INSTANCES));
        for (binding, buffer) in [(BONES, points), (INSTANCES, stretches)] {
            common.push(Binding { set: FRAME, binding, resource: Resource::Storage(buffer) });
        }
        let (mesh, part) = tube();
        let numbers: Vec<u32> = (0..room as u32).collect();
        let draw = a.scene.draws.len();
        let constants = a.draw_dynamic(&mesh, &part, &self.material, common, &numbers)?;
        let Some(made) = a.scene.draws.get_mut(draw) else { return Ok(()) };
        made.instances = 0;
        self.spot = Some(Spot { draw, points, stretches, constants, room });
        Ok(())
    }

    /// Hands over the string as it hangs now.
    pub fn fill(&self, ps: &[Particle], s: &Scope, give: &mut dyn FnMut(Filled) -> Result<()>) -> Result<()> {
        let Some(spot) = &self.spot else { return Ok(()) };
        let mut knots = Vec::new();
        if self.strength.now(s) > 0.0 {
            let mut order: Vec<&Particle> = ps.iter().collect();
            order.sort_by_key(|p| p.born);
            knots = order.into_iter().map(|p| self.knot(p, s)).collect();
        }
        let (points, stretches) = strung(knots, self.capped, spot.room);
        // the last record only ends a colour
        let count = (stretches.len() / STRETCH).saturating_sub(1) as u32;
        let mut extra = Vec::new();
        if count > 0 && !spot.constants.is_empty() {
            let mut values: Vec<_> =
                self.vars.iter().map(|v| (v.name.clone(), [finite(v.input.system(s)); 4])).collect();
            values.extend(self.repeats.now(s, count));
            values.extend(Frame::default().values);
            let frame = Frame { values, time: s.node().age as f32, ..Frame::default() };
            for (buffer, block) in &spot.constants {
                extra.push((*buffer, block.bytes(&frame)?));
            }
        }
        let mut buffers = vec![(spot.points, points.as_slice()), (spot.stretches, stretches.as_slice())];
        buffers.extend(extra.iter().map(|(b, bytes)| (*b, bytes.as_slice())));
        give(Filled { draws: spot.draw..spot.draw + 1, count, buffers })
    }

    fn knot(&self, p: &Particle, s: &Scope) -> Knot {
        let color = self.tint.on(p.now.color, self.color.get(p, s));
        let alpha = p.now.alpha * p.now.alpha2 * self.alpha.get(p, s);
        Knot {
            at: p.now.pos,
            wide: p.now.radius * self.radius.get(p, s),
            color: shown(color, alpha).map(|v| (v * 255.0).round() as u8),
        }
    }
}

/// The points and the stretches of a string as the shader reads them. Nothing for one that has no
/// length or cannot be seen. `room` is how many stretches there may be.
fn strung(mut knots: Vec<Knot>, capped: bool, room: usize) -> (Vec<u8>, Vec<u8>) {
    let seen = |k: &Knot| f64::from(k.color[3]) >= DIMMEST * 255.0 && k.wide > 0.0;
    let sound = |k: &Knot| k.at.length().is_finite() && k.wide.is_finite();
    // two in one place have no way between them, and the shader would divide by its length
    knots.dedup_by(|b, a| a.at.far(b.at) < 1e-3);
    knots.truncate(room - 2);
    if knots.len() < 2 || !knots.iter().all(sound) || !knots.iter().any(seen) {
        return (Vec::new(), Vec::new());
    }
    let [(start, second), (end, before)] = [(0, 1), (knots.len() - 1, knots.len() - 2)].map(|(a, b)| (knots[a], knots[b]));
    let out = |from: Knot, to: Knot| (to.at - from.at).unit();
    let (back, on) = (out(second, start), out(before, end));
    // the neighbour past an end: the shader bends the tube by it
    let (mut first, mut last) = (
        Knot { at: start.at * 2.0 - second.at, ..start },
        Knot { at: end.at * 2.0 - before.at, ..end },
    );
    if capped {
        // a cap closes the tube to a point. A neighbour of a thickness below zero marks it, and the
        // shader turns the normals away from where that neighbour is: the middle of the cap.
        let tip = |k: Knot, way: V3| Knot { at: k.at + way * k.wide, wide: 0.0, ..k };
        let middle = |k: Knot, way: V3| Knot { at: k.at - way * (k.wide * 0.05), wide: -k.wide.max(1e-3), ..k };
        (first, last) = (middle(start, back), middle(end, on));
        knots.insert(0, tip(start, back));
        knots.push(tip(end, on));
    }

    let mut stretches = Vec::with_capacity(knots.len() * STRETCH);
    for (i, k) in knots.iter().enumerate() {
        let color = u32::from_le_bytes(k.color);
        // the number of the stretch moves the picture on, and the first point is the neighbour
        let words = [color, 0, 0, i as u32, i as u32 + 1, 0, 0, 0];
        stretches.extend(words.into_iter().flat_map(u32::to_le_bytes));
    }

    // each ring keeps the side of the one before it, so the tube does not twist
    let mut side = if on.z.abs() < 0.9 { v3(0.0, 0.0, 1.0) } else { v3(1.0, 0.0, 0.0) };
    let mut points = Vec::with_capacity((knots.len() + 2) * POINT);
    for i in 0..knots.len() + 2 {
        let k = match i {
            0 => first,
            _ => *knots.get(i - 1).unwrap_or(&last),
        };
        let (a, b) = (knots[i.saturating_sub(2).min(knots.len() - 1)], knots[i.min(knots.len() - 1)]);
        let way = (b.at - a.at).unit();
        let flat = side - way * side.dot(way);
        if flat.length() > 1e-3 {
            side = flat.unit();
        }
        let rows = [k.at.x, k.at.y, k.at.z, k.wide, side.x, side.y, side.z, 0.0, 0.0, 0.0, 0.0, 0.0];
        points.extend(rows.into_iter().flat_map(|v| (v as f32).to_le_bytes()));
    }
    (points, stretches)
}

/// A stretch of tube as the shader bends it: a corner's place on the ring, how far along, how far round.
fn tube() -> (Mesh, MeshDraw) {
    let (mut data, mut indices) = (Vec::new(), Vec::new());
    for step in 0..=STEPS {
        for corner in 0..=ROUND {
            let round = corner as f32 / ROUND as f32;
            let (y, x) = (round * std::f32::consts::TAU).sin_cos();
            data.extend([x, y, step as f32 / STEPS as f32, round].into_iter().flat_map(f32::to_le_bytes));
        }
    }
    let wide = ROUND as u16 + 1;
    for step in 0..STEPS as u16 {
        for corner in 0..ROUND as u16 {
            let at = step * wide + corner;
            indices.extend([at, at + wide, at + 1, at + 1, at + wide, at + wide + 1]);
        }
    }
    let corners = VertexBuffer {
        stride: 16,
        count: data.len() / 16,
        data,
        fields: vec![Field { semantic: "POSITION".into(), index: 0, dxgi: FLOATS, offset: 0 }],
    };
    let draw = MeshDraw {
        material: String::new(),
        vertex_buffers: vec![(0, 0)],
        index_buffer: 0,
        first_index: 0,
        index_count: indices.len() as u32,
        base_vertex: 0,
        tint: [1.0; 3],
        alpha: 1.0,
    };
    let index_buffers = vec![IndexBuffer { width: 2, data: indices.into_iter().flat_map(u16::to_le_bytes).collect() }];
    (Mesh { vertex_buffers: vec![corners], index_buffers, ..Mesh::default() }, draw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knot(x: f64) -> Knot {
        Knot { at: v3(x, 0.0, 0.0), wide: 2.0, color: [255; 4] }
    }

    fn places(points: &[u8]) -> Vec<[f32; 4]> {
        let floats: Vec<f32> = points.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        floats.chunks(12).map(|p| [p[0], p[1], p[2], p[3]]).collect()
    }

    #[test]
    fn a_string_has_a_neighbour_past_each_end_and_a_record_more_than_stretches() {
        let (points, stretches) = strung(vec![knot(0.0), knot(10.0), knot(20.0)], false, 8);
        let at: Vec<f32> = places(&points).iter().map(|p| p[0]).collect();
        assert_eq!(at, [-10.0, 0.0, 10.0, 20.0, 30.0]);
        assert_eq!(stretches.len(), 3 * STRETCH);
        // the first stretch starts at the second point
        assert_eq!(stretches[16], 1);
    }

    #[test]
    fn a_cap_comes_to_a_point_and_is_marked_by_a_thickness_below_zero() {
        let (points, _) = strung(vec![knot(0.0), knot(10.0)], true, 8);
        let p = places(&points);
        assert_eq!(p.len(), 6);
        assert_eq!((p[1], p[4]), ([-2.0, 0.0, 0.0, 0.0], [12.0, 0.0, 0.0, 0.0]));
        assert!(p[0][3] < 0.0 && p[5][3] < 0.0);
    }

    #[test]
    fn nothing_is_drawn_of_a_string_without_length_or_past_its_room() {
        assert!(strung(vec![knot(1.0), knot(1.0)], true, 8).1.is_empty());
        let (points, stretches) = strung((0..40).map(|i| knot(f64::from(i))).collect(), true, 8);
        assert_eq!((points.len(), stretches.len()), (10 * POINT, 8 * STRETCH));
    }

    #[test]
    fn repeat_settings_and_float_vars_default_and_read() {
        use crate::particle::value::Reading;
        use serde_json::json;

        let reading = Reading::default();
        let plain = json!({ "m_hMaterial": "materials/test.vmat" });
        let cable = Cable::read(&Def { map: plain.as_object().unwrap(), reading: &reading }).unwrap();
        assert_eq!(cable.repeats.circumference.plain(), Some(1.0));
        assert_eq!(cable.repeats.segment.plain(), Some(1.0));
        assert_eq!(cable.repeats.mode, Repetition::Particle);
        assert_eq!(cable.repeats.offset_u.plain(), Some(0.0));
        assert_eq!(cable.repeats.offset_v.plain(), Some(0.0));
        assert_eq!(cable.repeats.normal_offset_u.plain(), Some(0.0));
        assert!(cable.vars.is_empty());

        let set = json!({
            "m_hMaterial": "materials/test.vmat",
            "m_flTextureRepeatsCircumference": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": -2.0 },
            "m_flTextureRepeatsPerSegment": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 0.5 },
            "m_nTextureRepetitionMode": "TEXTURE_REPETITION_PATH",
            "m_flColorMapOffsetU": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 0.25 },
            "m_flColorMapOffsetV": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 0.75 },
            "m_flNormalMapOffsetU": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 3.0 },
            "m_MaterialFloatVars": [
                {},
                { "m_strVariable": "$overbright", "m_flInput": { "m_nType": "PF_TYPE_LITERAL", "m_flLiteralValue": 65.0 } }
            ]
        });
        let cable = Cable::read(&Def { map: set.as_object().unwrap(), reading: &reading }).unwrap();
        assert_eq!(cable.repeats.circumference.plain(), Some(-2.0));
        assert_eq!(cable.repeats.segment.plain(), Some(0.5));
        assert_eq!(cable.repeats.mode, Repetition::Path);
        assert_eq!(cable.repeats.offset_u.plain(), Some(0.25));
        assert_eq!(cable.repeats.offset_v.plain(), Some(0.75));
        assert_eq!(cable.repeats.normal_offset_u.plain(), Some(3.0));
        assert_eq!(cable.vars.len(), 1);
        assert_eq!(cable.vars[0].name, "$overbright");
        assert_eq!(cable.vars[0].input.plain(), Some(65.0));
    }
}
