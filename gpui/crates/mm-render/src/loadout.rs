//! A hero as its loadout page shows it: on the pedestal, dressed, at a moment of an animation,
//! under the page's camera and light. Everything is read from the game's files.

use std::collections::HashMap;

use ash::vk;
use mm_core::hero_preview::{fx_plan, Plan};
use mm_core::hero_preview_fx::{preview_particles, FxPart, FxPlan, PlannedFx};
use mm_core::hero_showcase::{hero_stage, portraits, showcase_entry};
use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_particles::model_particle_entries;
use mm_core::particle_spec::{bind_item_particle, hero_loadout_particles, particle_def};
use mm_core::model_loadout::{all_sequences, idle_sequence, included_models, loadout_sequence, wearable_clip};
use serde_json::{json, Value};

use crate::animation::Animations;
use crate::assembly::{assemble, Figure, Files};
use crate::backdrop::Backdrop;
use crate::cloth::{Cloth, Swing, STEP};
use crate::effects::{self, Effects, Wearer, Wearers};
use crate::gems::Gem;
use crate::library::Library;
use crate::model::{Mesh, Model};
use crate::pose::{joined, playing, resting, skin, worn, Playing, Rows, STILL};
use crate::prop::{widened, Box3};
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
    /// What is behind them; nothing at all when None.
    pub backdrop: Option<Backdrop>,
    /// The particles of the items, by their place among them, and the hero's own below 0.
    pub effects: Vec<PlannedFx>,
    /// The gems of the items; the files have to come through `gems::with_gems` for them to show.
    pub gems: Vec<Gem>,
    pub hero: Worn,
    pub items: Vec<Worn>,
    pub pedestal: Option<String>,
    /// The particles of the pedestal.
    pub ground: Vec<PlannedFx>,
    /// How much larger than its model the hero is.
    pub scale: f32,
    /// The camera goes where everything is in sight, whatever the stage says.
    pub fit: bool,
    pub stage: Stage,
}

/// The hero as the item builder dresses it (`mm_core::hero_preview_staged::staged`).
pub fn dress(plan: &Plan, files: &Files, gems: &[Gem]) -> Dress {
    let entry = portraits(files.game, &plan.portrait_keys).and_then(|s| showcase_entry(&s, &plan.portrait_keys));
    let worn = |model: &str, skin: f64, hidden: &[String], clip: Option<String>| Worn {
        model: model.into(),
        look: skin.max(0.0) as usize,
        hidden: Some(hidden.to_vec()),
        clip,
    };
    let (pedestal, stage) = (pedestal(&plan.stage), Stage::read(&entry.unwrap_or_default()));
    Dress {
        backdrop: Some(Backdrop::read(&plan.stage["backdrop"], files.game)),
        // an effect that cannot be planned is not worth the hero
        effects: preview_particles(&fx_plan(plan, files.game), None).unwrap_or_default(),
        gems: gems.to_vec(),
        hero: worn(&plan.body, plan.body_skin, &plan.hidden, plan.clip.clone().or_else(|| Some(plan.idle.clone()))),
        items: plan.parts.iter().map(|p| worn(&p.model, p.skin, &p.hidden, p.clip.clone())).collect(),
        ground: pedestal.as_deref().map(|p| ground(files, p, &stage)).unwrap_or_default(),
        pedestal,
        scale: scale(&plan.stage),
        fit: false,
        stage,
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
    /// More particles, `particles/....vpcf`, on the last item.
    pub effects: &'a [String],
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
        let sequences = |model: &str| all_sequences(files.game, file(model).as_deref());
        let body = hero_model_path(files.game, self.hero).map_err(Error::Scene)?;
        let own = sequences(&body);
        let item =
            |model: &String| Worn { model: model.clone(), clip: wearable_clip(&sequences(model)), ..Worn::default() };
        let fx = FxPlan {
            body: body.clone(),
            body_fx: vec![],
            hero_fx: script.as_deref().and_then(|s| hero_loadout_particles(s).ok()).unwrap_or_default(),
            replacements: Default::default(),
            bindings: Default::default(),
            read: files.game,
            parts: self.items.iter().map(|m| FxPart { model: m.clone(), ..FxPart::default() }).collect(),
        };
        let mut effects = preview_particles(&fx, None).unwrap_or_default();
        let mut read = |path: &str| (files.game)(path);
        for path in self.effects {
            let def = particle_def(&mut read, path, &mut 256, 0, &HashMap::new());
            let def = def.ok_or_else(|| Error::Scene(format!("no {path}")))?;
            effects.push(PlannedFx { part: self.items.len() as i64 - 1, def });
        }
        Ok(Dress {
            backdrop: None,
            effects,
            gems: vec![],
            hero: Worn {
                clip: loadout_sequence(&own, &[]).or_else(|| idle_sequence(&own)),
                model: body,
                ..Worn::default()
            },
            items: self.items.iter().map(item).collect(),
            pedestal: pedestal(&around),
            ground: vec![],
            scale: scale(&around),
            fit: false,
            stage: Stage::read(&entry),
        })
    }

    pub fn scene(&self, files: &Files, library: &mut Library, size: (u32, u32), viewport: [f32; 4]) -> Result<Scene> {
        self.dress(files)?.scene(self.seconds, files, library, size, viewport)
    }
}

