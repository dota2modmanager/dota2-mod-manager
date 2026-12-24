//! The effect editor of the Workshop (renderer/catalog/fx/EffectModal.tsx, views/catalog/effects.ts):
//! find one of the game's effects by hero, ability or file, change its size, count, life, speed and
//! colour for all of it or one of its systems, see it play (stage3d.rs), then build it. The files are
//! changed by the core exactly as in the web.

use std::collections::BTreeMap;

use gpui::{div, img, prelude::*, px, AnyElement, Context, Entity, FontWeight, ObjectFit, SharedString, Window};
use serde_json::{json, Map, Value};

use super::pref3d::Place;
use super::studio::StudioTool;
use super::widgets::{btn, check_box, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::item_gems::{from_hex, to_hex};
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// EffectModal.tsx WHOLE: the sliders on every system of the effect.
pub const WHOLE: &str = "*";

/// One system's changes (api/fx.ts EffectEdit): percent of what the file says, and a colour.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Edit {
    size: Option<u32>,
    count: Option<u32>,
    life: Option<u32>,
    speed: Option<u32>,
    tint: Option<String>,
}

type Edits = BTreeMap<String, Edit>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Size,
    Count,
    Life,
    Speed,
}

impl Edit {
    fn is_empty(&self) -> bool {
        *self == Edit::default()
    }

    fn slot(&mut self, f: Field) -> &mut Option<u32> {
        match f {
            Field::Size => &mut self.size,
            Field::Count => &mut self.count,
            Field::Life => &mut self.life,
            Field::Speed => &mut self.speed,
        }
    }

    fn get(&self, f: Field) -> u32 {
        match f {
            Field::Size => self.size,
            Field::Count => self.count,
            Field::Life => self.life,
            Field::Speed => self.speed,
        }
        .unwrap_or(100)
    }
}

/// The edits as the core takes them: only the keys that differ from the file.
pub fn edits_json(e: &Edits) -> Value {
    let mut all = Map::new();
    for (k, v) in e {
        let mut o = Map::new();
        for (name, n) in [("size", v.size), ("count", v.count), ("life", v.life), ("speed", v.speed)] {
            if let Some(n) = n {
                o.insert(name.into(), json!(n));
            }
        }
        if let Some(t) = &v.tint {
            o.insert("tint".into(), json!(t));
        }
        all.insert(k.clone(), Value::Object(o));
    }
    Value::Object(all)
}

pub fn edits_from(v: &Value) -> Edits {
    let mut out = Edits::new();
    for (k, o) in v.as_object().into_iter().flatten() {
        let n = |name: &str| o[name].as_f64().map(|n| n.round() as u32);
        let e = Edit { size: n("size"), count: n("count"), life: n("life"), speed: n("speed"), tint: o["tint"].as_str().map(str::to_string) };
        if !e.is_empty() {
            out.insert(k.clone(), e);
        }
    }
    out
}

/// effects.ts edit: a percent of 100 is the file's own and leaves the key out; an emptied system leaves the map.
fn set_percent(edits: &mut Edits, chosen: &str, f: Field, v: u32) {
    let e = edits.entry(chosen.to_string()).or_default();
    *e.slot(f) = (v != 100).then_some(v);
    if e.is_empty() {
        edits.remove(chosen);
    }
}

fn set_tint(edits: &mut Edits, chosen: &str, tint: Option<String>) {
    let e = edits.entry(chosen.to_string()).or_default();
    e.tint = tint;
    if e.is_empty() {
        edits.remove(chosen);
    }
}

/// effects.ts key: what tells the changes on now from the ones on screen.
fn key(e: &Edits, items: bool) -> String {
    format!("{items}{}", edits_json(e))
}

/// EffectModal.tsx Slider: 10 to 300 percent in steps of 5, from where the mouse is across the line.
fn percent_at(x: f32) -> u32 {
    let steps = (x.clamp(0., 1.) * 58.).round() as u32;
    10 + steps * 5
}

fn part_of(v: u32) -> f32 {
    (v.clamp(10, 300) - 10) as f32 / 290.
}

/// EffectModal.tsx last/folder: the file's name and where it lies.
fn last(p: &str) -> String {
    p.trim_end_matches(".vpcf").rsplit('/').next().unwrap_or(p).to_string()
}

