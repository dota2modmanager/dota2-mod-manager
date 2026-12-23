//! The HUD editor of the Workshop (renderer/catalog/hud/HudModal.tsx, parts.ts, views/catalog/hud.ts):
//! the game's screen as a plan with its panels on it, to drag, size, tint or hide, then the build.
//! The arrow keys move the chosen panel by a pixel, by ten with Shift.

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use serde_json::{json, Value};

use super::studio::StudioTool;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::item_gems::{from_hex, to_hex};
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

/// What was changed on one panel (parts.ts HudPart).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Part {
    id: String,
    scale: Option<i32>,
    x: Option<i32>,
    y: Option<i32>,
    opacity: Option<i32>,
    tint: Option<String>,
    hidden: bool,
}

impl Part {
    fn bare(&self) -> bool {
        self.scale.is_none() && self.x.is_none() && self.y.is_none() && self.opacity.is_none() && self.tint.is_none() && !self.hidden
    }

    fn json(&self) -> Value {
        let mut o = json!({ "id": self.id });
        for (k, v) in [("scale", self.scale), ("x", self.x), ("y", self.y), ("opacity", self.opacity)] {
            if let Some(v) = v {
                o[k] = json!(v);
            }
        }
        if let Some(t) = &self.tint {
            o["tint"] = json!(t);
        }
        if self.hidden {
            o["hidden"] = json!(true);
        }
        o
    }

    fn from(v: &Value) -> Part {
        let n = |k: &str| v[k].as_f64().map(|n| n.round() as i32);
        Part { id: v["id"].as_str().unwrap_or("").into(), scale: n("scale"), x: n("x"), y: n("y"), opacity: n("opacity"), tint: v["tint"].as_str().map(str::to_string), hidden: v["hidden"] == true }
    }
}

/// A panel at rest (parts.ts PartShape).
struct Shape {
    id: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ax: f32,
    ay: f32,
    cols: u16,
    rows: u16,
    inside: bool,
}

#[allow(clippy::too_many_arguments)]
const fn sh(id: &'static str, x: f32, y: f32, w: f32, h: f32, ax: f32, ay: f32, cols: u16, rows: u16, inside: bool) -> Shape {
    Shape { id, x, y, w, h, ax, ay, cols, rows, inside }
}

const STAGE: [f32; 2] = [1920., 1080.];

/// parts.ts SHAPES, read off the game at 1920 x 1080.
const SHAPES: [Shape; 14] = [
    sh("lower_hud", 500., 935., 900., 145., 0.5, 1., 0, 0, false),
    sh("PortraitGroup", 540., 942., 100., 138., 0., 1., 0, 0, true),
    sh("stats_container", 640., 942., 60., 138., 0., 1., 0, 0, true),
    sh("abilities", 712., 942., 413., 74., 0., 1., 5, 1, true),
    sh("health_mana", 712., 1018., 413., 58., 0., 1., 1, 2, true),
    sh("inventory", 1138., 938., 198., 142., 1., 1., 3, 2, true),
    sh("topbar", 546., 0., 830., 42., 0.5, 0., 10, 1, false),
    sh("minimap_container", 0., 800., 280., 280., 0., 1., 0, 0, false),
    sh("shop_launcher_block", 1628., 976., 292., 104., 1., 1., 0, 0, false),
    sh("combat_events", 0., 395., 250., 150., 0., 0., 0, 0, false),
    sh("HudChat", 300., 640., 560., 160., 0., 1., 0, 0, false),
    // the three below are off the game's styles: a column under the menu buttons, and the corner
    sh("quickstats", 0., 60., 180., 62., 0., 0., 0, 0, false),
    sh("PlusStatus", 0., 126., 180., 38., 0., 0., 0, 0, false),
    sh("NetGraph", 1700., 0., 220., 44., 1., 0., 0, 0, false),
];

/// The width of the row of abilities that scales (parts.ts ABILITY_ROW).
const ABILITY_ROW: f32 = 250.;

fn is_left_of_row(id: &str) -> bool {
    matches!(id, "lower_hud" | "PortraitGroup" | "stats_container")
}

fn is_wide_with_row(id: &str) -> bool {
    matches!(id, "lower_hud" | "abilities" | "health_mana")
}

fn shape_of(id: &str) -> &'static Shape {
    SHAPES.iter().find(|s| s.id == id).unwrap_or(&SHAPES[0])
}

fn scale_of(p: Option<&Part>) -> f32 {
    p.and_then(|p| p.scale).unwrap_or(100) as f32 / 100.
}

