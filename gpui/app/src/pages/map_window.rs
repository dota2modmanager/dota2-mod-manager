//! The Workshop's two windows over the map, each a record of its own in My mods (the web's
//! views/catalog/decor.ts and catalog/decor/*). "Своя карта" makes the map (mm-core
//! looks/map_make.rs): its terrain, weather, dark look, ground in polygons, marks on the ground,
//! trees and towers a side each. "Оптимизация" takes things off the map that is on
//! (looks/map_decor.rs) by levels of detail and sliders. Both are built in Rust; this keeps what is
//! picked and puts it on. The 3D map beside them (mm_render::map) shows the map as the game's camera
//! does, without what the groups picked take away; it is gated like every other 3D view.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use mm_core::owner_preview3d::MapLook;
use serde_json::{json, Value};

use super::hero3d::{Look, Subject};
use super::map_levels::{self as lv, LineStyle, MapSet, Sides, Which};
use super::pref3d::Place;
use super::studio::StudioTool;
use super::widgets::{btn, check_box, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

const ONE_SIZE: &str = "trees:one-size";
const BY_SIDE: &str = "trees:by-side";
/// every name of the map's record the window turns on and off by a tick
const FLAGS: [&str; 10] = [
    ONE_SIZE,
    BY_SIDE,
    "terrain:highground-line",
    "terrain:camp-borders",
    "terrain:ward-spots",
    "terrain:ward-vision",
    "terrain:no-ward-zones",
    "terrain:rune-spots",
    "terrain:roshan-pit",
    "terrain:tormentor-area",
];
const MOD: &str = "mod:";
const CATALOG: &str = "catalog:";
const GAME: &str = "game:";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MapKind {
    /// Своя карта
    Map,
    /// Оптимизация
    #[default]
    Optimize,
}

/// A catalog mod a tile stands for: its name, archive and picture.
#[derive(Clone)]
pub struct Pick {
    name: String,
    file: String,
    preview: Option<String>,
}

#[derive(Default)]
pub struct MapUi {
    /// which of the two windows; a new MapUi is the window read again from what is on
    pub kind: MapKind,
    asked: bool,
    ready: bool,
    groups: Vec<String>,
    installed: Option<Vec<String>>,
    counts: Vec<(String, u64)>,
    /// each group's materials (decor:state samples), lowercased: what the 3D map stops drawing
    materials: BTreeMap<String, BTreeSet<String>>,
    /// the groups the Optimization that stands takes away, for the own map's 3D
    opt_groups: Vec<String>,
    /// the dusk or dark look of the own map that stands, for the Optimization's 3D light
    map_look: Vec<String>,
    /// the game's terrain items, by the map each belongs to (a tree set's picture)
    game_terrains: Vec<(String, String)>,
    weathers: Vec<(String, String)>,
    catalog_terrains: Vec<Pick>,
    catalog_trees: Vec<Pick>,
    terrain: Option<String>,
    installed_terrain: Option<String>,
    weather: Option<String>,
    installed_weather: Option<String>,
    /// the game's weather item picked before the window opened: chosen once the list is read
    asked_weather: Option<String>,
    asked_terrain: Option<String>,
    game_terrain: Option<String>,
    for_weather: bool,
    facets: Option<String>,
    installed_facets: Option<String>,
    flags: Vec<String>,
    installed_flags: Vec<String>,
    line: LineStyle,
    installed_line: LineStyle,
    mod_tree: Option<String>,
    installed_mod_tree: Option<String>,
    /// the library record of the Trees mod on now
    mod_tree_rec: Option<String>,
    /// the free cosmetics' terrain and weather picks on now: a map built does what they did
    slot_picks: Vec<String>,
    /// None when the game's item table cannot be read
    sets: Option<[Vec<MapSet>; 2]>,
    chosen: [Sides; 2],
    installed_sets: [Sides; 2],
    which: [Which; 2],
    map_name: Option<String>,
    /// what the 3D map was last asked to show of the catalog
    drawn: MapLook,
    busy: bool,
    /// the mark whose colours are open under it
    colours: Option<&'static str>,
}

const TREES: usize = 0;
const TOWERS: usize = 1;

impl MapUi {
    pub fn new(kind: MapKind) -> Self {
        MapUi { kind, ..Default::default() }
    }
    fn same_groups(&self) -> bool {
        self.installed.as_ref().is_some_and(|i| lv::same_set(i, &self.groups))
    }
    fn any_mark(&self) -> bool {
        self.flags.iter().any(|f| f.starts_with("terrain:"))
    }
    fn ground_same(&self) -> bool {
        self.terrain == self.installed_terrain
            && self.weather == self.installed_weather
            && self.facets == self.installed_facets
            && lv::same_set(&self.flags, &self.installed_flags)
            && (!self.any_mark() || self.line.same(&self.installed_line))
    }
    fn sets_same(&self) -> bool {
        self.ground_same() && self.mod_tree == self.installed_mod_tree && self.chosen == self.installed_sets
    }
    /// DecorModal's button: dead when nothing is picked, or nothing changed.
    fn can_install(&self) -> bool {
        match self.kind {
            MapKind::Optimize => !self.groups.is_empty() && !self.same_groups(),
            MapKind::Map => {
                let nothing = self.groups.is_empty() && self.terrain.is_none() && self.weather.is_none() && self.facets.is_none() && self.flags.is_empty() && self.installed_flags.is_empty();
                let unchanged = self.same_groups() && self.sets_same();
                !(nothing && self.sets_same()) && !unchanged
            }
        }
    }
    /// The materials the 3D map does not draw: the groups picked here, and on the own map those
    /// the Optimization that stands takes away too.
    fn hidden(&self) -> BTreeSet<String> {
        let taken: Vec<&String> = match self.kind {
            MapKind::Optimize => self.groups.iter().collect(),
            MapKind::Map => self.groups.iter().chain(&self.opt_groups).collect(),
        };
        // a group's standing effects go with it (map_fx.rs hide)
        let effects = taken.iter().map(|g| format!("{}{g}", mm_render::map_fx::GROUP));
        taken.iter().filter_map(|g| self.materials.get(*g)).flatten().cloned().chain(effects).collect()
    }

    /// Dota's light in the look picked (own map) or the one that stands (Optimization), as the
    /// build writes it into the game (map_optimize.rs LIGHT_DUSK, LIGHT_DARK).
    fn light(&self) -> f32 {
        let look = if self.kind == MapKind::Map { &self.groups } else { &self.map_look };
        let has = |g: &str| look.iter().any(|x| x == g);
        if has("dark") {
            0.5
        } else if has("dusk") {
            0.75
        } else {
            1.0
        }
    }

    /// The terrain and the trees picked, as the 3D map takes them.
    fn look(&self) -> MapLook {
        if self.kind == MapKind::Map {
            MapLook { terrain: self.terrain.clone(), trees: self.mod_tree.clone() }
        } else {
            MapLook::default()
        }
    }

    fn count(&self, g: &str) -> u64 {
        self.counts.iter().find(|(k, _)| k == g).map_or(0, |(_, n)| *n)
    }
}

/// A name of the record's after its key ("base:catalog:Winter.zip" → "catalog:Winter.zip").
fn named(names: &[String], key: &str) -> Option<String> {
    names.iter().find_map(|n| n.strip_prefix(key).and_then(|r| r.strip_prefix(':')).map(str::to_string))
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect()
}

fn sides_of(v: &Value) -> Sides {
    let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    Sides { radiant: s("radiant"), dire: s("dire") }
}

const PADS: [&str; 10] = ["mapPad:plants", "mapPad:debris", "mapPad:water", "mapPad:lights", "mapPad:mapFx", "mapPad:courierFx", "mapPad:eventFx", "mapPad:weather", "mapPad:fowEdge", "mapPad:dark"];

fn slider_text(id: &str) -> (String, Vec<String>) {
    let same = || L!("Как в игре");
    match id {
        "plants" => (L!("Растения"), vec![same(), L!("Без цветов, зверей и птиц"), L!("Без травы и кустов")]),
        "debris" => (
            L!("Камни и мусор"),
            vec![same(), L!("Без пятен крови и лепестков"), L!("Без мелкого декора, флагов и костей: все камни остаются"), L!("Без всех камней, костей и обломков")],
        ),
        "water" => (L!("Вода"), vec![same(), L!("Без водопадов"), L!("Без течения реки, кромки воды и лавы")]),
        "lights" => (L!("Освещение"), vec![same(), L!("Без лучей света и светлячков"), L!("Без огней фонарей, факелов и свечей")]),
        "mapFx" => (L!("Эффекты карты и зданий"), vec![same(), L!("Без свечения трона, зданий, колонн и фонтанов")]),
        "courierFx" => (L!("Эффекты курьеров"), vec![same(), L!("Без огня, искр и следов у курьеров")]),
        "eventFx" => (L!("Эффекты событий"), vec![same(), L!("Без эффектов ивентов и боевых пропусков")]),
        "weather" => (L!("Погода"), vec![same(), L!("Без дождя, снега и прочей погоды")]),
        "fowEdge" => (L!("Граница тумана"), vec![same(), L!("Чёткая: без размытия и колебаний, с тонкой линией")]),
        _ => (L!("Тёмная карта"), vec![same(), L!("Сумерки: земля темнее"), L!("Тёмная: как ночью, но не ночь")]),
    }
}

fn mark_text(mark: &str) -> (String, String) {
    match mark {
        "terrain:highground-line" => (L!("Линия границы возвышенности"), L!("Рисует на земле полосу на границе хайграунда, где меняется обзор и промах снизу вверх. Удобно на ландшафтах без ступенек")),
        "terrain:camp-borders" => (L!("Границы нейтральных кемпов"), L!("Рисует на земле рамки спавна нейтральных кемпов: видно, где блокируется и стакается лагерь")),
        "terrain:ward-spots" => (L!("Места для вардов на клифах"), L!("Обводит зелёными кругами возвышенности-столбы, на которые можно поставить вард")),
        "terrain:ward-vision" => (L!("Обзор варда с клифа"), L!("Бледный пунктирный круг вокруг каждой возвышенности: сколько увидел бы вард, поставленный туда. Это подсказка, а не настоящий вард")),
        "terrain:no-ward-zones" => (L!("Зоны, где нельзя ставить варды"), L!("Обводит красным области, где игра не даёт поставить вард: фонтаны, логова Рошана и другие запретные зоны")),
        "terrain:rune-spots" => (L!("Места рун"), L!("Обводит бирюзовыми кругами точки появления рун в реке и лесу")),
        "terrain:roshan-pit" => (L!("Границы ямы Рошана"), L!("Обводит оранжевым границы обеих ям Рошана: видно, откуда его можно бить и видеть")),
        _ => (L!("Зона Tormentor"), L!("Обводит пурпурными кругами зону отражения урона вокруг обоих Tormentor (1200)")),
    }
}

fn level_name(l: &str) -> String {
    match l {
        "original" => L!("Оригинал"),
        "high" => L!("Высокая"),
        "medium" => L!("Средняя"),
        "low" => L!("Низкая"),
        _ => L!("Минимум"),
    }
}

/// One tile of a picker: its value, name, a line under it, and where its picture comes from.
struct Tile {
    id: Option<String>,
    name: String,
    note: Option<String>,
    /// a catalog preview path
    picture: Option<String>,
    /// or a game item's icon, by its name
    item: Option<String>,
}

impl Tile {
    fn new(id: Option<String>, name: String) -> Self {
        Tile { id, name, note: None, picture: None, item: None }
    }
}

fn section_title(t: String) -> AnyElement {
    div().mt(px(6.)).text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(faint()).child(t.to_uppercase()).into_any_element()
}

fn step_line(t: String) -> AnyElement {
    div().text_size(px(TEXT_XS)).text_color(muted()).line_height(gpui::relative(1.45)).child(t).into_any_element()
}

/// `.opt-slider`: a card around one picker, lit when it changes something.
fn block(active: bool, head: String, meta: Option<String>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .rounded(px(RADIUS_SM))
        .border_1()
        .border_color(if active { alpha(primary(), 0.45) } else { border() })
        .bg(if active { alpha(primary(), 0.06) } else { surface() })
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(div().flex_1().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(head))
                .when_some(meta, |d, m| d.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(m))),
        )
}

