//! A hero as its loadout page shows it: on the pedestal, dressed, at a moment of an animation,
//! under the page's camera and light. Everything is read from the game's files.

use std::collections::HashMap;
use std::sync::Arc;

use ash::vk;
use mm_core::hero_abilities::HeroAbility;
use mm_core::hero_companions::{aside, Beside, Place};
use indexmap::IndexMap;
use mm_core::hidden_meshes;
use mm_core::hero_preview::{fx_plan, Plan, PlanPart};
use mm_core::hero_preview_fx::{hung, preview_particles, FxPart, FxPlan, PlannedFx};
use mm_core::hero_showcase::{hero_stage, portraits, showcase_entry};
use mm_core::item_builder_assets::hero_model_path;
use mm_core::model_particles::{model_hung_particles, model_particle_entries};
use mm_core::particle_spec::{bind_item_particle, hero_loadout_particles, particle_def};
use mm_core::model_loadout::{all_sequences, idle_sequence, included_models, loadout_sequence, wearable_clip, Turn, Turns};
use serde_json::{json, Value};

use crate::animation::Animations;
use crate::assembly::{assemble, Figure, Files};
use crate::backdrop::Backdrop;
use crate::cloth::{Cloth, Swing, STEP};
use crate::effects::{self, Effects, Moment, Wearer, Wearers};
use crate::gems::Gem;
use crate::library::Library;
use crate::model::{Mesh, Model};
use crate::pose::{joined, playing, resting, skin, worn, Playing, Rows, STILL};
use crate::prop::{closed_in, points, widened, Box3};
use crate::scene::{Image, Scene};
use crate::stage::{Camera, Stage};
use crate::texture;
use crate::{Error, Gpu, Renderer, Result};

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
    /// What an item plays while the hero comes in, and while he does a rare one.
    pub entrance: Option<String>,
    pub rare: Option<String>,
    /// Its own place on the stage, the one the hero page gives a creature.
    pub place: Option<Place>,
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
    /// What he does there, one after another; by his clip when there is nothing.
    pub turns: Turns,
    /// The other clips he can be asked for: an attack, a spell.
    pub motions: Vec<String>,
    /// The particles the items put in place of others, by path.
    pub swaps: HashMap<String, String>,
    pub items: Vec<Worn>,
    pub pedestal: Option<Worn>,
    /// The particles of the pedestal.
    pub ground: Vec<PlannedFx>,
    /// How much larger than its model the hero is.
    pub scale: f32,
    /// Where he stands, when a creature of the page has the middle.
    pub place: Option<Place>,
    /// The camera goes where everything is in sight, whatever the stage says.
    pub fit: bool,
    /// It is one of the hero's creatures in his place: the stage's camera comes to its size.
    pub creature: bool,
    /// Who is not here but shares an item with those who are, by model, with the paths of the item's
    /// particles: one that hangs on a point only the other has is not seen here.
    pub others: Vec<(String, Vec<String>)>,
    pub stage: Stage,
}

/// The paths of an item's particles as they are drawn on a creature.
fn drawn_on(b: &Beside) -> Vec<String> {
    b.fx.iter().map(|f| b.replacements.get(f).unwrap_or(f).clone()).collect()
}

/// One of the hero's forms or creatures in his place, `plan` being `mm_core::hero_companions::alone`
/// of it and `body` the hero's.
pub fn creature(plan: &Plan, b: &Beside, body: &str, files: &Files) -> Dress {
    let mut dress = dress(plan, &[], files, &[]);
    // its model says which of its parts are seen
    dress.hero.hidden = None;
    dress.creature = true;
    dress.others = vec![(body.to_string(), drawn_on(b))];
    // the particles of the game's own creatures wait for what their ability tells them, and without it
    // Lycan's spirit wolf covers him in gold: an item's only
    if !b.picked && b.place.is_none() {
        let mut own = drawn_on(b);
        for p in &plan.parts {
            own.extend(p.fx.iter().chain(p.replacements.iter().flat_map(|r| r.values())).cloned());
        }
        dress.effects.retain(|fx| own.iter().any(|p| fx.def["path"] == p.as_str()));
    }
    dress
}