/// A panel's box with `parts` on, in the stage's pixels, and how much one of its own pixels covers.
#[derive(Debug, PartialEq)]
struct Boxed {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    unit: f32,
}

/// parts.ts boxOf.
fn box_of(s: &Shape, parts: &[Part]) -> Boxed {
    let find = |id: &str| parts.iter().find(|p| p.id == id);
    let own = find(s.id);
    let bar = if s.inside { find("lower_hud") } else { None };
    let bar_shape = shape_of("lower_hud");
    let k = scale_of(bar);
    let k2 = k * scale_of(own);
    let widen = ABILITY_ROW * (scale_of(find("abilities")) - 1.) * k;
    let shift = if is_left_of_row(s.id) || is_wide_with_row(s.id) {
        -widen / 2.
    } else if s.id == "inventory" {
        widen / 2.
    } else {
        0.
    };
    let across = if is_wide_with_row(s.id) { widen } else { 0. };
    let (px, py) = (s.x + s.w * s.ax, s.y + s.h * s.ay);
    let (hx, hy) = (bar_shape.x + bar_shape.w * bar_shape.ax, bar_shape.y + bar_shape.h * bar_shape.ay);
    let ax = if s.inside { hx + (px - hx) * k + bar.and_then(|b| b.x).unwrap_or(0) as f32 } else { px };
    let ay = if s.inside { hy + (py - hy) * k + bar.and_then(|b| b.y).unwrap_or(0) as f32 } else { py };
    let wide = if s.id == "abilities" { s.w * k } else { s.w * k2 };
    Boxed {
        x: ax - wide * s.ax + own.and_then(|p| p.x).unwrap_or(0) as f32 * k + shift,
        y: ay - s.h * k2 * s.ay + own.and_then(|p| p.y).unwrap_or(0) as f32 * k,
        w: wide + across,
        h: s.h * k2,
        unit: if s.inside { k } else { 1. },
    }
}

/// parts.ts withPatch: a panel with a change made, dropped when nothing is left on it.
fn with_patch(parts: &mut Vec<Part>, id: &str, patch: impl FnOnce(&mut Part)) {
    let mut p = parts.iter().find(|p| p.id == id).cloned().unwrap_or(Part { id: id.into(), ..Default::default() });
    patch(&mut p);
    parts.retain(|x| x.id != id);
    if !p.bare() {
        parts.push(p);
    }
}

/// parts.ts layoutKey: a layout as a value to compare.
fn layout_key(parts: &[Part]) -> String {
    let mut v: Vec<&Part> = parts.iter().collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    format!("{:?}", v)
}

/// A value on a slider from min to max in steps of 5, from where the mouse is across it.
fn snap(x: f32, min: i32, max: i32) -> i32 {
    min + (x.clamp(0., 1.) * (max - min) as f32 / 5.).round() as i32 * 5
}

/// A panel shift on a step of 5, kept within channel_args.rs's [-1920, 1920].
fn clamp_shift(v: f32) -> i32 {
    ((v / 5.).round() as i32 * 5).clamp(-1920, 1920)
}

/// Where an arrow key takes a panel's shift.
fn nudged(key: &str, shift: bool, (x, y): (i32, i32)) -> Option<(i32, i32)> {
    let by = if shift { 10 } else { 1 };
    let (dx, dy) = match key {
        "left" => (-by, 0),
        "right" => (by, 0),
        "up" => (0, -by),
        "down" => (0, by),
        _ => return None,
    };
    Some(((x + dx).clamp(-1920, 1920), (y + dy).clamp(-1920, 1920)))
}

/// The panel under a point of the plan, the last drawn first.
fn hit(parts: &[Part], at: [f32; 2]) -> Option<&'static str> {
    let (x, y) = (at[0] * STAGE[0], at[1] * STAGE[1]);
    SHAPES.iter().rev().find(|s| {
        let b = box_of(s, parts);
        x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h
    }).map(|s| s.id)
}

/// HudModal.tsx partName.
fn part_name(id: &str) -> String {
    match id {
        "lower_hud" => L!("Нижняя панель"),
        "PortraitGroup" => L!("Портрет"),
        "stats_container" => L!("Характеристики"),
        "abilities" => L!("Способности"),
        "health_mana" => L!("Здоровье и мана"),
        "inventory" => L!("Предметы"),
        "topbar" => L!("Верхняя панель"),
        "minimap_container" => L!("Мини-карта"),
        "shop_launcher_block" => L!("Лавка и золото"),
        "combat_events" => L!("Лента событий"),
        "quickstats" => L!("Счёт и крипы"),
        "PlusStatus" => L!("Испытание Dota Plus"),
        "NetGraph" => L!("FPS и пинг"),
        _ => L!("Чат"),
    }
}