/// `.opt-levels`: a row of equal choices, the picked one lit.
fn choice(id: SharedString, label: String, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_1()
        .min_w(px(0.))
        .py(px(6.))
        .px(px(4.))
        .flex()
        .justify_center()
        .rounded(px(RADIUS_XS))
        .text_size(px(TEXT_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(on, |d| d.bg(primary_dim()).text_color(primary()))
        .when(!on, |d| d.bg(bg_elev()).text_color(muted()).hover(|s| s.text_color(text())))
        .child(div().truncate().child(label))
}

/// The key a map is built with for the game's weather item `id`, by decor:state's list.
fn weather_key(weathers: &Value, id: &str) -> Option<String> {
    let one = weathers.as_array()?.iter().find(|w| w["id"] == id)?;
    one["key"].as_str().map(str::to_string)
}

/// The base of a map built on a terrain item of the game: its map's word, as the record keeps it.
fn terrain_base(terrains: &Value, id: &str) -> Option<String> {
    let one = terrains.as_array()?.iter().find(|t| t["id"] == id)?;
    one["map"].as_str().filter(|w| !w.is_empty()).map(|w| format!("{GAME}{w}"))
}

impl Shell {
    /// "Своя карта" with this weather or terrain item chosen: where one picked without the item table goes.
    pub(super) fn map_with(&mut self, terrain: bool, id: String, cx: &mut Context<Self>) {
        if !self.studio.loaded {
            self.studio_load(cx);
        }
        self.studio_open(StudioTool::Map, cx);
        let m = &mut self.studio.map;
        (m.asked_weather, m.asked_terrain) = if terrain { (None, Some(id)) } else { (Some(id), None) };
        m.for_weather = !terrain;
    }

    fn map_read(&mut self, cx: &mut Context<Self>) {
        self.studio.map.asked = true;
        self.call("decor:state", vec![], cx, |this, r, cx| {
            let state = match r {
                Ok(v) if v.get("counts").is_some() => v,
                Ok(v) => return this.map_fail(v["error"].as_str().map_or_else(|| L!("Не удалось прочитать карту"), str::to_string), cx),
                Err(e) => return this.map_fail(e, cx),
            };
            this.call("map:state", vec![], cx, move |this, looks, cx| {
                this.call("mods:list", vec![], cx, move |this, lib, _| {
                    this.map_fill(&state, looks.ok().as_ref(), &lib.unwrap_or_default());
                });
            });
        });
    }

    fn map_fail(&mut self, e: String, cx: &mut Context<Self>) {
        self.toast(e, ToastKind::Error, cx);
        self.studio_close(cx);
    }

    fn catalog_picks(&self, cat: &str) -> Vec<Pick> {
        self.catalog
            .categories
            .iter()
            .filter(|c| c.id == cat)
            .flat_map(|c| &c.mods)
            .filter_map(|m| Some(Pick { name: m.name.to_string(), file: m.file.clone()?, preview: m.preview.clone() }))
            .collect()
    }

    /// decor.ts openDecor: the model on what is on now.
    fn map_fill(&mut self, r: &Value, looks: Option<&Value>, lib: &Value) {
        let kind = self.studio.map.kind;
        let records: Vec<&Value> = lib["installed"].as_array().into_iter().flatten().collect();
        let on = |x: &Value| x["enabled"] != false;
        let file = |x: &Value| x["fileRef"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let mod_tree = records.iter().find(|x| x["categoryId"] == "trees" && on(x) && file(x).is_some());
        let loose = records.iter().find(|x| x["categoryId"] == "terrains" && on(x) && file(x).is_some() && x["generated"].is_null());
        let slot_picks = records
            .iter()
            .filter(|x| matches!(x["slot"].as_str(), Some("terrain" | "weather")) && on(x))
            .filter_map(|x| x["id"].as_str().map(str::to_string))
            .collect();
        let terrains = self.catalog_picks("terrains");
        let names = strs(&r["map"]["names"]);
        let map_on = !r["map"].is_null() && r["map"]["enabled"] != false;
        let base = match kind {
            MapKind::Map => named(&names, "base"),
            MapKind::Optimize if map_on => named(&names, "base"),
            MapKind::Optimize => loose.and_then(|x| file(x)).map(|f| format!("{CATALOG}{f}")),
        };
        let weather = (kind == MapKind::Map || map_on).then(|| named(&names, "weather")).flatten();
        let facets = named(&names, "facets").filter(|f| f == "small" || f == "large");
        let opt_was = r["installed"].is_object().then(|| lv::from_record(&strs(&r["installed"]["groups"])).into_iter().filter(|g| !lv::LOOK.contains(&g.as_str())).collect::<Vec<_>>());
        let map_groups = lv::look_of_record(&names);
        let base_name = base.as_deref().and_then(|b| b.strip_prefix(CATALOG)).and_then(|f| terrains.iter().find(|t| t.file == f)).map(|t| t.name.clone());
        let flags: Vec<String> = FLAGS.iter().filter(|f| names.iter().any(|n| n == *f)).map(|f| f.to_string()).collect();
        let line = if r["lineStyle"].is_object() { LineStyle::of(&r["lineStyle"]) } else { LineStyle::default() };
        let sets = looks.filter(|l| l.get("trees").is_some()).map(|l| {
            let of = |k: &str| l[k].as_array().into_iter().flatten().filter_map(MapSet::of).collect::<Vec<_>>();
            [of("trees"), of("towers")]
        });
        let installed_sets = looks.map_or_else(Default::default, |l| [sides_of(&l["installed"]["trees"]), sides_of(&l["installed"]["towers"])]);
        let tree = mod_tree.and_then(|x| file(x));
        let catalog_trees = if kind == MapKind::Map { self.catalog_picks("trees") } else { vec![] };
        let m = &mut self.studio.map;
        m.ready = true;
        m.groups = match kind {
            MapKind::Map => map_groups.clone(),
            MapKind::Optimize => opt_was.clone().unwrap_or_else(|| lv::groups_of("medium")),
        };
        m.installed = match kind {
            MapKind::Map => (!r["map"].is_null()).then(|| map_groups.clone()),
            MapKind::Optimize => opt_was,
        };
        m.materials = r["samples"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(g, v)| (g.clone(), v["materials"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_lowercase).collect()))
            .collect();
        m.opt_groups = r["installed"]["groups"].as_array().map_or_else(Vec::new, |_| lv::from_record(&strs(&r["installed"]["groups"])));
        m.map_look = if map_on { map_groups.clone() } else { vec![] };
        m.counts = r["counts"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0))).collect();
        m.game_terrains = r["terrains"].as_array().into_iter().flatten().filter_map(|t| Some((t["name"].as_str()?.to_string(), t["map"].as_str().unwrap_or("").to_string()))).collect();
        m.weathers = r["weathers"].as_array().into_iter().flatten().filter_map(|w| Some((w["key"].as_str()?.to_string(), w["name"].as_str().unwrap_or("").to_string()))).collect();
        m.catalog_trees = catalog_trees;
        m.catalog_terrains = terrains;
        m.terrain = match m.asked_terrain.take() {
            Some(id) => terrain_base(&r["terrains"], &id).or_else(|| base.clone()),
            None => base.clone(),
        };
        m.game_terrain = m.terrain.clone().filter(|t| t.starts_with(GAME));
        m.installed_terrain = base;
        m.weather = match m.asked_weather.take() {
            Some(id) => weather_key(&r["weathers"], &id),
            None => weather.clone(),
        };
        m.installed_weather = weather;
        m.facets = facets.clone();
        m.installed_facets = facets;
        m.installed_flags = flags.clone();
        m.flags = flags;
        m.installed_line = if r["map"]["lineStyle"].is_object() { LineStyle::of(&r["map"]["lineStyle"]) } else { LineStyle::default() };
        m.line = line;
        m.mod_tree_rec = mod_tree.and_then(|x| x["id"].as_str()).map(str::to_string);
        m.mod_tree = tree.clone();
        m.installed_mod_tree = tree;
        m.slot_picks = slot_picks;
        m.sets = sets;
        m.chosen = installed_sets.clone();
        m.installed_sets = installed_sets;
        m.map_name = base_name.or_else(|| map_on.then(|| L!("своя карта")));
    }

    /// The marks' look kept for the next build (decor.ts flushLineStyleSave).
    fn map_save_line(&mut self, cx: &mut Context<Self>) {
        let v = self.studio.map.line.to_json();
        self.call("settings:set", vec![json!("mapLineStyle"), v], cx, |_, _, _| {});
    }

    fn map_install(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.studio.map;
        if m.busy || !m.can_install() {
            return;
        }
        m.busy = true;
        match m.kind {
            MapKind::Optimize => {
                let groups = m.groups.clone();
                self.call("decor:install", vec![json!(groups), json!(""), json!("")], cx, move |this, r, cx| {
                    let done = r.map(|_| ());
                    if done.is_ok() {
                        this.studio.map.installed = Some(groups);
                    }
                    this.map_done(done, cx);
                });
            }
            MapKind::Map => self.map_install_ground(cx),
        }
        cx.notify();
    }

    /// installMap, its first step: the map's own file and pak, when they changed.
    fn map_install_ground(&mut self, cx: &mut Context<Self>) {
        let m = &self.studio.map;
        let changed = !m.same_groups() || !m.ground_same();
        let mut names = m.groups.clone();
        names.extend(m.terrain.iter().map(|t| format!("base:{t}")));
        names.extend(m.weather.iter().map(|w| format!("weather:{w}")));
        names.extend(FLAGS.iter().filter(|f| m.flags.iter().any(|x| x == *f)).map(|f| f.to_string()));
        if !changed || (names.is_empty() && m.facets.is_none()) {
            return self.map_install_tree(cx);
        }
        let facets = m.facets.clone().unwrap_or_default();
        let picks = m.slot_picks.clone();
        self.map_save_line(cx);
        self.call("decor:install", vec![json!(names), json!(""), json!(facets), json!("map")], cx, move |this, r, cx| {
            if let Err(e) = r {
                return this.map_done(Err(e), cx);
            }
            let m = &mut this.studio.map;
            m.installed = Some(m.groups.clone());
            m.installed_terrain = m.terrain.clone();
            m.installed_weather = m.weather.clone();
            m.installed_facets = m.facets.clone();
            m.installed_flags = m.flags.clone();
            m.installed_line = m.line.clone();
            m.slot_picks.clear();
            for id in picks {
                this.call("mods:setEnabled", vec![json!(id), json!(false)], cx, |_, _, _| {});
            }
            this.map_install_tree(cx);
        });
    }

    /// The catalog's Trees mod picked, the one before it switched off.
    fn map_install_tree(&mut self, cx: &mut Context<Self>) {
        let m = &self.studio.map;
        if m.mod_tree == m.installed_mod_tree {
            return self.map_install_sets(TREES, cx);
        }
        let was = m.mod_tree_rec.clone();
        let pick = m.mod_tree.as_ref().and_then(|f| m.catalog_trees.iter().find(|t| &t.file == f)).cloned();
        let off = move |this: &mut Shell, cx: &mut Context<Shell>| {
            if let Some(id) = was {
                this.call("mods:setEnabled", vec![json!(id), json!(false)], cx, |_, _, _| {});
            }
            let m = &mut this.studio.map;
            m.installed_mod_tree = m.mod_tree.clone();
            m.mod_tree_rec = None;
            this.map_install_sets(TREES, cx);
        };
        let Some(p) = pick else { return off(self, cx) };
        let payload = json!({ "categoryId": "trees", "name": p.name, "styleLabel": null, "fileRef": p.file, "preview": p.preview });
        self.call("mods:install", vec![payload], cx, move |this, r, cx| match r {
            Err(e) if !e.contains("already") => this.map_done(Err(e), cx),
            _ => off(this, cx),
        });
    }

    /// The game's tree and tower sets that changed, each a mod of its own.
    fn map_install_sets(&mut self, kind: usize, cx: &mut Context<Self>) {
        if kind > TOWERS {
            return self.map_done(Ok(()), cx);
        }
        let m = &self.studio.map;
        if m.sets.is_none() || m.chosen[kind] == m.installed_sets[kind] {
            return self.map_install_sets(kind + 1, cx);
        }
        let c = m.chosen[kind].clone();
        let word = if kind == TREES { "trees" } else { "towers" };
        self.call("map:install", vec![json!(word), json!(c.radiant), json!(c.dire)], cx, move |this, r, cx| match r {
            Err(e) => this.map_done(Err(e), cx),
            Ok(_) => {
                this.studio.map.installed_sets[kind] = c;
                this.map_install_sets(kind + 1, cx);
            }
        });
    }

    fn map_done(&mut self, r: Result<(), String>, cx: &mut Context<Self>) {
        self.studio.map.busy = false;
        match r {
            Ok(()) => {
                self.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                self.load_library(cx);
            }
            Err(e) => self.toast(e, ToastKind::Error, cx),
        }
        cx.notify();
    }

    /// The window's title and body.
    pub(super) fn studio_map_body(&mut self, inner_w: f32, inner_h: f32, window: &mut Window, cx: &mut Context<Self>) -> (String, AnyElement) {
        let kind = self.studio.map.kind;
        let title = if kind == MapKind::Map { L!("Своя карта") } else { L!("Оптимизация карты") };
        if !self.studio.map.asked {
            self.map_read(cx);
        }
        if !self.studio.map.ready {
            let wait = div().h(px(240.)).flex().items_center().justify_center().text_color(muted()).child(L!("Читаю карту…"));
            return (title, wait.into_any_element());
        }
        let side_w = 340.;
        let stage_w = (inner_w - side_w - 16.).max(240.);
        let subject = if kind == MapKind::Map { "map" } else { "optimize" };
        let picture = self.map_flat(kind);
        let stage = self.gate3d(Place::Map, subject, picture, window, cx, |this, picture, window, cx| this.map3d_stage(picture, window, cx));
        let side = match kind {
            MapKind::Map => self.map_side(cx),
            MapKind::Optimize => self.opt_side(cx),
        };
        let look = self.studio.map.look();
        let picked = look != MapLook::default();
        // the game's own map is there already, a look of the catalog's is made when it is asked for
        if !picked {
            self.studio.map.drawn = look.clone();
        }
        let drawn = look == self.studio.map.drawn;
        let making = picked && drawn && self.hero3d_opening();
        // until a map is on the stage, the stage says itself what it waits for
        let on_stage = self.hero3d.map.is_some();
        let body = div()
            .flex()
            .gap(px(16.))
            .h(px(inner_h))
            .child(
                div()
                    .w(px(stage_w))
                    .h_full()
                    .relative()
                    .rounded(px(RADIUS_SM))
                    .overflow_hidden()
                    .bg(bg_elev())
                    .border_1()
                    .border_color(border())
                    .child(stage)
                    // the first time takes a download and about half a minute, so it is asked for
                    .when(on_stage && (!drawn || making), |d| {
                        let line = if making {
                            L!("Собираю карту с твоим выбором. В первый раз это около минуты")
                        } else {
                            L!("Твоего выбора на этой карте ещё нет")
                        };
                        let show = btn("mapShow3d", Btn::Primary, Size::Xs, Some("landscape"), L!("Показать в 3D")).on_click(cx.listener(|this, _, _, cx| {
                            this.studio.map.drawn = this.studio.map.look();
                            cx.notify();
                        }));
                        let strip = div().flex().items_center().gap(px(10.)).px(px(12.)).py(px(6.)).rounded(px(RADIUS_SM)).bg(alpha(gpui::rgb(0x000000), 0.72));
                        let strip = strip.text_color(gpui::white()).text_size(px(TEXT_SM)).child(line).when(!making, |d| d.child(show));
                        d.child(div().absolute().left_0().right_0().bottom(px(44.)).flex().justify_center().px(px(16.)).child(strip))
                    }),
            )
            .child(
                div()
                    .w(px(side_w))
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().id("mapSide").flex_1().min_h_0().overflow_y_scroll().pr(px(4.)).child(div().flex().flex_col().gap(px(10.)).children(side)))
                    .child(self.map_actions(cx)),
            );
        (title, body.into_any_element())
    }

    /// The stage without 3D: what the window is about, and where the map will stand.
    fn map_flat(&self, kind: MapKind) -> AnyElement {
        let line = if kind == MapKind::Map {
            L!("Карта собирается из файлов игры и ставится одним модом в «Моих модах»")
        } else {
            L!("Убери лишнее с карты, которая стоит: деревья, камни, свет и эффекты")
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .px(px(24.))
            .text_color(faint())
            .child(icon(if kind == MapKind::Map { "landscape" } else { "speed" }, 56.))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).text_center().child(line))
            .into_any_element()
    }

    /// The map in 3D as the game's camera sees it from above; its picture until it is there.
    fn map3d_stage(&mut self, picture: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let hidden = self.studio.map.hidden();
        if *self.hero3d.map_hidden != hidden {
            self.hero3d.map_hidden = Arc::new(hidden);
        }
        let weather = self.studio.map.weather.as_deref();
        if self.hero3d.map_weather.as_deref() != weather {
            self.hero3d.map_weather = weather.map(Arc::from);
        }
        let light = self.studio.map.light();
        if let Some(shot) = self.hero3d.map.as_mut() {
            shot.light = light;
        }
        let note = if self.studio.map.drawn == MapLook::default() {
            L!("Собираю 3D-карту из файлов игры…")
        } else {
            L!("Собираю карту с твоим выбором. В первый раз это около минуты")
        };
        let look = Look { note, cover: true };
        self.stage3d(Subject::Map(self.studio.map.drawn.clone()), picture, look, window, cx)
    }

    fn map_actions(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.studio.map;
        let label = if m.busy {
            L!("Собираю…")
        } else if m.installed.is_some() {
            L!("Обновить")
        } else {
            L!("Поставить")
        };
        let live = !m.busy && m.can_install();
        let note = if m.kind == MapKind::Map {
            L!("Карта собирается из файлов игры и ставится одним модом в «Моих модах». Оптимизация, если стоит, пересобирается на новой карте.")
        } else {
            L!("Список берётся из карты, которая стоит, и файлов игры при каждой сборке, а после обновления Доты приложение соберёт его заново. Чтобы всё вернуть, выключи или удали мод в «Моих модах».")
        };
        let button = btn("mapInstall", Btn::Primary, Size::Md, Some(if m.busy { "progress_activity" } else { "download" }), label)
            .w_full()
            .when(!live, |d| d.opacity(0.5))
            .when(live, |d| d.on_click(cx.listener(|this, _, _, cx| this.map_install(cx))));
        div().flex().flex_col().gap(px(8.)).child(button).child(step_line(note)).into_any_element()
    }

    // --- Оптимизация ---

    fn opt_side(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let m = &self.studio.map;
        let base = match &m.map_name {
            Some(n) => L!("Строится на карте, которая стоит: {0}", n),
            None => L!("Строится на карте, которая стоит: стандартная"),
        };
        let level = lv::level_of(&m.groups);
        let mut out = vec![step_line(base), section_title(L!("Детализация"))];
        let levels = div().flex().gap(px(4.)).children(lv::LEVELS.iter().map(|l| {
            let l = *l;
            choice(SharedString::from(format!("mapLevel:{l}")), level_name(l), level == Some(l))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let m = &mut this.studio.map;
                    m.groups = lv::with_level(l, &m.groups);
                    cx.notify();
                }))
                .into_any_element()
        }));
        out.push(levels.into_any_element());
        if level.is_none() {
            out.push(div().text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(primary()).child(L!("Свой набор")).into_any_element());
        }
        let sections: [(String, &[&str]); 5] = [
            (L!("Карта"), &["plants", "debris", "water"]),
            (L!("Свет"), &["lights"]),
            (L!("Эффекты"), &["mapFx", "courierFx", "eventFx"]),
            (L!("Погода"), &["weather"]),
            (L!("Туман войны"), &["fowEdge"]),
        ];
        for (title, ids) in sections {
            out.push(section_title(title));
            for id in ids {
                out.push(self.map_slider(id, cx));
            }
        }
        out
    }

    /// OptSide.tsx Slider: one kind of thing in steps, how many files its step takes out.
    fn map_slider(&mut self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.studio.map;
        let groups = lv::SLIDERS.iter().find(|(s, _)| *s == id).map_or(&[][..], |(_, g)| *g);
        let (name, steps) = slider_text(id);
        let step = lv::step_of(id, &m.groups);
        let last = steps.len().saturating_sub(1).max(1);
        // the dark's steps are the same files done more: count the step, not the sum
        let files: u64 = if id == "dark" {
            groups.get(step.max(1) - 1).map_or(0, |g| m.count(g))
        } else {
            groups.iter().take(step.max(1)).map(|g| m.count(g)).sum()
        };
        let empty = !m.counts.is_empty() && groups.iter().all(|g| m.count(g) == 0);
        let pad = PADS[lv::SLIDERS.iter().position(|(s, _)| *s == id).unwrap_or(0)];
        let n = steps.len();
        let slider = self.slider(pad, step as f32 / last as f32, empty || self.studio.map.busy, cx, move |this, x, _, cx| {
            let to = ((x.clamp(0., 1.) * (n - 1) as f32).round() as usize).min(n - 1);
            let m = &mut this.studio.map;
            if lv::step_of(id, &m.groups) != to {
                m.groups = lv::with_step(&m.groups, id, to);
                cx.notify();
            }
        });
        let meta = (step > 0 && !m.counts.is_empty()).then(|| L!("Файлов: {0}", files));
        block(step > 0, name, meta)
            .when(empty, |d| d.opacity(0.55))
            .child(slider)
            .child(step_line(steps.get(step).cloned().unwrap_or_default()))
            .into_any_element()
    }

    // --- Своя карта ---

    fn map_side(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.terrain_picker(cx)];
        if !self.studio.map.weathers.is_empty() {
            // opened for the weather, the window shows it before the terrain
            let at = if self.studio.map.for_weather { 0 } else { out.len() };
            out.insert(at, self.weather_picker(cx));
        }
        out.push(self.map_slider("dark", cx));
        out.push(self.facets_picker(cx));
        if self.studio.map.sets.is_some() || !self.studio.map.catalog_trees.is_empty() {
            out.push(self.sets_picker(TREES, cx));
        }
        if self.studio.map.sets.as_ref().is_some_and(|s| !s[TOWERS].is_empty()) {
            out.push(self.sets_picker(TOWERS, cx));
        }
        out
    }

    /// LookTiles.tsx: a choice of looks as pictures, the first always the game as it is.
    fn look_tiles(&mut self, key: &'static str, tiles: Vec<Tile>, value: Option<String>, wide: bool, cx: &mut Context<Self>, pick: impl Fn(&mut Shell, Option<String>, &mut Context<Shell>) + Clone + 'static) -> AnyElement {
        let (w, h) = if wide { (98., 56.) } else { (66., 50.) };
        let mut all = vec![Tile::new(None, L!("Как в игре"))];
        all.extend(tiles);
        let els: Vec<AnyElement> = all
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let on = t.id == value;
                let pic = match (&t.picture, &t.item) {
                    (Some(p), _) => self.picture(p, cx),
                    (None, Some(n)) => self.item_icon(n, cx),
                    _ => None,
                };
                let face = match pic {
                    Some(p) => crate::cover_of(Some(p), gpui::Corners::all(px(RADIUS_XS - 1.))),
                    None => div().size_full().flex().items_center().justify_center().text_color(faint()).child(icon(if t.id.is_none() { "landscape" } else { "image" }, 22.)).into_any_element(),
                };
                let id = t.id.clone();
                let pick = pick.clone();
                div()
                    .id(SharedString::from(format!("{key}:{i}")))
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w(px(w))
                            .h(px(h))
                            .rounded(px(RADIUS_XS))
                            .overflow_hidden()
                            .bg(bg_elev())
                            .border_2()
                            .border_color(if on { primary() } else { gpui::transparent_black().into() })
                            .child(face)
                            .when(on, |d| d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(16.)).rounded_full().bg(primary()).flex().items_center().justify_center().text_color(on_primary()).child(icon("check", 12.)))),
                    )
                    .child(div().text_size(px(11.)).line_height(gpui::relative(1.2)).text_color(if on { text() } else { muted() }).truncate().child(t.name))
                    .when_some(t.note, |d, n| d.child(div().text_size(px(10.)).text_color(faint()).truncate().child(n)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        pick(this, id.clone(), cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        div().flex().flex_wrap().gap(px(8.)).children(els).into_any_element()
    }

    fn tick_row(&self, id: SharedString, on: bool, label: String, cx: &mut Context<Self>, toggle: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .child(check_box(on, false))
            .child(div().flex_1().text_size(px(TEXT_SM)).child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                toggle(this, cx);
                cx.notify();
            }))
    }

    fn map_flag(&mut self, flag: &str) {
        let m = &mut self.studio.map;
        if let Some(i) = m.flags.iter().position(|f| f == flag) {
            m.flags.remove(i);
        } else {
            m.flags.push(flag.to_string());
        }
    }

    fn terrain_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.studio.map;
        let value = m.terrain.clone();
        let active = m.terrain.is_some() || m.any_mark();
        // a terrain of the game's own, when the map is asked for or stands on one: the catalog has
        // nearly all of them, and the whole list would show each twice
        let game = m.game_terrain.as_ref().and_then(|id| m.game_terrains.iter().find(|(_, map)| id.strip_prefix(GAME) == Some(map.as_str())));
        let game = game.map(|(name, map)| Tile { item: Some(name.clone()), ..Tile::new(Some(format!("{GAME}{map}")), name.clone()) });
        let catalog = m
            .catalog_terrains
            .iter()
            .map(|t| Tile { picture: t.preview.clone(), ..Tile::new(Some(format!("{CATALOG}{}", t.file)), t.name.clone()) });
        let tiles: Vec<Tile> = game.into_iter().chain(catalog).collect();
        let has_terrains = !tiles.is_empty();
        let mut el = block(active, L!("Ландшафт"), None);
        if has_terrains {
            el = el.child(self.look_tiles("mapTerrain", tiles, value, true, cx, |this, id, _| this.studio.map.terrain = id));
        }
        for (mark, _) in lv::MARKS {
            let on = self.studio.map.flags.iter().any(|f| f == mark);
            let (label, desc) = mark_text(mark);
            let swatch = self.studio.map.line.color(mark);
            let row = self
                .tick_row(SharedString::from(format!("mapMark:{mark}")), on, label, cx, move |this, _| this.map_flag(mark))
                .when(on, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("mapSwatch:{mark}")))
                            .size(px(18.))
                            .flex_none()
                            .rounded_full()
                            .border_1()
                            .border_color(border_strong())
                            .bg(gpui::rgb(swatch))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let c = &mut this.studio.map.colours;
                                *c = if *c == Some(mark) { None } else { Some(mark) };
                                cx.notify();
                            })),
                    )
                });
            el = el.child(row);
            if on && self.studio.map.colours == Some(mark) {
                el = el.child(self.mark_colours(mark, cx));
            }
            if on {
                el = el.child(step_line(desc));
            }
        }
        if self.studio.map.any_mark() {
            el = el.child(self.line_controls(cx));
        }
        if has_terrains {
            el = el.child(step_line(L!("Целая карта берётся основой; ландшафт из материалов ложится на стандартную. Погода и всё остальное строятся на ней")));
        }
        el.into_any_element()
    }

    /// The mark's eight swatches, its stock colour first (LineStyleControls.tsx MarkColorButton).
    fn mark_colours(&mut self, mark: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let now = self.studio.map.line.color(mark);
        div()
            .flex()
            .gap(px(6.))
            .pl(px(26.))
            .children(lv::presets_of(mark).into_iter().enumerate().map(|(i, c)| {
                div()
                    .id(SharedString::from(format!("mapChip:{mark}:{i}")))
                    .size(px(20.))
                    .rounded_full()
                    .bg(gpui::rgb(c))
                    .border_2()
                    .border_color(if c == now { white() } else { gpui::transparent_black().into() })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let m = &mut this.studio.map;
                        m.line = m.line.with_color(mark, c);
                        m.colours = None;
                        this.map_save_line(cx);
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    /// "Вид линий": brightness and width of every mark, kept as the setting when let go.
    fn line_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let l = self.studio.map.line.clone();
        let busy = self.studio.map.busy;
        let part = |v: f32, (lo, hi, _): (f32, f32, f32)| (v - lo) / (hi - lo);
        let opacity = self.slider("mapLineOpacity", part(l.opacity, lv::OPACITY), busy, cx, |this, x, done, cx| {
            let (lo, hi, _) = lv::OPACITY;
            this.studio.map.line.opacity = ((lo + x.clamp(0., 1.) * (hi - lo)) * 20.).round() / 20.;
            if done {
                this.map_save_line(cx);
            }
            cx.notify();
        });
        let width = self.slider("mapLineWidth", part(l.width, lv::WIDTH), busy, cx, |this, x, done, cx| {
            let (lo, hi, _) = lv::WIDTH;
            this.studio.map.line.width = ((lo + x.clamp(0., 1.) * (hi - lo)) * 10.).round() / 10.;
            if done {
                this.map_save_line(cx);
            }
            cx.notify();
        });
        let row = |name: String, val: String, s: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().flex().text_size(px(TEXT_XS)).text_color(muted()).child(div().flex_1().child(name)).child(val))
                .child(s)
        };
        let reset = btn("mapLineReset", Btn::Ghost, Size::Xs, None, L!("Сбросить"))
            .when(l.is_default(), |d| d.opacity(0.45))
            .when(!l.is_default(), |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.studio.map.line = LineStyle::default();
                    this.map_save_line(cx);
                    cx.notify();
                }))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .pt(px(4.))
            .child(div().flex().items_center().child(div().flex_1().text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).child(L!("Вид линий"))).child(reset))
            .child(row(L!("Яркость"), format!("{}%", (l.opacity * 100.).round()), opacity))
            .child(row(L!("Толщина"), format!("{:.1}×", l.width), width))
            .into_any_element()
    }

    fn weather_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.studio.map;
        let value = m.weather.clone();
        let tiles: Vec<Tile> = m
            .weathers
            .iter()
            .map(|(key, name)| {
                let short = name.trim_start_matches("Weather").trim_start_matches([':', ' ', '-']).to_string();
                Tile { item: Some(name.clone()), ..Tile::new(Some(key.clone()), if short.is_empty() { name.clone() } else { short }) }
            })
            .collect();
        let tiles = self.look_tiles("mapWeather", tiles, value.clone(), false, cx, |this, id, _| this.studio.map.weather = id);
        block(value.is_some(), L!("Погода"), None)
            .child(tiles)
            .child(step_line(L!("Погода записывается в саму карту, со своим светом и туманом")))
            .into_any_element()
    }

    fn facets_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.studio.map.facets.clone();
        let row = div().flex().gap(px(4.)).children([(None, L!("Как в игре")), (Some("large"), L!("Крупные")), (Some("small"), L!("Мелкие"))].into_iter().map(|(id, name)| {
            choice(SharedString::from(format!("mapFacets:{}", id.unwrap_or("none"))), name, now.as_deref() == id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.studio.map.facets = id.map(str::to_string);
                    cx.notify();
                }))
                .into_any_element()
        }));
        block(now.is_some(), L!("Лоу-поли земля"), None)
            .child(row)
            .child(step_line(L!("Земля плоскими треугольниками своих же цветов. Нужны Workshop Tools: картинки собирает компилятор Valve")))
            .into_any_element()
    }

    /// SidePickers.tsx: trees or towers, for both sides at once or for one.
    fn sets_picker(&mut self, kind: usize, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.studio.map;
        let which = m.which[kind];
        let sets = m.sets.as_ref().map_or_else(Vec::new, |s| s[kind].clone());
        let chosen = m.chosen[kind].clone();
        let trees = kind == TREES;
        let value = if trees && m.mod_tree.is_some() {
            m.mod_tree.as_ref().map(|f| format!("{MOD}{f}"))
        } else if !trees && which == Which::Both {
            lv::picked_both(&sets, &chosen)
        } else {
            lv::picked_of(&chosen, which)
        };
        let shown: Vec<MapSet> = if which == Which::Both {
            if trees { sets.clone() } else { lv::one_per_name(&sets) }
        } else {
            sets.iter().filter(|o| o.on(which)).cloned().collect()
        };
        let tree_icon = |name: &str| m.game_terrains.iter().find(|(_, map)| map == &name.to_lowercase()).map(|(n, _)| n.clone());
        let mut tiles: Vec<Tile> = shown
            .iter()
            .map(|o| {
                if trees {
                    Tile { note: Some(L!("из игры")), item: tree_icon(&o.name), ..Tile::new(Some(o.id.clone()), o.name.clone()) }
                } else {
                    Tile { item: Some(o.name.clone()), ..Tile::new(Some(o.id.clone()), lv::look_label(&o.name)) }
                }
            })
            .collect();
        if trees && which == Which::Both {
            tiles.extend(m.catalog_trees.iter().map(|t| Tile { note: Some(L!("из каталога")), picture: t.preview.clone(), ..Tile::new(Some(format!("{MOD}{}", t.file)), t.name.clone()) }));
        }
        let name_of = |id: &Option<String>| id.as_ref().and_then(|id| sets.iter().find(|o| &o.id == id)).map_or_else(|| L!("как в игре"), |o| lv::look_label(&o.name));
        let line = (!(trees && m.mod_tree.is_some())).then(|| L!("Свет: {0} · Тьма: {1}", name_of(&chosen.radiant), name_of(&chosen.dire)));
        let active = value.is_some() || chosen.radiant.is_some() || chosen.dire.is_some();
        let (one_size, by_side) = (m.flags.iter().any(|f| f == ONE_SIZE), m.flags.iter().any(|f| f == BY_SIDE));
        let switch = div().flex().gap(px(4.)).children([(Which::Both, L!("Обе стороны")), (Which::Radiant, L!("Свет")), (Which::Dire, L!("Тьма"))].into_iter().map(|(w, name)| {
            choice(SharedString::from(format!("mapSide:{kind}:{w:?}")), name, which == w)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.studio.map.which[kind] = w;
                    cx.notify();
                }))
                .into_any_element()
        }));
        let sets_for_pick = sets.clone();
        let pick = move |this: &mut Shell, id: Option<String>, _: &mut Context<Shell>| {
            let m = &mut this.studio.map;
            let file = id.as_deref().and_then(|i| i.strip_prefix(MOD)).map(str::to_string);
            let set = id.as_ref().and_then(|i| sets_for_pick.iter().find(|o| &o.id == i));
            m.chosen[kind] = if file.is_some() {
                // a catalog mod changes every tree of the map: the sets come off both sides
                Sides::default()
            } else if kind == TOWERS && which == Which::Both {
                lv::both_sides(&sets_for_pick, id.as_deref())
            } else {
                lv::sides_for(set, which, &m.chosen[kind])
            };
            if kind == TREES {
                m.mod_tree = file;
            }
        };
        let tiles = self.look_tiles(if trees { "mapTrees" } else { "mapTowers" }, tiles, value, trees, cx, pick);
        let mut el = block(active, if trees { L!("Деревья") } else { L!("Башни") }, None).child(switch).child(tiles).when_some(line, |d, l| d.child(step_line(l)));
        if trees {
            el = el
                .child(self.tick_row("mapOneSize".into(), one_size, L!("Все деревья одного размера и ровно"), cx, |this, _| this.map_flag(ONE_SIZE)))
                .when(one_size, |d| d.child(step_line(L!("Карта рисует часть деревьев меньше и поворачивает каждое по-своему. С этим все деревья в полный размер и без поворота: пеньки, кубы и другие моды из одной модели встают по квадратам карты. Где деревья стоят и что загораживают, не меняется"))))
                .child(self.tick_row("mapBySide".into(), by_side, L!("Деревья по сторонам"), cx, |this, _| this.map_flag(BY_SIDE)))
                .when(by_side, |d| d.child(step_line(L!("На каждой половине карты будут модели деревьев своей стороны: свои у Света и свои у Тьмы. Полезно для модов на деревья с разным видом для сторон"))))
                .child(step_line(L!("Наборы деревьев из игры, свои на каждой стороне, и моды из каталога. Мод скачивается, как при установке")));
        } else {
            el = el.child(step_line(L!("Башни любого события игры, свои у Света и у Тьмы")));
        }
        el.into_any_element()
    }

    /// My mods' menu and the tiles: which window built this record.
    pub(super) fn map_tool_of(generated: &Value) -> Option<StudioTool> {
        if generated["map"].is_array() {
            Some(StudioTool::Map)
        } else if generated["decor"].is_array() {
            Some(StudioTool::Optimize)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod weather_tests {
    use super::*;

    #[test]
    fn a_weather_item_is_found_in_the_maps_list() {
        let list = json!([{ "id": "10704", "name": "Weather Snow", "key": "snow" }]);
        assert_eq!(weather_key(&list, "10704").as_deref(), Some("snow"));
        assert_eq!(weather_key(&list, "555"), None);
        assert_eq!(weather_key(&Value::Null, "10704"), None);
    }
}
