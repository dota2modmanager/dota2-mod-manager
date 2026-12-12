//! A hero as its loadout page shows it: on the pedestal, dressed, at a moment of an animation,
//! under the page's camera and light. Everything is read from the game's files.

use ash::vk;
use mm_core::hero_preview::Plan;
use mm_core::hero_showcase::{hero_stage, portraits, showcase_entry};
use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_loadout::{idle_sequence, loadout_sequence, model_sequences, wearable_clip};
use serde_json::Value;

use crate::animation::{included, Animations};
use crate::assembly::{assemble, Figure, Files};
use crate::cloth::{Cloth, Swing, STEP};
use crate::library::Library;
use crate::model::{Mesh, Model};
use crate::pose::{joined, playing, resting, skin, worn, Playing, Rows, STILL};
use crate::scene::{Image, Scene};
use crate::stage::Stage;
use crate::texture;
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
        let file = |model: &str| (files.game)(&format!("{model}_c"));
        let sequences = |model: &str| {
            let own = file(model);
            let others = own.as_deref().map(included).unwrap_or_default();
            let others = others.iter().flat_map(|m| model_sequences(file(m).as_deref()));
            model_sequences(own.as_deref()).into_iter().chain(others).collect::<Vec<_>>()
        };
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
        let figures = dressed.figures(&mut Air::default(), None, self.seconds, 0.0);
        assemble(files, library, &figures, &dressed.stage, size, viewport)
    }
}

struct Body {
    model: Model,
    /// Its own clips, then those of the models it names for more.
    motions: Vec<Animations>,
    cloth: Option<Cloth>,
    /// What the shapes of each mesh's face lie in.
    pictures: Vec<Option<Image>>,
    worn: Worn,
}

impl Body {
    fn read(files: &Files, worn: &Worn) -> Result<Body> {
        let path = &worn.model;
        let file = (files.game)(&format!("{path}_c")).ok_or_else(|| Error::Scene(format!("no {path}")))?;
        let wrong = |e| Error::Scene(format!("{path}: {e}"));
        let model = Model::read(&file).map_err(wrong)?;
        let others = included(&file).into_iter();
        let others = others.filter_map(|m| Animations::read(&(files.game)(&format!("{m}_c"))?).ok());
        let picture = |mesh: &Mesh| {
            let face = mesh.face.as_ref().filter(|_| mesh.near())?;
            let picture = texture::read(&(files.game)(&format!("{}_c", face.picture))?, false).ok()?;
            (picture.format == vk::Format::R8G8B8A8_UNORM).then_some(picture)
        };
        Ok(Body {
            pictures: model.meshes.iter().map(picture).collect(),
            cloth: Cloth::read(&file, &model.bones).map_err(wrong)?,
            model,
            motions: std::iter::once(Animations::read(&file).map_err(wrong)?).chain(others).collect(),
            worn: worn.clone(),
        })
    }

    /// A clip by its name or by the name of a sequence it belongs to.
    fn clip(&self, name: &str, seconds: f32) -> Option<Playing<'_>> {
        self.motions.iter().find_map(|motions| {
            let clip = motions.clip(name).or_else(|| {
                let sequence = motions.sequences.iter().find(|s| s.name.eq_ignore_ascii_case(name))?;
                motions.clips.get(*sequence.clips.first()?)
            })?;
            Some(Playing { motions, clip, seconds })
        })
    }

    /// The clip asked for if the model has it, else the one it stands in.
    fn playing(&self, clip: Option<&str>, seconds: f32) -> Option<Playing<'_>> {
        let named = |name: Option<&str>| name.and_then(|n| self.clip(n, seconds));
        named(clip).or_else(|| named(self.worn.clip.as_deref()))
    }

    /// `plays` is what moves its face, the first that names a controller for that one.
    fn figure(&self, stands: &[Rows], root: &Rows, plays: &[Option<Playing>]) -> Figure<'_> {
        let faces = self.pictures.iter().any(Option::is_some);
        let values: Vec<_> =
            plays.iter().flatten().filter(|_| faces).map(|p| (&p.motions.shapes, p.shapes())).collect();
        let value = |name: &String| {
            let found =
                |(names, values): &(&Vec<String>, Vec<f32>)| Some(values[names.iter().position(|n| n == name)?]);
            values.iter().find_map(found).unwrap_or(0.0)
        };
        let moved = |(mesh, picture): (&Mesh, &Option<Image>)| {
            let face = mesh.face.as_ref()?;
            let weights = face.weights(&face.controllers.iter().map(value).collect::<Vec<_>>());
            let moves = weights.iter().any(|w| *w != 0.0);
            picture.as_ref().filter(|_| moves).map(|p| face.moved(&weights, p))
        };
        Figure {
            model: &self.model,
            faces: self.model.meshes.iter().zip(&self.pictures).map(moved).collect(),
            skins: self.model.meshes.iter().map(|m| skin(m, stands, root)).collect(),
            look: self.worn.look,
            hidden: self.worn.hidden.as_deref(),
        }
    }
}

