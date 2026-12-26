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
pub const SHAPE: f32 = 1.3;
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
        motions: vec![],
        swaps: HashMap::new(),
        // no model at all is a place for an effect to be at
        hero: models.first().map(worn).unwrap_or_default(),
        items: models.iter().skip(1).map(worn).collect(),
        pedestal: None,
        ground: vec![],
        scale: 1.0,
        place: None,
        fit: true,
        creature: false,
        others: vec![],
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
    points(figures).into_iter().fold(None, |all, at| widened(all, at, 0.0))
}

/// Everything drawn, corner by corner, as it stands.
pub fn points(figures: &[Figure]) -> Vec<[f32; 3]> {
    let mut all = vec![];
    for (mesh, skin, _) in figures.iter().flat_map(Figure::shown) {
        for (at, bone) in mesh.vertex_buffers.iter().flat_map(vertices) {
            let Some(m) = skin.get(bone).or(skin.first()) else { continue };
            all.push([0, 4, 8].map(|r| m[r] * at[0] + m[r + 1] * at[1] + m[r + 2] * at[2] + m[r + 3]));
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

/// How much of the page's height a hero takes, by the game's own pictures of them.
const TALL: f32 = 0.72;

/// The camera of a hero's page before one of his creatures, `points` being all of it: it looks the way
/// it did, the creature takes as much of the picture as a hero does and stands as low in it as he does
/// at `feet`. With how wide a picture has to be for that, in heights, and how far below the middle that
/// is, in halves of the height.
pub fn closed_in(from: &Camera, feet: [f32; 3], points: &[[f32; 3]]) -> (Camera, f32, f32) {
    let axes = from.axes();
    let seen = |p: &[f32; 3]| axes.map(|axis| axis.iter().zip(p).map(|(a, b)| a * b).sum::<f32>());
    let all = points.iter().fold(None, |all, p| widened(all, seen(p), 0.0));
    let Some([least, most]) = all else { return (from.clone(), SHAPE, 0.0) };
    let middle: [f32; 3] = std::array::from_fn(|i| (least[i] + most[i]) / 2.0);
    let tall = (from.fov.to_radians() / 2.0).tan() * TALL;
    let near = || points.iter().map(|p| std::array::from_fn::<f32, 3, _>(|i| seen(p)[i] - middle[i]));
    let needs = |[ahead, right, up]: [f32; 3]| (right.abs() / (tall * SHAPE)).max(up.abs() / tall) - ahead;
    let back = near().map(needs).fold(1.0, f32::max);
    let wide = near().map(|[ahead, right, _]| right.abs() / tall / (back + ahead)).fold(0.0, f32::max);
    let half = (from.fov.to_radians() / 2.0).tan();
    let [ahead, _, up] = seen(&std::array::from_fn(|i| feet[i] - from.position[i]));
    // where the page has its hero hang at the edge, what stands there still needs some floor
    let low = (-up / (ahead.max(1.0) * half)).clamp(0.0, 0.85);
    // under the middle of it, at its lowest: one that flies hangs no higher than the others stand
    let [least, most] = points.iter().fold(None, |all, p| widened(all, *p, 0.0)).unwrap_or_default();
    let under = seen(&[(least[0] + most[0]) / 2.0, (least[1] + most[1]) / 2.0, least[2]]);
    let rise = under[2] - middle[2] + low * half * (back + under[0] - middle[0]);
    let at = [middle[0] - back, middle[1], middle[2] + rise];
    let position = std::array::from_fn(|i| axes.iter().zip(at).map(|(axis, n)| axis[i] * n).sum());
    (Camera { position, far: from.far.max(back * 3.0), ..from.clone() }, wide, low)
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
    fn a_wolf_and_a_golem_take_as_much_of_the_page() {
        let page = Camera { position: [300.0, 0.0, 50.0], angles: [0.0, 180.0, 0.0], fov: 30.0, far: 2000.0 };
        for size in [20.0, 200.0] {
            let sides = [-size, size];
            let cube = sides.map(|x| sides.map(|y| sides.map(|z| [x, 10.0 + y, size + z])));
            let (c, wide, low) = closed_in(&page, [0.0; 3], cube.as_flattened().as_flattened());
            assert!((wide - 1.0).abs() < 0.01);
            let near = (c.position[0] - size) * 15f32.to_radians().tan();
            assert!((c.position[1] - 10.0).abs() < 0.01);
            // the hero's feet were 50 under the camera and 300 before it
            assert!((c.position[2] / c.position[0] - 50.0 / 300.0).abs() < 0.001 && low > 0.6);
            assert!((size / near - TALL).abs() < 0.01, "{}", size / near);
        }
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
