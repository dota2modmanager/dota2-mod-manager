//! The hero's live 3D view on the Items screen (renderer/catalog/preview3d/GamePreview.tsx,
//! game-view.ts, stage-tools.tsx). The renderer is mm-render, which draws with the shaders of the
//! player's own Dota 2 through Vulkan. A thread of its own holds the Vulkan device and the dressed
//! hero and answers one request at a time, so the window never waits on a frame: the next frame is
//! asked for only after the last has come, at 60 a second at most, and only while the stage is on
//! screen. The frame is made into a GPUI image on that thread too. There is one stage: the window
//! shows one subject at a time, and stage3d.rs puts the others on it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::{mpsc::channel as channel_of_beats, oneshot};
use futures::StreamExt;
use gpui::{canvas, div, img, prelude::*, px, AnyElement, Context, FocusHandle, FontWeight, MouseButton, ObjectFit, RenderImage, Window};
use mm_core::hero_abilities::HeroAbility;
use mm_core::hero_companions::Beside;
use mm_core::model_loadout::{drawn, Turn, Turns, RARE};
use mm_render::gems::Gem;
use mm_render::map::MapShot;
use serde_json::{json, Value};

use super::hero3d_model::{
    activity_word, follow, frame_size, motion_labels, next_wake, GameCamera, Keys, Named, Orbit, BEAT, TILT_PER_PX, TURN_PER_PX,
};
use super::thumb3d::Thumb;
use super::widgets::{btn, Btn, Choice, Size};
use crate::item_choice::option_of;
use crate::item_gems::{gem_of, gem_set_of};
use crate::theme::*;
use crate::icons::icon;
use crate::{Shell, L};

/// How long a stage may go undrawn before its session is closed (the page was left).
const GONE_AFTER: Duration = Duration::from_millis(400);

/// The most the particles go on by in one frame, in seconds.
const LONGEST_STEP: f32 = 0.05;

/// How long the shaders stay read with no hero open: they hold some hundred megabytes.
const KEPT: Duration = Duration::from_secs(60);

/// Why the stage is empty when the player can do something about it (Shell::stage3d_why).
const NO_SHADERS: &str = "the game's Vulkan shaders are not installed (a free add-on of Dota 2 on Steam)";
const NO_VULKAN: &str = "no Vulkan on this machine";

/// What the app is run with to open Vulkan and leave (`vulkan_survives`).
pub const PROBE: &str = "--gpu-probe";

/// Opens Vulkan in a process of its own first: MoltenVK aborts on some Macs' GPUs instead of
/// refusing them, and a broken Linux driver crashes, either of which would take the app along.
fn vulkan_survives() -> Result<(), String> {
    if cfg!(windows) {
        return Ok(());
    }
    let run = || std::process::Command::new(std::env::current_exe()?).arg(PROBE).output();
    match run() {
        // a refusal is an ordinary exit, and opening it here says why
        Ok(out) if out.status.code().is_none() => Err(format!("{NO_VULKAN}: its driver crashed ({})", out.status)),
        Ok(_) => Ok(()),
        Err(e) => {
            log::warn!("render3d: no process to try Vulkan in: {e}");
            Ok(())
        }
    }
}

/// Where the add-on is switched on: it has no page in the store.
const DOTA_ON_STEAM: &str = "steam://gameproperties/570";

/// A view that stopped by itself is opened again, but not more often than this: a driver that was
/// updated or reset takes the device away once, a broken one takes it every time.
const REOPEN_AFTER: Duration = Duration::from_secs(20);

/// The stage's motion list among the window's dropdowns.
const MOTIONS: &str = "hero3dMotion";
/// And the models of a mod that has more of them than buttons would fit.
const MODELS: &str = "hero3dModel";
/// The hero's forms and creatures.
const CREATURES: &str = "hero3dCreature";
const TABS: usize = 6;

pub struct Motion {
    pub name: String,
    pub label: String,
    pub length: f32,
    /// It has an end, and starts over there: it was picked to be looked at.
    pub once: bool,
    /// Present when this entry is a hero ability (effects loaded lazily on selection).
    pub ability: Option<HeroAbility>,
}

/// Who stands on the stage.
#[derive(Debug)]
pub(super) enum Subject {
    Hero {
        hero: String,
        slots: Vec<Value>,
        gems: Vec<Gem>,
        /// The recolour window's colours; None for the recolour he has on.
        paint: Option<Paint>,
        who: Who,
        #[expect(dead_code, reason = "read through Debug: the core reads these itself, so only their change matters")]
        kept: Kept,
    },
    /// A hero in the game's own items with a mod's files in them.
    Mod { category: String, file: String, hero: String, who: Who },
    /// One of the models of a mod of the world.
    Prop { category: String, file: String, index: usize },
    /// An effect with changes in it; `play` tells one playing of it from the next.
    Effect {
        path: String,
        edits: Value,
        #[expect(dead_code, reason = "read through Debug, which is how one subject is told from another")]
        play: u32,
    },
    /// The map (map_window.rs), the game's own or in a terrain and trees of the catalog.
    Map(mm_core::owner_preview3d::MapLook),
}

/// Who of the hero's page is on it: himself, or one of his forms and creatures in his place.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Who {
    #[default]
    Hero,
    /// The first of those there are.
    First,
    /// The one this slot of the item builder dresses; the hero when it is a slot of his own.
    Slot(String),
    /// By `Beside::of`.
    Creature(String),
}

impl Shell {
    /// Whether the 3D view is making what it was asked for.
    pub(super) fn hero3d_opening(&self) -> bool {
        self.hero3d.status == Status::Opening
    }
}

impl Who {
    /// His place among `all`; None for the hero.
    fn among(&self, all: &[Beside]) -> Option<usize> {
        match self {
            Who::Hero => None,
            Who::First => (!all.is_empty()).then_some(0),
            Who::Slot(slot) => all.iter().position(|b| b.slot == *slot),
            Who::Creature(of) => all.iter().position(|b| b.of == *of),
        }
    }
}

/// The creatures as the list names them: by the game's word, or by their model where it has none,
/// with a number where two are called the same.
fn creature_names(all: &[Beside]) -> Vec<(String, String)> {
    let name = |b: &Beside| Some(b.label.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| model_name(&b.model));
    let names: Vec<String> = all.iter().map(name).collect();
    let numbered = |i: usize| {
        let same = |to: usize| names[..to].iter().filter(|n| **n == names[i]).count();
        if same(names.len()) > 1 { format!("{} {}", names[i], same(i) + 1) } else { names[i].clone() }
    };
    all.iter().enumerate().map(|(i, b)| (b.of.clone(), numbered(i))).collect()
}

/// What the core reads of the hero on its own when it opens them: what each slot wears (item, effect
/// key, the item it is drawn instead of), the hero's own pedestal and the recolour he has on.
#[derive(Debug)]
pub(super) struct Kept {
    #[expect(dead_code)]
    worn: Vec<(Option<String>, Option<String>, String, String)>,
    #[expect(dead_code)]
    pedestal: (Option<String>, i64, bool),
    #[expect(dead_code)]
    painted: Vec<String>,
    /// The mods that are on: he stands in their files.
    #[expect(dead_code)]
    mods: Vec<String>,
}

fn kept_of(sh: &Shell, hero: &str) -> Kept {
    let worn = |data: &crate::items_data::ItemsData| {
        let slots = data.hero(hero).map_or(&[][..], |h| &h.all);
        slots.iter().filter_map(|&i| data.slots.get(i)).map(|s| (s.picked.clone(), s.in_dota.clone(), s.picked_effect.clone(), s.picked_target.clone())).collect()
    };
    let st = &sh.settings;
    Kept {
        worn: sh.items.as_ref().map(worn).unwrap_or_default(),
        pedestal: (st.pedestals.get(hero).cloned(), st.pedestal_heights.get(hero).copied().unwrap_or(0), st.pedestal_hide_base),
        painted: sh.installed.iter().flat_map(|m| &m.paints).filter(|p| p.0 == hero).map(|p| p.1.clone()).collect(),
        mods: sh.installed.iter().filter(|m| m.enabled).map(|m| m.id.clone()).collect(),
    }
}

/// The colours of the recolour window (paint.rs), as it would send them to be installed.
#[derive(Debug)]
pub(super) struct Paint {
    pub values: BTreeMap<String, String>,
    pub worn: Vec<String>,
    /// How many times a drawing on his textures was saved. Looks are compared as `Debug` prints them.
    #[expect(dead_code)]
    pub art: u64,
}

impl Subject {
    /// Who it is, whatever they wear: while this is the same, the view stays.
    fn name(&self) -> String {
        match self {
            Subject::Hero { hero, .. } => hero.clone(),
            Subject::Mod { category, file, .. } => format!("{category}/{file}"),
            Subject::Prop { category, file, index } => format!("{category}/{file} {index}"),
            Subject::Effect { path, .. } => path.clone(),
            Subject::Map(_) => "map".into(),
        }
    }
}

/// What is around the picture of a stage.
pub(super) struct Look {
    /// What is said while it opens.
    pub note: String,
    /// The picture it stands in for fills the stage.
    pub cover: bool,
}

