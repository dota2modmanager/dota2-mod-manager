//! The map's standing effects (map_build.rs world_effects: lamp flames, fireflies, the river's foam,
//! the lava) drawn into the map's frame by the game's own particle shaders, as the hero's are.
//!
//! The map's scene is in metres with y up (x north, z east); the particles run in the game's
//! inches with z up. Their camera is the map's camera put into inches, with the map's near plane,
//! so the cards test against the map's depth as they are.

use std::collections::HashMap;

use mm_core::hero_preview_fx::PlannedFx;
use mm_core::particle_spec::{model_attachments_with, particle_def};
use serde_json::Value;

use crate::assembly::{Assembly, Files, FRAME};
use crate::effects::{attachment, eval_attachment, Attachment, Effects};
use crate::model::Model;
use crate::particle::math::{v3, Place, Quat};
use crate::pose::resting;
use crate::library::Library;
use crate::map_light::Lit;
use crate::map::{distance_at, far_at, fov_at, vertical_fov, MapShot, INCH, NEAR};
use crate::particle::state::Body;
use crate::renderer::Renderer;
use crate::scene::{Binding, Resource, Scene};
use crate::stage::{Camera, Stage, VIEW_SIZE};
use crate::Result;

/// What a hidden name of the map starts with to hide an Optimization group's effects
/// (map_optimize.rs map_particle_group): "effects:fires".
pub const GROUP: &str = "effects:";

/// How long an effect that comes into view has already run, in seconds.
const WARM_UP: f64 = 3.0;
/// Past how far from the camera's target an effect rests, beyond the ground the view takes in, in
/// inches: the glow of a flame reaches in from past the edge.
const BEYOND: f32 = 1200.0;

/// The map's effects in its scene, and the buffer of their camera.
pub struct MapFx {
    effects: Effects,
    view: usize,
    /// The buffer of the light the effects' models take: the map's own at the camera.
    light: usize,
    stage: Stage,
    /// The seconds of the last frame.
    last: Option<f32>,
    /// Each effect's Optimization group.
    groups: Vec<String>,
}

/// A point of the map's scene in the game's inches.
fn to_game(s: [f32; 3]) -> [f32; 3] {
    [s[2] / INCH, s[0] / INCH, s[1] / INCH]
}

/// Where each attachment of a model sits on it as it was made, by name: the game puts a
/// building's own effect on its attach_fx, its other points on the attachments they name.
fn marks_of(files: &Files, model: &str) -> HashMap<String, Place> {
    let Some(file) = (files.game)(&format!("{model}_c")) else { return HashMap::new() };
    let Ok(read) = Model::read(&file) else { return HashMap::new() };
    let stands = resting(&read.bones);
    let bones: HashMap<String, usize> = read.bones.iter().enumerate().map(|(i, b)| (b.name.to_lowercase(), i)).collect();
    let mut more = |p: &str| (files.game)(p);
    let points = model_attachments_with(Some(&file), &mut more);
    let place = |a: &Attachment| Some((a.name.clone(), eval_attachment(a, |bone| stands.get(*bones.get(bone)?))?));
    points.iter().map(attachment).filter_map(|a| place(&a)).collect()
}

