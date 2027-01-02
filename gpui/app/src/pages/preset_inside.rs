//! "Что внутри" of a preset card (presets/PresetInside.tsx, presets/inside.ts, views/presets/inside.ts):
//! catalog mods by category, a hero's items under the hero's portrait, other looks by their slot.
//! The sorting is pure and tested; the pictures come from the library and the game as the strip does.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;

use super::presets::tip;
use super::widgets::{btn, Btn, Size};
use crate::i18n::plural;
use crate::icons::icon;
use crate::theme::*;
use crate::words::{cat_icon, cat_name, cosmetic_meta};
use crate::{L, Shell};

/// PresetInside.tsx HEROES_FIRST: heroes past these wait behind a button.
const HEROES_FIRST: usize = 8;

/// inside.ts BODY: where an item sits on the body, top to bottom; anything else after, by name.
const BODY: &[&str] = &[
    "head", "hair", "helmet", "neck", "shoulder", "shoulders", "arms", "arm", "armor", "back", "belt",
    "weapon", "offhand", "off_hand", "shield", "legs", "tail", "mount", "ambient", "misc", "persona_selector",
];

fn place(slot: &str) -> usize {
    BODY.iter().position(|s| *s == slot).unwrap_or(BODY.len())
}

/// inside.ts heroItem: `item:<hero>:<slot>` split, or None for a look that is not a hero's item.
pub fn hero_item(slot: &str) -> Option<(String, String)> {
    let rest = slot.strip_prefix("item:")?;
    let (hero, slot) = rest.split_once(':')?;
    if hero.is_empty() || slot.is_empty() || !hero.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return None;
    }
    Some((hero.to_string(), slot.to_string()))
}

/// views/presets/inside.ts lookGroup: a non-item look under the catalog's own name for its slot.
pub fn look_group(slot: &str) -> String {
    format!("cosmetic:{}", if slot.starts_with("item:") { "items" } else { slot })
}

/// views/presets/inside.ts slotLabel: where a hero's item goes, in the window's language.
pub fn slot_label(slot: &str) -> String {
    let ru = match slot {
        "head" => "Голова", "hair" => "Волосы", "helmet" => "Шлем", "neck" => "Шея",
        "shoulder" | "shoulders" => "Плечи", "arms" => "Руки", "arm" => "Рука", "armor" => "Броня",
        "back" => "Спина", "belt" => "Пояс", "weapon" => "Оружие", "offhand" | "off_hand" => "Вторая рука",
        "shield" => "Щит", "legs" => "Ноги", "tail" => "Хвост", "mount" => "Ездовое",
        "ambient" => "Эффект", "misc" => "Разное", "persona_selector" => "Персона", "hero_base" => "База героя",
        _ => "",
    };
    if ru.is_empty() { mm_core::mod_parts::slot_label(slot) } else { crate::i18n::tr(ru) }
}

/// model.ts InsideItem: one thing in a preset, its picture and its name.
#[derive(Clone)]
pub struct InsideItem {
    pub name: String,
    /// an installed catalog mod's cover path
    pub preview: Option<String>,
    /// a look's item name, for the game's icon
    pub item: Option<String>,
    /// the glyph until a picture comes, or for an absent mod
    pub glyph: &'static str,
    pub absent: bool,
    /// the slot it goes in, for a hero's item
    pub hint: Option<String>,
    /// the catalog mod it is: its category, name and look
    pub card: Option<(String, String, Option<String>)>,
    /// the pick as the preset has it: slot, itemId, effectId, targetItemId
    pub pick: Option<Value>,
}

/// inside.ts InsideEntry: a catalog mod or a look from the game.
pub enum InsideEntry {
    Mod { category: String, item: InsideItem },
    Look { slot: String, item: InsideItem },
}

/// inside.ts Sorted: groups biggest first, heroes by item count then token, items by body place.
pub struct Sorted {
    pub groups: Vec<(String, Vec<InsideItem>)>,
    pub heroes: Vec<(String, Vec<(String, InsideItem)>)>,
}