impl Dress {
    /// The moment `seconds` after everyone came to stand there. `viewport` is the part of the picture
    /// the hero's window takes: x, y, width, height.
    pub fn scene(
        &self,
        seconds: f32,
        files: &Files,
        library: &mut Library,
        size: (u32, u32),
        viewport: [f32; 4],
    ) -> Result<Scene> {
        let dressed = Dressed::read(files, self)?;
        let (mut air, mut effects) = (Air::default(), dressed.effects(files, self));
        // the particles have no moment to be drawn at, they come to it
        let steps = if effects.is_empty() { 0 } else { (seconds / EFFECT_STEP) as i32 };
        for i in 1..=steps {
            dressed.figures(&mut air, None, i as f32 * EFFECT_STEP, 0.0);
            dressed.blow_on(&mut effects, &air, EFFECT_STEP.into());
        }
        let figures = dressed.figures(&mut air, None, seconds, 0.0);
        let (behind, place) = (self.backdrop.as_ref(), (size, viewport));
        let mut scene = assemble(files, library, behind, &figures, &mut effects, &dressed.stage, place)?;
        effects.fill_scene(&mut scene)?;
        for (why, n) in &effects.undrawn {
            eprintln!("{n} not drawn: {why}");
        }
        Ok(scene)
    }
}

/// How far the particles go at once on the way to a moment.
pub(crate) const EFFECT_STEP: f32 = 1.0 / 30.0;

#[derive(Default)]
struct Body {
    wearer: Wearer,
    model: Model,
    /// Its own clips, then those of the models it names for more.
    motions: Vec<Animations>,
    cloth: Option<Cloth>,
    /// What the shapes of each mesh's face lie in.
    pictures: Vec<Option<Image>>,
    worn: Worn,
    /// A material of its own that only marks where its particles go.
    stand_in: Option<&'static str>,
}