fn folder(p: &str) -> String {
    let p = p.strip_prefix("particles/").unwrap_or(p);
    let mut parts: Vec<&str> = p.split('/').collect();
    parts.pop();
    parts.join("/")
}

#[derive(Clone)]
struct Group {
    id: String,
    kind: String,
    ability: Option<String>,
    name: Option<String>,
    paths: Vec<String>,
}

impl Group {
    fn title(&self) -> String {
        match self.kind.as_str() {
            "ability" => self.name.clone().or_else(|| self.ability.clone()).unwrap_or_default(),
            "items" => L!("Эффекты предметов"),
            _ => L!("Другие эффекты героя"),
        }
    }
}

struct Opened {
    path: String,
    name: String,
    systems: Vec<(String, u32)>,
    variants: u32,
    items: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Busy {
    #[default]
    No,
    Load,
    Build,
}

#[derive(Default)]
pub struct EffectsUi {
    read: bool,
    search: Option<Entity<TextInput>>,
    hex: Option<Entity<TextInput>>,
    query: String,
    results: Vec<String>,
    /// hero, ability, name
    hits: Vec<(String, String, String)>,
    saved: Vec<(String, String)>,
    heroes: Vec<(String, String)>,
    hero: Option<String>,
    /// bumped on hero change / clear so late fx:hero replies are dropped
    hero_req: u64,
    groups: Vec<Group>,
    group: Option<String>,
    open: Option<Opened>,
    /// bumped on fx:load / Back so late fx:load replies cannot overwrite a newer selection
    load_req: u64,
    chosen: String,
    edits: Edits,
    /// key() of what is built now
    on: String,
    /// goes up each time the effect is asked to play again
    play: u32,
    installed: bool,
    busy: Busy,
}

impl Shell {
    /// views/catalog/effects.ts openEffects: the window opens on the search.
    pub fn open_effects(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Effects, cx);
    }