pub(super) struct Opened {
    /// How wide a stage has to be, in heights; None for a hero, whom the game itself frames.
    wide: Option<f32>,
    /// How far below the middle a creature stands, in halves of the height.
    low: f32,
    camera: GameCamera,
    motions: Vec<Motion>,
    page: Page,
    missing: Vec<String>,
    /// The models there are to pick from, and which of them this is.
    models: (Vec<String>, usize),
    /// It drew nothing a person would see.
    empty: bool,
    /// The hero's forms and creatures, by `Beside::of` with their names, and which of them this is.
    creatures: (Vec<(String, String)>, Option<usize>),
    /// It is the map, which the game's camera looks at from above.
    map: bool,
}

pub(super) struct Shot {
    clip: String,
    seconds: f32,
    turn: f32,
    ability_seconds: Option<f32>,
    size: (u32, u32),
    position: [f32; 3],
    angles: [f32; 3],
    /// The map's camera, the materials not drawn and the weather's key, in place of the rest.
    map: Option<MapFrame>,
}

/// What a frame of the map takes: its camera, the materials not drawn, the weather's key.
type MapFrame = (MapShot, Arc<BTreeSet<String>>, Option<Arc<str>>);

pub(super) enum Job {
    /// The shaders most heroes need, ahead of the first one.
    Prepare,
    Open { subject: Subject, reply: oneshot::Sender<Result<Opened, String>> },
    /// Load (or clear) one chosen ability's particle effects on demand.
    Ability { ability: Option<HeroAbility> },
    Frame { shot: Shot, reply: oneshot::Sender<Result<Arc<RenderImage>, String>> },
    /// What lies under a pixel of the map's frame (the live mode, MM_MAP_LIVE), written to its folder.
    Pick { frame: MapFrame, x: f32, y: f32, reply: oneshot::Sender<Result<String, String>> },
    /// A small picture (thumb3d.rs), drawn when nothing else is asked for.
    Picture { thumb: Thumb, reply: oneshot::Sender<Result<Option<Vec<u8>>, String>> },
    Close,
}

#[derive(Default, PartialEq)]
enum Status {
    #[default]
    Idle,
    Opening,
    Shown,
    Failed(String),
}

/// What the hero does on the page while no motion is picked, with how long each lasts.
#[derive(Default)]
struct Page {
    entrance: Option<(String, f32)>,
    stands: Vec<(Turn, f32)>,
    rares: Vec<(Turn, f32)>,
}

impl Page {
    fn read(turns: &Turns, length: impl Fn(&str) -> Option<f32>) -> Page {
        // one with no length would be over at once, again and again
        let long = |name: &str| length(name).filter(|l| *l > 0.1);
        let all = |of: &[Turn]| of.iter().filter_map(|t| Some((t.clone(), long(&t.name)?))).collect::<Vec<_>>();
        Page {
            entrance: turns.entrances.first().and_then(|t| Some((t.name.clone(), long(&t.name)?))),
            stands: all(&turns.stands),
            rares: all(&turns.rares),
        }
    }

    fn has(&self, name: &str) -> bool {
        self.stands.iter().chain(&self.rares).any(|(t, _)| t.name == name)
            || self.entrance.as_ref().is_some_and(|(n, _)| n == name)
    }

    /// What comes when one of them is over, by two throws of the dice.
    fn next(&self, dice: [f64; 2]) -> Option<(&str, f32)> {
        let rare = dice[0] < RARE && !self.rares.is_empty() && !self.stands.is_empty();
        let (turn, long) = drawn(if rare { &self.rares } else { &self.stands }, |(t, _)| t.weight, dice[1])?;
        Some((&turn.name, *long))
    }
}

#[derive(Default)]
pub struct Hero3d {
    jobs: Option<Sender<Job>>,
    status: Status,
    /// When a view that had stopped was last opened again.
    reopened: Option<Instant>,
    /// who is open or opening, and the look's signature
    want: Option<(String, String)>,
    /// Another hero than the one before, who has not been seen yet.
    fresh: bool,
    generation: u64,
    orbit: Option<Orbit>,
    home_camera: Option<mm_render::stage::Camera>,
    ability_blend: f32,
    last_ability: Option<HeroAbility>,
    motions: Vec<Motion>,
    motion: String,
    motion_from: Option<Instant>,
    page: Page,
    /// What he does of the page while no motion is picked, and until when, from `motion_from`.
    doing: Option<(String, f32)>,
    missing: Vec<String>,
    models: (Vec<String>, usize),
    empty: bool,
    /// Who the player asked to see, of whose page and with what open next to it.
    wants: Option<(String, super::ItemView, Who)>,
    /// Who the view was opened for last.
    who: Who,
    creatures: (Vec<(String, String)>, Option<usize>),
    prepared: bool,
    keys: Keys,
    focus: Option<FocusHandle>,
    frame: Option<Arc<RenderImage>>,
    /// pictures painted since a moment, told to the log once a second, and the last of them
    painted: Option<(Instant, u32)>,
    last_painted: Option<gpui::ImageId>,
    /// frames the window no longer shows, to be given back to the window's atlas
    stale: Vec<Arc<RenderImage>>,
    waiting: bool,
    touched: Option<Instant>,
    /// since when the window has been behind another (rest.rs)
    rested: Option<Instant>,
    ticking: bool,
    /// the last wake of the loop
    woke: Option<Instant>,
    /// when the frame being drawn was asked for
    asked: Option<Instant>,
    yaw: f32,
    /// Where the hand has turned him to. He is shown at `yaw`, on his way there.
    yaw_to: f32,
    /// The camera is let go on the hero's own page, where the game holds it (`Orbit::look_around`).
    look_around: bool,
    /// What stands there has a page of the game's, and `look_around` is offered.
    held_page: bool,
    /// the button held on the stage and where the pointer was
    held: Option<(MouseButton, f32, f32)>,
    size: (f32, f32),
    /// Where the stage's top left lies in the window.
    origin: (f32, f32),
    scale: f32,
    /// The map's camera while the map is open.
    pub(super) map: Option<MapShot>,
    /// The materials of the map the window takes away (map_window.rs).
    pub(super) map_hidden: Arc<BTreeSet<String>>,
    /// The weather the map stands in (map_window.rs), whose zones' light it takes; none the everyday.
    pub(super) map_weather: Option<Arc<str>>,
}

impl Hero3d {
    /// Has him do the next thing of the page when the last is over, unless a motion is picked.
    fn go_on(&mut self) {
        let Some(from) = self.motion_from.filter(|_| self.motion.is_empty()) else { return };
        let until = self.doing.as_ref().map_or(0., |(_, until)| *until);
        if from.elapsed().as_secs_f32() < until {
            return;
        }
        let mut dice = crate::item_looks::dice();
        let Some((name, long)) = self.page.next([dice(), dice()]) else {
            // he only stands: his one clip goes round by itself
            if self.doing.take().is_some() {
                self.motion_from = Some(Instant::now());
            }
            return;
        };
        if self.doing.as_ref().is_some_and(|(was, _)| was == name) {
            // the same again goes on, so his cloak does not start anew
            self.doing = Some((name.into(), until + long));
        } else {
            self.doing = Some((name.into(), long));
            self.motion_from = Some(Instant::now());
        }
    }

    /// `RUST_LOG=mm_gpui=debug` tells how many pictures a second the window paints.
    fn count_painted(&mut self, id: gpui::ImageId) {
        if self.last_painted.replace(id) == Some(id) {
            return;
        }
        let (since, n) = self.painted.get_or_insert_with(|| (Instant::now(), 0));
        *n += 1;
        let passed = since.elapsed().as_secs_f32();
        if passed >= 1. {
            log::debug!("render3d: {:.0} pictures a second", *n as f32 / passed);
            self.painted = None;
        }
    }
}

/// The slots of the hero as render3d:open takes them (views/item-drafts.ts heroPreview): each with
/// its stock item, and what is being tried on: the choice waiting on it. A persona's slots too, which dress its body.
fn slots_of(sh: &Shell, hero: &str) -> Vec<Value> {
    let Some(data) = sh.items.as_ref() else { return vec![] };
    let Some(h) = data.hero(hero) else { return vec![] };
    let waiting = sh.items_ui.drafts.waiting(data, &h.slots);
    h.slots
        .iter()
        .filter_map(|&i| {
            let s = data.slots.get(i)?;
            if s.ability_fx {
                return None;
            }
            let own = s.target_id.as_deref()?;
            let mut v = json!({ "slot": s.slot, "stock": own });
            if sh.items_view == super::ItemView::Slot(i) && s.form != 0 {
                v["form"] = json!(s.form);
            }
            let mut instead = s.picked_target.as_str();
            if let Some(p) = waiting.iter().find(|p| p["slot"] == s.slot.as_str()) {
                let mut try_on = json!({ "itemId": p["itemId"], "effectId": p["effectId"].as_str().unwrap_or("") });
                if let Some(t) = p.get("targetItemId") {
                    try_on["targetItemId"] = t.clone();
                }
                instead = p["targetItemId"].as_str().unwrap_or("");
                v["tryOn"] = try_on;
            }
            if !instead.is_empty() {
                v["stock"] = json!(instead);
            }
            Some(v)
        })
        .collect()
}

/// The gems on what the hero wears, in the colours the gems tab shows.
fn gems_of(sh: &Shell, hero: &str) -> Vec<Gem> {
    let Some(data) = sh.items.as_ref() else { return vec![] };
    let Some(h) = data.hero(hero) else { return vec![] };
    let worn = |&i: &usize| {
        let s = data.slots.get(i)?;
        let set = gem_set_of(&option_of(s, &sh.items_ui.drafts.of(s).item)?.name)?;
        let color = sh.gem_now(hero, set);
        Some(Gem { set: set.into(), color, stock: color == gem_of(set) })
    };
    h.slots.iter().filter_map(worn).collect()
}

