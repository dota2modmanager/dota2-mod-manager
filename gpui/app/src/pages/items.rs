//! Items, the catalog pane's second section (views/catalog/sections.ts): its own rail, the hero
//! builder first and then the game's other looks (views/catalog.ts itemsRail), and the builder's
//! hub (catalog/screen/BuilderHub.tsx), every hero laid out as the game's hero grid. A hero opens
//! its window (catalog/builder/HeroModal.tsx, styles/builder.css `.wardrobe`): the hero on the
//! left, its tabs down the middle (the sets, each slot with what is on it), the tab's grid on the
//! right. A card chosen there waits (item_drafts.rs) while the player goes to other slots, and the
//! button at the bottom puts every waiting one on in one write, as in the web window.
//!
//! Not yet: the 3D hero, styles, effects, gems, looks, the pedestal and random looks.

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px, uniform_list, AnyElement, Context, FontWeight, SharedString, Window};
use serde_json::json;

use super::catalog::HeroTile;
use super::mod_window::{ease_in, ease_out, lerp};
use super::widgets::{btn, fchip, sep, toolbar, view_title, Btn, Size};
use crate::data::matches;
use crate::icons::icon;
use crate::item_drafts::{hero_prefix, Drafts};
use crate::items_data::{rarity_color, ItemOption, ItemSet, ATTRIBUTES};
use crate::theme::*;
use crate::Shell;
use crate::L;

/// styles/builder.css: the window's middle column, and the gaps between its three
const WARD_RAIL_W: f32 = 248.;
const WARD_GAP: f32 = 16.;
/// `.ward-grid` minmax(168px, 1fr), `.set-grid` minmax(210px, 1fr), `.item-pick-grid` gap
const ITEM_MIN: f32 = 168.;
const SET_MIN: f32 = 210.;
const GRID_GAP: f32 = 12.;
/// `.item-pick-card .card-body`: 64 px at least, and room for a name on two lines
const CARD_BODY: f32 = 76.;

const OPEN: Duration = Duration::from_millis(250);
const CLOSE: Duration = Duration::from_millis(180);

/// What the hero's window shows on the right.
#[derive(Clone, Copy, PartialEq)]
pub enum ItemView {
    Slot(usize),
    Sets,
}

/// The Items section's own state: the rail's pick, the hub's narrowing, the hero's window.
pub struct ItemsUi {
    /// a world slot open from the rail, or the builder's hub
    pub world: Option<usize>,
    pub worn_only: bool,
    /// the set chosen in the window and not on yet
    pub staged_set: Option<String>,
    /// the items chosen on the hero's slots and not on yet
    pub drafts: Drafts,
    /// the choices are written and the items are being read again: the window stays busy until then
    pub settling: bool,
    pub opened: Instant,
    pub closing: Option<Instant>,
    pub dressing: bool,
}

impl Default for ItemsUi {
    fn default() -> Self {
        ItemsUi {
            world: None,
            worn_only: false,
            staged_set: None,
            drafts: Drafts::default(),
            settling: false,
            opened: Instant::now(),
            closing: None,
            dressing: false,
        }
    }
}

/// The game's rarity in the window's language (the item table's own words).
fn rarity_name(key: &str) -> String {
    let ru = match key {
        "common" => "Обычный",
        "uncommon" => "Необычный",
        "rare" => "Редкий",
        "mythical" => "Мифический",
        "legendary" => "Легендарный",
        "immortal" => "Бессмертный",
        "arcana" => "Аркана",
        "ancient" => "Древний",
        _ => return String::new(),
    };
    crate::i18n::tr(ru)
}

impl Shell {
    pub fn load_items(&mut self, cx: &mut Context<Self>) {
        self.items_loading = true;
        self.call("cosmetics:slots", vec![], cx, |this, r, cx| {
            this.items_loading = false;
            if std::mem::take(&mut this.items_ui.settling) {
                this.busy_item = None;
            }
            match r {
                Ok(v) if v["error"].is_string() => this.notice = v["error"].as_str().map(str::to_string),
                Ok(v) => {
                    let first = this.items.is_none();
                    let data = crate::items_data::parse_items(&v);
                    this.items_ui.drafts.settle(&data);
                    // a persona put on or taken off changes which slots there are
                    if let ItemView::Slot(i) = this.items_view {
                        let open = this.items.as_ref().and_then(|d| d.slots.get(i)).map(|s| s.slot.clone());
                        if let Some(now) = open.and_then(|name| data.slots.iter().position(|s| s.slot == name)) {
                            this.items_view = ItemView::Slot(now);
                        }
                    }
                    this.items = Some(data);
                    // a hero opened before the items were in (MM_GPUI_PAGE=hero:<id>) opens as a click would
                    if let Some(hero) = this.items_hero.clone().filter(|_| first) {
                        this.open_hero(hero, cx);
                    }
                }
                Err(_) => {}
            }
        });
    }