/// inside.ts sortInside.
pub fn sort_inside(entries: Vec<InsideEntry>) -> Sorted {
    let mut groups: Vec<(String, Vec<InsideItem>)> = vec![];
    let mut heroes: Vec<(String, Vec<(String, InsideItem)>)> = vec![];
    let push = |list: &mut Vec<(String, Vec<InsideItem>)>, id: String, item: InsideItem| {
        match list.iter_mut().find(|(g, _)| *g == id) {
            Some((_, v)) => v.push(item),
            None => list.push((id, vec![item])),
        }
    };
    for e in entries {
        match e {
            InsideEntry::Look { slot, item } => {
                if let Some((hero, hslot)) = hero_item(&slot) {
                    match heroes.iter_mut().find(|(h, _)| *h == hero) {
                        Some((_, v)) => v.push((hslot, item)),
                        None => heroes.push((hero, vec![(hslot, item)])),
                    }
                    continue;
                }
                push(&mut groups, look_group(&slot), item);
            }
            InsideEntry::Mod { category, item } => {
                let id = if category.is_empty() { "other".to_string() } else { category };
                push(&mut groups, id, item);
            }
        }
    }
    groups.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    heroes.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    for (_, list) in heroes.iter_mut() {
        list.sort_by(|a, b| place(&a.0).cmp(&place(&b.0)).then(a.0.cmp(&b.0)));
    }
    Sorted { groups, heroes }
}

/// A shuffle list a preset saved, as its badge says it: how many looks are in it, and whether it was
/// shuffling.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InsideShuffle {
    pub n: usize,
    pub on: bool,
}

