//! A hero as its loadout page shows it: on the pedestal, dressed, at a moment of the loadout's
//! animation, under the page's camera and light. Everything is read from the game's files.

use mm_core::hero_showcase::{hero_stage, portraits, showcase_entry};
use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_loadout::{idle_sequence, loadout_sequence, model_sequences};

use crate::animation::Animations;
use crate::assembly::{assemble, Figure, Files};
use crate::model::Model;
use crate::pose::{playing, resting, skin, worn, Rows, STILL};
use crate::scene::Scene;
use crate::stage::Stage;
use crate::{Error, Result};

pub struct Loadout<'a> {
    /// `npc_dota_hero_tidehunter`.
    pub hero: &'a str,
    /// The models it wears, `models/....vmdl`.
    pub items: &'a [String],
    /// How far into the animation.
    pub seconds: f32,
}

fn model(files: &Files, path: &str) -> Result<(Vec<u8>, Model)> {
    let file = (files.game)(&format!("{path}_c")).ok_or_else(|| Error::Scene(format!("no {path}")))?;
    let model = Model::read(&file).map_err(|e| Error::Scene(format!("{path}: {e}")))?;
    Ok((file, model))
}

fn figure<'a>(model: &'a Model, stands: &[Rows], root: &Rows) -> Figure<'a> {
    Figure { model, skins: model.meshes.iter().map(|m| skin(m, stands, root)).collect(), look: 0 }
}

impl Loadout<'_> {
    /// `viewport` is the part of the picture the hero's window takes: x, y, width, height.
    pub fn scene(&self, files: &Files, size: (u32, u32), viewport: [f32; 4]) -> Result<Scene> {
        let keys = [self.hero.to_string()];
        let showcase = portraits(files.game, &keys);
        let script = (files.game)(&format!("scripts/npc/heroes/{}.txt", self.hero));
        let around = hero_stage(showcase.as_deref(), script.as_deref(), &keys);
        let entry = showcase.and_then(|s| showcase_entry(&s, &keys)).unwrap_or_default();
        let root = STILL.map(|v| v * around["scale"].as_f64().unwrap_or(1.0) as f32);

        let (file, hero) = model(files, &hero_model_path(files.game, self.hero).map_err(Error::Scene)?)?;
        let motions = Animations::read(&file).map_err(Error::Scene)?;
        let sequences = model_sequences(Some(&file));
        let name = loadout_sequence(&sequences, &[]).or_else(|| idle_sequence(&sequences));
        let stands = match name.and_then(|n| motions.clip(&n)) {
            Some(clip) => playing(&hero.bones, &motions, clip, self.seconds),
            None => resting(&hero.bones),
        };

        let pedestal = around["pedestal"].as_str().map(|p| model(files, p)).transpose()?;
        let items = self.items.iter().map(|p| model(files, p)).collect::<Result<Vec<_>>>()?;
        let mut figures = Vec::new();
        if let Some((_, pedestal)) = &pedestal {
            figures.push(figure(pedestal, &resting(&pedestal.bones), &STILL));
        }
        figures.push(figure(&hero, &stands, &root));
        for (_, item) in &items {
            figures.push(figure(item, &worn(&item.bones, &hero.bones, &stands), &root));
        }
        assemble(files, &figures, &Stage::read(&entry), size, viewport)
    }
}