/// The hero as the item builder dresses it (`mm_core::hero_preview_staged::staged`), with those of his
/// creatures (`mm_core::hero_companions::beside`) the game's page has next to him.
pub fn dress(plan: &Plan, beside: &[Beside], files: &Files, gems: &[Gem]) -> Dress {
    let entry = portraits(files.game, &plan.portrait_keys).and_then(|s| showcase_entry(&s, &plan.portrait_keys));
    let worn = |model: &str, skin: f64, hidden: &[String], clip: Option<String>| Worn {
        model: model.into(),
        look: skin.max(0.0) as usize,
        hidden: Some(hidden.to_vec()),
        clip,
        ..Worn::default()
    };
    let part_worn = |p: &PlanPart| Worn {
        entrance: p.entrance.clone(),
        rare: p.rare.clone(),
        ..worn(&p.model, p.skin, &p.hidden, p.clip.clone())
    };
    let near = |b: &&Beside| Worn { model: b.model.clone(), clip: b.clip.clone(), place: b.place, ..Worn::default() };
    let mut fx = fx_plan(plan, files.game);
    let part = |b: &&Beside| FxPart {
        model: b.model.clone(),
        fx: b.fx.clone(),
        replacements: Some(b.replacements.clone()),
        ..FxPart::default()
    };
    let (there, away): (Vec<_>, Vec<_>) = beside.iter().partition(|b| b.place.is_some());
    fx.parts.extend(there.iter().map(part));
    let entry = entry.unwrap_or_default();
    let (pedestal, stage) = (pedestal(files, &plan.stage), Stage::read(&entry));
    Dress {
        backdrop: Some(Backdrop::read(&plan.stage["backdrop"], files.game, true)),
        // an effect that cannot be planned is not worth the hero
        effects: preview_particles(&fx, None).unwrap_or_default(),
        gems: gems.to_vec(),
        turns: plan.turns.clone(),
        motions: plan.motions.iter().map(|m| m.name.clone()).collect(),
        swaps: fx.replacements.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        hero: worn(&plan.body, plan.body_skin, &plan.hidden, plan.clip.clone().or_else(|| Some(plan.idle.clone()))),
        items: plan.parts.iter().map(part_worn).chain(there.iter().map(near)).collect(),
        ground: ground(files, pedestal.as_ref().map(|p| p.model.as_str()), &stage),
        pedestal,
        scale: scale(&plan.stage),
        place: (!there.is_empty()).then(|| aside(&entry)).flatten(),
        fit: false,
        creature: false,
        others: away.iter().filter(|b| b.picked).map(|b| (b.model.clone(), drawn_on(b))).collect(),
        stage,
    }
}

fn pedestal(files: &Files, stage: &Value) -> Option<Worn> {
    let model = stage["pedestal"].as_str().filter(|p| !p.is_empty())?;
    let look = stage["pedestalSkin"].as_u64().unwrap_or(0) as usize;
    Some(Worn { look, ..ground_worn(files, model) })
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
            turns: Turns::default(),
            motions: vec![],
            swaps: HashMap::new(),
            hero: Worn {
                clip: loadout_sequence(&own, &[]).or_else(|| idle_sequence(&own, &[])),
                model: body,
                ..Worn::default()
            },
            items: self.items.iter().map(item).collect(),
            pedestal: pedestal(files, &around),
            ground: vec![],
            scale: scale(&around),
            place: None,
            fit: false,
            creature: false,
            others: vec![],
            stage: Stage::read(&entry),
        })
    }

    pub fn scene(&self, files: &Files, library: &mut Library, size: (u32, u32), viewport: [f32; 4]) -> Result<Scene> {
        self.dress(files)?.scene(self.seconds, files, library, size, viewport)
    }
}

/// Camera position/angles and hero yaw turn while an ability plays: the hero casts toward his
/// right as seen in the window and the camera stands back enough for the effect to fit the frame.
pub fn ability_framing(home: &Camera, ability: &HeroAbility) -> (Camera, f32) {
    let mut cam = home.clone();
    let [front, right, up] = home.axes();
    let dist: f32 = front.iter().zip(home.position).map(|(f, p)| -f * p).sum::<f32>().max(100.0);
    // one without effects has nothing beside him to show: he casts it to the person's face
    let aside = ability.directional && !ability.effects.is_empty();
    let zoom_out = ability.zoom_out.max(if aside { 1.5 } else { 1.25 });
    let back = dist * (zoom_out - 1.0);
    let shift_right = if aside { 62.0 } else { 0.0 };
    for k in 0..3 {
        cam.position[k] += -front[k] * back + right[k] * shift_right + up[k] * 14.0;
    }
    cam.far = home.far + back + 200.0;
    (cam, if aside { 68.0_f32.to_radians() } else { 0.0 })
}

impl Dress {
    fn build_scene_with(
        &self,
        seconds: f32,
        ability: Option<&HeroAbility>,
        files: &Files,
        library: &mut Library,
        size: (u32, u32),
        viewport: [f32; 4],
    ) -> Result<(Scene, Effects, Camera)> {
        let mut dressed = Dressed::read(files, self)?;
        let turn = if let Some(ab) = ability {
            let (cam, turn) = ability_framing(&dressed.stage.camera, ab);
            dressed.stage.camera = cam;
            turn
        } else {
            0.0
        };
        let clip = ability.and_then(|ab| ab.clip.as_deref());
        dressed.level(clip);
        let (mut air, mut effects) = (Air::default(), dressed.effects_with_ability(files, self, ability));
        // the particles have no moment to be drawn at, they come to it, by the frames of the game: one
        // born between two of them is as fast as they are apart
        const FRAME: f32 = 1.0 / 60.0;
        let steps = if effects.is_empty() { 0 } else { (seconds / FRAME).ceil() as i32 };
        // Give ambient effects a brief warm-up before an ability cast starts at t=0.
        if ability.is_some() {
            dressed.figures(&mut air, clip, 0.0, turn);
            dressed.blow_on_ability(&mut effects, &air, 0.0, Some(0.0));
        }
        for i in 1..=steps {
            let t = (i as f32 * FRAME).min(seconds);
            dressed.figures(&mut air, clip, t, turn);
            dressed.blow_on_ability(&mut effects, &air, FRAME.into(), ability.map(|_| t));
        }
        let figures = dressed.figures(&mut air, clip, seconds, turn);
        let (behind, place) = (self.backdrop.as_ref(), (size, viewport));
        let mut scene = assemble(files, library, behind, &figures, &mut effects, &dressed.stage, place)?;
        effects.fill_scene(&mut scene)?;
        for (why, n) in &effects.undrawn {
            eprintln!("{n} not drawn: {why}");
        }
        Ok((scene, effects, dressed.stage.camera))
    }