    fn fx_read(&mut self, cx: &mut Context<Self>) {
        self.studio.fx.read = true;
        self.fx_search(String::new(), cx);
        self.call("fx:heroes", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let mut list: Vec<(String, String)> = v["heroes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|h| (h["hero"].as_str().unwrap_or("").to_string(), h["name"].as_str().unwrap_or("").to_string()))
                    .collect();
                list.sort_by_key(|a| a.1.to_lowercase());
                this.studio.fx.heroes = list;
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn fx_search(&mut self, q: String, cx: &mut Context<Self>) {
        self.studio.fx.query = q.clone();
        self.call("fx:search", vec![json!(q)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let fx = &mut this.studio.fx;
                // a later word has been typed since
                if fx.query != q {
                    return;
                }
                fx.results = v["paths"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect();
                fx.hits = v["abilities"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| (a["hero"].as_str().unwrap_or("").into(), a["ability"].as_str().unwrap_or("").into(), a["name"].as_str().unwrap_or("").into()))
                    .collect();
                fx.saved = v["saved"].as_array().into_iter().flatten().map(|s| (s["path"].as_str().unwrap_or("").into(), s["name"].as_str().unwrap_or("").into())).collect();
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// effects.ts showHero: a hero's effects, ability by ability.
    fn fx_hero(&mut self, hero: Option<String>, group: Option<String>, cx: &mut Context<Self>) {
        self.studio.fx.hero_req = self.studio.fx.hero_req.wrapping_add(1);
        let req = self.studio.fx.hero_req;
        let Some(hero) = hero else {
            let fx = &mut self.studio.fx;
            fx.hero = None;
            fx.groups.clear();
            fx.group = None;
            cx.notify();
            return;
        };
        self.call("fx:hero", vec![json!(hero)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let fx = &mut this.studio.fx;
                if fx.hero_req != req {
                    return;
                }
                fx.groups = v["groups"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|g| Group {
                        id: g["id"].as_str().unwrap_or("").into(),
                        kind: g["kind"].as_str().unwrap_or("").into(),
                        ability: g["ability"].as_str().map(str::to_string),
                        name: g["name"].as_str().map(str::to_string),
                        paths: g["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect(),
                    })
                    .collect();
                fx.hero = Some(hero);
                fx.group = group;
                fx.query.clear();
                fx.results.clear();
                fx.hits.clear();
                if let Some(s) = fx.search.clone() {
                    s.update(cx, |i, cx| i.set_text("", cx));
                }
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// effects.ts showGroup: an ability opens whole, one effect alone opens at once.
    fn fx_group(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let g = self.studio.fx.groups.iter().find(|g| Some(&g.id) == id.as_ref()).cloned();
        if let (Some(g), Some(hero)) = (&g, self.studio.fx.hero.clone())
            && let Some(a) = &g.ability
        {
            return self.fx_load(format!("ability:{hero}/{a}"), cx);
        }
        self.studio.fx.group = id;
        if let Some(g) = g.filter(|g| g.paths.len() == 1) {
            self.fx_load(g.paths[0].clone(), cx);
        }
        cx.notify();
    }

    pub fn fx_load(&mut self, path: String, cx: &mut Context<Self>) {
        self.studio.fx.load_req = self.studio.fx.load_req.wrapping_add(1);
        let req = self.studio.fx.load_req;
        self.studio.fx.busy = Busy::Load;
        cx.notify();
        self.call("fx:load", vec![json!(path)], cx, move |this, r, cx| {
            if this.studio.fx.load_req != req {
                return;
            }
            this.studio.fx.busy = Busy::No;
            match r {
                Ok(v) => {
                    let edits = edits_from(&v["edits"]);
                    let items = v["items"] == true;
                    let fx = &mut this.studio.fx;
                    fx.on = key(&edits, items);
                    fx.installed = !edits.is_empty();
                    fx.edits = edits;
                    fx.chosen = WHOLE.to_string();
                    fx.open = Some(Opened {
                        path: v["path"].as_str().unwrap_or("").into(),
                        name: v["name"].as_str().unwrap_or("").into(),
                        systems: v["systems"].as_array().into_iter().flatten().map(|s| (s["path"].as_str().unwrap_or("").to_string(), s["depth"].as_u64().unwrap_or(0) as u32)).collect(),
                        variants: v["variants"].as_u64().unwrap_or(0) as u32,
                        items,
                    });
                    this.fx_sync_hex(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
    }

    /// The hex line shows the colour of the system the sliders are on.
    fn fx_sync_hex(&mut self, cx: &mut Context<Self>) {
        let fx = &self.studio.fx;
        let text = fx.edits.get(&fx.chosen).and_then(|e| e.tint.clone()).unwrap_or_default();
        if let Some(h) = fx.hex.clone() {
            h.update(cx, |i, cx| i.set_text(&text, cx));
        }
    }

    fn fx_same(&self) -> bool {
        let fx = &self.studio.fx;
        fx.open.as_ref().is_some_and(|o| key(&fx.edits, o.items) == fx.on)
    }

    fn fx_install(&mut self, cx: &mut Context<Self>) {
        let fx = &mut self.studio.fx;
        let Some(o) = &fx.open else { return };
        if fx.busy != Busy::No {
            return;
        }
        let (path, edits, items) = (o.path.clone(), edits_json(&fx.edits), o.items);
        let sent_key = key(&fx.edits, items);
        fx.busy = Busy::Build;
        self.call("fx:install", vec![json!(path), edits, json!(items)], cx, move |this, r, cx| {
            let fx = &mut this.studio.fx;
            fx.busy = Busy::No;
            match r {
                Ok(_) => {
                    if fx.open.as_ref().is_some_and(|o| o.path == path) {
                        fx.on = sent_key;
                        fx.installed = true;
                    }
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    this.load_library(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// A line of a list: the name, optional leading icon, optional modified dot, and folder under it.
    #[allow(clippy::too_many_arguments)]
    fn fx_row(&self, id: SharedString, label: String, small: String, on: bool, depth: u32, marked: bool, lead: Option<&'static str>, f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static, cx: &mut Context<Self>) -> AnyElement {
        let pl = match depth {
            0 => 8.,
            1 => 16.,
            _ => 24.,
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(pl))
            .pr(px(8.))
            .py(px(4.))
            .rounded(px(RADIUS_XS))
            .when(on, |d| d.bg(surface()))
            .text_color(if on { text() } else { muted() })
            .cursor_pointer()
            .hover(|s| s.text_color(text())).lit(surface(), None)
            .when_some(lead, |d, ic| d.child(div().size(px(24.)).flex_none().rounded(px(RADIUS_XS)).flex().items_center().justify_center().child(icon(ic, 16.))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().min_w_0().truncate().text_size(px(TEXT_SM)).child(label))
                            .when(marked, |d| d.child(div().size(px(4.)).flex_none().rounded_full().bg(primary()))),
                    )
                    .when(!small.is_empty(), |d| d.child(div().min_w_0().truncate().text_size(px(TEXT_XS)).text_color(faint()).child(small))),
            )
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
            .into_any_element()
    }

    fn fx_back(&self, id: &'static str, label: String, cx: &mut Context<Self>, f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> AnyElement {
        btn(id, Btn::Ghost, Size::Sm, Some("arrow_back"), label).self_start().on_click(cx.listener(move |this, _, _, cx| f(this, cx))).into_any_element()
    }

    /// The left column: the search, or the systems of the open effect.
    fn fx_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // as tall as the longest list, so the window keeps its size from one step to the next
        let mut col = div().min_h(px(480.)).flex().flex_col().gap(px(8.));
        if let Some(o) = &self.studio.fx.open {
            let ability = o.path.starts_with("ability:");
            let chosen = self.studio.fx.chosen.clone();
            let marked = |k: &str| self.studio.fx.edits.contains_key(k);
            let mut rows = vec![(WHOLE.to_string(), if ability { L!("Вся способность") } else { L!("Весь эффект") }, 0u32)];
            rows.extend(o.systems.iter().map(|(p, d)| (p.clone(), last(p), (*d).min(3))));
            let marks: Vec<bool> = rows.iter().map(|r| marked(&r.0)).collect();
            col = col.child(self.fx_back("fxBack", L!("К поиску"), cx, |this, cx| {
                let fx = &mut this.studio.fx;
                fx.load_req = fx.load_req.wrapping_add(1);
                fx.open = None;
                fx.edits.clear();
                fx.chosen = WHOLE.to_string();
                fx.installed = false;
                let q = fx.query.clone();
                this.fx_search(q, cx);
                cx.notify();
            }));
            let mut list = div().id("fxSystems").flex().flex_col().max_h(px(440.)).overflow_y_scroll();
            for (i, (p, name, depth)) in rows.into_iter().enumerate() {
                let on = chosen == p;
                list = list.child(self.fx_row(SharedString::from(format!("fxSys{i}")), name, String::new(), on, depth, marks[i], None, move |this, cx| {
                    this.studio.fx.chosen = p.clone();
                    this.fx_sync_hex(cx);
                    cx.notify();
                }, cx));
            }
            return col.child(list).into_any_element();
        }
        if self.studio.fx.search.is_none() {
            let input = cx.new(|cx| TextInput::new(L!("Герой, способность или файл"), cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                let q = input.read(cx).text().to_string();
                if q != this.studio.fx.query {
                    this.fx_search(q, cx);
                }
            })
            .detach();
            self.studio.fx.search = Some(input);
        }
        let search = self.studio.fx.search.clone().unwrap();
        col = col.child(div().h(px(32.)).px(px(12.)).flex().items_center().rounded(px(RADIUS_SM)).bg(surface()).border_1().border_color(border()).child(div().flex_1().min_w_0().child(search)));
        let q = self.studio.fx.query.trim().to_lowercase();
        let fx = &self.studio.fx;
        let files = |paths: &[String], this: &Shell, cx: &mut Context<Self>| {
            let mut ul = div().id("fxFiles").flex().flex_col().max_h(px(440.)).overflow_y_scroll();
            for (i, p) in paths.iter().enumerate() {
                let path = p.clone();
                ul = ul.child(this.fx_row(SharedString::from(format!("fxFile{i}")), last(p), folder(p), false, 0, false, None, move |this, cx| this.fx_load(path.clone(), cx), cx));
            }
            ul
        };
        if !q.is_empty() {
            let shown: Vec<(String, String)> = fx.heroes.iter().filter(|h| h.1.to_lowercase().contains(&q) || h.0.contains(&q)).cloned().collect();
            let (hits, results) = (fx.hits.clone(), fx.results.clone());
            col = self.fx_heroes(col, shown, cx);
            if !hits.is_empty() {
                let mut ul = div().flex().flex_col();
                for (i, (hero, ability, name)) in hits.iter().enumerate() {
                    let who = self.studio.fx.heroes.iter().find(|h| &h.0 == hero).map(|h| h.1.clone()).unwrap_or_default();
                    let (hero, ability) = (hero.clone(), ability.clone());
                    ul = ul.child(self.fx_row(SharedString::from(format!("fxHit{i}")), name.clone(), who, false, 0, false, None, move |this, cx| this.fx_hit(hero.clone(), ability.clone(), cx), cx));
                }
                col = col.child(ul);
            }
            if !results.is_empty() {
                col = col.child(files(&results, self, cx));
            }
            if results.is_empty() && hits.is_empty() {
                col = col.child(Shell::studio_note(L!("Ничего не нашлось")));
            }
        } else if let Some(hero) = fx.hero.clone() {
            let name = fx.heroes.iter().find(|h| h.0 == hero).map(|h| h.1.clone()).unwrap_or_default();
            let group = fx.groups.iter().find(|g| Some(&g.id) == fx.group.as_ref()).cloned();
            let groups = fx.groups.clone();
            col = col.child(self.fx_back("fxHeroBack", if group.is_some() { name } else { L!("Все герои") }, cx, {
                let in_group = group.is_some();
                move |this, cx| if in_group { this.fx_group(None, cx) } else { this.fx_hero(None, None, cx) }
            }));
            if let Some(g) = group {
                col = col.child(files(&g.paths, self, cx));
            } else {
                let mut ul = div().id("fxGroups").flex().flex_col().max_h(px(440.)).overflow_y_scroll();
                for (i, g) in groups.iter().enumerate() {
                    let id = g.id.clone();
                    let lead = if g.kind == "items" { "shield" } else { "auto_awesome" };
                    ul = ul.child(self.fx_row(SharedString::from(format!("fxGroup{i}")), g.title(), String::new(), false, 0, false, Some(lead), move |this, cx| this.fx_group(Some(id.clone()), cx), cx));
                }
                if groups.is_empty() {
                    ul = ul.child(Shell::studio_note(L!("У этого героя не нашлось своих эффектов")));
                }
                col = col.child(ul);
            }
        } else {
            let saved = fx.saved.clone();
            let heroes = fx.heroes.clone();
            if !saved.is_empty() {
                col = col.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Уже изменённые")));
                let mut ul = div().flex().flex_col();
                for (i, (p, name)) in saved.into_iter().enumerate() {
                    ul = ul.child(self.fx_row(SharedString::from(format!("fxSaved{i}")), name, String::new(), false, 0, false, None, move |this, cx| this.fx_load(p.clone(), cx), cx));
                }
                col = col.child(ul);
            }
            col = self.fx_heroes(col, heroes, cx);
        }
        col.into_any_element()
    }

    /// catalog.css `.fx-heroes` / `.fx-hero`: 4-column grid of 16:10 hero portraits.
    fn fx_heroes(&mut self, col: Div2, heroes: Vec<(String, String)>, cx: &mut Context<Self>) -> Div2 {
        if heroes.is_empty() {
            return col;
        }
        let mut grid = div().grid().grid_cols(4).gap(px(4.));
        for (hero, name) in heroes {
            let pic = self.portrait(&hero, cx);
            let h = hero.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("fxHero-{hero}")))
                    .h(px(40.))
                    .rounded(px(RADIUS_XS))
                    .overflow_hidden()
                    .bg(surface())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.border_2().border_color(border_strong()))
                    .child(match pic {
                        Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                        None => div().px(px(3.)).truncate().text_size(px(TEXT_XS)).text_color(muted()).child(name).into_any_element(),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.fx_hero(Some(h.clone()), None, cx))),
            );
        }
        col.child(div().id("fxHeroes").max_h(px(440.)).overflow_y_scroll().child(grid))
    }

    /// effects.ts showHit: the hero, then the ability's line.
    fn fx_hit(&mut self, hero: String, ability: String, cx: &mut Context<Self>) {
        self.fx_hero(Some(hero.clone()), None, cx);
        // the ability opens whole by its own path, as showGroup does for a line with an ability
        self.fx_load(format!("ability:{hero}/{ability}"), cx);
    }

    fn fx_slider(&self, id: &'static str, label: String, f: Field, cx: &mut Context<Self>) -> AnyElement {
        let fx = &self.studio.fx;
        let v = fx.edits.get(&fx.chosen).map_or(100, |e| e.get(f));
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("{label} {v}%")))
            .child(self.slider(id, part_of(v), false, cx, move |this, x, _, cx| {
                let fx = &mut this.studio.fx;
                let chosen = fx.chosen.clone();
                set_percent(&mut fx.edits, &chosen, f, percent_at(x));
                cx.notify();
            }))
            .into_any_element()
    }

    /// EffectModal Controls: four sliders in a 2x2 grid, the colour row, and the items switch.
    fn fx_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.studio.fx.hex.is_none() {
            let input = cx.new(|cx| TextInput::new("#FFAF00", cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                let text = input.read(cx).text().to_string();
                let fx = &mut this.studio.fx;
                if let Some(c) = from_hex(&text) {
                    let hex = to_hex(c).to_lowercase();
                    let chosen = fx.chosen.clone();
                    if fx.edits.get(&chosen).and_then(|e| e.tint.as_ref()) != Some(&hex) {
                        set_tint(&mut fx.edits, &chosen, Some(hex));
                        cx.notify();
                    }
                }
            })
            .detach();
            self.studio.fx.hex = Some(input);
            self.fx_sync_hex(cx);
        }
        let hex = self.studio.fx.hex.clone().unwrap();
        let tint = self.studio.fx.edits.get(&self.studio.fx.chosen).and_then(|e| e.tint.clone());
        let swatch = tint.as_deref().and_then(from_hex).map_or(white(), |[r, g, b]| gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32));
        let (variants, items) = self.studio.fx.open.as_ref().map_or((0, false), |o| (o.variants, o.items));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_x(px(16.))
                    .gap_y(px(8.))
                    .child(self.fx_slider("fxSize", L!("Размер"), Field::Size, cx))
                    .child(self.fx_slider("fxCount", L!("Количество"), Field::Count, cx))
                    .child(self.fx_slider("fxLife", L!("Время жизни"), Field::Life, cx))
                    .child(self.fx_slider("fxSpeed", L!("Скорость"), Field::Speed, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().size(px(24.)).flex_none().rounded(px(RADIUS_XS)).bg(swatch).border_1().border_color(border()))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(match &tint {
                        Some(t) => L!("Цвет {0}", t),
                        None => L!("Свой цвет эффекта"),
                    }))
                    .child(div().w(px(110.)).px(px(8.)).py(px(4.)).rounded(px(RADIUS_SM)).bg(surface()).border_1().border_color(border()).child(hex))
                    .when(tint.is_some(), |d| {
                        d.child(btn("fxTintOff", Btn::Ghost, Size::Sm, None, L!("Убрать")).on_click(cx.listener(|this, _, _, cx| {
                            let fx = &mut this.studio.fx;
                            let chosen = fx.chosen.clone();
                            set_tint(&mut fx.edits, &chosen, None);
                            this.fx_sync_hex(cx);
                            cx.notify();
                        })))
                    }),
            )
            .when(variants > 0, |d| {
                d.child(
                    div()
                        .id("fxItems")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(TEXT_SM))
                        .text_color(muted())
                        .cursor_pointer()
                        .child(check_box(items, false))
                        .child(L!("И на версиях от предметов: {0}", variants))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(o) = &mut this.studio.fx.open {
                                o.items = !o.items;
                            }
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    /// The whole window (EffectModal.tsx): 280px list left, 16:9 stage + controls right, actions and
    /// note along the bottom once an effect is open.
    pub fn studio_fx_body(&mut self, inner_w: f32, window: &mut Window, cx: &mut Context<Self>) -> (String, AnyElement) {
        if !self.studio.fx.read {
            self.fx_read(cx);
        }
        let title = self.studio.fx.open.as_ref().map_or_else(|| L!("Редактор эффектов"), |o| o.name.clone());
        let list = self.fx_list(cx);
        let right_w = (inner_w - 280. - 16.).max(260.);
        let stage_h = (right_w * 9. / 16.).min(380.);
        let open = self.studio.fx.open.as_ref().map(|o| (o.path.clone(), edits_json(&self.studio.fx.edits), self.studio.fx.play));
        let is_open = open.is_some();
        let right = if let Some(open) = open {
            let (key, blank) = (open.0.clone(), div().into_any_element());
            let stage = self.gate3d(Place::Effects, &key, blank, window, cx, |this, _, window, cx| this.effect3d_stage(open, window, cx));
            let replay = div()
                .id("fxReplay")
                .size(px(32.))
                .rounded_full()
                .bg(surface_hover())
                .text_color(text())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .lit(state_active(), None)
                .child(icon("replay", 18.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.studio.fx.play += 1;
                    cx.notify();
                }));
            let stage = div()
                .relative()
                .h(px(stage_h))
                .rounded(px(RADIUS_SM))
                .overflow_hidden()
                .bg(bg_deep())
                .child(stage)
                .child(div().absolute().right(px(8.)).bottom(px(8.)).child(replay));
            div().flex().flex_col().gap(px(12.)).child(stage).child(self.fx_controls(cx)).into_any_element()
        } else {
            let ic = if self.studio.fx.busy == Busy::Load { "progress_activity" } else { "auto_awesome" };
            div()
                .h(px(stage_h))
                .rounded(px(RADIUS_SM))
                .bg(bg_deep())
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .px(px(24.))
                .text_size(px(TEXT_SM))
                .text_color(faint())
                .text_center()
                .child(icon(ic, 26.))
                .child(L!("Выбери героя и способность слева: эффект заиграет здесь"))
                .into_any_element()
        };
        let (changed, busy, installed) = (!self.studio.fx.edits.is_empty(), self.studio.fx.busy, self.studio.fx.installed);
        let same = self.fx_same();
        let actions = is_open.then(|| {
            let install = if busy == Busy::Build {
                Shell::studio_busy_btn("fxInstallBtn", L!("Собираю…")).into_any_element()
            } else {
                let ready = changed && !same;
                btn("fxInstallBtn", Btn::Primary, Size::Md, Some("download"), if installed { L!("Обновить") } else { L!("Поставить") })
                    .when(!ready, |d| d.opacity(0.45))
                    .when(ready, |d| d.on_click(cx.listener(|this, _, _, cx| this.fx_install(cx))))
                    .into_any_element()
            };
            Shell::studio_actions().child(install).when(changed, |d| {
                d.child(btn("fxResetBtn", Btn::Ghost, Size::Md, None, L!("Вернуть всё как в игре")).on_click(cx.listener(|this, _, _, cx| {
                    this.studio.fx.edits.clear();
                    this.fx_sync_hex(cx);
                    cx.notify();
                })))
            })
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .child(div().w(px(280.)).flex_none().child(list))
                    .child(div().flex_1().min_w_0().font_weight(FontWeight::NORMAL).child(right)),
            )
            .children(actions)
            .when(is_open, |d| d.child(Shell::studio_note(L!("Просмотр примерный: форму спрайтов и следы точно показывает только игра. Эффект заменится везде, где игра его играет."))))
            .into_any_element();
        (title, body)
    }
}

type Div2 = gpui::Div;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hundred_percent_leaves_the_key_and_an_empty_system_leaves_the_map() {
        let mut e = Edits::new();
        set_percent(&mut e, WHOLE, Field::Size, 150);
        assert_eq!(edits_json(&e), json!({ "*": { "size": 150 } }));
        set_percent(&mut e, WHOLE, Field::Size, 100);
        assert!(e.is_empty());
    }

    #[test]
    fn tint_stays_with_the_percents() {
        let mut e = Edits::new();
        set_tint(&mut e, "a.vpcf", Some("#ff0000".into()));
        set_percent(&mut e, "a.vpcf", Field::Life, 40);
        assert_eq!(edits_json(&e), json!({ "a.vpcf": { "life": 40, "tint": "#ff0000" } }));
        assert_eq!(edits_from(&edits_json(&e)), e);
    }

    #[test]
    fn slider_runs_from_10_to_300_in_fives() {
        assert_eq!(percent_at(0.), 10);
        assert_eq!(percent_at(1.), 300);
        assert_eq!(percent_at(0.5), 155);
        assert_eq!(part_of(10), 0.);
        assert_eq!(part_of(300), 1.);
    }

    #[test]
    fn file_names_as_effect_modal_shows_them() {
        assert_eq!(last("particles/units/a/b.vpcf"), "b");
        assert_eq!(folder("particles/units/a/b.vpcf"), "units/a");
    }
}