    pub fn open_hero(&mut self, hero: String, cx: &mut Context<Self>) {
        let data = self.items.as_ref();
        let has_sets = data.is_some_and(|d| d.sets.iter().any(|s| s.hero == hero));
        let first = data.and_then(|d| d.hero(&hero)).and_then(|h| h.slots.first().copied());
        // views/item-hero.ts: the sets first when the hero has any
        self.items_view = if has_sets { ItemView::Sets } else { first.map_or(ItemView::Sets, ItemView::Slot) };
        self.items_hero = Some(hero);
        self.items_ui.staged_set = None;
        self.items_ui.drafts.clear();
        self.items_ui.opened = Instant::now();
        self.items_ui.closing = None;
        self.ward_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    fn close_hero(&mut self, cx: &mut Context<Self>) {
        if self.items_ui.closing.is_none() {
            let p = ease_out(self.items_ui.opened.elapsed().as_secs_f32() / OPEN.as_secs_f32());
            self.items_ui.closing = Some(Instant::now() - CLOSE.mul_f32(1. - p));
        }
        cx.notify();
    }

    fn tab(&mut self, view: ItemView, cx: &mut Context<Self>) {
        self.items_view = view;
        self.items_ui.staged_set = None;
        self.ward_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    fn settle_drafts(&mut self) {
        if let Some(d) = self.items.as_ref() {
            self.items_ui.drafts.settle(d);
        }
    }

    /// The choices waiting in a hero's window, in the order of the hero's slots.
    fn waiting(&self, hero: &str) -> Vec<serde_json::Value> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        d.hero(hero).map_or(vec![], |h| self.items_ui.drafts.waiting(d, &h.slots))
    }

    /// item-hero.ts wearAll: every choice waiting goes on at once, the game written once.
    fn wear_all(&mut self, hero: &str, cx: &mut Context<Self>) {
        let picks = self.waiting(hero);
        if picks.is_empty() || self.busy_item.is_some() {
            return;
        }
        let word = |p: &serde_json::Value, k: &str| p[k].as_str().unwrap_or("").to_string();
        let done = match picks.as_slice() {
            [p] if word(p, "itemId").is_empty() => L!("Вернули как в игре"),
            [p] => L!("Надето: {0}", word(p, "name")),
            _ => L!("Надето предметов: {0}", picks.len()),
        };
        // one card turns its hourglass; several have only the button to say so
        self.busy_item = Some(if picks.len() == 1 { word(&picks[0], "itemId") } else { "*".to_string() });
        let prefix = hero_prefix(&word(&picks[0], "slot")).to_string();
        self.call("cosmetics:pickMany", vec![json!(prefix), json!(picks)], cx, move |this, r, cx| {
            let failed = match r {
                Ok(v) => v["error"].as_str().map(str::to_string),
                Err(e) => Some(e),
            };
            match failed {
                // the choices stay, to be pressed again
                Some(e) => {
                    this.busy_item = None;
                    this.toast(e, crate::chrome::ToastKind::Error, cx);
                }
                None => {
                    this.toast(done, crate::chrome::ToastKind::Info, cx);
                    // a pick can take others off with it (a persona): read what is on, and the
                    // choices that went on let go of themselves
                    this.items_ui.settling = true;
                    this.load_items(cx);
                }
            }
            this.load_library(cx);
        });
    }

    /// The chosen card on its slot: an item put on, or the game's own back ("").
    fn wear(&mut self, slot_ix: usize, id: String, cx: &mut Context<Self>) {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return };
        if self.busy_item.is_some() {
            return;
        }
        if id.is_empty() {
            let Some(record) = slot.record_id.clone() else { return };
            self.busy_item = Some(String::new());
            self.call("mods:remove", vec![json!(record)], cx, move |this, r, cx| {
                this.busy_item = None;
                if r.is_ok() {
                    if let Some(s) = this.items.as_mut().and_then(|d| d.slots.get_mut(slot_ix)) {
                        (s.picked, s.record_id) = (None, None);
                    }
                    this.settle_drafts();
                    this.toast(L!("Вернули как в игре"), crate::chrome::ToastKind::Info, cx);
                }
                this.load_library(cx);
            });
            return;
        }
        let Some(option) = slot.options.iter().find(|o| o.id == id).cloned() else { return };
        self.busy_item = Some(option.id.clone());
        let args = vec![json!(slot.slot), json!(option.id), json!(option.name.as_ref()), json!("")];
        self.call("cosmetics:pick", args, cx, move |this, r, cx| {
            this.busy_item = None;
            match r {
                Ok(v) if v["error"].is_string() => {
                    this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx)
                }
                Ok(v) => {
                    if let Some(s) = this.items.as_mut().and_then(|d| d.slots.get_mut(slot_ix)) {
                        s.picked = Some(option.id.clone());
                        s.record_id = v["record"]["id"].as_str().map(str::to_string);
                    }
                    this.settle_drafts();
                    this.toast(L!("Надето: {0}", option.name), crate::chrome::ToastKind::Info, cx);
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// A take-off from the rail (`.ward-off`): the slot back to the game's own at once.
    fn take_off(&mut self, slot_ix: usize, cx: &mut Context<Self>) {
        self.wear(slot_ix, String::new(), cx);
    }

    /// A set's pieces on their slots, read back whole after: it changes several at once.
    fn wear_set(&mut self, set: ItemSet, cx: &mut Context<Self>) {
        if self.busy_item.is_some() {
            return;
        }
        self.busy_item = Some(set.id.clone());
        self.call("cosmetics:pickSet", vec![json!(set.id), json!(0)], cx, move |this, r, cx| {
            this.busy_item = None;
            if let Ok(v) = r {
                let applied = v["applied"].as_u64().unwrap_or(0);
                this.items_ui.staged_set = None;
                this.toast(format!("{}: {applied} / {}", set.name, set.pieces), crate::chrome::ToastKind::Info, cx);
            }
            this.load_items(cx);
            this.load_library(cx);
        });
    }

    /// "Вернуть всё стандартное": every slot of the hero back to the game's own, in one write.
    fn reset_hero(&mut self, hero: &str, cx: &mut Context<Self>) {
        let Some(d) = self.items.as_ref() else { return };
        let Some(h) = d.hero(hero) else { return };
        let ids: Vec<String> = h.slots.iter().filter_map(|&i| d.slots[i].record_id.clone()).collect();
        if ids.is_empty() || self.busy_item.is_some() {
            return;
        }
        self.busy_item = Some(String::new());
        self.call("mods:removeMany", vec![json!(ids)], cx, |this, _, cx| {
            this.busy_item = None;
            this.items_ui.staged_set = None;
            this.load_items(cx);
            this.load_library(cx);
        });
    }

    /// item-hub.ts dressAll: every hero who wears nothing gets the best the game has.
    fn dress_all(&mut self, cx: &mut Context<Self>) {
        if self.items_ui.dressing {
            return;
        }
        self.items_ui.dressing = true;
        self.call("cosmetics:dressAll", vec![json!(true)], cx, |this, r, cx| {
            this.items_ui.dressing = false;
            match r {
                Ok(v) if v["error"].is_string() => {
                    this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx)
                }
                Ok(v) => {
                    let heroes = v["heroes"].as_u64().unwrap_or(0);
                    let text = if heroes == 0 {
                        L!("Все герои уже одеты")
                    } else {
                        L!(
                            "Одето героев: {0}, аркан: {1}, имморталок: {2}",
                            heroes,
                            v["arcanas"].as_u64().unwrap_or(0),
                            v["immortals"].as_u64().unwrap_or(0)
                        )
                    };
                    this.toast(text, crate::chrome::ToastKind::Info, cx);
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            }
            this.load_items(cx);
            this.load_library(cx);
        });
    }

    pub fn items_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.items.is_none() {
            if !self.items_loading {
                self.load_items(cx);
            }
            return div()
                .flex_1()
                .flex()
                .min_w_0()
                .child(self.items_rail(cx))
                .child(centered(L!("Читаем схему игры…")))
                .into_any_element();
        }
        let main = match self.items_ui.world {
            Some(ix) => self.world_screen(ix, window, cx),
            None => self.hub(window, cx),
        };
        div()
            .flex_1()
            .flex()
            .min_w_0()
            .child(self.items_rail(cx))
            .child(div().id("gripRail").w(px(6.)).h_full().flex_none().hover(|s| s.bg(primary_dim())))
            .child(main)
            .into_any_element()
    }

    /// The hero's window over the whole window, or nothing (main.rs draws it over the bars too).
    pub fn hero_window_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page != crate::Page::Items || self.items.is_none() {
            return None;
        }
        let hero = self.items_hero.clone()?;
        let p = match self.items_ui.closing {
            Some(at) if at.elapsed() >= CLOSE => {
                self.items_hero = None;
                self.items_ui.closing = None;
                return None;
            }
            Some(at) => 1. - ease_in(at.elapsed().as_secs_f32() / CLOSE.as_secs_f32()),
            None => ease_out(self.items_ui.opened.elapsed().as_secs_f32() / OPEN.as_secs_f32()),
        };
        if self.items_ui.closing.is_some() || p < 1. {
            window.request_animation_frame();
        }
        Some(self.hero_window(&hero, p, window, cx))
    }

    /// views/catalog.ts itemsRail: the builder, then "Виды из игры".
    fn items_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.items_ui.world;
        let item = |key: SharedString, target: Option<usize>, ic: String, label: String, dot: bool, cx: &mut Context<Self>| {
            let on = active == target;
            div()
                .id(key)
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(12.))
                .py(px(7.))
                .rounded_full()
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(on, |d| d.bg(primary_dim()).text_color(primary()).shadow(vec![shadow_of(alpha(primary(), 0.15), 0., 0., 16.)]))
                .when(!on, |d| d.text_color(muted()).hover(|s| s.bg(surface()).text_color(text())))
                .child(icon(&ic, 17.).text_color(if on { primary() } else { faint() }))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when(dot, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(installed())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.items_ui.world = target;
                    this.items_input.update(cx, |input, cx| input.set_text("", cx));
                    cx.notify();
                }))
        };
        let mut rail = div()
            .id("itemRail")
            .w(px(super::RAIL_W))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .pt(px(14.))
            .px(px(10.))
            .pb(px(60.))
            .border_r_1()
            .border_color(border())
            .bg(alpha(bg_base(), 0.55));
        let Some(d) = self.items.as_ref() else {
            return rail.child(item("rail-hub".into(), None, "checkroom".into(), L!("Конструктор героев"), false, cx));
        };
        let any_worn = d.heroes.iter().any(|h| d.worn(h) > 0);
        let world: Vec<(usize, String, String, bool)> =
            d.world.iter().map(|&i| (i, d.slots[i].icon.clone(), d.slots[i].label.to_string(), d.slots[i].picked.is_some())).collect();
        if !d.heroes.is_empty() {
            rail = rail.child(item("rail-hub".into(), None, "checkroom".into(), L!("Конструктор героев"), any_worn, cx));
        }
        if !world.is_empty() {
            rail = rail.child(
                div()
                    .pt(px(14.))
                    .pb(px(5.))
                    .px(px(10.))
                    .text_size(px(10.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(faint())
                    .child(L!("Виды из игры").to_uppercase()),
            );
            for (i, ic, label, dot) in world {
                rail = rail.child(item(SharedString::from(format!("rail-w{i}")), Some(i), ic, label, dot, cx));
            }
        }
        rail
    }

    fn search_field(&self, input: gpui::Entity<crate::text_input::TextInput>, w: f32) -> impl IntoElement {
        div()
            .w(px(w))
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded_full()
            .bg(surface())
            .border_1()
            .border_color(border())
            .child(icon("search", 16.).text_color(faint()))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(input))
    }

    /// BuilderHub.tsx: the title, the toolbar, and the heroes in the game's four columns.
    fn hub(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = self.items.as_ref().expect("items read");
        let q = self.items_query.clone();
        let worn_only = self.items_ui.worn_only;
        let tiles: Vec<HeroTile> = data
            .heroes
            .iter()
            .filter(|h| matches(&q, &h.label))
            .filter(|h| !worn_only || data.worn(h) > 0)
            .map(|h| HeroTile {
                hero: h.label.to_string(),
                id: Some(h.id.clone()),
                attr: ATTRIBUTES.iter().map(|a| a.0).find(|a| *a == h.attr).unwrap_or("other"),
                count: h.slots.len(),
                installed: data.worn(h) > 0,
                art: None,
            })
            .collect();
        let narrowed = !q.is_empty() || worn_only;
        let count = if narrowed {
            let n = tiles.len() as i64;
            format!("{n} {}", crate::i18n::plural(n, "герой", "героя", "героев"))
        } else {
            String::new()
        };
        let empty = tiles.is_empty();
        let dressing = self.items_ui.dressing;
        let grid = if empty {
            div().py(px(48.)).flex().justify_center().text_color(muted()).child(L!("Ничего не найдено — сбрось фильтры")).into_any_element()
        } else {
            self.hero_columns_with(tiles, window, cx, |this, t, cx| {
                if let Some(id) = t.id.clone() {
                    this.open_hero(id, cx);
                }
            })
        };
        div()
            .id("itemHub")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(90.))
                    .child(div().mb_4().child(view_title(L!("Конструктор героев"))))
                    .child(
                        toolbar().child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(self.search_field(self.items_input.clone(), 240.))
                                .child(sep())
                                .child(fchip("cosInstalledChip", Some("check_circle"), L!("Надетые"), worn_only).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.items_ui.worn_only = !this.items_ui.worn_only;
                                        cx.notify();
                                    },
                                )))
                                .child(div().text_size(px(12.)).text_color(faint()).child(count))
                                .child(div().flex_1())
                                .child(
                                    btn(
                                        "dressAllBtn",
                                        Btn::Plain,
                                        Size::Md,
                                        Some(if dressing { "hourglass_top" } else { "auto_awesome" }),
                                        if dressing { L!("Одеваю…") } else { L!("Одеть всех") },
                                    )
                                    .when(!dressing, |d| d.on_click(cx.listener(|this, _, _, cx| this.dress_all(cx)))),
                                ),
                        ),
                    )
                    .child(grid),
            )
            .into_any_element()
    }

    /// A world slot from the rail: its looks in a grid, one put on with a press.
    fn world_screen(&mut self, slot_ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return centered(String::new()) };
        let title = slot.label.to_string();
        let avail = f32::from(window.viewport_size().width) - super::RAIL_W - 6. - 52. - 9.;
        let options = self.slot_options(slot_ix, &self.items_query);
        let picked = slot.picked.clone();
        let rows = self.card_rows(slot_ix, options, picked, avail, ITEM_MIN, cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .pt(px(22.))
            .px(px(26.))
            .child(div().mb_4().child(view_title(title)))
            .child(toolbar().child(div().flex().items_center().gap_2().child(self.search_field(self.items_input.clone(), 240.))))
            .child(rows)
            .into_any_element()
    }

    /// The slot's cards: the game's own first, then its items by the search.
    fn slot_options(&self, slot_ix: usize, q: &str) -> Vec<ItemOption> {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return vec![] };
        let stock = ItemOption { id: String::new(), name: L!("Стандартный").into(), rarity: None };
        std::iter::once(stock)
            .filter(|_| q.is_empty())
            .chain(slot.options.iter().filter(|o| matches(q, &o.name)).cloned())
            .collect()
    }

    /// `.item-pick-grid`: cards in rows, as many across as `min` lets in `width`, drawn near the
    /// screen only. A press chooses (or, outside the hero's window, puts on at once).
    fn card_rows(
        &mut self,
        slot_ix: usize,
        options: Vec<ItemOption>,
        picked: Option<String>,
        width: f32,
        min: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if options.is_empty() {
            return centered(L!("Ничего не найдено. Очисти поиск"));
        }
        let cols = (((width + GRID_GAP) / (min + GRID_GAP)).floor() as usize).max(1);
        let card_w = (width - GRID_GAP * (cols as f32 - 1.)) / cols as f32;
        let media_h = (card_w * 10. / 16.).floor();
        let row_h = media_h + CARD_BODY + 2. + GRID_GAP;
        let in_window = self.items_hero.is_some();
        let count = options.len();
        uniform_list(
            SharedString::from(format!("slot-cards-{slot_ix}")),
            count.div_ceil(cols),
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|row| {
                        let start = row * cols;
                        let end = (start + cols).min(options.len());
                        let mut cards: Vec<AnyElement> = options[start..end]
                            .iter()
                            .map(|o| {
                                let on = picked.as_deref().unwrap_or("") == o.id;
                                let chosen = in_window
                                    && this
                                        .items
                                        .as_ref()
                                        .and_then(|d| this.items_ui.drafts.on(d.slots.get(slot_ix)?))
                                        == Some(o.id.as_str());
                                let busy = this.busy_item.as_deref() == Some(o.id.as_str());
                                let fallback = this.items.as_ref().map_or("checkroom".to_string(), |d| d.slots[slot_ix].icon.clone());
                                let pic = if o.id.is_empty() { None } else { this.item_icon(&o.name, cx) };
                                let id = o.id.clone();
                                item_card(SharedString::from(format!("card-{slot_ix}-{}", o.id)), media_h, pic, &fallback, o, on, chosen, busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.items_hero.is_some() {
                                            // held still while it is written: a click then would be
                                            // a choice the write never saw
                                            let slot = this.items.as_ref().and_then(|d| d.slots.get(slot_ix));
                                            if let Some(slot) = slot.filter(|_| this.busy_item.is_none()) {
                                                this.items_ui.drafts.choose(slot, id.clone());
                                                cx.notify();
                                            }
                                        } else {
                                            this.wear(slot_ix, id.clone(), cx);
                                        }
                                    }))
                                    .into_any_element()
                            })
                            .collect();
                        cards.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                        div().w_full().h(px(row_h)).pb(px(GRID_GAP)).flex().gap(px(GRID_GAP)).children(cards)
                    })
                    .collect()
            }),
        )
        .flex_1()
        .into_any_element()
    }

    fn hero_sets(&self, hero: &str, q: &str) -> Vec<ItemSet> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        d.sets.iter().filter(|s| s.hero == hero && matches(q, &s.name)).cloned().collect()
    }

    /// HeroModal.tsx `.wardrobe`: one size whatever the tab, only the grid scrolls.
    fn hero_window(&mut self, hero_id: &str, p: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = self.items.as_ref().expect("items read");
        let Some(hero) = data.hero(hero_id) else {
            self.items_hero = None;
            return div().into_any_element();
        };
        let label = hero.label.clone();
        let attr = hero.attr.clone();
        let slot_ixs = hero.slots.clone();
        let changed = data.worn(hero);
        let sets = data.sets.iter().filter(|s| s.hero == hero_id).count();
        let pending = self.items_ui.drafts.waiting(data, &slot_ixs).len();
        let busy = self.busy_item.is_some();
        // a slot the hero lost (a persona taken off) leaves its tab for the first one
        if matches!(self.items_view, ItemView::Slot(i) if !slot_ixs.contains(&i)) {
            self.items_view = if sets > 0 { ItemView::Sets } else { slot_ixs.first().map_or(ItemView::Sets, |&i| ItemView::Slot(i)) };
        }
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        // builder.css: min(1360px, 96vw) by 92vh; under 1100 px the hero's column steps aside
        let (w, h) = ((vw * 0.96).min(1360.), vh * 0.92);
        let narrow = vw <= 1100.;
        let inner = w - 40.;
        let stage_w = if narrow { 0. } else { (inner - WARD_RAIL_W - 2. * WARD_GAP - 360.).clamp(240., 420.) };
        let pane_w = inner - stage_w - WARD_RAIL_W - if narrow { WARD_GAP } else { 2. * WARD_GAP };

        let colour = attr_colour(&attr);
        let state = if changed > 0 {
            L!("Изменено {0} из {1}", changed, slot_ixs.len())
        } else {
            L!("Всё стандартное")
        };
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .min_h(px(40.))
            .child(div().size(px(8.)).flex_none().rounded_full().bg(colour).shadow(vec![shadow_of(alpha(colour, 0.6), 0., 0., 8.)]))
            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(label.clone()))
            .child(div().text_size(px(TEXT_SM)).text_color(faint()).child(state))
            .when(pending > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(TEXT_SM))
                        .text_color(primary())
                        .child(icon("pending", 16.))
                        .child(L!("Не надето: {0}", pending))
                        .child(
                            btn("wardDiscard", Btn::Ghost, Size::Sm, None, L!("Сбросить"))
                                .when(busy, |d| d.opacity(0.45))
                                .when(!busy, |d| {
                                    d.on_click(cx.listener(|this, _, _, cx| {
                                        this.items_ui.drafts.clear();
                                        cx.notify();
                                    }))
                                }),
                        ),
                )
            })
            .child(div().flex_1())
            .child(close_button("modalCloseBtn").on_click(cx.listener(|this, _, _, cx| this.close_hero(cx))));

        let stage = (!narrow).then(|| self.ward_stage(hero_id, &attr, changed > 0, stage_w, cx));
        let rail = self.ward_rail(hero_id, &slot_ixs, sets, cx);
        let pane = match self.items_view {
            ItemView::Slot(i) => self.ward_slot(hero_id, i, pane_w, cx),
            ItemView::Sets => self.ward_sets(hero_id, pane_w, cx),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(WARD_GAP))
            .children(stage)
            .child(rail)
            .child(div().w(px(pane_w)).flex_none().min_h_0().flex().flex_col().child(pane));

        // modal.css: the dark fades in and the window rises out of a little smaller
        let s = lerp(0.96, 1., p);
        let (ww, wh) = (w * s, h * s);
        div()
            .id("ward-overlay")
            .absolute()
            .size_full()
            .occlude()
            .bg(gpui::rgba(0x030306_00 | ((0.7 * p * 255.) as u32)))
            .on_click(cx.listener(|this, _, _, cx| this.close_hero(cx)))
            .child(
                div()
                    .id("wardrobe")
                    .absolute()
                    .left(px((vw - ww) / 2.))
                    .top(px((vh - wh) / 2. + (1. - p) * 12.))
                    .w(px(ww))
                    .h(px(wh))
                    .opacity(p)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pt_4()
                    .px_5()
                    .rounded(px(RADIUS_LG))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(border_strong())
                    .shadow(vec![shadow_of(shadow_ink(0.6), 0., 24., 64.)])
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(head)
                    .child(body),
            )
            .into_any_element()
    }

    /// `.ward-stage`: the portrait over its attribute's colour, and the hero's two buttons.
    fn ward_stage(&mut self, hero_id: &str, attr: &str, changed: bool, w: f32, cx: &mut Context<Self>) -> AnyElement {
        let colour = attr_colour(attr);
        let portrait = match self.portrait(hero_id, cx) {
            Some(p) => div()
                .w(px((w * 0.7).min(200.)))
                .aspect_ratio(2. / 3.)
                .rounded(px(RADIUS_SM))
                .shadow(vec![shadow_of(shadow_ink(0.6), 0., 12., 32.)])
                .child(crate::cover_of(Some(p), gpui::Corners::all(px(RADIUS_SM))))
                .into_any_element(),
            None => icon("person", 48.).text_color(faint()).into_any_element(),
        };
        let busy = self.busy_item.is_some();
        let hero = hero_id.to_string();
        div()
            .w(px(w))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .pb_4()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS_MD))
                    .bg(gpui::linear_gradient(
                        0.,
                        gpui::linear_color_stop(mix(colour, 0.22, surface_hover()), 0.),
                        gpui::linear_color_stop(bg_deep(), 0.75),
                    ))
                    .child(portrait),
            )
            .child(
                btn("dressReset", Btn::Ghost, Size::Sm, Some("restart_alt"), L!("Вернуть всё стандартное"))
                    .w_full()
                    .when(!changed || busy, |d| d.opacity(0.45))
                    .when(changed && !busy, |d| d.on_click(cx.listener(move |this, _, _, cx| this.reset_hero(&hero, cx)))),
            )
            .into_any_element()
    }

    /// `.ward-rail`: the sets, then each slot with what is on it and a way to take it off.
    fn ward_rail(&mut self, hero_id: &str, slot_ixs: &[usize], sets: usize, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = vec![];
        if sets > 0 {
            let sub = format!("{sets} {}", crate::i18n::plural(sets as i64, "набор", "набора", "наборов"));
            let active = self.items_view == ItemView::Sets;
            rows.push(
                rail_tab("ward-sets".into(), active, Mark::Stock, rail_thumb_icon("inventory_2"), L!("Наборы"), Some(sets), sub.into())
                    .on_click(cx.listener(|this, _, _, cx| this.tab(ItemView::Sets, cx)))
                    .into_any_element(),
            );
            rows.push(rail_sep());
        }
        let busy = self.busy_item.is_some();
        for &i in slot_ixs {
            let (label, on, staged, fallback, count) = {
                let s = &self.items.as_ref().expect("items read").slots[i];
                let name_of = |id: &str| s.options.iter().find(|o| o.id == id).map(|o| o.name.clone());
                let on = s.picked.as_deref().and_then(name_of);
                // chosen here, not on yet: the button at the bottom puts it on with the others
                let staged = self.items_ui.drafts.on(s).map(|id| name_of(id).unwrap_or_else(|| L!("Стандартный").into()));
                (s.label.clone(), on, staged, s.icon.clone(), s.options.len())
            };
            let thumb = match on.as_ref().and_then(|n| self.item_icon(n, cx)) {
                Some(pic) => div()
                    .w(px(56.))
                    .h(px(42.))
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .bg(surface())
                    .relative()
                    .child(crate::cover_of(Some(pic), gpui::Corners::all(px(RADIUS_XS))))
                    .into_any_element(),
                None => rail_thumb_icon(&fallback),
            };
            let sub: SharedString = match staged.as_ref().or(on.as_ref()) {
                Some(n) => n.clone(),
                None => format!("{} · {count}", L!("Стандартный")).into(),
            };
            let active = self.items_view == ItemView::Slot(i);
            let mark = if staged.is_some() { Mark::Staged } else if on.is_some() { Mark::On } else { Mark::Stock };
            let group = SharedString::from(format!("ward-row-{i}"));
            rows.push(
                div()
                    .relative()
                    .flex_none()
                    .group(group.clone())
                    .child(
                        rail_tab(SharedString::from(format!("ward-slot-{i}")), active, mark, thumb, label.to_string(), None, sub)
                            .when(on.is_some(), |d| d.pr(px(32.)))
                            .on_click(cx.listener(move |this, _, _, cx| this.tab(ItemView::Slot(i), cx))),
                    )
                    .when(on.is_some(), |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("ward-off-{i}")))
                                .absolute()
                                .right(px(4.))
                                .top(px(13.))
                                .size(px(24.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .border_color(border())
                                .bg(surface_solid())
                                .text_color(muted())
                                .cursor_pointer()
                                .opacity(0.55)
                                .group_hover(group, |s| s.opacity(1.))
                                .hover(|s| s.text_color(danger()).border_color(mix(danger(), 0.5, border())))
                                .child(icon("close", 16.))
                                .when(!busy, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.take_off(i, cx);
                                    }))
                                }),
                        )
                    })
                    .into_any_element(),
            );
        }
        let _ = hero_id;
        div()
            .id("ward-rail")
            .w(px(WARD_RAIL_W))
            .flex_none()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(1.))
            .pb_4()
            .children(rows)
            .into_any_element()
    }

    /// SlotPane.tsx: the slot's title and tab, the search, the grid, and the bar that puts it on.
    fn ward_slot(&mut self, hero: &str, slot_ix: usize, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return div().into_any_element() };
        let title = slot.label.to_string();
        let picked = slot.picked.clone();
        let total = slot.options.len() + 1;
        let staged = self.items_ui.drafts.on(slot).map(str::to_string);
        let waiting = self.waiting(hero).len();
        let q = self.ward_query.clone();
        let options = self.slot_options(slot_ix, &q);
        let grid = self.card_rows(slot_ix, options, picked.clone(), width - 8., ITEM_MIN, cx);

        // the foot: what is chosen on this slot, and the press, which puts on every slot's choice and
        // says so once another slot has one waiting
        let fresh = staged.is_some();
        let choice = staged.or(picked).unwrap_or_default();
        let choice_name = self
            .items
            .as_ref()
            .and_then(|d| d.slots[slot_ix].options.iter().find(|o| o.id == choice))
            .map_or(L!("Стандартный"), |o| o.name.to_string());
        let busy = self.busy_item.is_some();
        let ready = waiting > 0 && !busy;
        let (ic, action) = if busy {
            ("hourglass_top", L!("Надеваю…"))
        } else if waiting > usize::from(fresh) {
            ("checkroom", L!("Надеть всё ({0})", waiting))
        } else if !fresh {
            ("check", L!("Надето"))
        } else if choice.is_empty() {
            ("restart_alt", L!("Вернуть стандартный"))
        } else {
            ("checkroom", L!("Надеть"))
        };
        let hero = hero.to_string();
        let foot = ward_foot(choice_name).child(
            btn("itemApplyBtn", Btn::Primary, Size::Md, Some(ic), action)
                .when(!ready, |d| d.opacity(0.45))
                .when(ready, |d| d.on_click(cx.listener(move |this, _, _, cx| this.wear_all(&hero, cx)))),
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(pane_title(title))
                    .child(ward_tabs(L!("Предметы"), total))
                    .child(div().flex_1())
                    .child(self.search_field(self.ward_input.clone(), 220.)),
            )
            .child(grid)
            .child(foot)
            .into_any_element()
    }

    /// SetsPane.tsx: the hero's sets, one chosen and put on whole with the bar's button.
    fn ward_sets(&mut self, hero: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let q = self.ward_query.clone();
        let sets = self.hero_sets(hero, &q);
        let total = self.hero_sets(hero, "").len();
        let staged = self.items_ui.staged_set.clone();
        let chosen = staged.as_ref().and_then(|id| sets.iter().find(|s| &s.id == id)).cloned();
        let grid = if sets.is_empty() {
            centered(L!("Ничего не найдено. Очисти поиск"))
        } else {
            let width = width - 8.;
            let cols = (((width + GRID_GAP) / (SET_MIN + GRID_GAP)).floor() as usize).max(1);
            let card_w = (width - GRID_GAP * (cols as f32 - 1.)) / cols as f32;
            let media_h = (card_w * 10. / 16.).floor();
            let row_h = media_h + CARD_BODY + 2. + GRID_GAP;
            let count = sets.len();
            uniform_list(
                "ward-set-cards",
                count.div_ceil(cols),
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|row| {
                            let start = row * cols;
                            let end = (start + cols).min(sets.len());
                            let mut cards: Vec<AnyElement> = sets[start..end]
                                .iter()
                                .map(|s| {
                                    let pic = this.item_icon(&s.name, cx);
                                    let chosen = this.items_ui.staged_set.as_deref() == Some(s.id.as_str());
                                    let busy = this.busy_item.as_deref() == Some(s.id.as_str());
                                    let o = ItemOption {
                                        id: s.id.clone(),
                                        name: s.name.clone(),
                                        rarity: s.rarity.clone(),
                                    };
                                    let meta = format!("{} / {}", s.fit, s.pieces);
                                    let id = s.id.clone();
                                    item_card(SharedString::from(format!("set-{}", s.id)), media_h, pic, "inventory_2", &o, false, chosen, busy)
                                        .child(div().absolute().top(px(8.)).right(px(8.)).child(crate::pages::card::mtag(meta)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.items_ui.staged_set = Some(id.clone());
                                            cx.notify();
                                        }))
                                        .into_any_element()
                                })
                                .collect();
                            cards.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                            div().w_full().h(px(row_h)).pb(px(GRID_GAP)).flex().gap(px(GRID_GAP)).children(cards)
                        })
                        .collect()
                }),
            )
            .flex_1()
            .into_any_element()
        };
        let busy = self.busy_item.is_some();
        let foot = ward_foot(chosen.as_ref().map_or(L!("Выбери набор"), |s| s.name.to_string())).child(
            btn(
                "itemApplyBtn",
                Btn::Primary,
                Size::Md,
                Some(if busy { "hourglass_top" } else { "checkroom" }),
                if busy { L!("Надеваю скин…") } else { L!("Надеть набор") },
            )
            .when(chosen.is_none() || busy, |d| d.opacity(0.45))
            .when_some(chosen.filter(|_| !busy), |d, set| d.on_click(cx.listener(move |this, _, _, cx| this.wear_set(set.clone(), cx)))),
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(pane_title(L!("Наборы")))
                    .child(ward_tabs(L!("Наборы"), total))
                    .child(div().flex_1())
                    .child(self.search_field(self.ward_input.clone(), 220.)),
            )
            .child(grid)
            .child(foot)
            .into_any_element()
    }
}