impl Body {
    fn read(files: &Files, worn: &Worn) -> Result<Body> {
        let path = &worn.model;
        // a place for an effect to be at, with nothing to see
        if path.is_empty() {
            return Ok(Body::default());
        }
        let file = (files.game)(&format!("{path}_c")).ok_or_else(|| Error::Scene(format!("no {path}")))?;
        let wrong = |e| Error::Scene(format!("{path}: {e}"));
        let model = Model::read(&file).map_err(wrong)?;
        let others = included_models(&file).into_iter();
        let others = others.filter_map(|m| Animations::read(&(files.game)(&format!("{m}_c"))?).ok());
        let picture = |mesh: &Mesh| {
            let face = mesh.face.as_ref().filter(|_| mesh.near())?;
            let picture = texture::read(&(files.game)(&format!("{}_c", face.picture))?, false).ok()?;
            (picture.format == vk::Format::R8G8B8A8_UNORM).then_some(picture)
        };
        Ok(Body {
            wearer: Wearer::read(&file, &model.bones),
            pictures: model.meshes.iter().map(picture).collect(),
            cloth: Cloth::read(&file, &model.bones).map_err(wrong)?,
            model,
            motions: std::iter::once(Animations::read(&file).map_err(wrong)?).chain(others).collect(),
            worn: worn.clone(),
            stand_in: None,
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
            stand_in: self.stand_in,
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
    /// Where everyone's bones are on the stage in the last frame, the hero's first and the
    /// pedestal's last, and the stage's own turn.
    stands: Vec<Vec<Rows>>,
    root: Option<Rows>,
}

/// Io is made of particles: the ball in his model is there for them to be born on, and the game does
/// not draw it.
fn stand_in(dress: &Dress) -> Option<&'static str> {
    let path = |fx: &PlannedFx| fx.def["path"].as_str().is_some_and(|p| p.ends_with("/wisp_ambient.vpcf"));
    let io = dress.hero.model.eq_ignore_ascii_case("models/heroes/wisp/wisp.vmdl");
    (io && dress.effects.iter().any(path)).then_some("io_color")
}

/// The specks in the light over the hero. The map of the page (dota_hud_loadout_2022) plays
/// dota_hud_loadout_pedestal, which also has beams of light, but a captured frame of the game
/// draws the specks alone, so the beams stay out here too.
const SPECKS: &str = "particles/ui/dota_hud_loadout_godrays_dust.vpcf";

/// The particles of the page: those a pedestal's model names, the fog on the usual one and the fire
/// of an arcana's, then the specks of the map. The page gives the fog and the specks its hero's
/// colours, as a point.
fn ground(files: &Files, pedestal: &str, stage: &Stage) -> Vec<PlannedFx> {
    let mut read = |path: &str| (files.game)(path);
    let mut out = Vec::new();
    for l in model_particle_entries(read(&format!("{pedestal}_c")).as_deref()) {
        if let Some(def) = particle_def(&mut read, &l.path, &mut 64, 0, &HashMap::new()) {
            let mut def = bind_item_particle(&def, None, &l.config);
            if l.path.ends_with("_groundfog.vpcf") {
                colour(&mut def, stage.fog);
            }
            out.push(PlannedFx { part: -1, def });
        }
    }
    if let Some(mut def) = particle_def(&mut read, SPECKS, &mut 64, 0, &HashMap::new()) {
        colour(&mut def, stage.rays);
        out.push(PlannedFx { part: -1, def });
    }
    out
}

/// Puts a colour into point 1 of a system, where its file has one for the editor.
fn colour(def: &mut Value, to: [f32; 3]) {
    let points = def.pointer_mut("/tree/m_controlPointConfigurations/0/m_drivers").and_then(Value::as_array_mut);
    if let Some(points) = points {
        points.retain(|p| p["m_iControlPoint"] != 1);
        points.push(json!({ "m_iControlPoint": 1, "m_iAttachType": "PATTACH_WORLDORIGIN", "m_vecOffset": to }));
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
    /// The place of each item of the dress among those read.
    placed: Vec<Option<usize>>,
}

impl Dressed {
    pub fn read(files: &Files, dress: &Dress) -> Result<Dressed> {
        let pedestal = dress.pedestal.iter().map(|p| Worn { model: p.clone(), ..Worn::default() });
        let (mut items, mut missing, mut placed) = (vec![], vec![], vec![]);
        for item in &dress.items {
            match Body::read(files, item) {
                Ok(body) => {
                    placed.push(Some(items.len()));
                    items.push(body);
                }
                Err(_) => {
                    placed.push(None);
                    missing.push(item.model.clone());
                }
            }
        }
        let mut hero = Body::read(files, &dress.hero)?;
        hero.stand_in = stand_in(dress);
        Ok(Dressed {
            hero,
            items,
            missing,
            placed,
            pedestal: pedestal.map(|w| Body::read(files, &w)).next().transpose()?,
            scale: dress.scale,
            stage: dress.stage.clone(),
        })
    }

    /// The particles of the dress, none of them born yet. Those of an item left out are too.
    pub fn effects(&self, files: &Files, dress: &Dress) -> Effects {
        let by = |fx: &PlannedFx| match usize::try_from(fx.part) {
            Ok(part) => Some(self.placed.get(part).copied()?? + 1),
            Err(_) => Some(0),
        };
        let mut worn: Vec<_> = dress.effects.iter().filter_map(|fx| Some((by(fx)?, fx))).collect();
        worn.extend(dress.ground.iter().map(|fx| (self.items.len() + 1, fx)));
        let hero = &self.hero;
        let file = (files.game)(&format!("{}_c", hero.worn.model)).unwrap_or_default();
        // his blades are drawn from one model, each with points of its own
        let split = hero.worn.model.contains("/terrorblade/");
        Effects::read(files, &worn, &|| effects::body(&file, &hero.model.bones), split, &dress.gems)
    }

    /// How far the effects of the dress get in their first two seconds.
    pub fn reach(&self, files: &Files, dress: &Dress) -> Option<Box3> {
        let (mut air, mut effects, mut all) = (Air::default(), self.effects(files, dress), None);
        self.figures(&mut air, None, 0.0, 0.0);
        for i in 1..=60 {
            self.blow_on(&mut effects, &air, EFFECT_STEP.into());
            if let Some([least, most]) = effects.reach().filter(|_| i % 6 == 0) {
                all = widened(widened(all, least, 0.0), most, 0.0);
            }
        }
        all
    }

    /// The particles go on by a time, on everyone as the last frame left them.
    pub fn blow_on(&self, effects: &mut Effects, air: &Air, seconds: f64) {
        let all = std::iter::once(&self.hero).chain(&self.items).chain(&self.pedestal).map(|b| &b.wearer).collect();
        effects.update(seconds, &Wearers(all), &air.stands, &air.root.unwrap_or(STILL));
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
        let ground = self.pedestal.as_ref().map(|p| (p, resting(&p.model.bones)));
        let mut out: Vec<_> = ground.iter().map(|(p, stands)| p.figure(stands, &turned, &[])).collect();
        let everyone = std::iter::once(&self.hero).chain(&self.items);
        let lead = self.hero.playing(clip, seconds);
        out.extend(everyone.zip(&stands).enumerate().map(|(i, (body, stands))| {
            let own = if i == 0 { None } else { body.playing(None, seconds) };
            body.figure(stands, &turned, &[own, lead])
        }));
        let all = stands.iter().chain(ground.iter().map(|(_, stands)| stands));
        air.stands = all.map(|own| own.iter().map(|bone| joined(&turned, bone)).collect()).collect();
        air.root = Some(turned);
        out
    }
}