    fn build_scene(
        &self,
        seconds: f32,
        files: &Files,
        library: &mut Library,
        size: (u32, u32),
        viewport: [f32; 4],
    ) -> Result<(Scene, Effects, Camera)> {
        self.build_scene_with(seconds, None, files, library, size, viewport)
    }

    /// Draws the moment `seconds` of an ability into RGBA pixels, returning `(pixels, draw_count, image_count)`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_ability(
        &self,
        gpu: Arc<Gpu>,
        ability: &HeroAbility,
        seconds: f32,
        files: &Files,
        library: &mut Library,
        size: (u32, u32),
        viewport: [f32; 4],
        samples: u32,
    ) -> Result<(Vec<u8>, usize, usize)> {
        let (scene, mut effects, camera) =
            self.build_scene_with(seconds, Some(ability), files, library, size, viewport)?;
        let (draws, images) = (scene.draws.len(), scene.images.len());
        let mut renderer = Renderer::new(gpu, &scene, samples)?;
        let plan = effects.visibility_plan();
        if plan.probes.is_empty() {
            return Ok((renderer.render()?, draws, images));
        }
        let (_, shares) = renderer.render_with_probes(&camera, viewport, &plan.probes)?;
        effects.apply_visibility(&plan, &shares, 0.0);
        effects.show(&mut renderer)?;
        Ok((renderer.render()?, draws, images))
    }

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
        Ok(self.build_scene(seconds, files, library, size, viewport)?.0)
    }

    /// Draws the moment `seconds` into RGBA pixels, returning `(pixels, draw_count, image_count)`.
    /// When any effect asks for pixel visibility, draws twice and takes the second frame.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        gpu: Arc<Gpu>,
        seconds: f32,
        files: &Files,
        library: &mut Library,
        size: (u32, u32),
        viewport: [f32; 4],
        samples: u32,
    ) -> Result<(Vec<u8>, usize, usize)> {
        let (scene, mut effects, camera) = self.build_scene(seconds, files, library, size, viewport)?;
        let (draws, images) = (scene.draws.len(), scene.images.len());
        let mut renderer = Renderer::new(gpu, &scene, samples)?;
        let plan = effects.visibility_plan();
        if plan.probes.is_empty() {
            return Ok((renderer.render()?, draws, images));
        }
        let (_, shares) = renderer.render_with_probes(&camera, viewport, &plan.probes)?;
        effects.apply_visibility(&plan, &shares, 0.0);
        effects.show(&mut renderer)?;
        Ok((renderer.render()?, draws, images))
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
    /// Where it stands, for one that is not worn.
    place: Option<Rows>,
}