/// `.card.item-pick-card`: the look's picture 16:10, its name, and what it is or that it is on.
fn item_card(
    id: SharedString,
    media_h: f32,
    pic: Option<std::sync::Arc<gpui::Image>>,
    fallback: &str,
    o: &ItemOption,
    on: bool,
    chosen: bool,
    busy: bool,
) -> gpui::Stateful<gpui::Div> {
    let r = px(RADIUS_LG - 1.);
    let media: AnyElement = if o.id.is_empty() {
        noimg("block")
    } else {
        match pic {
            Some(p) => crate::cover_of(Some(p), gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) }),
            None => noimg(fallback),
        }
    };
    let rarity = o.rarity.as_deref().and_then(|k| rarity_color(Some(k)).map(|c| (rarity_name(k), c)));
    let hover_glow = alpha(primary(), 0.18);
    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(if chosen { primary() } else if on { installed() } else { border() })
        .cursor_pointer()
        .when(chosen, |d| d.shadow(vec![shadow_of(primary(), 0., 0., 1.), shadow_of(alpha(primary(), 0.2), 0., 0., 18.)]))
        .when(on && !chosen, |d| d.shadow(vec![shadow_of(alpha(installed(), 0.3), 0., 0., 20.)]))
        .hover(move |s| {
            s.bg(surface_hover()).border_color(if chosen { primary() } else { alpha(primary(), 0.5) }).shadow(vec![
                shadow_of(shadow_ink(0.55), 0., 14., 40.),
                shadow_of(hover_glow, 0., 0., 32.),
            ])
        })
        .child(div().w_full().h(px(media_h)).flex_none().relative().overflow_hidden().rounded_t(r).bg(bg_elev()).child(media).when(busy, |d| {
            d.child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_t(r)
                    .bg(gpui::rgba(0x00000080))
                    .child(icon("hourglass_top", 28.).text_color(white())),
            )
        }))
        .child(
            div()
                .min_h(px(CARD_BODY))
                .flex()
                .flex_col()
                .gap_1()
                .pt_2()
                .px_3()
                .pb_3()
                .when(on, |d| d.bg(alpha(installed(), 0.07)).rounded_b(r))
                .child(div().text_size(px(TEXT_SM)).line_height(px(17.)).font_weight(FontWeight::BOLD).line_clamp(2).child(o.name.clone()))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(TEXT_XS))
                        .when(on, |d| d.text_color(installed()).font_weight(FontWeight::SEMIBOLD).child(L!("Надето")))
                        .when(!on, |d| d.when_some(rarity, |d, (name, c)| d.text_color(c).child(name))),
                ),
        )
}

