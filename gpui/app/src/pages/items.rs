//! Items (renderer/views/item-hub.ts, item-hero.ts, item-sets.ts), without the 3D hero for now:
//! the heroes in the game's four groups, and a hero's slots with the items each can wear, put on
//! and taken off with a press. A whole set goes on from the hero's Sets.

use gpui::{div, img, prelude::*, px, uniform_list, AnyElement, Context, FontWeight, ObjectFit, SharedString, Window};
use serde_json::json;

use crate::data::matches;
use crate::items_data::{parse_items, rarity_color, ItemOption, ItemSet, ATTRIBUTES};
use crate::theme::*;
use crate::Shell;

const SIDE_W: f32 = 260.;
const TILE_W: f32 = 156.;
const TILE_H: f32 = 160.;
const GAP: f32 = 12.;

/// What a hero's page shows beside its slots.
#[derive(Clone, Copy, PartialEq)]
pub enum ItemView {
    Slot(usize),
    Sets,
}

impl Shell {
    pub fn load_items(&mut self, cx: &mut Context<Self>) {
        self.items_loading = true;
        self.call("cosmetics:slots", vec![], cx, |this, r, cx| {
            this.items_loading = false;
            match r {
                Ok(v) if v["error"].is_string() => this.notice = v["error"].as_str().map(str::to_string),
                Ok(v) => {
                    let first = this.items.is_none();
                    this.items = Some(parse_items(&v));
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
        let first = self.items.as_ref().and_then(|d| d.hero(&hero)).and_then(|h| h.slots.first().copied());
        self.items_view = first.map_or(ItemView::Sets, ItemView::Slot);
        self.items_hero = Some(hero);
        self.items_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// An item put on its slot, or taken off when it is the one worn.
    fn wear(&mut self, slot_ix: usize, option: ItemOption, cx: &mut Context<Self>) {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return };
        if self.busy_item.is_some() {
            return;
        }
        self.busy_item = Some(option.id.clone());
        if slot.picked.as_deref() == Some(option.id.as_str()) {
            let record = slot.record_id.clone().unwrap_or_default();
            self.call("mods:remove", vec![json!(record)], cx, move |this, r, cx| {
                this.busy_item = None;
                if r.is_ok() {
                    if let Some(s) = this.items.as_mut().and_then(|d| d.slots.get_mut(slot_ix)) {
                        (s.picked, s.record_id) = (None, None);
                    }
                    this.notice = Some("Back to the game's own".into());
                }
                this.load_library(cx);
            });
            return;
        }
        let args = vec![json!(slot.slot), json!(option.id), json!(option.name.as_ref()), json!("")];
        self.call("cosmetics:pick", args, cx, move |this, r, cx| {
            this.busy_item = None;
            if let Ok(v) = r {
                if let Some(s) = this.items.as_mut().and_then(|d| d.slots.get_mut(slot_ix)) {
                    s.picked = Some(option.id.clone());
                    s.record_id = v["record"]["id"].as_str().map(str::to_string);
                }
                this.notice = Some(format!("Worn: {}", option.name));
            }
            this.load_library(cx);
        });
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
                this.notice = Some(format!("{}: {applied} of {} pieces on", set.name, set.pieces));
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
            return centered("Reading the game's items…");
        }
        match self.items_hero.clone() {
            Some(hero) => self.hero_page(&hero, window, cx),
            None => self.hero_grid(cx),
        }
    }

    fn search_box(&self) -> impl IntoElement {
        div()
            .w(px(280.))
            .h(px(32.))
            .px_3()
            .flex()
            .items_center()
            .rounded_full()
            .bg(surface())
            .border_1()
            .border_color(border())
            .child(self.items_input.clone())
    }

    fn hero_grid(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let data = self.items.as_ref().expect("items read");
        let heroes: Vec<(String, SharedString, String, usize)> = data
            .heroes
            .iter()
            .filter(|h| matches(&self.items_query, &h.label))
            .map(|h| (h.id.clone(), h.label.clone(), h.attr.clone(), data.worn(h)))
            .collect();
        let mut groups: Vec<AnyElement> = Vec::new();
        for (attr, title) in ATTRIBUTES {
            let tiles: Vec<AnyElement> = heroes
                .iter()
                .filter(|h| h.2 == attr)
                .map(|(id, label, _, worn)| self.hero_tile(id, label.clone(), *worn, cx))
                .collect();
            if tiles.is_empty() {
                continue;
            }
            groups.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(section_title(title))
                    .child(div().flex().flex_wrap().gap(px(10.)).children(tiles))
                    .into_any_element(),
            );
        }
        div()
            .id("item-heroes")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_4()
                            .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child("Items"))
                            .child(div().text_color(faint()).child(format!("{} heroes", heroes.len())))
                            .child(div().flex_1())
                            .child(self.search_box()),
                    )
                    .children(groups),
            )
            .into_any_element()
    }

    fn hero_tile(&mut self, id: &str, label: SharedString, worn: usize, cx: &mut Context<Self>) -> AnyElement {
        let pic = match self.portrait(id, cx) {
            Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
            None => div().size_full().bg(bg_deep()).into_any_element(),
        };
        let open = id.to_string();
        div()
            .id(SharedString::from(format!("hero-{id}")))
            .w(px(96.))
            .flex()
            .flex_col()
            .gap_1()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.open_hero(open.clone(), cx)))
            .child(
                div()
                    .relative()
                    .w(px(96.))
                    .h(px(136.))
                    .rounded_lg()
                    .overflow_hidden()
                    .border_1()
                    .border_color(if worn > 0 { primary() } else { border() })
                    .hover(|s| s.border_color(border_strong()))
                    .child(pic)
                    .when(worn > 0, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_1()
                                .right_1()
                                .px_1p5()
                                .rounded_full()
                                .bg(primary())
                                .text_color(on_primary())
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .child(worn.to_string()),
                        )
                    }),
            )
            .child(div().text_size(px(12.)).text_color(muted()).truncate().child(label))
            .into_any_element()
    }

    fn hero_page(&mut self, hero_id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = self.items.as_ref().expect("items read");
        let Some(hero) = data.hero(hero_id) else {
            self.items_hero = None;
            return centered("No items for this hero");
        };
        let label = hero.label.clone();
        let worn = data.worn(hero);
        let sets = data.sets.iter().filter(|s| s.hero == hero_id).count();
        let rows: Vec<(usize, SharedString, Option<SharedString>)> = hero
            .slots
            .iter()
            .map(|&i| {
                let s = &data.slots[i];
                let on = s.picked.as_ref().and_then(|p| s.options.iter().find(|o| &o.id == p)).map(|o| o.name.clone());
                (i, s.label.clone(), on)
            })
            .collect();

        let mut side: Vec<AnyElement> = vec![self.side_row(
            "sets".into(),
            "Sets".into(),
            Some(format!("{sets} sets").into()),
            self.items_view == ItemView::Sets,
            None,
            cx.listener(|this, _, _, cx| {
                this.items_view = ItemView::Sets;
                cx.notify();
            }),
            cx,
        )];
        for (i, slot_label, on) in rows {
            let icon = on.as_ref().and_then(|n| self.item_icon(n, cx));
            side.push(self.side_row(
                format!("slot-{i}").into(),
                slot_label,
                Some(on.unwrap_or_else(|| "The game's own".into())),
                self.items_view == ItemView::Slot(i),
                icon,
                cx.listener(move |this, _, _, cx| {
                    this.items_view = ItemView::Slot(i);
                    cx.notify();
                }),
                cx,
            ));
        }

        let main = match self.items_view {
            ItemView::Slot(i) => self.slot_grid(i, window, cx),
            ItemView::Sets => self.sets_grid(hero_id, window, cx),
        };
        let portrait = match self.portrait(hero_id, cx) {
            Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
            None => div().size_full().bg(bg_deep()).into_any_element(),
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_6()
                    .pt_5()
                    .pb_4()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        pill_button("All heroes")
                            .id("heroes-back")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.items_hero = None;
                                this.items_input.update(cx, |input, cx| input.set_text("", cx));
                                cx.notify();
                            })),
                    )
                    .child(div().w(px(40.)).h(px(56.)).rounded_md().overflow_hidden().child(portrait))
                    .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child(label))
                    .child(div().text_color(faint()).child(format!("{worn} worn")))
                    .child(div().flex_1())
                    .child(self.search_box()),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("item-slots")
                            .w(px(SIDE_W))
                            .flex_none()
                            .px_3()
                            .pb_4()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(side),
                    )
                    .child(main),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn side_row(
        &self,
        id: SharedString,
        title: SharedString,
        sub: Option<SharedString>,
        active: bool,
        icon: Option<std::sync::Arc<gpui::Image>>,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded_lg()
            .cursor_pointer()
            .when(active, |d| d.bg(primary_dim()))
            .when(!active, |d| d.hover(|s| s.bg(surface_hover())))
            .on_click(on_click)
            .child(
                div()
                    .w(px(48.))
                    .h(px(32.))
                    .flex_none()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(bg_deep())
                    .when_some(icon, |d, i| d.child(img(i).size_full().object_fit(ObjectFit::Cover))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if active { primary() } else { text() })
                            .child(title),
                    )
                    .when_some(sub, |d, s| d.child(div().text_size(px(12.)).text_color(faint()).truncate().child(s))),
            )
            .into_any_element()
    }

    fn columns(window: &Window) -> usize {
        let width = f32::from(window.viewport_size().width) - SIDE_W - 48.;
        (((width + GAP) / (TILE_W + GAP)).floor() as usize).max(1)
    }

    fn slot_options(&self, slot_ix: usize) -> Vec<ItemOption> {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return vec![] };
        slot.options.iter().filter(|o| matches(&self.items_query, &o.name)).cloned().collect()
    }

    fn slot_grid(&mut self, slot_ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let cols = Self::columns(window);
        let count = self.slot_options(slot_ix).len();
        if count == 0 {
            return centered("No items here");
        }
        uniform_list(
            "slot-items",
            count.div_ceil(cols),
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let all = this.slot_options(slot_ix);
                let picked = this.items.as_ref().and_then(|d| d.slots[slot_ix].picked.clone());
                range
                    .map(|row| {
                        let start = row * cols;
                        let end = (start + cols).min(all.len());
                        let mut tiles: Vec<AnyElement> = all[start..end]
                            .iter()
                            .map(|o| {
                                let worn = picked.as_deref() == Some(o.id.as_str());
                                this.item_tile(slot_ix, o.clone(), worn, cx)
                            })
                            .collect();
                        tiles.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                        div().w_full().h(px(TILE_H + GAP)).pr_6().flex().gap(px(GAP)).children(tiles)
                    })
                    .collect()
            }),
        )
        .flex_1()
        .into_any_element()
    }

    fn item_tile(&mut self, slot_ix: usize, o: ItemOption, worn: bool, cx: &mut Context<Self>) -> AnyElement {
        let icon = self.item_icon(&o.name, cx);
        let busy = self.busy_item.as_deref() == Some(o.id.as_str());
        let color = rarity_color(o.rarity.as_deref());
        let name = o.name.clone();
        tile(SharedString::from(format!("item-{}", o.id)), icon, name, color, worn, busy)
            .on_click(cx.listener(move |this, _, _, cx| this.wear(slot_ix, o.clone(), cx)))
            .into_any_element()
    }

    fn hero_sets(&self, hero: &str) -> Vec<ItemSet> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        d.sets.iter().filter(|s| s.hero == hero && matches(&self.items_query, &s.name)).cloned().collect()
    }

    fn sets_grid(&mut self, hero: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let cols = Self::columns(window);
        let count = self.hero_sets(hero).len();
        if count == 0 {
            return centered("No sets for this hero");
        }
        let hero = hero.to_string();
        uniform_list(
            "hero-sets",
            count.div_ceil(cols),
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let all = this.hero_sets(&hero);
                range
                    .map(|row| {
                        let start = row * cols;
                        let end = (start + cols).min(all.len());
                        let mut tiles: Vec<AnyElement> = all[start..end]
                            .iter()
                            .map(|s| {
                                let icon = this.item_icon(&s.name, cx);
                                let busy = this.busy_item.as_deref() == Some(s.id.as_str());
                                let set = s.clone();
                                let title: SharedString = format!("{} · {}/{}", s.name, s.fit, s.pieces).into();
                                tile(
                                    SharedString::from(format!("set-{}", s.id)),
                                    icon,
                                    title,
                                    rarity_color(s.rarity.as_deref()),
                                    false,
                                    busy,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.wear_set(set.clone(), cx)))
                                .into_any_element()
                            })
                            .collect();
                        tiles.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                        div().w_full().h(px(TILE_H + GAP)).pr_6().flex().gap(px(GAP)).children(tiles)
                    })
                    .collect()
            }),
        )
        .flex_1()
        .into_any_element()
    }
}

