//! The points of a compiled particle snapshot (.vsnap_c): what
//! the 3D preview spreads a snapshot's particles from, in the snapshot's own space.

use serde_json::{json, Map, Value};

use crate::js::json_number;
use crate::resource;

fn err<T>(m: &str) -> Result<T, String> {
    Err(format!("snapshot: {m}"))
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| "snapshot: a read past the block".into())
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| "snapshot: a read past the block".into())
}

fn f32_at(b: &[u8], at: i64) -> Result<f64, String> {
    usize::try_from(at)
        .ok()
        .and_then(|a| b.get(a..a + 4))
        .map(|s| f32::from_le_bytes(s.try_into().unwrap()) as f64)
        .ok_or_else(|| "snapshot: a read past the block".into())
}

fn i32_at(b: &[u8], at: i64) -> Result<f64, String> {
    usize::try_from(at)
        .ok()
        .and_then(|a| b.get(a..a + 4))
        .map(|s| i32::from_le_bytes(s.try_into().unwrap()) as f64)
        .ok_or_else(|| "snapshot: a read past the block".into())
}

fn i16_at(b: &[u8], at: i64) -> Result<i16, String> {
    usize::try_from(at)
        .ok()
        .and_then(|a| b.get(a..a + 2))
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "snapshot: a read past the block".into())
}

/// SNAP keeps a size header, then raw bytes or groups of 16 LZ tokens.
fn unpack(block: &[u8]) -> Result<Vec<u8>, String> {
    let header = u32_at(block, 0)?;
    let size = (header & 0x7fff_ffff) as usize;
    if size > 8 * 1024 * 1024 {
        return err("SNAP block too large");
    }
    if header as usize != size {
        if block.len() < 4 + size {
            return err("Truncated SNAP block");
        }
        return Ok(block[4..4 + size].to_vec());
    }
    let mut out = vec![0u8; size];
    let (mut input, mut offset) = (4usize, 0usize);
    while offset < size {
        let mask = u16_at(block, input)?;
        input += 2;
        let mut bit = 0;
        while bit < 16 && offset < size {
            if mask & (1 << bit) == 0 {
                out[offset] = *block.get(input).ok_or("snapshot: a read past the block")?;
                offset += 1;
                input += 1;
                bit += 1;
                continue;
            }
            let token = u16_at(block, input)? as usize;
            input += 2;
            let (distance, length) = ((token >> 4) + 1, (token & 15) + 3);
            if distance > offset || length > size - offset {
                return err("Invalid SNAP back reference");
            }
            for _ in 0..length {
                out[offset] = out[offset - distance];
                offset += 1;
            }
            bit += 1;
        }
    }
    Ok(out)
}

/// How a snapshot's points go into another bind pose: quarter turns to the left, then a shift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    pub turns: u8,
    pub by: [f32; 3],
}

impl Moved {
    pub fn turned(turns: u8, v: [f32; 3]) -> [f32; 3] {
        (0..turns).fold(v, |v, _| [-v[1], v[0], v[2]])
    }
}

/// The snapshot with every point moved, or None where it cannot be read or has no points.
pub fn moved(file: &[u8], to: Moved) -> Option<Vec<u8>> {
    use crate::kv3::Node;
    let kv = crate::kv3::read(resource::data(file, "DATA", 0).ok()?).ok()?;
    let count = kv.number_of(kv.root.get("num_particles")?).filter(|n| (1.0..=32768.0).contains(n))? as usize;
    let mut bytes = unpack(resource::data(file, "SNAP", 0).ok()?).ok()?;
    let mut offset = 0;
    let mut any = false;
    for attribute in kv.root.get("attributes")?.items() {
        let width = match attribute.get("type").and_then(Node::as_str)? {
            "skinning" => 24,
            "float3" | "vector" => 12,
            "float" | "int" | "string" | "bone" => 4,
            _ => return None,
        };
        let name = attribute.get("name").and_then(Node::as_str);
        if width == 12 && matches!(name, Some("position" | "normal")) {
            let by = if name == Some("position") { to.by } else { [0.0; 3] };
            for point in bytes.get_mut(offset..offset + count * 12)?.as_chunks_mut::<12>().0 {
                let values = point.as_chunks_mut::<4>().0;
                let at = Moved::turned(to.turns, [0, 1, 2].map(|k| f32::from_le_bytes(values[k])));
                for k in 0..3 {
                    values[k] = (at[k] + by[k]).to_le_bytes();
                }
            }
            any |= name == Some("position");
        }
        offset += count * width;
    }
    if !any {
        return None;
    }
    let mut block = (0x8000_0000 | bytes.len() as u32).to_le_bytes().to_vec();
    block.extend(bytes);
    resource::replace(file, "SNAP", 0, &block).ok()
}

