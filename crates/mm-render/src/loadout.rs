//! A hero as its loadout page shows it: on the pedestal, dressed, at a moment of an animation,
//! under the page's camera and light. Everything is read from the game's files.

use mm_core::hero_preview::Plan;
use mm_core::hero_showcase::{hero_stage, portraits, showcase_entry};
use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_loadout::{idle_sequence, loadout_sequence, model_sequences, wearable_clip};
use serde_json::Value;

use crate::animation::{Animations, Clip};
use crate::assembly::{assemble, Figure, Files};
use crate::library::Library;
use crate::model::Model;
use crate::pose::{joined, playing, resting, skin, worn, Playing, Rows, STILL};
use crate::scene::Scene;
use crate::stage::Stage;
use crate::{Error, Result};

/// A model as it is worn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Worn {
    /// `models/....vmdl`.
    pub model: String,
    /// Which of the model's material groups.
    pub look: usize,
    /// The meshes turned off, in lower case; None leaves it to the model.
    pub hidden: Option<Vec<String>>,
    /// What it plays while nothing else is asked for.
    pub clip: Option<String>,
}

/// What stands on the page, by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Dress {
    pub hero: Worn,
    pub items: Vec<Worn>,
    pub pedestal: Option<String>,
    /// How much larger than its model the hero is.
    pub scale: f32,
    pub stage: Stage,
}

/// The hero as the item builder dresses it (`mm_core::hero_preview_staged::staged`).
pub fn dress(plan: &Plan, files: &Files) -> Dress {
    let entry = portraits(files.game, &plan.portrait_keys).and_then(|s| showcase_entry(&s, &plan.portrait_keys));
    let worn = |model: &str, skin: f64, hidden: &[String], clip: Option<String>| Worn {
        model: model.into(),
        look: skin.max(0.0) as usize,
        hidden: Some(hidden.to_vec()),
        clip,
    };
    Dress {
        hero: worn(&plan.body, plan.body_skin, &plan.hidden, plan.clip.clone().or_else(|| Some(plan.idle.clone()))),
        items: plan.parts.iter().map(|p| worn(&p.model, p.skin, &p.hidden, p.clip.clone())).collect(),
        pedestal: pedestal(&plan.stage),
        scale: scale(&plan.stage),
        stage: Stage::read(&entry.unwrap_or_default()),
    }
}

fn pedestal(stage: &Value) -> Option<String> {
    stage["pedestal"].as_str().filter(|p| !p.is_empty()).map(String::from)
}

fn scale(stage: &Value) -> f32 {
    stage["scale"].as_f64().unwrap_or(1.0) as f32
}

/// A hero and the models it wears, when there is no plan to go by.
pub struct Loadout<'a> {
    /// `npc_dota_hero_tidehunter`.
    pub hero: &'a str,
    /// The models it wears, `models/....vmdl`.
    pub items: &'a [String],
    /// How far into the animation.
    pub seconds: f32,
}

impl Loadout<'_> {
    pub fn dress(&self, files: &Files) -> Result<Dress> {
        let keys = [self.hero.to_string()];
        let showcase = portraits(files.game, &keys);
        let script = (files.game)(&format!("scripts/npc/heroes/{}.txt", self.hero));
        let around = hero_stage(showcase.as_deref(), script.as_deref(), &keys);
        let entry = showcase.and_then(|s| showcase_entry(&s, &keys)).unwrap_or_default();
        let sequences = |model: &str| model_sequences((files.game)(&format!("{model}_c")).as_deref());
        let body = hero_model_path(files.game, self.hero).map_err(Error::Scene)?;
        let own = sequences(&body);
        let item =
            |model: &String| Worn { model: model.clone(), clip: wearable_clip(&sequences(model)), ..Worn::default() };
        Ok(Dress {
            hero: Worn {
                clip: loadout_sequence(&own, &[]).or_else(|| idle_sequence(&own)),
                model: body,
                ..Worn::default()
            },
            items: self.items.iter().map(item).collect(),
            pedestal: pedestal(&around),
            scale: scale(&around),
            stage: Stage::read(&entry),
        })
    }

    /// `viewport` is the part of the picture the hero's window takes: x, y, width, height.
    pub fn scene(&self, files: &Files, library: &mut Library, size: (u32, u32), viewport: [f32; 4]) -> Result<Scene> {
        let dressed = Dressed::read(files, &self.dress(files)?)?;
        let figures = dressed.figures(None, self.seconds, 0.0);
        assemble(files, library, &figures, &dressed.stage, size, viewport)
    }
}