/// The rows that put a creature in its place on the page.
fn stood(at: &Place) -> Rows {
    let [(sp, cp), (sy, cy), (sr, cr)] = at.angles.map(|a| a.to_radians().sin_cos());
    let turn = [
        [cp * cy, sr * sp * cy - cr * sy, cr * sp * cy + sr * sy],
        [cp * sy, sr * sp * sy + cr * cy, cr * sp * sy - sr * cy],
        [-sp, sr * cp, cr * cp],
    ];
    std::array::from_fn(|i| match i % 4 {
        3 => at.position[i / 4],
        k => turn[i / 4][k] * at.scale,
    })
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
        let model = Model::read_with(&file, files.game).map_err(wrong)?;
        let others = included_models(&file).into_iter();
        let others = others.filter_map(|m| Animations::read_with(&(files.game)(&format!("{m}_c"))?, files.game).ok()).flatten();
        let picture = |mesh: &Mesh| {
            let face = mesh.face.as_ref().filter(|_| mesh.near())?;
            let picture = texture::read(&(files.game)(&format!("{}_c", face.picture))?, false).ok()?;
            (picture.format == vk::Format::R8G8B8A8_UNORM).then_some(picture)
        };
        Ok(Body {
            wearer: Wearer::read(&file, &model, files.game),
            pictures: model.meshes.iter().map(picture).collect(),
            cloth: Cloth::read_with(&file, &model.bones, files.game).map_err(wrong)?,
            model,
            motions: Animations::read_with(&file, files.game).map_err(wrong)?.into_iter().chain(others).collect(),
            worn: worn.clone(),
            stand_in: None,
            place: worn.place.as_ref().map(stood),
        })
    }

    /// Sets body groups on top of what is worn.
    fn turn_on(&mut self, files: &Files, groups: &IndexMap<String, f64>) {
        let Some(file) = (files.game)(&format!("{}_c", self.worn.model)) else { return };
        let without = |groups: &IndexMap<String, f64>| hidden_meshes(&file, groups).unwrap_or_default();
        let (before, after) = (without(&IndexMap::new()), without(groups));
        if let Some(hidden) = self.worn.hidden.as_mut().filter(|_| before != after) {
            hidden.retain(|m| after.contains(m) || !before.contains(m));
            hidden.extend(after.into_iter().filter(|m| !before.contains(m)));
        }
    }

    /// Its bones when nobody wears it.
    fn alone(&self, now: Option<Playing>, by: &Rows) -> Vec<Rows> {
        let bones = &self.model.bones;
        let own = now.map_or_else(|| resting(bones), |now| playing(bones, now));
        own.iter().map(|bone| joined(by, bone)).collect()
    }

    /// A clip by its name or by the name of a sequence it belongs to.
    fn clip(&self, name: &str, seconds: f32) -> Option<Playing<'_>> {
        self.motions.iter().find_map(|motions| {
            let clip = motions.clip(name).or_else(|| {
                let sequence = motions.sequences.iter().find(|s| s.name.eq_ignore_ascii_case(name))?;
                motions.clips.get(*sequence.clips.first()?)
            })?;
            // what is only added to a pose has the whole of it beside itself (Razor, Leshrac)
            let whole = || motions.clip(&format!("@{}", clip.name)).filter(|c| !c.delta);
            let clip = if clip.delta { whole().unwrap_or(clip) } else { clip };
            Some(Playing { motions, clip, seconds, over: None })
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
    /// The clip asked of the hero in the last frame, and the moment of it.
    plays: Option<String>,
    seconds: f32,
    /// The clip before this one, where it was at the change, and the moment of this one then.
    before: Option<(Option<String>, f32, f32)>,
}

impl Air {
    /// The next frame is a picture by itself: its clip comes in over nothing.
    pub fn still(&mut self, clip: Option<&str>) {
        (self.plays, self.before) = (clip.map(String::from), None);
    }

    /// The clip starts over when the frame before was further into it: he goes from its end into its
    /// beginning as into another one, and the cloth hangs on from where it is. Whether it did.
    pub fn over(&mut self, clip: Option<&str>, seconds: f32) -> bool {
        let over = self.root.is_some() && self.plays.as_deref() == clip && seconds < self.seconds;
        if over {
            self.before = Some((self.plays.clone(), self.seconds, seconds));
            self.step = (f64::from(seconds) / f64::from(STEP)).ceil() as i64 - 1;
        }
        over
    }
}

/// What the hero is asked to do, and when: a clip of his or the one he stands in, and what was before.
#[derive(Clone, Copy)]
struct Now<'a> {
    clip: Option<&'a str>,
    seconds: f32,
    before: Option<&'a (Option<String>, f32, f32)>,
}

/// Io is made of particles: the ball in his model is there for them to be born on, and the game does
/// not draw it.
fn stand_in(dress: &Dress) -> Option<&'static str> {
    let path = |fx: &PlannedFx| fx.def["path"].as_str().is_some_and(|p| p.ends_with("/wisp_ambient.vpcf"));
    let io = dress.hero.model.eq_ignore_ascii_case("models/heroes/wisp/wisp.vmdl");
    (io && dress.effects.iter().any(path)).then_some("io_color")
}

/// The beams of light over the hero and the specks in them. The map of the page
/// (dota_hud_loadout_2022) plays dota_hud_loadout_pedestal, which has nothing but these.
const RAYS: &str = "particles/ui/dota_hud_loadout_godrays.vpcf";

/// White is the colour nobody chose: Bex has it for both, and her page has neither rays nor fog.
const UNSET: [f32; 3] = [1.0; 3];

/// A pedestal, which comes up with the hero and stands or stirs with him: the slabs under Earthshaker sink back
/// into the floor by theirs.
fn ground_worn(files: &Files, model: &str) -> Worn {
    let moves = all_sequences(files.game, (files.game)(&format!("{model}_c")).as_deref());
    let of = |act: &str| moves.iter().find(|s| s.acts.first().is_some_and(|a| a == act)).map(|s| s.name.clone());
    Worn {
        model: model.into(),
        clip: wearable_clip(&moves),
        entrance: of("ACT_DOTA_SPAWN"),
        rare: of("ACT_DOTA_LOADOUT_RARE"),
        ..Worn::default()
    }
}