/// An item's or a set's tile: its icon over a line in its rarity's colour, and its name.
fn tile(
    id: SharedString,
    icon: Option<std::sync::Arc<gpui::Image>>,
    name: SharedString,
    color: Option<gpui::Hsla>,
    worn: bool,
    busy: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(px(TILE_H))
        .flex()
        .flex_col()
        .rounded_lg()
        .overflow_hidden()
        .bg(surface())
        .border_1()
        .border_color(if worn { primary() } else { border() })
        .cursor_pointer()
        .hover(|s| s.border_color(border_strong()))
        .child(
            div()
                .relative()
                .w_full()
                .h(px(100.))
                .bg(bg_deep())
                .when_some(icon, |d, i| d.child(img(i).size_full().object_fit(ObjectFit::Cover)))
                .when(worn || busy, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top_1()
                            .left_1()
                            .px_2()
                            .rounded_full()
                            .bg(primary())
                            .text_color(on_primary())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .child(if busy { "…" } else { "Worn" }),
                    )
                }),
        )
        .child(div().h(px(3.)).w_full().bg(color.unwrap_or(border().into())))
        .child(div().px_2().pt_1().text_size(px(12.)).line_height(px(16.)).text_color(text()).line_clamp(2).child(name))
}

fn centered(text: &'static str) -> AnyElement {
    div().flex_1().flex().items_center().justify_center().text_color(faint()).child(text).into_any_element()
}