/// `.noimg`: the slot's glyph on a soft glow, where the game has no picture.
fn noimg(glyph: &str) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(faint())
        .child(icon(glyph, 34.))
        .into_any_element()
}

fn rail_thumb_icon(glyph: &str) -> AnyElement {
    div()
        .w(px(56.))
        .h(px(42.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_XS))
        .bg(surface())
        .text_color(faint())
        .child(icon(glyph, 22.))
        .into_any_element()
}

fn rail_sep() -> AnyElement {
    div().flex_none().h(px(1.)).mx_2().my_1().bg(border()).into_any_element()
}

/// What a rail's row says of its slot: the game's own, something on it, or a choice waiting.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Stock,
    On,
    Staged,
}

/// `.ward-rail-tab`: a thumb, a label (with a count), and what is on, or waits, under it.
fn rail_tab(
    id: SharedString,
    active: bool,
    mark: Mark,
    thumb: AnyElement,
    label: String,
    count: Option<usize>,
    sub: SharedString,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .px_2()
        .rounded(px(RADIUS_SM))
        .cursor_pointer()
        .when(active, |d| d.bg(state_active()))
        .when(!active, |d| d.hover(|s| s.bg(state_hover())))
        .when(active, |d| d.child(div().absolute().left_0().top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(primary())))
        .child(div().relative().child(thumb).when(mark != Mark::Stock, |d| {
            let line = if mark == Mark::Staged { primary() } else { installed() };
            d.child(div().absolute().left_0().right_0().bottom_0().h(px(2.)).rounded_b(px(RADIUS_XS)).bg(line))
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(TEXT_SM))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().truncate().child(label))
                        .when_some(count, |d, n| d.child(count_pill(n.to_string()))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(TEXT_XS))
                        .text_color(match mark {
                            Mark::Staged => primary(),
                            Mark::On => muted(),
                            Mark::Stock => faint(),
                        })
                        .when(mark == Mark::Staged, |d| d.child(icon("arrow_forward", 14.)))
                        .child(div().min_w_0().truncate().child(sub)),
                ),
        )
}

