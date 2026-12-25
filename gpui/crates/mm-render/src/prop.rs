//! What has no page of the game's to stand on: a model of the world (a ward, a tower, a courier) or
//! an effect by itself. It stands in a light of ours, and the camera goes where all of it is in
//! sight.

use std::collections::HashMap;

use mm_core::hero_preview_fx::PlannedFx;
use serde_json::Value;

use crate::assembly::{Figure, Files};
use crate::backdrop::Backdrop;
use crate::loadout::{Dress, Worn};
use crate::model::{Mesh, VertexBuffer};
use crate::stage::{Camera, Stage};

/// The corners of a box, the least of each axis and the most.
pub type Box3 = [[f32; 3]; 2];

/// Up and down, in degrees.
const FOV: f32 = 30.0;
/// The camera looks down on it a little.
const PITCH: f32 = 8.0;
/// How wide a picture the box is fitted into, in heights, and how much air there is around it.
const SHAPE: f32 = 1.3;
const AIR: f32 = 1.12;

/// The loadout's light for a hero with none of its own comes from behind, which leaves a pedestal or
/// a tower nearly black. This one comes over the viewer's left shoulder, the rest of the sky with it.
fn lit() -> Stage {
    Stage {
        light_angles: [38.0, 150.0, 0.0],
        light_scale: 1.4,
        ambient_direction: [80.0, 60.0, 70.0],
        ambient_color: [150.0, 165.0, 180.0],
        // the lamp of a portrait is set for a hero on his pedestal, not for a tower or a tree
        shadows: false,
        ..Stage::read(&HashMap::new())
    }
}

/// `models` stand in one place, each with the clip it plays; the effects are on the first.
pub fn dress(models: &[(String, Option<String>)], effects: &[PlannedFx], files: &Files) -> Dress {
    let worn = |(model, clip): &(String, Option<String>)| Worn {
        model: model.clone(),
        clip: clip.clone(),
        ..Worn::default()
    };
    Dress {
        // an effect is seen best on black, as the game's own tools show it
        backdrop: (!models.is_empty()).then(|| Backdrop::read(&Value::Null, files.game, false)),
        effects: effects.to_vec(),
        gems: vec![],
        turns: Default::default(),
        swaps: HashMap::new(),
        // no model at all is a place for an effect to be at
        hero: models.first().map(worn).unwrap_or_default(),
        items: models.iter().skip(1).map(worn).collect(),
        pedestal: None,
        ground: vec![],
        scale: 1.0,
        place: None,
        fit: true,
        stage: lit(),
    }
}

/// The box with a ball `by` wide in it too.
pub fn widened(all: Option<Box3>, at: [f32; 3], by: f32) -> Option<Box3> {
    if !at.iter().all(|v| v.is_finite()) || !by.is_finite() {
        return all;
    }
    let [least, most] = all.unwrap_or([at, at]);
    Some([std::array::from_fn(|i| least[i].min(at[i] - by)), std::array::from_fn(|i| most[i].max(at[i] + by))])
}

/// The place of a vertex and the number of the bone that pulls at it first.
fn vertices(buffer: &VertexBuffer) -> impl Iterator<Item = ([f32; 3], usize)> + '_ {
    let field = |name: &str| buffer.fields.iter().find(|f| f.semantic == name && f.index == 0);
    // three floats: the DXGI number 6, which every model of the game's has here
    let place = field("POSITION").filter(|f| f.dxgi == 6).map(|f| f.offset as usize);
    let bone = field("BLENDINDICES").map(|f| (f.offset as usize, f.dxgi == 12));
    let rows = buffer.data.chunks_exact(buffer.stride.max(1) as usize);
    rows.filter_map(move |row| {
        let place = row.get(place?..)?.get(..12)?;
        let bone = bone.and_then(|(at, wide)| {
            let low = *row.get(at)?;
            let high = if wide { *row.get(at + 1)? } else { 0 };
            Some(usize::from(u16::from_le_bytes([low, high])))
        });
        let at = std::array::from_fn(|i| f32::from_le_bytes([0, 1, 2, 3].map(|b| place[i * 4 + b])));
        Some((at, bone.unwrap_or(0)))
    })
}

/// How far everything drawn reaches, as it stands.
pub fn bounds(figures: &[Figure]) -> Option<Box3> {
    let mut all = None;
    for (mesh, skin, _) in figures.iter().flat_map(Figure::shown) {
        for (at, bone) in mesh.vertex_buffers.iter().flat_map(vertices) {
            let Some(m) = skin.get(bone).or(skin.first()) else { continue };
            let placed = [0, 4, 8].map(|r| m[r] * at[0] + m[r + 1] * at[1] + m[r + 2] * at[2] + m[r + 3]);
            all = widened(all, placed, 0.0);
        }
    }
    all
}