/// The particles of the page: those a pedestal's model names, the fog on the usual one and the fire
/// of an arcana's, then the rays of the map. The page gives the fog and the rays its hero's
/// colours, as a point.
fn ground(files: &Files, pedestal: Option<&str>, stage: &Stage) -> Vec<PlannedFx> {
    let mut read = |path: &str| (files.game)(path);
    let mut out = Vec::new();
    let model = pedestal.and_then(|p| read(&format!("{p}_c")));
    for l in model_particle_entries(model.as_deref()) {
        if let Some(def) = particle_def(&mut read, &l.path, &mut 64, 0, &HashMap::new()) {
            let mut def = bind_item_particle(&def, None, &l.config);
            if l.path.ends_with("_groundfog.vpcf") {
                if stage.fog == UNSET {
                    continue;
                }
                colour(&mut def, stage.fog);
            }
            out.push(PlannedFx { part: -1, def });
        }
    }
    for h in model_hung_particles(model.as_deref()) {
        if let Some(def) = particle_def(&mut read, &h.path, &mut 64, 0, &HashMap::new()) {
            out.push(PlannedFx { part: -1, def: hung(&def, &h.place) });
        }
    }
    let rays = if stage.rays == UNSET { None } else { particle_def(&mut read, RAYS, &mut 64, 0, &HashMap::new()) };
    if let Some(mut def) = rays {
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
    /// Where he stands on the stage, in his size.
    root: Rows,
    /// A clip of an ability made higher or lower than the one the hero stands in, and by how much: some
    /// hang in the air in the match and stand on their page (Outworld Destroyer).
    off: Option<(String, f32)>,
    /// The clip of the ability that was chosen, and where his hips are as he stands.
    casts: Option<(String, usize, [f32; 3])>,
    pub stage: Stage,
    /// How wide a picture has to be, in heights, to hold a creature alone on the page.
    pub wide: Option<f32>,
    /// How far below the middle of the picture it stands then, in halves of the height.
    pub low: f32,
    /// Items left out, because their models could not be read.
    pub missing: Vec<String>,
    /// What he does on the page.
    turns: Turns,
    /// The place of each item of the dress among those read.
    placed: Vec<Option<usize>>,
}

impl Dressed {
    pub fn read(files: &Files, dress: &Dress) -> Result<Dressed> {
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
        let groups: IndexMap<String, f64> = {
            // what he turns on as he comes in stays on, so his stand has the last word
            let page = dress.turns.rares.iter().chain(&dress.turns.entrances).map(|t| &*t.name);
            let clips = page.chain(hero.worn.clip.as_deref()).filter_map(|name| hero.clip(name, 0.0));
            // and Mars's spear shows itself
            let items = items.iter().filter_map(|i| i.clip(i.worn.clip.as_deref()?, 0.0));
            items.chain(clips).flat_map(|p| &p.clip.groups).cloned().collect()
        };
        if !groups.is_empty() {
            std::iter::once(&mut hero).chain(&mut items).for_each(|body| body.turn_on(files, &groups));
        }
        let at = dress.place.unwrap_or(Place { position: [0.0; 3], angles: [0.0; 3], scale: 1.0 });
        let mut read = Dressed {
            hero,
            items,
            missing,
            placed,
            pedestal: dress.pedestal.as_ref().map(|w| Body::read(files, w)).transpose()?,
            root: stood(&Place { scale: at.scale * dress.scale, ..at }),
            off: None,
            casts: None,
            stage: dress.stage.clone(),
            wide: None,
            low: 0.0,
            turns: dress.turns.clone(),
        };
        if dress.creature {
            let stands = read.stands(Now { clip: None, seconds: 0.0, before: None }, |_, _, _| {});
            let feet = [3, 7, 11].map(|i| read.root[i]);
            let (camera, wide, low) = closed_in(&read.stage.camera, feet, &points(&[read.hero.figure(&stands[0], &STILL, &[])]));
            (read.stage.camera, read.wide, read.low) = (camera, Some(wide), low);
        }
        Ok(read)
    }

    /// The particles of the dress, none of them born yet. Those of an item left out are too.
    /// The effects the clips of the page start at moments of their own, and who plays them.
    fn cued(&self, files: &Files, dress: &Dress) -> Vec<(usize, PlannedFx, Moment)> {
        let clips = |by: usize, body: &Body| {
            let (worn, turns) = (&body.worn, &dress.turns);
            let lists = [&turns.entrances, &turns.stands, &turns.rares];
            let page = lists.into_iter().flatten().map(|t| &t.name).filter(|_| by == 0);
            let own = worn.clip.iter().chain(&worn.entrance).chain(&worn.rare).chain(page);
            let own: std::collections::BTreeSet<_> = own.cloned().collect();
            let asked: Vec<_> = dress.motions.iter().filter(|m| !own.contains(*m)).cloned().collect();
            own.into_iter().chain(asked).collect::<Vec<_>>()
        };
        let mut read = |path: &str| (files.game)(path);
        let (mut out, mut budget) = (vec![], 768);
        for (by, body) in std::iter::once(&self.hero).chain(&self.items).enumerate() {
            for name in clips(by, body) {
                let Some(clip) = body.clip(&name, 0.0).map(|p| p.clip) else { continue };
                // the pedestal this app sews into a model is on the page as itself
                for cue in clip.cues.iter().filter(|c| c.config != mm_core::SEWN_PEDESTAL) {
                    let path = dress.swaps.get(&cue.path).unwrap_or(&cue.path);
                    let Some(def) = particle_def(&mut read, path, &mut budget, 0, &HashMap::new()) else { continue };
                    let points = cue.points.iter().map(|(i, kind, to)| {
                        json!({ "index": i, "attachType": format!("PATTACH_{}", kind.to_uppercase()), "attachment": to,
                            "named": true })
                    });
                    let place = (!cue.points.is_empty()).then(|| json!({ "points": points.collect::<Vec<_>>() }));
                    let def = bind_item_particle(&def, place.as_ref(), &cue.config);
                    let round = clip.looping.then(|| clip.seconds());
                    let moment = Moment { clip: name.clone(), at: cue.at, round, until: cue.until, ends: cue.ends };
                    out.push((by, PlannedFx { part: -1, def }, moment));
                }
            }
        }
        out
    }

    pub fn effects(&self, files: &Files, dress: &Dress) -> Effects {
        self.effects_with_ability(files, dress, None)
    }

    pub fn effects_with_ability(&self, files: &Files, dress: &Dress, ability: Option<&HeroAbility>) -> Effects {
        let by = |fx: &PlannedFx| match usize::try_from(fx.part) {
            Ok(part) => Some(self.placed.get(part).copied()?? + 1),
            Err(_) => Some(0),
        };
        let mut worn: Vec<_> = dress.effects.iter().filter_map(|fx| Some((by(fx)?, fx))).collect();
        // an item that is only a creature gives its effects to the hero and to the creature: one that
        // hangs on a point only one of the two has is that one's
        let apart = |by: usize| by > 0 && self.items.get(by - 1).is_some_and(|b| b.place.is_some());
        let has = |by: usize, fx: &PlannedFx| {
            effects::hangs_on(&fx.def, if by == 0 { &self.hero.wearer } else { &self.items[by - 1].wearer })
        };
        let all = worn.clone();
        worn.retain(|&(by, fx)| {
            let twin = |&&(other, o): &&(usize, &PlannedFx)| {
                o.def["path"] == fx.def["path"] && if by == 0 { apart(other) } else { apart(by) && other == 0 }
            };
            has(by, fx) != Some(false) || !all.iter().filter(twin).any(|&(other, o)| has(other, o) == Some(true))
        });
        for (model, paths) in &dress.others {
            let Some(file) = (files.game)(&format!("{model}_c")) else { continue };
            let Ok(model) = Model::read_with(&file, files.game) else { continue };
            let other = Wearer::read(&file, &model, files.game);
            worn.retain(|&(by, fx)| {
                let shared = by == 0 && paths.iter().any(|p| fx.def["path"] == p.as_str());
                !shared || has(by, fx) != Some(false) || effects::hangs_on(&fx.def, &other) != Some(true)
            });
        }
        worn.extend(dress.ground.iter().map(|fx| (self.items.len() + 1, fx)));
        let mut moments: Vec<Option<Moment>> = vec![None; worn.len()];
        let cued = self.cued(files, dress);
        for (by, fx, moment) in &cued {
            worn.push((*by, fx));
            moments.push(Some(moment.clone()));
        }
        let hero = &self.hero;
        let file = (files.game)(&format!("{}_c", hero.worn.model)).unwrap_or_default();
        // his blades are drawn from one model, each with points of its own
        let split = hero.worn.model.contains("/terrorblade/");
        let models: Vec<&str> = std::iter::once(self.hero.worn.model.as_str())
            .chain(self.items.iter().map(|b| b.worn.model.as_str()))
            .chain(self.pedestal.iter().map(|b| b.worn.model.as_str()))
            .collect();
        let body_fn = |by: usize, def: &Value| {
            let body = effects::body_with(&file, &hero.model.bones, files.game);
            let item = by.checked_sub(1).and_then(|i| self.items.iter().chain(&self.pedestal).nth(i));
            let own = item.and_then(|b| (files.game)(&format!("{}_c", b.worn.model))).unwrap_or_default();
            let item = item.map(|b| (&own[..], &b.model.bones[..], &b.wearer));
            effects::fitted(body, (&file, &hero.wearer), item, def, files.game)
        };
        let mut out = Effects::read(files, &worn, &moments, &body_fn, &models, split, &dress.gems);
        if let Some(ab) = ability {
            out.add_ability(files, ab, &dress.swaps, &body_fn, &models, &dress.gems);
        }
        out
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
        self.blow_on_ability(effects, air, seconds, None);
    }

    /// The same, while an ability is playing at `ability_time` seconds into its cycle.
    pub fn blow_on_ability(&self, effects: &mut Effects, air: &Air, seconds: f64, ability_time: Option<f32>) {
        let all = std::iter::once(&self.hero).chain(&self.items).chain(&self.pedestal).map(|b| &b.wearer).collect();
        effects.set_camera(self.stage.camera.position);
        let items = self.items.iter().map(|i| self.follows(i, air.plays.as_deref()));
        let hero = air.plays.as_deref().or(self.hero.worn.clip.as_deref());
        let plays: Vec<_> = std::iter::once(hero).chain(items).map(|c| Some((c?, air.seconds))).collect();
        effects.update_with_ability(seconds, &Wearers(all), &air.stands, &air.root.unwrap_or(STILL), &plays, ability_time);
    }

    /// How long a clip of the hero's lasts, in seconds; None when the model has no such clip.
    pub fn length(&self, clip: &str) -> Option<f32> {
        let clip = self.hero.clip(clip, 0.0)?.clip;
        Some(clip.seconds())
    }

    /// What an item plays while the hero plays `clip`: its own of that name, or the one for the same
    /// moment of the page, or what it always does.
    fn follows<'a>(&self, item: &'a Body, clip: Option<&'a str>) -> Option<&'a str> {
        let own = item.worn.clip.as_deref();
        let Some(clip) = clip.filter(|c| Some(*c) != self.hero.worn.clip.as_deref()) else { return own };
        if item.place.is_none() && item.clip(clip, 0.0).is_some() {
            return Some(clip);
        }
        let of = |turns: &[Turn]| turns.iter().any(|t| t.name == clip);
        let there = match () {
            _ if of(&self.turns.entrances) => item.worn.entrance.as_deref(),
            _ if of(&self.turns.rares) => item.worn.rare.as_deref(),
            _ => None,
        };
        there.or(own)
    }

    /// What one of them plays at a moment, coming in over what it played before.
    fn moves<'a>(&'a self, body: &'a Body, now: Now<'a>) -> Option<Playing<'a>> {
        let named = |clip| if std::ptr::eq(body, &self.hero) { clip } else { self.follows(body, clip) };
        let plays = body.playing(named(now.clip), now.seconds)?;
        let Some((clip, left, began)) = now.before else { return Some(plays) };
        let passed = now.seconds - began;
        let old = body.playing(named(clip.as_deref()), left + passed.max(0.0));
        Some(old.map_or(plays, |old| plays.after(old, passed)))
    }

    /// Remembers how far off the ground a clip begins, both his lowest bone and his highest.
    pub fn level(&mut self, clip: Option<&str>) {
        const FAR: f32 = 35.0;
        (self.off, self.casts) = (None, None);
        let Some(clip) = clip else { return };
        let ends = |clip| {
            let own = &self.stands(Now { clip, seconds: 0.0, before: None }, |_, _, _| {})[0];
            own.iter().fold([f32::MAX, f32::MIN], |[least, most], bone| [least.min(bone[11]), most.max(bone[11])])
        };
        let (stood, begins) = (ends(None), ends(Some(clip)));
        let [low, high] = [begins[0] - stood[0], begins[1] - stood[1]];
        if low.abs().min(high.abs()) > FAR && low.signum() == high.signum() {
            self.off = Some((clip.into(), if low.abs() < high.abs() { low } else { high }));
        }
        let hips = |name: &str| ["pelvis", "hip", "root"].iter().position(|part| name.to_lowercase().contains(part));
        let bones = self.hero.model.bones.iter().enumerate();
        if let Some((_, i)) = bones.filter_map(|(i, b)| Some((hips(&b.name)?, i))).min() {
            let at = self.stands(Now { clip: None, seconds: 0.0, before: None }, |_, _, _| {})[0][i];
            self.casts = Some((clip.into(), i, [at[3], at[7], at[11]]));
        }
    }

    /// A leap of an ability goes only so far on the page: the match has the room for it, the picture
    /// would be left empty (Kez flies off on his claw). Down he may go, into the ground and all.
    fn held(&self, now: Now, own: &mut [Rows]) {
        const ASIDE: f32 = 45.0;
        const UP: f32 = 70.0;
        let Some((clip, hips, stood)) = &self.casts else { return };
        let before = now.before.and_then(|b| b.0.as_deref());
        if ![now.clip, before].contains(&Some(clip)) {
            return;
        }
        let gone: [f32; 3] = std::array::from_fn(|k| own[*hips][3 + 4 * k] - stood[k]);
        let aside = gone[0].hypot(gone[1]);
        let past = if aside > ASIDE { 1.0 - ASIDE / aside } else { 0.0 };
        let back = [gone[0] * past, gone[1] * past, (gone[2] - UP).max(0.0)];
        for bone in own {
            (0..3).for_each(|k| bone[3 + 4 * k] -= back[k]);
        }
    }

    /// How much of that is taken from him now: going from one clip to the other it goes with the pose.
    fn off_the_ground(&self, now: Now, plays: Option<Playing>) -> f32 {
        let Some((of, off)) = &self.off else { return 0.0 };
        let of = |clip: Option<&str>| if clip == Some(of) { *off } else { 0.0 };
        let old = plays.and_then(|p| p.over).map_or(0.0, |over| over.share);
        of(now.clip) * (1.0 - old) + now.before.map_or(0.0, |b| of(b.0.as_deref())) * old
    }

    /// Where the hero's bones are on the stage at a moment, then each item's. `swung` puts a model's cloth on its
    /// bones, given its place among them all.
    fn stands(&self, now: Now, mut swung: impl FnMut(usize, &Body, &mut Vec<Rows>)) -> Vec<Vec<Rows>> {
        let hero = &self.hero;
        let plays = self.moves(hero, now);
        let mut root = self.root;
        root[11] -= self.off_the_ground(now, plays);
        let mut own = hero.alone(plays, &root);
        self.held(now, &mut own);
        swung(0, hero, &mut own);
        let mut out = vec![own];
        for (i, item) in self.items.iter().enumerate() {
            let now = self.moves(item, now);
            let mut own = match item.place {
                Some(place) => item.alone(now, &place),
                None => worn(&item.model.bones, &hero.model.bones, &out[0], now),
            };
            swung(i + 1, item, &mut own);
            out.push(own);
        }
        out
    }

    /// One step of everyone's cloth; without a swing to go on it starts where the animation is.
    fn swing(&self, swings: &mut [Option<Swing>], now: Now, keep: f32) {
        self.stands(now, |i, body, stands| {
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
            let now = Now { clip, seconds: step.max(0) as f32 * STEP, before: air.before.as_ref() };
            self.swing(&mut air.swings, now, keep);
        }
        (air.clip, air.step) = (clip.map(String::from), to);
    }

    /// Everyone's bones at a moment of one of the hero's clips, None for the one it stands in, with
    /// the whole stage turned by `turn` radians. `air` is the cloth as the frame before left it.
    pub fn figures(&self, air: &mut Air, clip: Option<&str>, seconds: f32, turn: f32) -> Vec<Figure<'_>> {
        let (sin, cos) = turn.sin_cos();
        let turned = [cos, -sin, 0.0, 0.0, sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        if air.root.is_some() && air.plays.as_deref() != clip {
            air.before = Some((air.plays.take(), air.seconds, seconds));
        }
        self.blow(air, clip, seconds);
        let before = air.before.clone();
        let now = Now { clip, seconds, before: before.as_ref() };
        let part = 1.0 - (air.step as f32 - seconds / STEP).clamp(0.0, 1.0);
        let stands = self.stands(now, |i, body, stands| {
            if let (Some(cloth), Some(Some(swing))) = (&body.cloth, air.swings.get(i)) {
                cloth.bones(swing, stands, &body.model.bones, part);
            }
        });
        let ground = self.pedestal.as_ref().map(|p| (p, p.alone(self.moves(p, now), &STILL)));
        let mut out: Vec<_> = ground.iter().map(|(p, stands)| p.figure(stands, &turned, &[])).collect();
        let everyone = std::iter::once(&self.hero).chain(&self.items);
        let lead = self.moves(&self.hero, now);
        out.extend(everyone.zip(&stands).enumerate().map(|(i, (body, stands))| {
            let own = if i == 0 { None } else { self.moves(body, now) };
            // a creature does not make his faces
            body.figure(stands, &turned, &[own, lead.filter(|_| body.place.is_none())])
        }));
        let all = stands.iter().chain(ground.iter().map(|(_, stands)| stands));
        air.stands = all.map(|own| own.iter().map(|bone| joined(&turned, bone)).collect()).collect();
        air.root = Some(turned);
        (air.plays, air.seconds) = (clip.map(String::from), seconds);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ability_framing_pulls_camera_back_and_turns_hero_for_directional_spells() {
        let home = Camera { position: [668.0, 0.0, 80.0], angles: [0.0, 180.0, 0.0], fov: 15.0, far: 2000.0 };
        let base = HeroAbility {
            id: "test".into(),
            name: "Test".into(),
            activity: None,
            clip: None,
            cast_point: 0.3,
            duration: 2.0,
            channelled: false,
            directional: true,
            radius: 110.0,
            zoom_out: 1.5,
            effects: vec![mm_core::hero_abilities::AbilityEffect {
                path: "particles/x.vpcf".into(),
                moment: 0.3,
                until: None,
                placement: mm_core::hero_abilities::Placement::Target,
                travel: 0.0,
                points: vec![],
            }],
        };
        let (cam, turn) = ability_framing(&home, &base);
        assert!(cam.position[0] > home.position[0] + 300.0, "pulled back: {:?}", cam.position);
        assert!(cam.position[1] > 40.0, "shifted right to frame target: {:?}", cam.position);
        assert!(turn > 1.0, "hero turned toward screen-right: {turn}");

        let radial = HeroAbility { directional: false, ..base };
        let (cam_r, turn_r) = ability_framing(&home, &radial);
        assert!(cam_r.position[0] > home.position[0] + 300.0);
        assert!(cam_r.position[1].abs() < 1e-4, "{:?}", cam_r.position);
        assert_eq!(turn_r, 0.0);
    }
}