/// Reads a file of the game by its path.
type ReadGame = Box<dyn Fn(&str) -> Option<Vec<u8>>>;

/// RGBA rows into the BGRA a GPUI image takes. There is the hero's background behind everything, so
/// the picture is solid whatever the materials leave in its alpha.
fn to_image(w: u32, h: u32, mut px: Vec<u8>) -> Result<Arc<RenderImage>, String> {
    mm_render::bgra_solid(&mut px);
    let buf = image::RgbaImage::from_raw(w, h, px).ok_or("the frame has the wrong size")?;
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

/// What the renderer reads of the game whoever the hero is.
struct Shop {
    shaders: Vec<mm_core::vpk::Index>,
    /// The engine's own files: some effects take a picture from there.
    engine: Option<mm_core::vpk::Index>,
    material_system: Vec<u8>,
}

impl Shop {
    fn open(game: &Path) -> Result<Shop, String> {
        let pak = game.join("dota/shaders_vulkan_dir.vpk");
        let mut shaders = vec![mm_core::vpk::Index::open(&pak).map_err(|_| NO_SHADERS)?];
        shaders.extend(mm_core::vpk::Index::open(&game.join("core/shaders_vulkan_dir.vpk")).ok());
        let libraries = [
            "bin/win64/materialsystem2.dll",
            "bin/linuxsteamrt64/libmaterialsystem2.so",
            "bin/osx64/libmaterialsystem2.dylib",
        ];
        let library = libraries.iter().map(|p| game.join(p)).find(|p| p.is_file()).ok_or("no materialsystem2")?;
        let engine = mm_core::vpk::Index::open(&game.join("core/pak01_dir.vpk")).ok();
        Ok(Shop { shaders, engine, material_system: std::fs::read(library).map_err(|e| e.to_string())? })
    }

    fn engine(&self, path: &str) -> Option<Vec<u8>> {
        self.engine.as_ref()?.read(path).ok().flatten()
    }

    fn shader(&self, path: &str) -> Option<Vec<u8>> {
        self.shaders.iter().find_map(|pak| pak.read(path).ok().flatten())
    }
}

/// Files and appearance state kept for the currently open hero so an ability chosen later can
/// load its particle effects lazily without reopening the hero.
struct HeroFiles {
    read: ReadGame,
    gems: Vec<Gem>,
    painted: Option<mm_core::hero_paint_service::Painted>,
}

/// What the thread of the 3D view holds.
#[derive(Default)]
pub(super) struct Workshop {
    shop: Option<Shop>,
    gpu: Option<Arc<mm_render::Gpu>>,
    library: mm_render::library::Library,
    viewer: Option<mm_render::viewer::Viewer>,
    hero_files: Option<HeroFiles>,
    map: Option<mm_render::map::MapViewer>,
    /// The light of the map's zones, each weather's (owner_preview3d::map_light), the weather the
    /// map is lit by now, and when it opened: its clouds drift from then.
    map_light: (serde_json::Value, Option<Option<Arc<str>>>, Option<Instant>),
    /// What can be painted on the hero of the recolour window, and who and what they wear.
    layers: Option<((String, Vec<String>), mm_core::owner_preview3d::PaintLayers)>,
}

impl Workshop {
    fn prepare(&mut self, owner: &mm_core::owner::Owner) -> Result<(), String> {
        if self.shop.is_none() {
            let game = owner.core().game().ok_or("Dota 2 not found")?;
            self.shop = Some(Shop::open(&game)?);
        }
        if self.gpu.is_none() {
            vulkan_survives()?;
            self.gpu = Some(Arc::new(mm_render::Gpu::open().map_err(|e| e.to_string())?));
        }
        let shop = self.shop.as_ref().ok_or("closed")?;
        let files = mm_render::assembly::Files {
            game: &|_| None,
            shaders: &|p| shop.shader(p),
            material_system: &shop.material_system,
        };
        self.library.prepare(&files);
        Ok(())
    }

    /// Someone dressed and ready to be drawn, with what they wear read by `read`.
    pub(super) fn look_at(
        &mut self,
        owner: &mm_core::owner::Owner,
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
        dress: impl FnOnce(&mm_render::assembly::Files) -> mm_render::loadout::Dress,
    ) -> Result<mm_render::viewer::Viewer, String> {
        self.prepare(owner)?;
        let shop = self.shop.as_ref().ok_or("closed")?;
        let gpu = self.gpu.clone().ok_or("closed")?;
        let files = mm_render::assembly::Files {
            game: &|p| read(p).or_else(|| shop.engine(p)),
            shaders: &|p| shop.shader(p),
            material_system: &shop.material_system,
        };
        let dress = dress(&files);
        mm_render::viewer::Viewer::open(gpu, &files, &mut self.library, &dress).map_err(|e| e.to_string())
    }

    fn open(&mut self, owner: &mm_core::owner::Owner, subject: &Subject) -> Result<Opened, String> {
        use mm_core::owner::{owner_mod_look, owner_preview3d};
        use mm_render::{gems::with_gems, loadout, paint::with_paint, prop, viewer::Viewer};
        self.viewer = None;
        self.hero_files = None;
        self.map = None;
        if let Subject::Map(look) = subject {
            return self.open_map(owner, look);
        }
        let started = Instant::now();
        self.prepare(owner)?;
        let prepared = started.elapsed();
        let read: ReadGame;
        let (mut plan, mut props, mut gems, mut models) = (None, (vec![], vec![]), &[][..], (vec![], 0));
        let (mut painted, mut near, mut who) = (None, vec![], &Who::Hero);
        match subject {
            Subject::Hero { hero, slots, gems: set, paint, who: asked, .. } => {
                if let Some(Paint { values, worn, .. }) = paint {
                    let of = (hero.clone(), worn.clone());
                    if self.layers.as_ref().is_none_or(|l| l.0 != of) {
                        let layers = owner_preview3d::paint_layers_for(owner, hero, &json!(worn))?;
                        self.layers = Some((of, layers));
                    }
                    let colors = values.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                    painted = self.layers.as_ref().map(|(_, l)| l.painted(&colors)).transpose()?;
                } else {
                    self.layers = None;
                }
                let owner_preview3d::StagedHero { plan: staged, beside: all, files } =
                    owner_preview3d::staged_for(owner, hero, slots, paint.is_some())?;
                (plan, gems, near, who) = (Some(staged), set, all, asked);
                read = Box::new(move |p| files.read(p));
            }
            Subject::Mod { category, file, hero, who: asked } => {
                let (staged, creatures, files) = owner_mod_look::staged_mod(owner, category, file, hero)?;
                (plan, near, who) = (Some(staged), creatures, asked);
                read = Box::new(move |p| files.read(p));
            }
            Subject::Prop { category, file, index } => {
                let (staged, files) = owner_mod_look::staged_prop(owner, category, file, *index)?;
                (props, models) = ((staged.models, staged.particles), (staged.groups, staged.index));
                read = Box::new(move |p| files.read(p));
            }
            Subject::Effect { path, edits, .. } => {
                let (defs, pak) = effect_of(owner, path, edits)?;
                props.1 = defs;
                read = Box::new(move |p| pak.read(p).ok().flatten());
            }
            Subject::Map(_) => return Err("the map opens on its own".into()),
        }
        let planned = started.elapsed();
        let shop = self.shop.as_ref().ok_or("closed")?;
        let gpu = self.gpu.clone().ok_or("closed")?;
        let files = mm_render::assembly::Files {
            game: &|p| read(p).or_else(|| shop.engine(p)),
            shaders: &|p| shop.shader(p),
            material_system: &shop.material_system,
        };
        let library = &mut self.library;
        let shown = who.among(&near);
        // his own body, once the creature has his place
        let mut body = String::new();
        if let (Some(b), Some(hero)) = (shown.map(|i| &near[i]), plan.as_mut()) {
            let alone = mm_core::hero_companions::alone(hero, b, files.game);
            body = std::mem::replace(hero, alone).body;
        }
        let mut turns = Turns::default();
        let viewer = with_gems(&files, gems, |files| {
            with_paint(files, painted.as_ref(), |files| {
                let mut dress = match (&plan, shown) {
                    (Some(plan), Some(i)) => loadout::creature(plan, &near[i], &body, files),
                    (Some(plan), None) => loadout::dress(plan, &near, files, gems),
                    (None, _) => prop::dress(&props.0, &props.1, files),
                };
                // one of the ways he comes in, as the effects of them all would be many
                let all = std::mem::take(&mut dress.turns.entrances);
                dress.turns.entrances.extend(drawn(&all, |t| t.weight, crate::item_looks::dice()()).cloned());
                turns = dress.turns.clone();
                Viewer::open(gpu, files, library, &dress)
            })
        });
        let viewer = viewer.map_err(|e| e.to_string())?;
        let name = subject.name();
        for (why, n) in viewer.undrawn() {
            log::info!("render3d: {name}: {n} not drawn: {why}");
        }
        let clips = plan.as_ref().map(|p| p.motions.as_slice()).unwrap_or_default();
        let hero_id = match subject {
            Subject::Hero { hero, .. } | Subject::Mod { hero, .. } if shown.is_none() => Some(hero.as_str()),
            _ => None,
        };
        let abilities: Vec<HeroAbility> = hero_id
            .and_then(|hero| {
                let script = read(&format!("scripts/npc/heroes/{hero}.txt"))?;
                let pak = owner_preview3d::game_files(owner)?;
                let parsed = mm_core::hero_abilities::parse_hero_script(&script);
                let short = hero.strip_prefix("npc_dota_hero_").unwrap_or(hero);
                let folder = parsed.particle_folder.unwrap_or_else(|| format!("particles/units/heroes/hero_{short}"));
                let by_folder = mm_core::hero_abilities::cached_hero_particle_paths(&pak);
                let folder_paths: Vec<&str> =
                    by_folder.get(&folder).map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
                let titles = mm_core::hero_abilities::cached_ability_titles(
                    &|p| read(p),
                    mm_core::i18n::lang().code(),
                );
                Some(mm_core::hero_abilities::list_hero_abilities(
                    hero,
                    &script,
                    clips,
                    &|p| pak.has(p),
                    &folder_paths,
                    &|id| titles.get(id).cloned(),
                ))
            })
            .unwrap_or_default();
        let named: Vec<Named> =
            clips.iter().map(|m| Named { name: m.name.clone(), act: m.act.clone(), mods: m.mods.clone() }).collect();
        let claimed: BTreeSet<&str> = abilities.iter().filter_map(|a| a.clip.as_deref()).collect();
        let mut motions = Vec::new();
        let mut inserted_abilities = false;
        let push_abilities = |out: &mut Vec<Motion>| {
            for ab in &abilities {
                out.push(Motion {
                    name: format!("ability:{}", ab.id),
                    label: ab.name.clone(),
                    length: ab.duration,
                    once: true,
                    ability: Some(ab.clone()),
                });
            }
        };
        for (m, label) in clips.iter().zip(motion_labels(&named, &activity_word)) {
            if !abilities.is_empty() && !inserted_abilities && matches!(m.group, "ability" | "emote" | "other") {
                push_abilities(&mut motions);
                inserted_abilities = true;
            }
            if !abilities.is_empty() {
                if claimed.contains(m.name.as_str()) {
                    continue;
                }
                if m.group == "ability" && !m.act.starts_with("ACT_DOTA_GENERIC_CHANNEL") {
                    continue;
                }
            }
            // a name no file of the hero has a clip for is left out
            if let Some(length) = viewer.length(&m.name) {
                motions.push(Motion { name: m.name.clone(), label, length, once: m.once, ability: None });
            }
        }
        if !abilities.is_empty() && !inserted_abilities {
            push_abilities(&mut motions);
        }
        let c = viewer.camera();
        let opened = Opened {
            camera: GameCamera { position: c.position, angles: c.angles, fov: c.fov },
            motions,
            page: Page::read(&turns, |name| viewer.length(name)),
            missing: viewer.missing().to_vec(),
            models,
            empty: viewer.is_empty(),
            creatures: (creature_names(&near), shown),
            wide: viewer.wide(),
            low: viewer.low(),
            map: false,
        };
        log::info!(
            "render3d: {name} opened in {} ms (shaders {}, plan {})",
            started.elapsed().as_millis(),
            prepared.as_millis(),
            (planned - prepared).as_millis()
        );
        self.viewer = Some(viewer);
        if hero_id.is_some() {
            self.hero_files = Some(HeroFiles { read, gems: gems.to_vec(), painted });
        }
        Ok(opened)
    }

    fn set_ability(&mut self, ability: Option<&HeroAbility>) -> Result<(), String> {
        use mm_render::{gems::with_gems, paint::with_paint};
        let Some(viewer) = self.viewer.as_mut() else { return Ok(()) };
        let Some(shop) = self.shop.as_ref() else { return Ok(()) };
        let Some(hf) = self.hero_files.as_ref() else { return Ok(()) };
        let files = mm_render::assembly::Files {
            game: &|p| (hf.read)(p).or_else(|| shop.engine(p)),
            shaders: &|p| shop.shader(p),
            material_system: &shop.material_system,
        };
        let library = &mut self.library;
        with_gems(&files, &hf.gems, |files| {
            with_paint(files, hf.painted.as_ref(), |files| viewer.set_ability(files, library, ability))
        })
        .map_err(|e| e.to_string())
    }

    /// The map's light copy on the GPU: it needs Vulkan. Its standing effects (flames, fireflies,
    /// the river's foam) need the game's shaders too; without them it opens with none.
    fn open_map(&mut self, owner: &mm_core::owner::Owner, look: &mm_core::owner_preview3d::MapLook) -> Result<Opened, String> {
        let started = Instant::now();
        if self.gpu.is_none() {
            vulkan_survives()?;
            self.gpu = Some(Arc::new(mm_render::Gpu::open().map_err(|e| e.to_string())?));
        }
        let gpu = self.gpu.clone().ok_or("closed")?;
        let (bytes, lights) = mm_core::owner_preview3d::map_world(owner, look)?;
        if let Err(e) = self.prepare(owner) {
            log::warn!("render3d: the map's effects are off: {e}");
        }
        let game = owner.core().game();
        let pak = game.and_then(|g| mm_core::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).ok());
        let viewer = match (self.shop.as_ref(), pak) {
            (Some(shop), Some(pak)) => {
                let files = mm_render::assembly::Files {
                    game: &|p| pak.read(p).ok().flatten().or_else(|| shop.engine(p)),
                    shaders: &|p| shop.shader(p),
                    material_system: &shop.material_system,
                };
                let placed = &lights["plain"]["world_effects"];
                mm_render::map::MapViewer::open_with_effects(gpu.clone(), &bytes, Some((&files, placed))).or_else(|e| {
                    log::warn!("render3d: the map's effects failed, opening it without: {e}");
                    mm_render::map::MapViewer::open(gpu, &bytes)
                })
            }
            _ => mm_render::map::MapViewer::open(gpu, &bytes),
        }
        .map_err(|e| e.to_string())?;
        log::info!(
            "render3d: {look:?} opened in {} ms, {} draws, effects {:?}",
            started.elapsed().as_millis(),
            viewer.draws(),
            viewer.effect_counts()
        );
        self.map = Some(viewer);
        self.map_light = (lights, None, Some(Instant::now()));
        Ok(Opened {
            wide: None,
            low: 0.,
            camera: GameCamera { position: [0.; 3], angles: [0.; 3], fov: 60. },
            motions: vec![],
            page: Page::default(),
            missing: vec![],
            models: (vec![], 0),
            empty: false,
            creatures: Default::default(),
            map: true,
        })
    }

    /// What lies under `x`, `y` of the map's frame: written with the camera and the frame, a cross on
    /// it, to the live folder as pick.json and pick.png; told back in a line.
    fn pick(&mut self, (map, hidden, weather): MapFrame, x: f32, y: f32) -> Result<String, String> {
        let viewer = self.map.as_mut().ok_or("closed")?;
        let folder = viewer.live_folder().ok_or("not live")?.to_path_buf();
        viewer.hide(&hidden);
        let seconds = self.map_light.2.map_or(0., |t| t.elapsed().as_secs_f32());
        let shot = MapShot { seconds, ..map };
        let picked = viewer.pick(&shot, x, y).map_err(|e| e.to_string())?;
        let mut pixels = viewer.frame(&shot).map_err(|e| e.to_string())?;
        let (w, h) = (shot.width as i32, shot.height as i32);
        for d in -12i32..=12 {
            for (px, py) in [(x as i32 + d, y as i32), (x as i32, y as i32 + d)] {
                if d.abs() > 3 && (0..w).contains(&px) && (0..h).contains(&py) {
                    let at = ((py * w + px) * 4) as usize;
                    pixels[at..at + 4].copy_from_slice(&[255, 0, 255, 255]);
                }
            }
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        let _ = std::fs::create_dir_all(&folder);
        // each pick is kept: picks.jsonl and pick-<n>.png, pick.png the newest
        let n = std::fs::read_to_string(folder.join("picks.jsonl")).map_or(0, |t| t.lines().count()) + 1;
        let _ = image::save_buffer(folder.join(format!("pick-{n}.png")), &pixels, shot.width, shot.height, image::ColorType::Rgba8);
        image::save_buffer(folder.join("pick.png"), &pixels, shot.width, shot.height, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
        let said = match &picked {
            Some(p) => format!("{} #{} ({:.0} {:.0} {:.0})", p.material, p.copy, p.game[0], p.game[1], p.game[2]),
            None => "nothing".into(),
        };
        let note = json!({
            "picked": picked,
            "pixel": [x, y],
            "camera": { "target": shot.target, "zoom": shot.zoom, "light": shot.light, "width": shot.width, "height": shot.height },
            "weather": weather.as_deref(),
            "hidden": hidden.iter().collect::<Vec<_>>(),
        });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("picks.jsonl")) {
            use std::io::Write as _;
            let _ = writeln!(f, "{}", json!({ "n": n, "note": &note }));
        }
        std::fs::write(folder.join("pick.json"), serde_json::to_string_pretty(&note).unwrap_or_default()).map_err(|e| e.to_string())?;
        Ok(said)
    }

    fn frame(&mut self, shot: Shot, passed: f32) -> Result<Arc<RenderImage>, String> {
        let (width, height) = shot.size;
        if let Some((map, hidden, weather)) = &shot.map {
            let viewer = self.map.as_mut().ok_or("closed")?;
            viewer.hide(hidden);
            let (lights, lit_by, opened) = &mut self.map_light;
            if lit_by.as_ref() != Some(weather) {
                let look = weather.as_deref().and_then(|w| lights.get(w)).unwrap_or(&lights["plain"]);
                viewer.light(look);
                *lit_by = Some(weather.clone());
            }
            let seconds = opened.map_or(0., |t| t.elapsed().as_secs_f32());
            let pixels = viewer.frame(&MapShot { width, height, seconds, ..*map }).map_err(|e| e.to_string())?;
            return to_image(width, height, pixels);
        }
        let viewer = self.viewer.as_mut().ok_or("closed")?;
        let mut camera = viewer.camera().clone();
        (camera.position, camera.angles) = (shot.position, shot.angles);
        let look = mm_render::viewer::Shot {
            passed,
            clip: Some(shot.clip).filter(|c| !c.is_empty()),
            seconds: shot.seconds,
            turn: shot.turn,
            camera,
            width,
            height,
        };
        let started = Instant::now();
        let pixels = match shot.ability_seconds {
            Some(t) => viewer.frame_ability(&look, t),
            None => viewer.frame(&look),
        }
        .map_err(|e| e.to_string())?;
        let (drawn, converting) = (started.elapsed(), Instant::now());
        let image = to_image(width, height, pixels);
        log::trace!("render3d: frame {width}x{height}: drawn in {} ms, made a picture in {} ms", drawn.as_millis(), converting.elapsed().as_millis());
        image
    }
}

/// The particles of an effect with the editor's changes, and the game's files they are drawn from.
type EffectFiles = (Vec<mm_core::hero_preview_fx::PlannedFx>, Arc<mm_core::vpk::Index>);

fn effect_of(owner: &mm_core::owner::Owner, path: &str, edits: &Value) -> Result<EffectFiles, String> {
    let game = owner.core().game().ok_or("Dota 2 not found")?;
    let pak = mm_core::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
    let answer = owner.invoke("fx:preview", &[json!(path), edits.clone()]).ok_or("no fx:preview")??;
    if let Some(e) = answer["error"].as_str() {
        return Err(e.to_string());
    }
    let planned = |def: &Value| mm_core::hero_preview_fx::PlannedFx { part: -1, def: def.clone() };
    Ok((answer["defs"].as_array().into_iter().flatten().map(planned).collect(), pak))
}

/// A request answered. One that fails, or panics on a file nobody has met yet, costs the view its
/// device and everything on it and not the thread: the next request starts from nothing.
fn answer<T>(shop: &mut Workshop, ask: impl FnOnce(&mut Workshop) -> Result<T, String>) -> Result<T, String> {
    let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ask(shop)));
    let answer = asked.unwrap_or_else(|_| Err("the renderer stopped on this one".into()));
    if answer.is_err() {
        *shop = Workshop::default();
    }
    answer
}