/// How far the meshes reach as they were made, before any bone moves them.
pub fn made(meshes: &[Mesh]) -> Option<Box3> {
    let near = meshes.iter().filter(|m| m.near());
    near.flat_map(|m| &m.vertex_buffers).flat_map(vertices).fold(None, |all, (at, _)| widened(all, at, 0.0))
}

/// A camera in front of a box, with all of it in sight.
pub fn around([least, most]: Box3) -> Camera {
    let size: [f32; 3] = std::array::from_fn(|i| most[i] - least[i]);
    let middle: [f32; 3] = std::array::from_fn(|i| (most[i] + least[i]) / 2.0);
    // it turns on its place, so its depth may come to be its width
    let wide = size[0].max(size[1]);
    let half = (size[2] / 2.0).max(wide / 2.0 / SHAPE).max(1.0);
    let away = half * AIR / (FOV.to_radians() / 2.0).tan() + wide / 2.0;
    let (sin, cos) = PITCH.to_radians().sin_cos();
    Camera {
        position: [middle[0] + away * cos, middle[1], middle[2] + away * sin],
        angles: [PITCH, 180.0, 0.0],
        fov: FOV,
        far: (away * 6.0).max(2000.0),
    }
}

/// The camera farther back along its own line, and in the middle of the box from side to side, so
/// that all of the box is in sight. It never comes closer.
pub fn withdrawn(from: &Camera, [least, most]: Box3) -> Camera {
    let [front, right, up] = from.axes();
    let corners: Vec<[f32; 3]> = (0..8)
        .map(|n| {
            let at: [f32; 3] = std::array::from_fn(|i| [least, most][n >> i & 1][i] - from.position[i]);
            [front, right, up].map(|axis| axis.iter().zip(at).map(|(a, b)| a * b).sum())
        })
        .collect();
    let side = |pick: fn(f32, f32) -> f32| corners.iter().map(|c| c[1]).reduce(pick).unwrap_or(0.0);
    let middle = (side(f32::min) + side(f32::max)) / 2.0;
    let tall = (from.fov.to_radians() / 2.0).tan() / AIR;
    let needs = |c: &[f32; 3]| ((c[1] - middle).abs() / (tall * SHAPE)).max(c[2].abs() / tall) - c[0];
    let back = corners.iter().map(needs).fold(0.0, f32::max);
    Camera {
        position: std::array::from_fn(|i| from.position[i] + right[i] * middle - front[i] * back),
        far: from.far + back,
        ..from.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Field;

    #[test]
    fn a_camera_sees_the_whole_box_from_the_front() {
        let c = around([[-50.0, -50.0, 0.0], [50.0, 50.0, 400.0]]);
        let away = (c.position[0].powi(2) + (c.position[2] - 200.0).powi(2)).sqrt();
        assert!((away - 50.0) * (FOV / 2.0).to_radians().tan() >= 200.0);
        assert_eq!((c.position[1], c.angles[1]), (0.0, 180.0));
        assert!(c.far > away * 2.0);
    }

    #[test]
    fn a_camera_goes_back_for_those_who_stand_apart() {
        let near = Camera { position: [300.0, 0.0, 50.0], angles: [0.0, 180.0, 0.0], fov: 30.0, far: 2000.0 };
        // what it sees already does not move it
        assert_eq!(withdrawn(&near, [[-5.0, -5.0, 45.0], [5.0, 5.0, 55.0]]), near);
        let far = withdrawn(&near, [[-20.0, -40.0, 0.0], [20.0, 260.0, 100.0]]);
        assert!((far.position[1] - 110.0).abs() < 0.01 && (far.position[2] - 50.0).abs() < 0.01);
        assert!((far.position[0] - 20.0) * 15f32.to_radians().tan() * SHAPE >= 150.0);
    }

    #[test]
    fn a_vertex_gives_its_place_and_its_bone() {
        let field = |semantic: &str, dxgi, offset| Field { semantic: semantic.into(), index: 0, dxgi, offset };
        let mut data: Vec<u8> = [1f32, 2.0, 3.0].into_iter().flat_map(f32::to_le_bytes).collect();
        data.extend([7, 0, 0, 0]);
        let fields = vec![field("POSITION", 6, 0), field("BLENDINDICES", 30, 12)];
        let buffer = VertexBuffer { stride: 16, count: 1, data, fields };
        assert_eq!(vertices(&buffer).collect::<Vec<_>>(), [([1.0, 2.0, 3.0], 7)]);
    }
}