/// Whether the points of a snapshot plainly stand by the second places of their bones and not the first
/// (bone, one place, the other): the glow of Pugna's Golden Nether Lord's Hat was made on the hero,
/// though the hat's own model lies on its side.
pub fn stands_by_second(file: &[u8], places: &[(String, [f32; 3], [f32; 3])]) -> bool {
    let Some(data) = crate::particle_spec::data_tree(Some(file)) else { return false };
    let Ok(points) = snapshot_points(file, &Value::Object(data)) else { return false };
    let (mut first, mut second) = (0.0, 0.0);
    for p in &points {
        let bone = p["weights"][0][0].as_str().unwrap_or("");
        let Some((_, a, b)) = places.iter().find(|(n, ..)| n.eq_ignore_ascii_case(bone)) else { continue };
        let far = |to: &[f32; 3]| {
            (0..3).map(|k| (p["position"][k].as_f64().unwrap_or(0.0) - f64::from(to[k])).powi(2)).sum::<f64>().sqrt()
        };
        first += far(a);
        second += far(b);
    }
    // a point is off its bone by itself: Grimstroke's horns glow a little nearer to the wrong place
    second * 2.0 < first
}

/// The field number the preview knows an attribute by.
fn field_id(name: &str) -> Option<u32> {
    Some(match name {
        "life_duration" => 1,
        "rotation" => 4,
        "rotation_speed" => 5,
        "creation_time" => 8,
        "sequence_number" => 9,
        "trail_length" => 10,
        "yaw" => 12,
        "sequence_number1" => 13,
        "hitbox" => 14,
        "hitbox_offset_position" => 15,
        "alpha2" => 16,
        "scratch_vec" => 17,
        "scratch_float" => 18,
        "pitch" => 20,
        "glow_rgb" => 22,
        "glow_alpha" => 23,
        _ => return None,
    })
}

fn clamp01(v: f64) -> f64 {
    // Math.min(1, Math.max(0, v)), which never gives -0
    if v > 1.0 {
        1.0
    } else if v > 0.0 {
        v
    } else {
        0.0
    }
}