/// The thread that owns Vulkan and the hero.
fn worker(backend: crate::backend::Backend, jobs: std::sync::mpsc::Receiver<Job>) {
    let owner = backend.owner();
    let mut shop = Workshop::default();
    let mut last = Instant::now();
    let mut thumbs = std::collections::VecDeque::new();
    loop {
        let wait = if thumbs.is_empty() { KEPT } else { Duration::ZERO };
        let mut job = match jobs.recv_timeout(wait) {
            Ok(Job::Picture { thumb, reply }) => {
                thumbs.push_back((thumb, reply));
                continue;
            }
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) if !thumbs.is_empty() => {
                if let Some((thumb, reply)) = thumbs.pop_front() {
                    let _ = reply.send(answer(&mut shop, |s| s.picture(&owner, &thumb)));
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                if shop.viewer.is_none() && shop.map.is_none() {
                    shop = Workshop::default();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // only the newest look is worth opening: a colour being picked asks for many
        for next in jobs.try_iter() {
            match next {
                Job::Prepare => {}
                Job::Picture { thumb, reply } => thumbs.push_back((thumb, reply)),
                Job::Pick { frame, x, y, reply } => {
                    let _ = reply.send(answer(&mut shop, |s| s.pick(frame, x, y)));
                }
                Job::Ability { ability } => {
                    if let Err(e) = answer(&mut shop, |s| s.set_ability(ability.as_ref())) {
                        log::warn!("render3d:ability: {e}");
                    }
                }
                next => job = next,
            }
        }
        match job {
            Job::Prepare => {
                if let Err(e) = answer(&mut shop, |s| s.prepare(&owner)) {
                    log::info!("render3d: not prepared: {e}");
                }
            }
            Job::Close => {
                shop.viewer = None;
                shop.hero_files = None;
                shop.map = None;
                crate::give_back_freed_memory();
            }
            Job::Picture { .. } => {}
            Job::Ability { ability } => {
                if let Err(e) = answer(&mut shop, |s| s.set_ability(ability.as_ref())) {
                    log::warn!("render3d:ability: {e}");
                }
            }
            Job::Pick { frame, x, y, reply } => {
                let _ = reply.send(answer(&mut shop, |s| s.pick(frame, x, y)));
            }
            Job::Open { subject, reply } => {
                let _ = reply.send(answer(&mut shop, |s| s.open(&owner, &subject)));
                // the models and textures were read through hundreds of MB of buffers
                crate::give_back_freed_memory();
            }
            Job::Frame { shot, reply } => {
                // the particles go on whatever the hero does, and after a stop from where they were
                let passed = last.elapsed().as_secs_f32().min(LONGEST_STEP);
                last = Instant::now();
                let _ = reply.send(answer(&mut shop, |s| s.frame(shot, passed)));
            }
        }
    }
}

impl Shell {
    pub(super) fn hero3d_send(&mut self, job: Job) {
        let jobs = self.hero3d.jobs.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let backend = self.backend.clone();
            let _ = std::thread::Builder::new().name("hero3d".into()).spawn(move || worker(backend, rx));
            tx
        });
        let _ = jobs.send(job);
    }

    /// The list of heroes is on screen, so one of them may be opened soon.
    pub(super) fn hero3d_prepare(&mut self) {
        if !std::mem::replace(&mut self.hero3d.prepared, true) {
            self.hero3d_send(Job::Prepare);
        }
    }

    /// Opens the hero for the stage, or keeps the open one; a new look on the same hero keeps the view.
    fn hero3d_ensure(&mut self, subject: Subject, cx: &mut Context<Self>) {
        let want = (subject.name(), format!("{subject:?}"));
        if self.hero3d.want.as_ref() == Some(&want) && self.hero3d.status != Status::Idle {
            return;
        }
        if matches!(self.hero3d.status, Status::Failed(_)) && self.hero3d.want.as_ref() == Some(&want) {
            return;
        }
        let same_hero = self.hero3d.want.as_ref().is_some_and(|w| w.0 == want.0);
        // a colour being dragged asks for many looks: one at a time, so that each is seen
        if same_hero && self.hero3d.status == Status::Opening {
            return;
        }
        if !same_hero {
            let old = self.hero3d.frame.take();
            self.hero3d.stale.extend(old);
            self.hero3d.orbit = None;
            self.hero3d.home_camera = None;
            self.hero3d.ability_blend = 0.;
            self.hero3d.last_ability = None;
            self.hero3d.yaw = 0.;
            self.hero3d.motion.clear();
            self.hero3d.doing = None;
            self.hero3d.fresh = true;
            (self.hero3d.yaw_to, self.hero3d.empty) = (0., false);
            self.hero3d.creatures = Default::default();
            self.hero3d.map = None;
        }
        let who = match &subject {
            Subject::Hero { who, .. } | Subject::Mod { who, .. } => who.clone(),
            _ => Who::Hero,
        };
        if std::mem::replace(&mut self.hero3d.who, who.clone()) != who && same_hero {
            // another body: the camera finds its place anew, and its motions are its own
            self.hero3d.orbit = None;
            self.hero3d.home_camera = None;
            self.hero3d.ability_blend = 0.;
            self.hero3d.last_ability = None;
            (self.hero3d.yaw, self.hero3d.yaw_to) = (0., 0.);
            self.hero3d.motion.clear();
            self.hero3d.doing = None;
            self.hero3d.motion_from = None;
        }
        self.hero3d.want = Some(want);
        self.hero3d.generation += 1;
        self.hero3d.status = Status::Opening;
        let generation = self.hero3d.generation;
        let (tx, rx) = oneshot::channel();
        self.hero3d_send(Job::Open { subject, reply: tx });
        let touched_at = Instant::now();
        self.hero3d.touched.get_or_insert(touched_at);
        cx.spawn(async move |this, cx| {
            let r = rx.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| {
                if this.hero3d.generation != generation {
                    return;
                }
                match r {
                    Ok(o) => {
                        this.hero3d.home_camera = Some(mm_render::stage::Camera {
                            position: o.camera.position,
                            angles: o.camera.angles,
                            fov: o.camera.fov,
                            far: 2000.0,
                        });
                        let mut orbit = Orbit::new(o.camera);
                        if let Some(wide) = o.wide {
                            let (w, h) = this.hero3d.size;
                            // a creature has the page of its hero, whose camera never moves
                            orbit = if o.creatures.1.is_some() { orbit.fitted(wide, o.low, w, h) } else { orbit.free(wide, w, h) };
                        }
                        // what the person let go stays so from hero to hero, until it is put back
                        this.hero3d.held_page = !orbit.is_free();
                        if this.hero3d.held_page && this.hero3d.look_around {
                            orbit.look_around(true);
                        }
                        if let Some(now) = this.hero3d.orbit.as_ref().filter(|o| !o.is_home()) {
                            orbit.restore(now.state());
                        }
                        this.hero3d.orbit = Some(orbit);
                        // an item that swaps the body takes the clips of the old one with it
                        if !o.motions.iter().any(|m| m.name == this.hero3d.motion) {
                            this.hero3d.motion.clear();
                        }
                        this.hero3d.motions = o.motions;
                        if let Some(ab) = this
                            .hero3d
                            .motions
                            .iter()
                            .find(|m| m.name == this.hero3d.motion)
                            .and_then(|m| m.ability.clone())
                        {
                            this.hero3d.last_ability = Some(ab.clone());
                            this.hero3d_send(Job::Ability { ability: Some(ab) });
                        }
                        this.hero3d.missing = o.missing;
                        this.hero3d.models = o.models;
                        this.hero3d.empty = o.empty;
                        this.hero3d.creatures = o.creatures;
                        this.hero3d.map = o.map.then(|| this.hero3d.map.unwrap_or(MapShot::start(1, 1)));
                        this.hero3d.status = Status::Shown;
                        this.hero3d.page = o.page;
                        // as the game's page does: a hero comes in once, and only then stands
                        if std::mem::take(&mut this.hero3d.fresh) {
                            this.hero3d.doing = this.hero3d.page.entrance.clone();
                            this.hero3d.motion_from = None;
                        } else if this.hero3d.doing.as_ref().is_some_and(|(name, _)| !this.hero3d.page.has(name)) {
                            this.hero3d.doing = None;
                        }
                        this.hero3d.motion_from.get_or_insert_with(Instant::now);
                        this.hero3d.waiting = false;
                        // nothing is drawn while it opens, which is not the page being left
                        this.hero3d.touched = Some(Instant::now());
                        this.hero3d_tick(cx);
                    }
                    Err(e) => {
                        log::warn!("render3d:open: {e}");
                        this.hero3d.status = Status::Failed(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The frame loop: wakes 60 times a second, and ends (closing the hero) when the stage was not
    /// drawn. The beat comes from a thread that sleeps: the executor's timers are as coarse as the
    /// system's clock, which made 17 frames a second out of 30 on Windows.
    fn hero3d_tick(&mut self, cx: &mut Context<Self>) {
        if self.hero3d.ticking {
            return;
        }
        self.hero3d.ticking = true;
        let (mut beat, mut beats) = channel_of_beats(0);
        let _ = std::thread::Builder::new().name("hero3d-beat".into()).spawn(move || {
            let mut due = Instant::now();
            // a beat the window has not taken yet is enough; the loop's end drops the other side
            while !beat.try_send(()).is_err_and(|e| e.is_disconnected()) {
                due = next_wake(due, Instant::now());
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                if crate::rest::resting() {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        });
        cx.spawn(async move |this, cx| {
            while beats.next().await.is_some() {
                let go = this.update(cx, |this, cx| this.hero3d_step(cx)).unwrap_or(false);
                if !go {
                    break;
                }
            }
        })
        .detach();
    }

    /// The pose goes on from where it stood, and the page counts as drawn until it is drawn anew.
    pub(crate) fn hero3d_rest(&mut self, on: bool) {
        let h = &mut self.hero3d;
        if on {
            h.rested = Some(Instant::now());
        } else if let Some(at) = h.rested.take() {
            h.motion_from = h.motion_from.map(|t| t + at.elapsed());
            h.touched = h.touched.map(|_| Instant::now());
            h.woke = None;
        }
    }

    /// One wake of the loop; false ends it.
    fn hero3d_step(&mut self, cx: &mut Context<Self>) -> bool {
        // the window has nothing to draw anew while someone opens, which is not the page being left
        if self.hero3d.status == Status::Opening {
            return true;
        }
        // behind another window the last frame stays; the first one is still drawn
        if crate::rest::resting() && self.hero3d.frame.is_some() {
            return true;
        }
        // a frame that came late was followed at once (below): the beat just after it is spent
        if self.hero3d.woke.is_some_and(|t| t.elapsed() < BEAT / 2) {
            return true;
        }
        // the live mode (MM_MAP_LIVE) keeps the map open while the window is not looked at, so a
        // shader or a number changed shows as soon as it is
        let live = self.hero3d.map.is_some() && std::env::var_os("MM_MAP_LIVE").is_some();
        let on_screen = live || self.hero3d.touched.is_some_and(|t| t.elapsed() < GONE_AFTER);
        if !on_screen || self.hero3d.status != Status::Shown {
            if on_screen {
                return true;
            }
            self.hero3d.ticking = false;
            if self.hero3d.status != Status::Idle {
                self.hero3d_send(Job::Close);
                self.hero3d.status = Status::Idle;
                self.hero3d.want = None;
                self.hero3d.generation += 1;
                self.hero3d.prepared = false;
                self.hero3d.keys.clear();
                let old = self.hero3d.frame.take();
                self.hero3d.stale.extend(old);
            }
            return false;
        }
        let h = &mut self.hero3d;
        let passed = h.woke.replace(Instant::now()).map_or(0., |t| t.elapsed().as_secs_f32().min(LONGEST_STEP * 2.));
        h.yaw = follow(h.yaw, h.yaw_to, passed);
        if let Some(map) = h.map.as_mut() {
            // the game's camera pans 3000 units a second (dota_camera_speed), Shift twice that
            let (ahead, right) = h.keys.walk();
            let long = (ahead * ahead + right * right).sqrt();
            if long > 0. {
                let step = 3000. * mm_render::map::INCH * if h.keys.fast { 2. } else { 1. } * passed.min(LONGEST_STEP) / long;
                *map = map.moved(ahead * step, right * step);
            }
        }
        // a swing or a spell ends and goes again, until another is picked
        let over = |m: &Motion| m.once && m.name == h.motion && h.motion_from.is_some_and(|t| t.elapsed().as_secs_f32() >= m.length);
        if h.motions.iter().any(over) {
            h.motion_from = Some(Instant::now());
        }
        h.go_on();
        let active_ab = h.motions.iter().find(|m| m.name == h.motion).and_then(|m| m.ability.as_ref());
        let want_blend = if active_ab.is_some_and(|a| !a.effects.is_empty()) { 1. } else { 0. };
        h.ability_blend = follow(h.ability_blend, want_blend, passed);
        if h.waiting || h.size.0 < 1. || h.size.1 < 1. {
            return true;
        }
        let Some(orbit) = h.orbit.as_ref() else { return true };
        let (mut position, angles) = orbit.at();
        let mut turn = h.yaw;
        if h.ability_blend > 0.001
            && let (Some(home), Some(ab)) = (h.home_camera.as_ref(), h.last_ability.as_ref())
        {
            let (ab_cam, ab_turn) = mm_render::loadout::ability_framing(home, ab);
            for k in 0..3 {
                position[k] += (ab_cam.position[k] - home.position[k]) * h.ability_blend;
            }
            turn += ab_turn * h.ability_blend;
        }
        let seconds = h.motion_from.map_or(0., |t| t.elapsed().as_secs_f32());
        let size = frame_size(h.size.0, h.size.1, h.scale);
        let map = h.map.map(|m| (MapShot { width: size.0, height: size.1, ..m }, h.map_hidden.clone(), h.map_weather.clone()));
        let clip = h.doing.as_ref().map_or_else(
            || match active_ab {
                Some(ab) => ab.clip.clone().unwrap_or_default(),
                None => h.motion.clone(),
            },
            |(name, _)| name.clone(),
        );
        let ability_seconds = active_ab.map(|_| seconds);
        let shot = Shot { clip, seconds, turn, ability_seconds, size, position, angles, map };
        h.waiting = true;
        h.asked = Some(Instant::now());
        let generation = h.generation;
        let (tx, rx) = oneshot::channel();
        self.hero3d_send(Job::Frame { shot, reply: tx });
        cx.spawn(async move |this, cx| {
            let r = rx.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| {
                if this.hero3d.generation != generation {
                    return;
                }
                this.hero3d.waiting = false;
                match r {
                    Ok(image) => {
                        if let Some(old) = this.hero3d.frame.replace(image) {
                            this.hero3d.stale.push(old);
                        }
                        // one that took longer than a beat does not wait for the next: with the beat
                        // alone 20 ms frames came 30 a second
                        if this.hero3d.asked.is_some_and(|t| t.elapsed() >= BEAT) {
                            this.hero3d_step(cx);
                        }
                    }
                    Err(e) => {
                        log::warn!("render3d:frame: {e}");
                        let again = this.hero3d.reopened.is_none_or(|t| t.elapsed() > REOPEN_AFTER);
                        this.hero3d.status = if again { Status::Idle } else { Status::Failed(e) };
                        if again {
                            this.hero3d.reopened = Some(Instant::now());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// The stage's picture in place of the portrait; the portrait stays while the view is not ready.
    pub(super) fn hero3d_stage(&mut self, hero: &str, fallback: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // a window over the page has the stage
        if self.modal.is_some() {
            return div().size_full().flex().items_center().justify_center().child(fallback).into_any_element();
        }
        let open = self.paint.is_open() && !self.paint.loading;
        let paint = open.then(|| Paint { values: self.paint.values(), worn: self.paint.worn.clone(), art: self.paint.art_version });
        let slots = slots_of(self, hero);
        // the slot of a creature opens on the creature
        let slot = match self.items_view {
            super::ItemView::Slot(i) => self.items.as_ref().and_then(|d| d.slots.get(i)),
            _ => None,
        };
        let or = slot.and_then(|s| s.slot.rsplit(':').next()).map_or(Who::Hero, |s| Who::Slot(s.to_string()));
        let who = self.stage3d_who(hero, or);
        let subject = Subject::Hero { hero: hero.to_string(), slots, gems: gems_of(self, hero), paint, who, kept: kept_of(self, hero) };
        self.stage3d(subject, fallback, Look { note: L!("Читаю героя и шейдеры из игры…"), cover: false }, window, cx)
    }

    /// Who the player asked to see on the page of `name`, until something else opens next to it.
    pub(super) fn stage3d_who(&self, name: &str, or: Who) -> Who {
        let asked = self.hero3d.wants.as_ref().filter(|w| w.0 == name && w.1 == self.items_view);
        asked.map_or(or, |w| w.2.clone())
    }

    /// The stage with someone on it, and `fallback` until they are there.
    pub(super) fn stage3d(
        &mut self,
        subject: Subject,
        fallback: AnyElement,
        look: Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let off = self.off("preview3d").or_else(|| matches!(subject, Subject::Map(_)).then(|| self.off("map")).flatten());
        if let Some(note) = off {
            if matches!(subject, Subject::Effect { .. }) {
                return div().size_full().flex().items_center().justify_center().p_4().child(crate::switches::off_inline(note)).into_any_element();
            }
            return Self::stage_waits(fallback, note);
        }
        self.hero3d.touched = Some(Instant::now());
        self.hero3d.scale = window.scale_factor().max(1.) * self.settings.preview3d.quality.part();
        for old in std::mem::take(&mut self.hero3d.stale) {
            let _ = window.drop_image(old);
        }
        self.hero3d_ensure(subject, cx);
        let body: AnyElement = match (&self.hero3d.status, self.hero3d.frame.clone()) {
            (Status::Failed(e), _) => {
                let why = Shell::stage3d_why(e, cx);
                let picture = div().flex_1().min_h_0().w_full().flex().items_center().justify_center().overflow_hidden();
                div().size_full().pb_3().flex().flex_col().gap_2().items_center().child(picture.child(fallback)).child(why).into_any_element()
            }
            // while a new look opens the old one stays
            (_, Some(frame)) => self.hero3d_picture(frame, window, cx),
            _ if look.cover => Shell::stage_waits(fallback, look.note),
            _ => div()
                .flex()
                .flex_col()
                .gap_2()
                .items_center()
                .child(fallback)
                .child(div().text_size(px(12.)).text_color(faint()).child(look.note))
                .into_any_element(),
        };
        let shown = self.hero3d.frame.is_some() && matches!(self.hero3d.status, Status::Shown | Status::Opening);
        let tools = shown.then(|| self.hero3d_tools(cx));
        let missing = &self.hero3d.missing;
        let missing = (shown && !missing.is_empty()).then(|| {
            let label = div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Без модели: {0}", missing.len()));
            div().absolute().left_3().bottom_3().child(label)
        });
        let empty = (shown && self.hero3d.empty).then(|| {
            let why = L!("Здесь этот эффект почти не виден: просмотр пока рисует не всё. В игре он выглядит полностью.");
            let why = div().max_w(px(320.)).text_center().text_size(px(TEXT_SM)).text_color(muted()).child(why);
            div().absolute().inset_0().flex().items_center().justify_center().child(why)
        });
        // the frames are made as large as the stage turns out to be
        let shell = cx.entity();
        let measure = canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let origin = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                shell.update(cx, |this, _| (this.hero3d.size, this.hero3d.origin) = (size, origin));
            },
            |_, _, _, _| {},
        );
        div()
            .size_full()
            .group("hero3d")
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(measure.absolute().inset_0())
            .child(div().size_full().flex().items_center().justify_center().overflow_hidden().child(body))
            // a hero has the one move, which needs no words
            .when(shown && (self.hero3d.map.is_some() || self.hero3d.orbit.as_ref().is_some_and(Orbit::is_free)), |d| d.child(move_hints(missing.is_some(), self.hero3d.map.is_some(), self.hero3d.orbit.as_ref().is_some_and(Orbit::is_free))))
            .children(missing)
            .children(empty)
            .children(tools)
            .into_any_element()
    }

    /// What is in the way of the 3D view, and what the player can press about it. The exact reason
    /// is in the log (hero3d_ensure).
    fn stage3d_why(reason: &str, cx: &mut Context<Self>) -> AnyElement {
        let (why, steam) = if reason == NO_SHADERS {
            (L!("Для 3D нужно бесплатное дополнение Доты. В свойствах игры в Steam, в разделе DLC, включи «Dota 2 - Vulkan support»"), true)
        } else if reason.starts_with(NO_VULKAN) {
            (L!("Видеокарта или её драйвер не поддерживают Vulkan 1.2, поэтому 3D не работает. Попробуй обновить драйвер"), false)
        } else {
            (L!("Не удалось открыть 3D"), false)
        };
        let steam = steam.then(|| {
            btn("hero3dSteam", Btn::Primary, Size::Sm, Some("open_in_new"), L!("Открыть в Steam")).on_click(cx.listener(|this, _, _, cx| {
                if let Err(e) = crate::backend::open_with_system(DOTA_ON_STEAM) {
                    this.toast(e, crate::chrome::ToastKind::Error, cx);
                }
            }))
        });
        let again = btn("hero3dAgain", Btn::Plain, Size::Sm, Some("refresh"), L!("Повторить")).on_click(cx.listener(|this, _, _, cx| {
            this.hero3d.status = Status::Idle;
            cx.notify();
        }));
        div()
            .flex_none()
            .px_3()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(div().max_w(px(340.)).text_center().text_size(px(TEXT_SM)).text_color(muted()).child(why))
            .child(div().flex().gap_2().children(steam).child(again))
            .into_any_element()
    }

    /// The hero, and the mouse on him; on the map the keys too.
    fn hero3d_picture(&mut self, frame: Arc<RenderImage>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.hero3d.count_painted(frame.id);
        let focus = self.hero3d.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        if !focus.is_focused(window) {
            self.hero3d.keys.clear();
        }
        let mut stage = div()
            .id("hero3dStage")
            .track_focus(&focus)
            .size_full()
            .cursor_grab()
            .child(img(frame).size_full().rounded(px(RADIUS_MD)).object_fit(ObjectFit::Cover))
            .on_scroll(cx.listener(|this, ev: &gpui::ScrollEvent, _, cx| {
                let away = -crate::smooth_scroll::distance(ev.delta);
                let half = (this.hero3d.size.1 / 2.).max(1.);
                let up = 1. - (f32::from(ev.position.y) - this.hero3d.origin.1) / half;
                if let Some(m) = this.hero3d.map.as_mut() {
                    m.zoom = (m.zoom + away / crate::smooth_scroll::NOTCH_PX * mm_render::map::NOTCH).clamp(0., 1.);
                } else if let Some(o) = this.hero3d.orbit.as_mut().filter(|o| o.is_free()) {
                    // wheel down moves away
                    o.zoom(away, up);
                } else {
                    // the game's page has no zoom: the wheel is the window's
                    return;
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                let with = ev.keystroke.modifiers;
                if with.control || with.alt || with.platform {
                    return;
                }
                if this.hero3d.map.is_some() && this.hero3d.keys.down(&ev.keystroke.key) {
                    this.hero3d.keys.fast = with.shift;
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|this, ev: &gpui::KeyUpEvent, _, _| this.hero3d.keys.up(&ev.keystroke.key)))
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, _| {
                this.hero3d.keys.fast = ev.modifiers.shift;
            }));
        // any of them drags the map; the hero turns by the left one, as in the game
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            let focus = focus.clone();
            stage = stage
                .on_mouse_down(
                    button,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                        focus.focus(window, cx);
                        if button == MouseButton::Left && ev.modifiers.control && this.hero3d.map.is_some() {
                            this.hero3d_pick(f32::from(ev.position.x), f32::from(ev.position.y), cx);
                        } else if button == MouseButton::Left && ev.click_count >= 2 {
                            this.hero3d_home();
                        } else {
                            this.hero3d.held = Some((button, f32::from(ev.position.x), f32::from(ev.position.y)));
                        }
                        cx.notify();
                    }),
                );
        }
        stage.child(Self::hero3d_drag(cx)).into_any_element()
    }

    /// The drag begun on the stage, heard wherever the pointer goes: off the stage, and off the
    /// window too, which the system goes on telling of the mouse while a button is held.
    fn hero3d_drag(cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                if shell.read(cx).hero3d.held.is_some() {
                    window.set_window_cursor_style(gpui::CursorStyle::ClosedHand);
                }
                let moved = shell.clone();
                window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    moved.update(cx, |this, _| {
                        let Some((button, ..)) = this.hero3d.held else { return };
                        if ev.pressed_button.is_none() {
                            // let go where the window did not hear it
                            this.hero3d.held = None;
                            return;
                        }
                        this.hero3d_dragged(button, f32::from(ev.position.x), f32::from(ev.position.y));
                    });
                });
                window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        shell.update(cx, |this, _| {
                            if this.hero3d.held.is_some_and(|(button, ..)| button == ev.button) {
                                this.hero3d.held = None;
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// The live mode's pick (MM_MAP_LIVE): what lies under the window's point `x`, `y` of the map.
    fn hero3d_pick(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let h = &self.hero3d;
        let Some(m) = h.map else { return };
        let size = frame_size(h.size.0, h.size.1, h.scale);
        let k = size.0 as f32 / h.size.0.max(1.);
        let (px, py) = ((x - h.origin.0) * k, (y - h.origin.1) * k);
        let frame = (MapShot { width: size.0, height: size.1, ..m }, h.map_hidden.clone(), h.map_weather.clone());
        let (tx, rx) = oneshot::channel();
        self.hero3d_send(Job::Pick { frame, x: px, y: py, reply: tx });
        cx.spawn(async move |this, cx| {
            let r = rx.await.unwrap_or_else(|_| Err("closed".into()));
            let _ = this.update(cx, |this, cx| match r {
                Ok(said) => this.toast(format!("Выбрано: {said}"), crate::chrome::ToastKind::Info, cx),
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            });
        })
        .detach();
    }

    /// The pointer has come to `x`, `y` with `button` held.
    fn hero3d_dragged(&mut self, button: MouseButton, x: f32, y: f32) {
        let h = &mut self.hero3d;
        let Some((_, x0, y0)) = h.held.replace((button, x, y)) else { return };
        let (dx, dy) = (x - x0, y - y0);
        if let Some(m) = h.map.as_mut() {
            // the ground goes with the hand, whichever button holds it
            let k = MapShot { height: h.size.1.max(1.) as u32, ..*m }.metres_a_pixel();
            *m = m.moved(dy * k, -dx * k);
            return;
        }
        let Some(o) = h.orbit.as_mut() else { return };
        if button == MouseButton::Left {
            // sideways turns what stands there, up and down tilts the camera, where it moves
            h.yaw_to += dx * TURN_PER_PX;
            o.tilt(dy * TILT_PER_PX);
        }
    }

    /// Back to the game's own view of the hero.
    fn hero3d_home(&mut self) {
        self.hero3d.yaw = 0.;
        self.hero3d.yaw_to = 0.;
        if let Some(m) = self.hero3d.map.as_mut() {
            *m = MapShot::start(m.width, m.height);
        }
        if let Some(o) = self.hero3d.orbit.as_mut() {
            o.reset();
        }
    }

    /// stage-tools.tsx: the clip the hero plays, "as in the game" for none, and the way back home.
    fn hero3d_tools(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let switch = self.tools3d(cx);
        let h = &self.hero3d;
        let busy = h.status == Status::Opening;
        let choices: Vec<Choice> = h.motions.iter().map(|m| Choice { value: m.name.clone(), label: m.label.clone() }).collect();
        let motion = h.motion.clone();
        let picker = (!choices.is_empty()).then(|| {
            let ic = if busy { "progress_activity" } else { "animation" };
            let pick = |this: &mut Self, name: String, _: &mut Context<Self>| {
                let ability = this.hero3d.motions.iter().find(|m| m.name == name).and_then(|m| m.ability.clone());
                let h = &mut this.hero3d;
                h.motion = name;
                h.doing = None;
                h.motion_from = Some(Instant::now());
                if ability.is_some() {
                    h.last_ability = ability.clone();
                }
                this.hero3d_send(Job::Ability { ability });
            };
            self.dropdown(MOTIONS, ic, &motion, Some(L!("Как в игре")), None, choices, pick, cx)
        });
        let around = (h.map.is_none() && h.held_page).then(|| {
            let on = h.look_around;
            let hint = if on { L!("Вернуть камеру как в Dota") } else { L!("Свободная камера: колесо приближает, мышь вверх и вниз наклоняет") };
            btn("hero3dAround", if on { Btn::Primary } else { Btn::Ghost }, Size::Sm, None, "")
                .px_2()
                .child(icon("3d_rotation", 16.))
                .tooltip(super::tip(hint))
                .on_click(cx.listener(|this, _, _, cx| {
                    let h = &mut this.hero3d;
                    h.look_around = !h.look_around;
                    if let Some(o) = h.orbit.as_mut() {
                        o.look_around(h.look_around);
                    }
                    cx.notify();
                }))
        });
        // on a hero's own page the camera button itself puts it back
        let moves = h.map.is_some() || (!h.held_page && h.orbit.as_ref().is_some_and(Orbit::is_free));
        let home = btn("hero3dHome", Btn::Ghost, Size::Sm, None, "").px_2().child(icon("center_focus_strong", 16.)).on_click(
            cx.listener(|this, _, _, cx| {
                this.hero3d_home();
                cx.notify();
            }),
        );
        let creatures = (!h.creatures.0.is_empty()).then(|| {
            let choices = h.creatures.0.iter().map(|(of, name)| Choice { value: of.clone(), label: name.clone() }).collect();
            let now = h.creatures.1.and_then(|i| h.creatures.0.get(i));
            let display = now.map_or_else(|| L!("Герой"), |(_, name)| name.clone());
            let pick = |this: &mut Self, of: String, _: &mut Context<Self>| {
                let who = if of.is_empty() { Who::Hero } else { Who::Creature(of) };
                let name = this.hero3d.want.as_ref().map(|w| w.0.clone()).unwrap_or_default();
                this.hero3d.wants = Some((name, this.items_view, who));
            };
            let value = now.map_or("", |(of, _)| of);
            // a long name is cut, for the tools to keep to one line
            self.dropdown_max(CREATURES, "pets", value, Some(L!("Герой")), Some(display), choices, 150., pick, cx)
        });
        let around_shown = around.is_some();
        let (models, shown) = (&h.models.0, h.models.1);
        let many = (models.len() > TABS).then(|| {
            let choices = models.iter().enumerate().map(|(i, m)| Choice { value: i.to_string(), label: model_name(m) });
            let pick = |this: &mut Self, index: String, _: &mut Context<Self>| this.mod3d_pick(index.parse().unwrap_or(0));
            self.dropdown(MODELS, "deployed_code", &shown.to_string(), None, None, choices.collect(), pick, cx)
        });
        let tabs = models.iter().enumerate().filter(|_| (2..=TABS).contains(&models.len())).map(|(i, m)| {
            let kind = if i == shown { Btn::Primary } else { Btn::Ghost };
            btn(("stage3dModel", i), kind, Size::Sm, None, model_name(m)).on_click(cx.listener(move |this, _, _, cx| {
                this.mod3d_pick(i);
                cx.notify();
            }))
        });
        let tabs: Vec<_> = tabs.collect();
        // the 3D's own button keeps the corner, whatever the others take
        let own = div().absolute().top_3().right_3().flex().gap_2().children(moves.then_some(home)).children(around).children(switch);
        let tools = div()
            .absolute()
            .top_3()
            .left_3()
            .right(px(84. + if moves { 44. } else { 0. } + if around_shown { 44. } else { 0. }))
            .flex()
            // always one line: where the names are long, each gives up some of its own
            .items_start()
            .gap_2()
            .children([picker, many, creatures].into_iter().flatten().map(|tool| div().min_w_0().child(tool)))
            .child(div().flex_1().min_w_0().flex().flex_wrap().gap_1().children(tabs));
        div().absolute().inset_0().child(tools).child(own).into_any_element()
    }
}

/// "models/props_gameplay/default_ward.vmdl" as "default ward".
fn model_name(model: &str) -> String {
    let file = model.rsplit('/').next().unwrap_or(model).trim_end_matches(".vmdl");
    file.trim_start_matches("n_creep_").replace('_', " ")
}

/// preview3d.css .preview3d-hint: the moves, while the pointer is over the stage.
fn move_hints(lifted: bool, map: bool, free: bool) -> AnyElement {
    let hint = |what: String, does: String| {
        let what = div().font_weight(FontWeight::SEMIBOLD).text_color(text()).child(what);
        div().flex().gap_1().child(what).child(does)
    };
    div()
        .absolute()
        .left_3()
        .right_3()
        .bottom(px(if lifted { 32. } else { 12. }))
        .flex()
        .flex_wrap()
        .justify_center()
        .gap_x_3()
        .gap_y_1()
        .text_size(px(TEXT_XS))
        .text_color(muted())
        .opacity(0.)
        .group_hover("hero3d", |s| s.opacity(1.))
        .when(map, |d| {
            d.child(hint(L!("Мышь"), L!("двигать")))
                .child(hint(L!("Колесо"), L!("выше")))
                .child(hint("WASD".into(), L!("двигать")))
                .child(hint("Shift".into(), L!("быстрее")))
        })
        .when(!map, |d| d.child(hint(L!("Левая кнопка"), L!("вращать"))))
        .when(free, |d| d.child(hint(L!("Колесо"), L!("ближе"))))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creatures_called_the_same_are_numbered_and_a_slot_opens_on_its_own() {
        let one = |of: &str, label: &str, slot: &str| Beside {
            of: of.into(),
            label: label.into(),
            slot: slot.into(),
            model: "models/heroes/x/some_form.vmdl".into(),
            ..Beside::default()
        };
        let all = [one("a", "Wolf", "summon"), one("b", "", "ability4"), one("c", "Wolf", "")];
        let names: Vec<String> = creature_names(&all).into_iter().map(|n| n.1).collect();
        assert_eq!(names, ["Wolf 1", &model_name(&all[1].model), "Wolf 2"]);
        let slot = |name: &str| Who::Slot(name.into()).among(&all);
        assert_eq!((slot("ability4"), slot("head"), Who::Hero.among(&all)), (Some(1), None, None));
        assert_eq!((Who::First.among(&all), Who::First.among(&[])), (Some(0), None));
        assert_eq!(Who::Creature("c".into()).among(&all), Some(2));
    }
}