/// `.ward-tab-count`
fn count_pill(n: String) -> gpui::Div {
    div()
        .px_2()
        .rounded_full()
        .bg(surface_hover())
        .text_size(px(TEXT_XS))
        .font_weight(FontWeight::MEDIUM)
        .text_color(muted())
        .child(n)
}

/// `.ward-pane-title`
fn pane_title(t: String) -> gpui::Div {
    div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(t)
}

/// `.ward-tabs` with its one tab for now
fn ward_tabs(label: String, count: usize) -> gpui::Div {
    div().flex().p(px(1.)).rounded_full().bg(surface()).child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .py_1()
            .px_3()
            .rounded_full()
            .bg(primary_dim())
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::MEDIUM)
            .child(label)
            .child(count_pill(count.to_string())),
    )
}

/// `.item-picker-foot`: what the press puts on, then the press.
fn ward_foot(summary: String) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .py_3()
        .border_t_1()
        .border_color(border())
        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::BOLD).child(summary))
}

fn close_button(id: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(gpui::rgba(0x0f0e13cc))
        .border_1()
        .border_color(border())
        .cursor_pointer()
        .hover(|s| s.bg(gpui::rgba(0xe81123d9)).text_color(white()))
        .child(icon("close", 20.))
}

fn centered(text: String) -> AnyElement {
    div().flex_1().flex().items_center().justify_center().text_color(faint()).child(text).into_any_element()
}