/// Decode the attributes of a compiled snapshot, without treating its local points as world
/// coordinates. `data` is the snapshot's DATA tree as JSON.
pub fn snapshot_points(file: &[u8], data: &Value) -> Result<Vec<Value>, String> {
    let count = match data.get("num_particles") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => return Ok(vec![]),
    };
    let Some(attributes) = data.get("attributes").and_then(Value::as_array) else { return Ok(vec![]) };
    if count.fract() != 0.0 || !(1.0..=32768.0).contains(&count) {
        return Ok(vec![]);
    }
    let count = count as i64;
    let bytes = unpack(resource::data(file, "SNAP", 0).map_err(|e| e.to_string())?)?;
    let (mut offset, mut position, mut skin, mut color, mut normal, mut alpha, mut radius) =
        (0i64, -1i64, -1i64, -1i64, -1i64, -1i64, -1i64);
    // older ones name one bone for each point instead of four with weights
    let mut hitbox = -1i64;
    let mut fields: Vec<(u32, i64, i64, bool)> = Vec::new();
    for attribute in attributes {
        let ty = attribute.get("type").and_then(Value::as_str).unwrap_or("");
        if !["skinning", "float3", "vector", "float", "int", "string", "bone"].contains(&ty) {
            return Ok(vec![]);
        }
        let width = match ty {
            "skinning" => 24,
            "float3" | "vector" => 12,
            _ => 4,
        };
        let name = attribute.get("name").and_then(Value::as_str);
        match (name, width) {
            (Some("position"), 12) => position = offset,
            (Some("color"), 12) => color = offset,
            (Some("normal"), 12) => normal = offset,
            (Some("alpha"), 4) => alpha = offset,
            (Some("radius"), 4) => radius = offset,
            _ => {}
        }
        if ty == "skinning" {
            skin = offset;
        }
        if ty == "string" && name == Some("hitbox") {
            hitbox = offset;
        }
        if let Some(id) = name.and_then(field_id) {
            fields.push((id, offset, width, ty == "int"));
        }
        offset += count * width;
    }
    if position < 0 || offset > bytes.len() as i64 {
        return Ok(vec![]);
    }
    let names: &[Value] = data.get("string_list").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut out = Vec::new();
    for i in 0..count {
        let (p, joint) = (position + i * 12, skin + i * 24);
        let mut weights = Vec::new();
        for k in 0..4 {
            if skin < 0 {
                break;
            }
            let at = i16_at(&bytes, joint + k * 2)?;
            let weight = f32_at(&bytes, joint + 8 + k * 4)?;
            let name =
                usize::try_from(at).ok().and_then(|a| names.get(a)).and_then(Value::as_str).filter(|n| !n.is_empty());
            if let Some(name) = name {
                if weight.is_finite() && weight > 0.0 {
                    weights.push(json!([name, json_number(weight)]));
                }
            }
        }
        if weights.is_empty() && hitbox >= 0 {
            let at = i32_at(&bytes, hitbox + i * 4)? as i64;
            let name = usize::try_from(at).ok().and_then(|a| names.get(a)).and_then(Value::as_str);
            weights.extend(name.filter(|n| !n.is_empty()).map(|name| json!([name, 1])));
        }
        let mut point = Map::new();
        if color >= 0 {
            let tint = [
                f32_at(&bytes, color + i * 12)?,
                f32_at(&bytes, color + i * 12 + 4)?,
                f32_at(&bytes, color + i * 12 + 8)?,
            ];
            let max = if tint.iter().any(|v| v.is_nan()) {
                f64::NAN
            } else {
                tint.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b))
            };
            let divisor = if max > 1.0 { 255.0 } else { 1.0 };
            if tint.iter().all(|v| v.is_finite()) {
                point.insert(
                    "color".into(),
                    Value::Array(tint.iter().map(|v| json_number(clamp01(v / divisor))).collect()),
                );
            }
        }
        let mut extra = Map::new();
        for &(id, at, width, integer) in &fields {
            let read = |axis: i64| {
                if integer {
                    i32_at(&bytes, at + i * width + axis)
                } else {
                    f32_at(&bytes, at + i * width + axis)
                }
            };
            let values = if width == 12 { vec![read(0)?, read(4)?, read(8)?] } else { vec![read(0)?] };
            if values.iter().all(|v| v.is_finite()) {
                let v = if width == 12 {
                    Value::Array(values.into_iter().map(json_number).collect())
                } else {
                    json_number(values[0])
                };
                extra.insert(id.to_string(), v);
            }
        }
        if !extra.is_empty() {
            point.insert("attributes".into(), Value::Object(extra));
        }
        if normal >= 0 {
            let axis = [
                f32_at(&bytes, normal + i * 12)?,
                f32_at(&bytes, normal + i * 12 + 4)?,
                f32_at(&bytes, normal + i * 12 + 8)?,
            ];
            if axis.iter().all(|v| v.is_finite()) {
                point.insert("normal".into(), Value::Array(axis.into_iter().map(json_number).collect()));
            }
        }
        let a = if alpha < 0 { f64::NAN } else { f32_at(&bytes, alpha + i * 4)? };
        let r = if radius < 0 { f64::NAN } else { f32_at(&bytes, radius + i * 4)? };
        if a.is_finite() {
            point.insert("alpha".into(), json_number(clamp01(a)));
        }
        if r.is_finite() {
            point.insert("radius".into(), json_number(if r > 0.0 { r } else { 0.0 }));
        }
        let pos = [f32_at(&bytes, p)?, f32_at(&bytes, p + 4)?, f32_at(&bytes, p + 8)?];
        if !pos.iter().all(|v| v.is_finite()) {
            continue;
        }
        point.insert("position".into(), Value::Array(pos.into_iter().map(json_number).collect()));
        point.insert("weights".into(), Value::Array(weights));
        out.push(Value::Object(point));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_an_older_snapshot_is_held_by_the_bone_of_its_hitbox() {
        let mut snap = Vec::new();
        [7.0f32, 0.0, 0.0, 9.0, 0.0, 0.0].iter().for_each(|v| snap.extend(v.to_le_bytes()));
        [1i32, -1].iter().for_each(|v| snap.extend(v.to_le_bytes()));
        let mut block = (0x8000_0000 | snap.len() as u32).to_le_bytes().to_vec();
        block.extend(snap);
        let empty = [16u32, 12, 8, 0].map(u32::to_le_bytes).concat();
        let file = crate::models::model_merge::with_blocks(&empty, &[("SNAP".into(), block)]);
        let data = json!({
            "num_particles": 2,
            "string_list": ["root", "blade"],
            "attributes": [{ "name": "position", "type": "float3" }, { "name": "hitbox", "type": "string" }],
        });
        let points = snapshot_points(&file, &data).unwrap();
        assert_eq!(points[0]["weights"], json!([["blade", 1]]));
        assert_eq!(points[1]["weights"], json!([]));
    }
}