/// inside.ts withShuffles: a category's list by its group, a hero's by the hero. `saved` is the
/// preset's `shuffle`, `looks` the saved looks there are now: a hero's list counts only those.
pub fn saved_shuffles(saved: &Value, looks: &HashSet<&str>) -> Vec<(ListOf, InsideShuffle)> {
    let name = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    let mut out = vec![];
    for (key, list) in saved.as_object().into_iter().flatten() {
        let ids = list["ids"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let hero = key.strip_prefix("hero:item:").and_then(|k| k.strip_suffix(':')).filter(|h| name(h));
        let (of, n) = match (key.strip_prefix("slot:").filter(|s| name(s)), hero) {
            (Some(slot), _) => (ListOf::Group(look_group(slot)), ids.count()),
            (_, Some(hero)) => (ListOf::Hero(hero.to_string()), ids.filter(|id| looks.contains(id)).count()),
            _ => continue,
        };
        if n > 0 {
            out.push((of, InsideShuffle { n, on: list["on"] == true && n > 1 }));
        }
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
pub enum ListOf {
    Group(String),
    Hero(String),
}

pub struct InsideGroup {
    pub icon: &'static str,
    pub name: String,
    pub items: Vec<InsideItem>,
    pub shuffle: Option<InsideShuffle>,
}

pub struct InsideHero {
    pub hero: String,
    pub items: Vec<InsideItem>,
    pub shuffle: Option<InsideShuffle>,
}

pub struct InsideModel {
    pub groups: Vec<InsideGroup>,
    pub heroes: Vec<InsideHero>,
}

/// views/presets/inside.ts insideModel: the sorted entries with the catalog's names and glyphs, and
/// the shuffle lists on them. A list saved with nothing on gets a group or a hero of its own at the
/// end, or it would not show at all.
pub fn inside_model(entries: Vec<InsideEntry>, lists: Vec<(ListOf, InsideShuffle)>, catalog: &crate::data::CatalogData) -> InsideModel {
    let mut s = sort_inside(entries);
    for (of, _) in &lists {
        match of {
            ListOf::Group(id) if !s.groups.iter().any(|(g, _)| g == id) => s.groups.push((id.clone(), vec![])),
            ListOf::Hero(id) if !s.heroes.iter().any(|(h, _)| h == id) => s.heroes.push((id.clone(), vec![])),
            _ => {}
        }
    }
    let list_of = |of: ListOf| lists.iter().find(|(o, _)| *o == of).map(|(_, l)| *l);
    let groups = s
        .groups
        .into_iter()
        .map(|(id, items)| {
            let (name, icon) = match id.strip_prefix("cosmetic:") {
                Some(slot) => cosmetic_meta(slot),
                None => (cat_name(&id, catalog.category(&id).map(|c| c.label.as_str())), cat_icon(&id)),
            };
            InsideGroup { icon, name, items, shuffle: list_of(ListOf::Group(id)) }
        })
        .collect();
    let heroes = s
        .heroes
        .into_iter()
        .map(|(hero, list)| {
            let items = list.into_iter().map(|(slot, mut item)| { item.hint = Some(slot_label(&slot)); item }).collect();
            InsideHero { shuffle: list_of(ListOf::Hero(hero.clone())), hero, items }
        })
        .collect();
    InsideModel { groups, heroes }
}

/// views/presets/inside.ts lookEntry: a look's entry, its picture fetched by the item's name.
pub fn look_entry(pick: &Value) -> InsideEntry {
    let (slot, name) = (pick["slot"].as_str().unwrap_or(""), pick["name"].as_str().unwrap_or(""));
    let glyph = cosmetic_meta(if slot.starts_with("item:") { "items" } else { slot }).1;
    InsideEntry::Look {
        slot: slot.to_string(),
        item: InsideItem { name: name.to_string(), preview: None, item: Some(name.to_string()), glyph, absent: false, hint: None, card: None, pick: Some(pick.clone()) },
    }
}

impl Shell {
    /// views/presets.ts ownCard's inside: installed mods, absent members, then the looks it puts on.
    pub fn own_inside_entries(&self, p: &Value) -> Vec<InsideEntry> {
        let by_id: HashMap<&str, &crate::data::Installed> = self.installed.iter().map(|m| (m.id.as_str(), m)).collect();
        let mut out = vec![];
        for mid in p["modIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some(m) = by_id.get(mid) {
                out.push(InsideEntry::Mod {
                    category: m.category_id.clone(),
                    item: InsideItem { name: m.name.to_string(), preview: m.preview.clone(), item: None, glyph: cat_icon(&m.category_id), absent: false, hint: None, card: Some((m.category_id.clone(), m.catalog_name.clone(), m.style_label.clone())), pick: None },
                });
            }
        }
        for a in p["absent"].as_array().into_iter().flatten() {
            let cat = a["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other");
            out.push(InsideEntry::Mod {
                category: cat.to_string(),
                item: InsideItem { name: a["name"].as_str().unwrap_or("").to_string(), preview: None, item: None, glyph: cat_icon(cat), absent: true, hint: None, card: Some((cat.to_string(), a["name"].as_str().unwrap_or("").to_string(), a["styleLabel"].as_str().map(str::to_string))), pick: None },
            });
        }
        for pick in p["picks"].as_array().into_iter().flatten() {
            out.push(look_entry(pick));
        }
        out
    }

    /// views/presets/community.ts card's inside: a community preset's mods and looks.
    pub fn community_inside_entries(&self, p: &Value) -> Vec<InsideEntry> {
        let mut out = vec![];
        for m in p["mods"].as_array().into_iter().flatten() {
            if m["kind"].as_str() == Some("cosmetic") {
                out.push(look_entry(m));
            } else {
                let cat = m["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other");
                let name = m["name"].as_str().unwrap_or("");
                let style = m["styleLabel"].as_str().filter(|s| !s.is_empty());
                let preview = self.catalog.category(cat).and_then(|c| c.mods.iter().find(|x| x.name.as_ref() == name)).and_then(|x| {
                    style
                        .and_then(|st| x.styles.iter().find(|s| s.label == st).and_then(|s| s.preview.clone()))
                        .or_else(|| x.preview.clone())
                });
                out.push(InsideEntry::Mod {
                    category: cat.to_string(),
                    item: InsideItem { name: name.to_string(), preview, item: None, glyph: cat_icon(cat), absent: false, hint: None, card: Some((cat.to_string(), name.to_string(), style.map(str::to_string))), pick: None },
                });
            }
        }
        out
    }

    /// PresetInside.tsx: the collapsible "Что внутри" under a card, own or published.
    /// Entries are only built and sorted once the fold is opened, then cached per card id so
    /// scrolling never rescans the catalog or installed list.
    pub fn preset_inside_view(
        &mut self,
        id: &str,
        build_entries: impl FnOnce(&Self) -> (Vec<InsideEntry>, Value),
        avail_w: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.preset_ui.inside_open.contains(id);
        let toggle_id = id.to_string();
        let summary = div()
            .id(SharedString::from(format!("inside-toggle-{id}")))
            .self_start()
            .flex()
            .items_center()
            .gap(px(4.))
            .mt(px(10.))
            .py(px(3.))
            .text_size(px(12.))
            .text_color(muted())
            .cursor_pointer()
            .hover(|s| s.text_color(text()))
            .child(super::widgets::chevron(open, 0., 2., 16., muted()))
            .child(L!("Что внутри"))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.preset_ui.inside_open.remove(&toggle_id) {
                    this.preset_ui.inside_open.insert(toggle_id.clone());
                }
                cx.notify();
            }));
        if !open {
            return div().flex().flex_col().child(summary).into_any_element();
        }
        let model = match self.preset_ui.inside_cache.get(id) {
            Some(m) => m.clone(),
            None => {
                let (entries, saved) = build_entries(self);
                let looks = self.items_ui.looks.iter().filter_map(|l| l["id"].as_str()).collect();
                let built = Arc::new(inside_model(entries, saved_shuffles(&saved, &looks), &self.catalog));
                self.preset_ui.inside_cache.insert(id.to_string(), built.clone());
                built
            }
        };
        let all_heroes = self.preset_ui.inside_all_heroes.contains(id);
        let hero_count = model.heroes.len();
        let item_count: usize = model.heroes.iter().map(|h| h.items.len()).sum();
        let dressed = model.heroes.iter().filter(|h| !h.items.is_empty()).count();
        let shown_heroes = if all_heroes { hero_count } else { hero_count.min(HEROES_FIRST) };
        let more_id = id.to_string();

        let cats: Vec<AnyElement> = model
            .groups
            .iter()
            .enumerate()
            .map(|(gi, g)| {
                let mods: Vec<AnyElement> = g
                    .items
                    .iter()
                    .enumerate()
                    .map(|(ii, it)| self.inside_mod_tile(it, format!("imod-{id}-{gi}-{ii}"), cx))
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .child(match g.shuffle {
                        Some(list) => self.group_head(g.icon, &g.name, "").child(shuffle_badge(list, format!("ishuf-{id}-{gi}"))),
                        None => self.group_head(g.icon, &g.name, &g.items.len().to_string()),
                    })
                    .when(!mods.is_empty(), |d| d.child(div().mt(px(8.)).flex().flex_wrap().gap(px(8.)).children(mods)))
                    .into_any_element()
            })
            .collect();

        let heroes: Vec<AnyElement> = model
            .heroes
            .iter()
            .take(shown_heroes)
            .enumerate()
            .map(|(hi, h)| self.inside_hero_block(h, id, hi, cx))
            .collect();
        let hero_cols = (((avail_w + 8.) / (300. + 8.)).floor() as u16).max(1);
        let heroes_word = if item_count == 0 {
            String::new()
        } else {
            format!(
                "{item_count} {} · {dressed} {}",
                plural(item_count as i64, "предмет", "предмета", "предметов"),
                plural(dressed as i64, "герой", "героя", "героев")
            )
        };

        div()
            .flex()
            .flex_col()
            .child(summary)
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .when(!cats.is_empty(), |d| d.child(div().flex().flex_wrap().gap_x(px(22.)).gap_y(px(14.)).children(cats)))
                    .when(hero_count > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .child(self.group_head("checkroom", &L!("Вещи на героях"), &heroes_word))
                                .child(div().mt(px(8.)).grid().grid_cols(hero_cols).gap(px(8.)).children(heroes))
                                .when(hero_count > HEROES_FIRST, |d| {
                                    let label = if all_heroes { L!("Свернуть") } else { L!("Показать всех героев (ещё {0})", hero_count - HEROES_FIRST) };
                                    d.child(
                                        btn(SharedString::from(format!("inside-more-{more_id}")), Btn::Ghost, Size::Xs, None, label)
                                            .mt(px(8.))
                                            .self_start()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.preset_ui.inside_all_heroes.remove(&more_id) {
                                                    this.preset_ui.inside_all_heroes.insert(more_id.clone());
                                                }
                                                cx.notify();
                                            })),
                                    )
                                }),
                        )
                    }),
            )
            .into_any_element()
    }

    /// presets.css .preset-group-head: a glyph, a name and a count, if there is one.
    fn group_head(&self, ic: &'static str, name: &str, n: &str) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(text())
            .child(icon(ic, 14.).text_color(primary()))
            .child(name.to_string())
            .when(!n.is_empty(), |d| d.child(div().text_color(muted()).font_weight(FontWeight::MEDIUM).child(n.to_string())))
    }

    /// PresetInside.tsx Tile title: absent mark, or slot hint, or the name itself.
    fn inside_tile_title(item: &InsideItem) -> String {
        let catalog = item.card.as_ref().is_some_and(|(category, _, _)| category != "imported");
        let name = if catalog { crate::words::catalog_name(&item.name) } else { item.name.clone() };
        if item.absent {
            format!("{name} — {}", L!("не установлен"))
        } else if let Some(hint) = &item.hint {
            format!("{name} · {hint}")
        } else {
            name
        }
    }

    /// presets.css .inside-mod: a cover with its name under it, 112 px wide.
    fn inside_mod_tile(&mut self, item: &InsideItem, elem_id: String, cx: &mut Context<Self>) -> AnyElement {
        let pic = self.inside_pic(item, 112., 70., RADIUS_XS, bg_elev(), cx);
        let title = Self::inside_tile_title(item);
        div()
            .id(SharedString::from(elem_id))
            .w(px(112.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_w_0()
            .when(item.absent, |d| d.opacity(0.45))
            .cursor_pointer()
            .rounded(px(RADIUS_XS))
            .hover(|s| s.bg(surface_hover()))
            .on_click({
                let item = item.clone();
                cx.listener(move |this, _, _, cx| this.open_inside(&item, cx))
            })
            .tooltip(tip(title))
            .child(pic)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(muted())
                    .line_height(gpui::relative(1.3))
                    .line_clamp(2).text_ellipsis()
                    .when(item.absent, |d| d.line_through())
                    .child(if item.card.as_ref().is_some_and(|(category, _, _)| category != "imported") {
                        crate::words::catalog_name(&item.name)
                    } else {
                        item.name.clone()
                    }),
            )
            .into_any_element()
    }

    /// presets.css .inside-item: a hero's item, its picture only (the name is its tooltip).
    fn inside_item_tile(&mut self, item: &InsideItem, hero: &str, picks: &Arc<Vec<Value>>, elem_id: String, cx: &mut Context<Self>) -> AnyElement {
        let title = Self::inside_tile_title(item);
        let pic = self.inside_pic(item, 44., 30., 4., surface(), cx);
        div().id(SharedString::from(elem_id)).w(px(44.)).flex_none().tooltip(tip(title)).cursor_pointer().rounded(px(4.)).border_1().border_color(gpui::transparent_black()).hover(|s| s.border_color(primary()))
            .on_click({
                let (hero, picks, slot) = (hero.to_string(), picks.clone(), item.pick.as_ref().and_then(|p| p["slot"].as_str()).map(str::to_string));
                cx.listener(move |this, _, _, cx| {
                    // the hero's block under it opens him too, without the slot
                    cx.stop_propagation();
                    this.open_preset_hero(hero.clone(), picks.to_vec(), slot.clone(), cx)
                })
            })
            .child(pic).into_any_element()
    }

    fn inside_pic(&mut self, item: &InsideItem, w: f32, h: f32, radius: f32, bg: gpui::Rgba, cx: &mut Context<Self>) -> AnyElement {
        let inner = if let Some(rel) = &item.preview {
            self.cover_in(Some(rel), radius, cx)
        } else if let Some(name) = &item.item {
            match self.item_icon(name, cx) {
                Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(radius))),
                None => icon(item.glyph, 16.).text_color(faint()).into_any_element(),
            }
        } else {
            icon(item.glyph, 16.).text_color(faint()).into_any_element()
        };
        div()
            .w(px(w))
            .h(px(h))
            .flex_none()
            .rounded(px(radius))
            .overflow_hidden()
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .child(inner)
            .into_any_element()
    }

    /// presets.css .inside-hero: the portrait and name, then the items in body order.
    fn inside_hero_block(&mut self, h: &InsideHero, card_id: &str, hi: usize, cx: &mut Context<Self>) -> AnyElement {
        let pic = match self.portrait(&h.hero, cx) {
            Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(4.))),
            None => icon("person", 15.).text_color(faint()).into_any_element(),
        };
        let name = mm_core::hero_names::display_name(&h.hero);
        let picks: Arc<Vec<Value>> = Arc::new(h.items.iter().filter_map(|i| i.pick.clone()).collect());
        let items: Vec<AnyElement> = h
            .items
            .iter()
            .enumerate()
            .map(|(ii, it)| self.inside_item_tile(it, &h.hero, &picks, format!("iitem-{card_id}-{hi}-{ii}"), cx))
            .collect();
        let hero = h.hero.clone();
        div()
            .id(SharedString::from(format!("ihero-{card_id}-{hi}")))
            .min_w_0()
            .bg(bg_elev())
            .rounded(px(RADIUS_SM))
            .when(!picks.is_empty(), |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(surface_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_preset_hero(hero.clone(), picks.to_vec(), None, cx)))
            })
            .px(px(10.))
            .py(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!items.is_empty(), |d| d.mb(px(6.)))
                    .child(
                        div().w(px(44.)).h(px(25.)).flex_none().rounded(px(4.)).overflow_hidden().bg(surface())
                            .flex().items_center().justify_center().child(pic),
                    )
                    .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(name))
                    // the badge follows the name, and the count keeps the far end
                    .children(h.shuffle.map(|list| shuffle_badge(list, format!("ihshuf-{card_id}-{hi}"))))
                    .when(!h.items.is_empty(), |d| {
                        d.child(div().ml_auto().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(muted()).child(h.items.len().to_string()))
                    }),
            )
            .when(!items.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(4.)).children(items)))
            .into_any_element()
    }
}