struct Body {
    model: Model,
    motions: Animations,
    worn: Worn,
}

impl Body {
    fn read(files: &Files, worn: &Worn) -> Result<Body> {
        let path = &worn.model;
        let file = (files.game)(&format!("{path}_c")).ok_or_else(|| Error::Scene(format!("no {path}")))?;
        let wrong = |e| Error::Scene(format!("{path}: {e}"));
        Ok(Body {
            model: Model::read(&file).map_err(wrong)?,
            motions: Animations::read(&file).map_err(wrong)?,
            worn: worn.clone(),
        })
    }

    /// A clip by its name or by the name of a sequence it belongs to.
    fn clip(&self, name: &str) -> Option<&Clip> {
        self.motions.clip(name).or_else(|| {
            let sequence = self.motions.sequences.iter().find(|s| s.name.eq_ignore_ascii_case(name))?;
            self.motions.clips.get(*sequence.clips.first()?)
        })
    }

    /// The clip asked for if the model has it, else the one it stands in.
    fn playing(&self, clip: Option<&str>, seconds: f32) -> Option<Playing<'_>> {
        let named = |name: Option<&str>| name.and_then(|n| self.clip(n));
        let clip = named(clip).or_else(|| named(self.worn.clip.as_deref()))?;
        Some(Playing { motions: &self.motions, clip, seconds })
    }

    fn figure(&self, stands: &[Rows], root: &Rows) -> Figure<'_> {
        Figure {
            model: &self.model,
            skins: self.model.meshes.iter().map(|m| skin(m, stands, root)).collect(),
            look: self.worn.look,
            hidden: self.worn.hidden.as_deref(),
        }
    }
}

/// The models of a dress, read and ready to be posed.
pub struct Dressed {
    hero: Body,
    items: Vec<Body>,
    pedestal: Option<Body>,
    scale: f32,
    pub stage: Stage,
    /// Items left out, because their models could not be read.
    pub missing: Vec<String>,
}

impl Dressed {
    pub fn read(files: &Files, dress: &Dress) -> Result<Dressed> {
        let pedestal = dress.pedestal.iter().map(|p| Worn { model: p.clone(), ..Worn::default() });
        let (mut items, mut missing) = (vec![], vec![]);
        for item in &dress.items {
            match Body::read(files, item) {
                Ok(body) => items.push(body),
                Err(_) => missing.push(item.model.clone()),
            }
        }
        Ok(Dressed {
            hero: Body::read(files, &dress.hero)?,
            items,
            missing,
            pedestal: pedestal.map(|w| Body::read(files, &w)).next().transpose()?,
            scale: dress.scale,
            stage: dress.stage.clone(),
        })
    }

    /// How long a clip of the hero's lasts, in seconds; None when the model has no such clip.
    pub fn length(&self, clip: &str) -> Option<f32> {
        let clip = self.hero.clip(clip)?;
        Some(clip.frames.saturating_sub(1) as f32 / clip.fps.max(1.0))
    }

    /// Everyone's bones at a moment of one of the hero's clips, None for the one it stands in, with
    /// the whole stage turned by `turn` radians.
    pub fn figures(&self, clip: Option<&str>, seconds: f32, turn: f32) -> Vec<Figure<'_>> {
        let (sin, cos) = turn.sin_cos();
        let turned = [cos, -sin, 0.0, 0.0, sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let root = joined(&turned, &STILL.map(|v| v * self.scale));
        let hero = &self.hero;
        let stands = match hero.playing(clip, seconds) {
            Some(now) => playing(&hero.model.bones, now),
            None => resting(&hero.model.bones),
        };
        let mut out = Vec::new();
        if let Some(p) = &self.pedestal {
            out.push(p.figure(&resting(&p.model.bones), &turned));
        }
        out.push(hero.figure(&stands, &root));
        for item in &self.items {
            let now = item.playing(None, seconds);
            out.push(item.figure(&worn(&item.model.bones, &hero.model.bones, &stands, now), &root));
        }
        out
    }
}