/// How long the cloth falls before the first frame, in steps, and how much of its speed it keeps at
/// each: a hook on a chain would swing for half a minute otherwise.
const SETTLED: i64 = 120;
const CALM: f32 = 0.9;
/// A gap between two frames longer than this is not swung through, the cloth settles anew.
const GAP: i64 = 30;

/// The cloth of everyone in a dress between two frames.
#[derive(Debug, Clone, Default)]
pub struct Air {
    clip: Option<String>,
    /// The last step taken, counted from the start of the clip.
    step: i64,
    /// The hero's, then the items'; None for one without cloth.
    swings: Vec<Option<Swing>>,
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
        let clip = self.hero.clip(clip, 0.0)?.clip;
        Some(clip.frames.saturating_sub(1) as f32 / clip.fps.max(1.0))
    }

    /// Where the hero's bones are on the stage at a moment, then each item's. `swung` puts a model's cloth on its
    /// bones, given its place among them all.
    fn stands(
        &self,
        clip: Option<&str>,
        seconds: f32,
        mut swung: impl FnMut(usize, &Body, &mut Vec<Rows>),
    ) -> Vec<Vec<Rows>> {
        let hero = &self.hero;
        let size = STILL.map(|v| v * self.scale);
        let mut own = match hero.playing(clip, seconds) {
            Some(now) => playing(&hero.model.bones, now),
            None => resting(&hero.model.bones),
        };
        own.iter_mut().for_each(|bone| *bone = joined(&size, bone));
        swung(0, hero, &mut own);
        let mut out = vec![own];
        for (i, item) in self.items.iter().enumerate() {
            let now = item.playing(None, seconds);
            let mut own = worn(&item.model.bones, &hero.model.bones, &out[0], now);
            swung(i + 1, item, &mut own);
            out.push(own);
        }
        out
    }

    /// One step of everyone's cloth; without a swing to go on it starts where the animation is.
    fn swing(&self, swings: &mut [Option<Swing>], clip: Option<&str>, seconds: f32, keep: f32) {
        self.stands(clip, seconds, |i, body, stands| {
            let Some(cloth) = &body.cloth else { return };
            match &mut swings[i] {
                Some(swing) => cloth.step(swing, stands, keep),
                none => *none = Some(cloth.still(stands)),
            }
            if let Some(swing) = &swings[i] {
                cloth.bones(swing, stands, &body.model.bones, 1.0);
            }
        });
    }

    /// Takes the cloth to a moment. Going on from the frame before, it swings on; anywhere else it
    /// settles first, so a frame out of the blue does not depend on the ones before it.
    fn blow(&self, air: &mut Air, clip: Option<&str>, seconds: f32) {
        if self.hero.cloth.is_none() && self.items.iter().all(|i| i.cloth.is_none()) {
            return;
        }
        let to = (f64::from(seconds) / f64::from(STEP)).ceil() as i64;
        let known = air.swings.len() == self.items.len() + 1;
        let mut keep = 1.0;
        let from = if known && air.clip.as_deref() != clip {
            // another motion catches the cloth where it is
            to - 1
        } else if known && (air.step..=air.step + GAP).contains(&to) {
            air.step
        } else {
            air.swings = vec![None; self.items.len() + 1];
            keep = CALM;
            to - SETTLED
        };
        for step in from + 1..=to {
            self.swing(&mut air.swings, clip, step.max(0) as f32 * STEP, keep);
        }
        (air.clip, air.step) = (clip.map(String::from), to);
    }

    /// Everyone's bones at a moment of one of the hero's clips, None for the one it stands in, with
    /// the whole stage turned by `turn` radians. `air` is the cloth as the frame before left it.
    pub fn figures(&self, air: &mut Air, clip: Option<&str>, seconds: f32, turn: f32) -> Vec<Figure<'_>> {
        let (sin, cos) = turn.sin_cos();
        let turned = [cos, -sin, 0.0, 0.0, sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        self.blow(air, clip, seconds);
        let part = 1.0 - (air.step as f32 - seconds / STEP).clamp(0.0, 1.0);
        let stands = self.stands(clip, seconds, |i, body, stands| {
            if let (Some(cloth), Some(Some(swing))) = (&body.cloth, air.swings.get(i)) {
                cloth.bones(swing, stands, &body.model.bones, part);
            }
        });
        let mut out = Vec::new();
        if let Some(p) = &self.pedestal {
            out.push(p.figure(&resting(&p.model.bones), &turned, &[]));
        }
        let everyone = std::iter::once(&self.hero).chain(&self.items);
        let lead = self.hero.playing(clip, seconds);
        out.extend(everyone.zip(&stands).enumerate().map(|(i, (body, stands))| {
            let own = if i == 0 { None } else { body.playing(None, seconds) };
            body.figure(stands, &turned, &[own, lead])
        }));
        out
    }
}