/// A panel held on the plan: its name, where it was taken, and where it lay.
type Held = (String, [f32; 2], i32, i32);

pub struct HudUi {
    read: bool,
    parts: Vec<Part>,
    /// the layout on now
    on: Vec<Part>,
    chosen: String,
    installed: bool,
    hud_mod: Option<String>,
    building: bool,
    /// a drag gesture on the plan: Some(Some(...)) dragging a panel, Some(None) pressed on empty space
    drag: Option<Option<Held>>,
    hex: Option<Entity<TextInput>>,
}

impl Default for HudUi {
    fn default() -> Self {
        HudUi { read: false, parts: vec![], on: vec![], chosen: "lower_hud".into(), installed: false, hud_mod: None, building: false, drag: None, hex: None }
    }
}

impl Shell {
    /// views/catalog/hud.ts openHud.
    pub fn open_hud(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Hud, cx);
    }

    fn hud_read(&mut self, cx: &mut Context<Self>) {
        self.studio.hud.read = true;
        self.call("hud:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let parts: Vec<Part> = v["installed"]["parts"].as_array().into_iter().flatten().map(Part::from).collect();
                let h = &mut this.studio.hud;
                h.installed = !v["installed"].is_null();
                h.hud_mod = v["hudMod"].as_str().map(str::to_string);
                h.on = parts.clone();
                h.parts = parts;
                this.hud_sync_hex(cx);
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// A key pressed while the editor is open: whether it moved the chosen panel.
    pub fn hud_key(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        if self.studio.tool != Some(StudioTool::Hud) || self.studio.hud.building || self.studio.hud.drag.is_some() {
            return false;
        }
        let h = &mut self.studio.hud;
        let at = h.parts.iter().find(|p| p.id == h.chosen).map_or((0, 0), |p| (p.x.unwrap_or(0), p.y.unwrap_or(0)));
        let Some((x, y)) = nudged(key, shift, at) else { return false };
        let chosen = h.chosen.clone();
        with_patch(&mut h.parts, &chosen, |p| {
            p.x = (x != 0).then_some(x);
            p.y = (y != 0).then_some(y);
        });
        cx.notify();
        true
    }

    fn hud_install(&mut self, cx: &mut Context<Self>) {
        let h = &mut self.studio.hud;
        if h.building {
            return;
        }
        h.building = true;
        let parts = h.parts.clone();
        let list = Value::Array(parts.iter().map(Part::json).collect());
        self.call("hud:install", vec![list], cx, move |this, r, cx| {
            let h = &mut this.studio.hud;
            h.building = false;
            match r {
                Ok(_) => {
                    h.on = parts;
                    h.installed = true;
                    this.call("hud:state", vec![], cx, |this, r, _| {
                        if let Ok(v) = r {
                            this.studio.hud_state = Some(v);
                        }
                    });
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    this.load_library(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The text line shows the tint of the chosen panel.
    fn hud_sync_hex(&mut self, cx: &mut Context<Self>) {
        let h = &self.studio.hud;
        let text = h.parts.iter().find(|p| p.id == h.chosen).and_then(|p| p.tint.clone()).unwrap_or_default();
        if let Some(i) = h.hex.clone() {
            i.update(cx, |i, cx| i.set_text(&text, cx));
        }
    }

    fn hud_choose(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.studio.hud.chosen != id {
            self.studio.hud.chosen = id.to_string();
            self.hud_sync_hex(cx);
        }
    }

    /// The plan: the panels as blocks with repeating cell grids (HudModal.tsx), one pad over them for the drag.
    fn hud_plan(&self, plan_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let h = &self.studio.hud;
        let plan_h = plan_w * 9. / 16.;
        let mut stage = div().relative().w(px(plan_w)).h(px(plan_h)).rounded(px(RADIUS_SM)).overflow_hidden().bg(bg_deep()).border_1().border_color(border());
        for s in SHAPES.iter() {
            let b = box_of(s, &h.parts);
            let p = h.parts.iter().find(|p| p.id == s.id);
            let hidden = p.is_some_and(|p| p.hidden);
            let tint = p.and_then(|p| p.tint.as_deref()).and_then(from_hex).map_or(primary(), |[r, g, b]| gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32));
            let frame = s.id == "lower_hud";
            let chosen = h.chosen == s.id;
            let fade = p.and_then(|p| p.opacity).unwrap_or(100) as f32 / 100.;
            let cells = (!hidden && s.cols > 0 && s.rows > 0).then(|| {
                let mut rows_el = div().size_full().flex().flex_col().gap(px(1.));
                for _ in 0..s.rows {
                    let mut r = div().flex_1().w_full().flex().gap(px(1.));
                    for _ in 0..s.cols {
                        r = r.child(div().flex_1().h_full().rounded(px(2.)).bg(alpha(tint, 0.40)));
                    }
                    rows_el = rows_el.child(r);
                }
                rows_el
            });
            stage = stage.child(
                div()
                    .absolute()
                    .left(gpui::relative(b.x / STAGE[0]))
                    .top(gpui::relative(b.y / STAGE[1]))
                    .w(gpui::relative(b.w / STAGE[0]))
                    .h(gpui::relative(b.h / STAGE[1]))
                    .rounded(px(RADIUS_XS))
                    .when(!hidden, |d| d.bg(alpha(tint, if frame { 0.12 } else { 0.34 })).opacity(fade))
                    .when(!hidden && frame && !chosen, |d| d.border_1().border_color(alpha(tint, 0.30)))
                    .when(hidden, |d| d.border_1().border_color(border_strong()))
                    .when(chosen, |d| d.border_2().border_color(primary()))
                    .children(cells),
            );
        }
        stage
            .cursor_pointer()
            .child(self.pad("hudPlan", cx, |this, at, done, cx| {
                if this.studio.hud.drag.is_none() && !done {
                    // the press: the panel under the mouse is chosen and taken; pressing empty space stays empty
                    let picked = hit(&this.studio.hud.parts, at).map(|id| {
                        let p = this.studio.hud.parts.iter().find(|p| p.id == id);
                        (id, (id.to_string(), at, p.and_then(|p| p.x).unwrap_or(0), p.and_then(|p| p.y).unwrap_or(0)))
                    });
                    if let Some((id, state)) = picked {
                        this.hud_choose(id, cx);
                        this.studio.hud.drag = Some(Some(state));
                    } else {
                        this.studio.hud.drag = Some(None);
                    }
                } else if let Some(Some((id, from, x0, y0))) = this.studio.hud.drag.clone() {
                    let h = &mut this.studio.hud;
                    let unit = box_of(shape_of(&id), &h.parts).unit;
                    // hud HudModal.tsx down: the way across the plan in the panel's own pixels, on a step of 5
                    let x = clamp_shift(x0 as f32 + (at[0] - from[0]) * STAGE[0] / unit);
                    let y = clamp_shift(y0 as f32 + (at[1] - from[1]) * STAGE[1] / unit);
                    with_patch(&mut h.parts, &id, |p| {
                        p.x = (x != 0).then_some(x);
                        p.y = (y != 0).then_some(y);
                    });
                }
                if done {
                    this.studio.hud.drag = None;
                }
            }))
            .into_any_element()
    }

    fn hud_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let h = &self.studio.hud;
        let mut col = div().flex().flex_col();
        for (i, s) in SHAPES.iter().enumerate() {
            let p = h.parts.iter().find(|p| p.id == s.id);
            let (hidden, changed) = (p.is_some_and(|p| p.hidden), p.is_some());
            let id = s.id;
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .rounded(px(RADIUS_XS))
                    .when(h.chosen == id, |d| d.bg(surface()))
                    .child(
                        div()
                            .id(SharedString::from(format!("hudList{i}")))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .pl(px(if s.inside { 16. } else { 8. }))
                            .pr(px(8.))
                            .py(px(4.))
                            .text_size(px(TEXT_SM))
                            .text_color(if h.chosen == id { text() } else { muted() })
                            .cursor_pointer()
                            .hover(|s| s.text_color(text()))
                            .child(div().min_w_0().truncate().child(part_name(id)))
                            .when(changed, |d| d.child(div().size(px(4.)).flex_none().rounded_full().bg(primary())))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.hud_choose(id, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("hudEye{i}")))
                            .size(px(26.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(if hidden { text() } else { faint() })
                            .cursor_pointer()
                            .hover(|s| s.text_color(text()))
                            .child(icon(if hidden { "visibility_off" } else { "visibility" }, 16.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                with_patch(&mut this.studio.hud.parts, id, |p| p.hidden = !p.hidden);
                                cx.notify();
                            })),
                    ),
            );
        }
        col.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn hud_slider(&self, id: &'static str, label: String, v: i32, min: i32, max: i32, cx: &mut Context<Self>, set: fn(&mut Part, Option<i32>)) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("{label} {v}%")))
            .child(self.slider(id, (v - min) as f32 / (max - min) as f32, self.studio.hud.building, cx, move |this, x, _, cx| {
                let n = snap(x, min, max);
                let chosen = this.studio.hud.chosen.clone();
                with_patch(&mut this.studio.hud.parts, &chosen, |p| set(p, (n != 100).then_some(n)));
                cx.notify();
            }))
            .into_any_element()
    }

    /// HudModal.tsx Panel: size, opacity, tint and shift of the chosen panel.
    fn hud_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.studio.hud.hex.is_none() {
            let input = cx.new(|cx| TextInput::new("#FFAF00", cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                if let Some(c) = from_hex(input.read(cx).text()) {
                    let hex = to_hex(c).to_lowercase();
                    let chosen = this.studio.hud.chosen.clone();
                    let same = this.studio.hud.parts.iter().find(|p| p.id == chosen).and_then(|p| p.tint.as_ref()) == Some(&hex);
                    if !same {
                        with_patch(&mut this.studio.hud.parts, &chosen, |p| p.tint = Some(hex));
                        cx.notify();
                    }
                }
            })
            .detach();
            self.studio.hud.hex = Some(input);
            self.hud_sync_hex(cx);
        }
        let hex = self.studio.hud.hex.clone().unwrap();
        let chosen = self.studio.hud.chosen.clone();
        let p = self.studio.hud.parts.iter().find(|p| p.id == chosen).cloned().unwrap_or_default();
        let shifted = p.x.unwrap_or(0) != 0 || p.y.unwrap_or(0) != 0;
        let tint = p.tint.clone();
        let swatch = tint.as_deref().and_then(from_hex).map_or(white(), |[r, g, b]| gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32));
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(12.))
            .border_t_1()
            .border_color(border())
            .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::SEMIBOLD).child(part_name(&chosen)))
            .child(self.hud_slider("hudScale", L!("Размер"), p.scale.unwrap_or(100), 60, 130, cx, |p, v| p.scale = v))
            .child(self.hud_slider("hudOpacity", L!("Непрозрачность"), p.opacity.unwrap_or(100), 10, 100, cx, |p, v| p.opacity = v))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(24.)).flex_none().rounded(px(RADIUS_XS)).bg(swatch).border_1().border_color(border()))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(match &tint {
                        Some(t) => L!("Оттенок {0}", t),
                        None => L!("Без оттенка"),
                    }))
                    .child(div().flex_1().min_w_0().px(px(8.)).py(px(4.)).rounded(px(RADIUS_SM)).bg(surface()).border_1().border_color(border()).child(hex))
                    .when(tint.is_some(), |d| {
                        d.child(btn("hudTintOff", Btn::Ghost, Size::Sm, None, L!("Убрать")).on_click(cx.listener(|this, _, _, cx| {
                            let chosen = this.studio.hud.chosen.clone();
                            with_patch(&mut this.studio.hud.parts, &chosen, |p| p.tint = None);
                            this.hud_sync_hex(cx);
                            cx.notify();
                        })))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(if shifted { L!("Сдвиг {0}, {1}", p.x.unwrap_or(0), p.y.unwrap_or(0)) } else { L!("На своём месте") }))
                    .when(shifted, |d| {
                        d.child(btn("hudShiftOff", Btn::Ghost, Size::Sm, None, L!("Вернуть")).on_click(cx.listener(|this, _, _, cx| {
                            let chosen = this.studio.hud.chosen.clone();
                            with_patch(&mut this.studio.hud.parts, &chosen, |p| {
                                p.x = None;
                                p.y = None;
                            });
                            cx.notify();
                        })))
                    }),
            )
            .into_any_element()
    }

    /// HudModal (catalog.css `.hud-room`): 1fr 16:9 plan left, 248px list + panel right, then actions.
    pub fn studio_hud_body(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.hud.read {
            self.hud_read(cx);
        }
        let plan_w = (inner_w - 248. - 16.).max(320.);
        let plan = self.hud_plan(plan_w, cx);
        let list = self.hud_list(cx);
        let panel = self.hud_panel(cx);
        let h = &self.studio.hud;
        let saved = layout_key(&h.parts) == layout_key(&h.on);
        let note = match &h.hud_mod {
            Some(m) => L!("Поверх HUD-мода «{0}»: если его выключить, собери интерфейс заново.", m),
            None => L!("Перетаскивай панели мышью, стрелки двигают точнее."),
        };
        let (building, installed, any) = (h.building, h.installed, !h.parts.is_empty());
        let install = if building {
            Shell::studio_busy_btn("hudInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("hudInstallBtn", Btn::Primary, Size::Md, Some("download"), if installed { L!("Обновить") } else { L!("Поставить") })
                .when(saved, |d| d.opacity(0.45))
                .when(!saved, |d| d.on_click(cx.listener(|this, _, _, cx| this.hud_install(cx))))
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(16.))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(8.)).child(plan).child(Shell::studio_note(note)))
                    .child(div().w(px(248.)).flex_none().flex().flex_col().gap(px(12.)).child(list).child(panel)),
            )
            .child(Shell::studio_actions().child(install).when(any, |d| {
                d.child(btn("hudResetBtn", Btn::Ghost, Size::Md, None, L!("Вернуть всё как в игре")).on_click(cx.listener(|this, _, _, cx| {
                    this.studio.hud.parts.clear();
                    this.hud_sync_hex(cx);
                    cx.notify();
                })))
            }))
            .child(Shell::studio_note(L!("После обновления Доты приложение соберёт стиль интерфейса заново само.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str) -> Part {
        Part { id: id.into(), ..Default::default() }
    }

    #[test]
    fn a_panel_at_rest_stands_where_the_game_has_it() {
        let b = box_of(shape_of("topbar"), &[]);
        assert_eq!((b.x, b.y, b.w, b.h, b.unit), (546., 0., 830., 42., 1.));
        let b = box_of(shape_of("abilities"), &[]);
        assert_eq!((b.x, b.y, b.w), (712., 942., 413.));
    }

    #[test]
    fn a_bigger_bar_carries_what_is_inside_it() {
        let mut bar = part("lower_hud");
        bar.scale = Some(110);
        let b = box_of(shape_of("PortraitGroup"), &[bar]);
        assert!((b.unit - 1.1).abs() < 1e-6);
        assert!((b.h - 138. * 1.1).abs() < 1e-3);
        // its bottom edge stays on the bar's
        assert!((b.y + b.h - 1080.).abs() < 1e-3);
    }

    #[test]
    fn a_bare_panel_leaves_the_layout() {
        let mut v = vec![];
        with_patch(&mut v, "inventory", |p| p.hidden = true);
        assert_eq!(v.len(), 1);
        with_patch(&mut v, "inventory", |p| p.hidden = false);
        assert!(v.is_empty());
        assert_eq!(layout_key(&v), layout_key(&[]));
    }

    #[test]
    fn parts_go_to_the_core_with_only_what_changed() {
        let p = Part { id: "topbar".into(), scale: Some(90), tint: Some("#ff0000".into()), hidden: true, ..Default::default() };
        assert_eq!(p.json(), json!({ "id": "topbar", "scale": 90, "tint": "#ff0000", "hidden": true }));
        assert_eq!(Part::from(&p.json()), p);
    }

    #[test]
    fn sliders_snap_to_fives_inside_their_range() {
        assert_eq!(snap(0., 60, 130), 60);
        assert_eq!(snap(1., 60, 130), 130);
        assert_eq!(snap(0.5, 60, 130), 95);
        assert_eq!(snap(1., 10, 100), 100);
    }

    #[test]
    fn the_plan_picks_the_inner_panel_over_the_bar() {
        // the middle of the abilities row is inside the bar too
        assert_eq!(hit(&[], [900. / 1920., 980. / 1080.]), Some("abilities"));
        assert_eq!(hit(&[], [0.01, 0.01]), None);
        assert_eq!(hit(&[], [0.99, 0.01]), Some("NetGraph"));
    }

    #[test]
    fn an_arrow_moves_a_panel_by_a_pixel_and_by_ten_with_shift() {
        assert_eq!(nudged("left", false, (0, 0)), Some((-1, 0)));
        assert_eq!(nudged("down", true, (3, 4)), Some((3, 14)));
        assert_eq!(nudged("right", true, (1915, 0)), Some((1920, 0)));
        assert_eq!(nudged("a", false, (0, 0)), None);
    }

    #[test]
    fn dragged_shift_stays_within_channel_args_bounds() {
        assert_eq!(clamp_shift(2560.), 1920);
        assert_eq!(clamp_shift(-3000.), -1920);
        assert_eq!(clamp_shift(12.), 10);
    }
}