/// PresetInside.tsx ShuffleBadge: the list saved for a category or a hero, lit if it was shuffling and
/// quiet if it was switched off.
fn shuffle_badge(list: InsideShuffle, elem_id: String) -> gpui::Stateful<gpui::Div> {
    let looks = format!("{} {}", list.n, plural(list.n as i64, "образ", "образа", "образов"));
    let hint = if list.on { L!("Случайная смена: {0}", looks) } else { L!("Случайная смена выключена, сохранено: {0}", looks) };
    let (line, ink) = if list.on { (primary(), primary()) } else { (border(), muted()) };
    div()
        .id(SharedString::from(elem_id))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(7.))
        .py(px(1.))
        .rounded_full()
        .border_1()
        .border_color(line)
        .when(list.on, |d| d.bg(primary_dim()))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .tooltip(tip(hint))
        .child(icon("shuffle", 13.))
        .child(if list.on { list.n.to_string() } else { format!("{} {}", list.n, L!("выкл")) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_saved_list_goes_on_its_group_and_one_with_nothing_on_gets_its_own() {
        let saved = json!({
            "slot:weather": { "ids": ["1", "2"], "on": true },
            "slot:courier": { "ids": ["7"], "on": true },
            "slot:ward": { "ids": [], "on": true },
            "hero:item:axe:": { "ids": ["look-a", "look-b", "gone"], "on": false },
            "hero:item:luna:": { "ids": ["gone"], "on": true },
            "nonsense": { "ids": ["1", "2"], "on": true },
        });
        let lists = saved_shuffles(&saved, &["look-a", "look-b"].into());
        let entries = vec![look_entry(&json!({ "slot": "weather", "name": "Ash" })), look_entry(&json!({ "slot": "item:lina:head", "name": "Hair" }))];
        let m = inside_model(entries, lists, &Default::default());
        let groups: Vec<_> = m.groups.iter().map(|g| (g.items.len(), g.shuffle)).collect();
        // one look cannot shuffle, whatever the switch said
        assert_eq!(groups, [(1, Some(InsideShuffle { n: 2, on: true })), (0, Some(InsideShuffle { n: 1, on: false }))]);
        let heroes: Vec<_> = m.heroes.iter().map(|h| (h.hero.as_str(), h.items.len(), h.shuffle)).collect();
        assert_eq!(heroes, [("lina", 1, None), ("axe", 0, Some(InsideShuffle { n: 2, on: false }))]);
        assert!(saved_shuffles(&Value::Null, &HashSet::new()).is_empty());
    }

    fn item(name: &str) -> InsideItem {
        InsideItem { name: name.to_string(), preview: None, item: None, glyph: "widgets", absent: false, hint: None, card: None, pick: None }
    }

    #[test]
    fn hero_item_splits_only_a_hero_slot() {
        assert_eq!(hero_item("item:axe:head"), Some(("axe".into(), "head".into())));
        assert_eq!(hero_item("item:queenofpain:weapon"), Some(("queenofpain".into(), "weapon".into())));
        assert_eq!(hero_item("weather"), None);
        assert_eq!(hero_item("item:Axe:head"), None);
        assert_eq!(hero_item("item:axe:"), None);
    }

    #[test]
    fn slot_label_reads_the_body_place() {
        // the word comes in the window's language, whatever it is set to
        assert_eq!(slot_label("head"), crate::i18n::tr("Голова"));
        assert_eq!(slot_label("off_hand"), crate::i18n::tr("Вторая рука"));
        assert_eq!(slot_label("ability_ultimate"), mm_core::item_builder_slots::slot_display_label("ability_ultimate"));
        // a persona's slot is the plain one, marked
        assert!(slot_label("weapon_persona_1").contains(" · "));
        assert_eq!(slot_label("some_slot"), "Some slot");
    }

    #[test]
    fn sort_inside_groups_biggest_first_and_heroes_by_count() {
        let entries = vec![
            InsideEntry::Mod { category: "heroes".into(), item: item("A") },
            InsideEntry::Mod { category: "terrains".into(), item: item("B") },
            InsideEntry::Mod { category: "heroes".into(), item: item("C") },
            InsideEntry::Look { slot: "item:axe:weapon".into(), item: item("W") },
            InsideEntry::Look { slot: "item:axe:head".into(), item: item("H") },
            InsideEntry::Look { slot: "weather".into(), item: item("Sky") },
        ];
        let s = sort_inside(entries);
        assert_eq!(s.groups[0].0, "heroes");
        assert_eq!(s.groups[0].1.len(), 2);
        // inside.ts: a stable sort, so the one-count groups keep the order they came in
        assert_eq!(s.groups[1].0, "terrains");
        assert_eq!(s.groups[2].0, "cosmetic:weather");
        assert_eq!(s.heroes[0].0, "axe");
        // head sits above weapon on the body (BODY order)
        assert_eq!(s.heroes[0].1[0].0, "head");
        assert_eq!(s.heroes[0].1[1].0, "weapon");
    }

    #[test]
    fn look_group_names_items_and_other_slots() {
        assert_eq!(look_group("item:axe:head"), "cosmetic:items");
        assert_eq!(look_group("weather"), "cosmetic:weather");
    }
}