/// The effects of a look's `world_effects` ({fx, at, turn}) added to the map's scene.
pub(crate) fn add(files: &Files, scene: Scene, list: &Value) -> Result<(Scene, MapFx)> {
    let mut defs: HashMap<String, Option<Value>> = HashMap::new();
    let mut planned = Vec::new();
    let mut places = Vec::new();
    let mut groups = Vec::new();
    let mut models: HashMap<String, HashMap<String, Place>> = HashMap::new();
    for e in list.as_array().into_iter().flatten() {
        let Some(path) = e["fx"].as_str() else { continue };
        let three = |k: &str| -> Option<[f64; 3]> {
            let a = e[k].as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
        };
        let Some(at) = three("at") else { continue };
        let def = defs.entry(path.to_string()).or_insert_with(|| {
            let mut read = |p: &str| (files.game)(p);
            particle_def(&mut read, path, &mut 256, 0, &HashMap::new())
        });
        let Some(def) = def else { continue };
        planned.push(PlannedFx { part: 0, def: def.clone() });
        let [p, y, r] = three("turn").unwrap_or_default().map(f64::to_radians);
        let whole = Place { at: v3(at[0], at[1], at[2]), turn: Quat::angles(p, y, r) };
        let on = |local: &Place| Place { at: whole.at + whole.turn.turn(local.at), turn: whole.turn.then(local.turn) };
        let marks = match e["model"].as_str() {
            Some(m) => models.entry(m.to_string()).or_insert_with(|| marks_of(files, m)).iter().map(|(k, v)| (k.clone(), on(v))).collect(),
            None => HashMap::new(),
        };
        places.push((marks.get("attach_fx").copied().unwrap_or(whole), marks));
        groups.push(e["group"].as_str().unwrap_or_default().to_string());
    }
    let worn: Vec<(usize, &PlannedFx)> = planned.iter().map(|p| (0, p)).collect();
    let mut effects = Effects::read(files, &worn, &[], &|_, _| Body::default(), &[], false, &[]);
    for (i, (at, marks)) in places.into_iter().enumerate() {
        effects.place_at(i, at, marks);
    }
    effects.group_alike(&planned.iter().map(|p| p.def["path"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>());
    let mut library = Library::default();
    let mut a = Assembly::onto(files, &mut library, scene, [0.0, 0.0, 16.0, 16.0]);
    let stage = Stage::read(&HashMap::new());
    let (mut light, mut view) = (0, 0);
    for (binding, bytes) in [stage.light(), vec![0; VIEW_SIZE], [0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()).collect()]
        .into_iter()
        .enumerate()
    {
        let buffer = a.buffer(bytes);
        match binding {
            0 => light = buffer,
            1 => view = buffer,
            _ => {}
        }
        a.common.push(Binding { set: FRAME, binding: binding as u32, resource: Resource::Uniform(buffer) });
    }
    effects.assemble(&mut a);
    Ok((a.scene, MapFx { effects, view, light, stage, last: None, groups }))
}

impl MapFx {
    /// How many effects the map has standing, and how many run now.
    pub fn counts(&self) -> (usize, usize) {
        (self.effects.len(), self.effects.active())
    }

    /// Takes away the effects of the groups `hidden` names (GROUP and the group).
    pub(crate) fn hide(&mut self, hidden: &std::collections::BTreeSet<String>) {
        for (i, group) in self.groups.iter().enumerate() {
            self.effects.set_off(i, hidden.contains(&format!("{GROUP}{group}")));
        }
    }

    /// Why some renderers draw nothing, and how many of each there are.
    pub fn undrawn(&self) -> &std::collections::BTreeMap<String, usize> {
        &self.effects.undrawn
    }

    /// The effects on by the shot's seconds, those near its target, and their camera put where the
    /// map's is.
    pub(crate) fn step(&mut self, renderer: &mut Renderer, shot: &MapShot, lit: &Lit) -> Result<()> {
        renderer.set_buffer(self.light, &self.stage.light_of_map(lit))?;
        let eye = to_game(shot.eye());
        let target = to_game(shot.target);
        let front: [f32; 3] = std::array::from_fn(|i| target[i] - eye[i]);
        let long = front.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let pitch = (-front[2] / long).asin().to_degrees();
        let yaw = front[1].atan2(front[0]).to_degrees();
        self.stage.camera = Camera {
            position: eye,
            angles: [pitch, yaw, 0.0],
            fov: vertical_fov(fov_at(shot.zoom)),
            far: far_at(shot.zoom) * 1.5,
        };
        let (w, h) = (shot.width.max(1) as f32, shot.height.max(1) as f32);
        let view = self.stage.view_near([w, h], [0.0, 0.0, w, h], [1, 1], shot.seconds, NEAR / INCH);
        renderer.set_buffer(self.view, &view)?;

        let dt = self.last.map_or(0.0, |l| (shot.seconds - l).clamp(0.0, 0.1));
        self.last = Some(shot.seconds);
        let reach = distance_at(shot.zoom) * 1.2 + BEYOND;
        let (tx, ty) = (f64::from(target[0]), f64::from(target[1]));
        let near = |at: [f64; 3]| (at[0] - tx).hypot(at[1] - ty) < f64::from(reach);
        self.effects.set_camera(eye);
        self.effects.update_placed(f64::from(dt), near, WARM_UP);
        self.effects.show(renderer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_target_lands_on_the_game_point_it_was_moved_to() {
        // ours.sh puts a game point (x east, y north) under the camera as --at north,east
        let (x, y) = (2143.0f32, -8351.0f32);
        let shot = MapShot::start(960, 540).moved(y * INCH, x * INCH);
        let at = to_game(shot.target);
        assert!((at[0] - x).abs() < 1.0 && (at[1] - y).abs() < 1.0, "{at:?}");
        // and the eye stands south of it, above
        let eye = to_game(shot.eye());
        assert!(eye[1] < at[1] && eye[2] > at[2], "{eye:?}");
    }
}
