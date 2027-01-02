//! Items, the catalog pane's second section (views/catalog/sections.ts): its own rail, the hero
//! builder first and then the game's other looks (views/catalog.ts itemsRail), and the builder's
//! hub (catalog/screen/BuilderHub.tsx), every hero laid out as the game's hero grid. A hero opens
//! its window (catalog/builder/HeroModal.tsx, styles/builder.css `.wardrobe`): the hero on the
//! left, its tabs down the middle (the sets, each slot with what is on it), the tab's grid on the
//! right. A card chosen there waits (item_drafts.rs) while the player goes to other slots, and the
//! button at the bottom puts every waiting one on in one write, as in the web window.
//!
//! A slot's pane is item_slot.rs, the saved and random looks item_looks_pane.rs.
//!
//! The hero in 3D is hero3d.rs.


use gpui::{div, prelude::*, px, uniform_list, AnyElement, Context, FontWeight, SharedString, Window};
use serde_json::json;

use super::pref3d::Place;
use super::catalog::HeroTile;
use super::item_slot::SlotTab;
use super::lib_banners::{Kind, Say};
use super::weather_ask::WeatherAsk;
use super::widgets::{btn, fchip, nothing_found, toolbar, view_title, Btn, Size};
use crate::chrome::ToastKind;
use crate::feel::Lit;
use crate::motion::{CardIn, Enters};
use crate::data::matches;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::item_choice::{option_of, Choice};
use crate::item_drafts::{hero_prefix, Drafts};
use crate::items_data::{rarity_color, ItemOption, ItemSet, ATTRIBUTES};
use crate::shuffle::{can_shuffle, group_of};
use crate::theme::*;
use crate::Shell;
use crate::L;

/// styles/builder.css: the window's middle column, and the gaps between its three
const WARD_RAIL_W: f32 = 248.;
const WARD_GAP: f32 = 16.;
/// `.ward-grid` minmax(168px, 1fr), `.set-grid` minmax(210px, 1fr), `.item-pick-grid` gap
pub(super) const ITEM_MIN: f32 = 168.;
const SET_MIN: f32 = 210.;
pub(super) const GRID_GAP: f32 = 12.;

/// A grid that scrolls cuts what goes past its edges: this much round the cards is for their light.
pub(super) trait LitRoom: gpui::Styled + Sized {
    fn lit_room(self) -> Self {
        self.px(px(20.)).mx(px(-20.)).pt(px(12.)).mt(px(-12.))
    }
}
impl<T: gpui::Styled> LitRoom for T {}
/// `.item-pick-card .card-body`: 64 px at least, and room for a name on two lines
pub(super) const CARD_BODY: f32 = 76.;


/// What the hero's window shows on the right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ItemView {
    Slot(usize),
    Sets,
    Pedestal,
    Looks,
}

/// The Items section's own state: the rail's pick, the hub's narrowing, the hero's window.
pub struct ItemsUi {
    /// a world slot open from the rail, or the builder's hub
    pub world: Option<usize>,
    pub worn_only: bool,
    /// the name being typed over the heroes
    pub typing: super::hero_typing::HeroTyping,
    /// a preset's hero to open once the items are in
    pub preset_wanted: Option<super::preset_look::PresetHero>,
    /// the looks the library has on, record and slot, and whether the slots were held against them
    looks_on: Vec<(String, String)>,
    looks_new: bool,
    /// the world slot whose cards are narrowed to those in its shuffle list
    pub shuffled_in: Option<String>,
    /// monotonic guard for `cosmetics:slots`, as lib_gen is for the library: a roll reads the items
    /// again at any moment, a pick being read among them
    pub read_gen: u64,
    /// the set chosen in the window and not on yet
    pub staged_set: Option<String>,
    /// the items chosen on the hero's slots and not on yet
    pub drafts: Drafts,
    /// the choices are written and the items are being read again: the window stays busy until then
    pub settling: bool,
    pub dressing: bool,
    /// the open slot's tab: its items, the chosen one's styles, the effects
    pub slot_tab: SlotTab,
    /// the hero's window lists only the items with an effect, and only those with a sound
    pub only: [bool; 2],
    pub tabs_scroll: gpui::ScrollHandle,
    /// the cards of the slot open, for MM_GPUI_SCROLL_TEST
    pub grid_scroll: gpui::UniformListScrollHandle,
    /// record id to the item its pick is drawn instead of (`mods:list`, the slots do not say)
    pub targets: std::collections::HashMap<String, String>,
    /// the slots with an item of the player's own on them in Dota, and the item
    pub in_dota: std::collections::HashMap<String, String>,
    /// "Одеть всех" put some of the picks on: they can come off together
    pub dressed: bool,
    /// the saved looks of every hero, as the settings keep them
    pub looks: Vec<serde_json::Value>,
    /// the hero asked about, and the imported builds that dress him (`mods:heroBuilds`)
    pub builds: (String, Vec<String>),
    /// the random look's menu is open
    pub random_open: bool,
    /// the pad the mouse is held on (pad.rs)
    pub held: Option<&'static str>,
    pub pedestals: super::item_pedestal::Pedestals,
    pub pedestal_busy: bool,
    /// the pedestal's height while its slider is held
    pub lift: Option<i64>,
    pub gems: super::item_gems_pane::GemsUi,
    /// a gem set asked for before the items were read: its colours open once they are
    pub gems_wanted: Option<&'static str>,
    /// where a hero opened from another page goes back to when its window shuts
    pub(super) back: Option<crate::Page>,
}

impl Default for ItemsUi {
    fn default() -> Self {
        ItemsUi {
            world: None,
            builds: Default::default(),
            worn_only: false, typing: Default::default(), preset_wanted: None, looks_on: vec![], looks_new: false,
            shuffled_in: None,
            read_gen: 0,
            staged_set: None,
            drafts: Drafts::default(),
            settling: false,
            dressing: false,
            slot_tab: SlotTab::Items,
            only: [false; 2],
            tabs_scroll: Default::default(),
            grid_scroll: gpui::UniformListScrollHandle::new(),
            targets: Default::default(),
            in_dota: Default::default(),
            dressed: false,
            looks: vec![],
            random_open: false,
            held: None,
            pedestals: Default::default(),
            pedestal_busy: false,
            lift: None,
            gems_wanted: None,
            back: None,
            gems: Default::default(),
        }
    }
}

/// The game's rarity in the window's language: Rarity_* of the game's own dota_<language>.txt. They are
/// not in the tables of i18n.rs, where "Обычный" is already "Default".
pub(super) fn rarity_name(key: &str) -> String {
    use crate::i18n::{Lang, lang};
    let (ru, en, zh) = match key {
        "common" => ("Обычный", "Common", "普通"),
        "uncommon" => ("Необычный", "Uncommon", "罕见"),
        "rare" => ("Редкий", "Rare", "稀有"),
        "mythical" => ("Мифический", "Mythical", "神话"),
        "legendary" => ("Легендарный", "Legendary", "传说"),
        "immortal" => ("Бессмертный", "Immortal", "不朽"),
        "arcana" => ("Аркана", "Arcana", "至宝"),
        "ancient" => ("Древний", "Ancient", "远古"),
        // the web window prints the key itself, "Seasonal"
        _ => {
            let mut c = key.chars();
            return c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
        }
    };
    match lang() {
        Lang::Ru => ru,
        Lang::En => en,
        Lang::Zh => zh,
    }
    .to_string()
}

impl Shell {
    pub fn load_items(&mut self, cx: &mut Context<Self>) {
        self.items_loading = true;
        self.items_ui.read_gen = self.items_ui.read_gen.wrapping_add(1);
        let seq = self.items_ui.read_gen;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            // read, parsed and its JSON dropped off the window's thread: the game's items are big
            let answer = cx
                .background_executor()
                .spawn(async move { backend.call("cosmetics:slots", vec![]).map(|v| crate::items_data::parse_items(&v)) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.items_ui.read_gen != seq {
                    return;
                }
                if let Err(e) = &answer {
                    log::warn!("cosmetics:slots: {e}");
                }
                this.items_arrived(answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn items_arrived(&mut self, r: Result<crate::items_data::ItemsData, String>, cx: &mut Context<Self>) {
        self.items_loading = false;
        if std::mem::take(&mut self.items_ui.settling) {
            self.busy_item = None;
        }
        match r {
            Ok(mut data) => {
                let first = self.items.is_none();
                if first {
                    self.load_hero_names(cx);
                }
                data.note_targets(&self.items_ui.targets);
                data.note_worn(&self.items_ui.in_dota);
                if first {
                    self.read_worn(cx);
                }
                if let Some(old) = self.items.as_ref() {
                    data.keep_effects(old);
                }
                self.items_ui.drafts.settle(&data);
                // a persona put on or taken off changes which slots there are
                if let ItemView::Slot(i) = self.items_view {
                    let open = self.items.as_ref().and_then(|d| d.slots.get(i)).map(|s| s.slot.clone());
                    if let Some(now) = open.and_then(|name| data.slots.iter().position(|s| s.slot == name)) {
                        self.items_view = ItemView::Slot(now);
                    }
                }
                self.items = Some(data);
                self.follow_looks(cx);
                self.gems_follow(cx);
                self.event_place();
                // a hero opened before the items were in (MM_GPUI_PAGE=hero:<id>) opens as a click would
                if let Some(hero) = self.items_hero.clone().filter(|_| first) {
                    self.open_hero(hero, cx);
                }
                self.preset_hero_waited(cx);
                if let Some(set) = self.items_ui.gems_wanted.take()
                    && !self.open_gems(set, cx)
                {
                    self.arcana_window(set, None, cx);
                }
                // MM_GPUI_PAGE=paint:<hero id>: open once the hero's label and worn items are known
                if let Some(raw) = self.paint.open_on_load.take() {
                    let id = raw.strip_prefix("npc_dota_hero_").unwrap_or(&raw).to_string();
                    let label = self.items.as_ref().and_then(|d| d.hero(&id)).map_or_else(|| id.clone(), |h| h.label.to_string());
                    let worn = self.hero_worn_items(&id);
                    self.open_paint(id, label, worn, cx);
                }
            }
            Err(_) => {
                if let Some(set) = self.items_ui.gems_wanted.take() {
                    self.arcana_window(set, None, cx);
                }
                if let Some(raw) = self.paint.open_on_load.take() {
                    let id = raw.strip_prefix("npc_dota_hero_").unwrap_or(&raw).to_string();
                    self.open_paint(id.clone(), id, vec![], cx);
                }
            }
        }
    }

    /// What the heroes wear in Dota itself, read at first and again once Dota closes.
    pub fn read_worn(&mut self, cx: &mut Context<Self>) {
        self.call("cosmetics:worn", vec![], cx, |this, r, cx| {
            let Ok(v) = r else { return };
            let pair = |w: &serde_json::Value| Some((w["slot"].as_str()?.to_string(), w["itemId"].as_str()?.to_string()));
            this.items_ui.in_dota = v.as_array().into_iter().flatten().filter_map(pair).collect();
            if let Some(d) = this.items.as_mut() {
                d.note_worn(&this.items_ui.in_dota);
            }
            this.load_hero_faces(cx);
            cx.notify();
        });
    }

    /// What the library knows of the picks and the slots do not say (main.rs load_library).
    pub fn note_picks(&mut self, list: &serde_json::Value, cx: &mut Context<Self>) {
        let records = || list["installed"].as_array().into_iter().flatten();
        self.items_ui.dressed = records().any(|r| !r["dressedAll"].is_null());
        self.items_ui.targets = records()
            .filter_map(|r| Some((r["id"].as_str()?.to_string(), r["targetItemId"].as_str().filter(|t| !t.is_empty())?.to_string())))
            .collect();
        if let Some(d) = self.items.as_mut() {
            d.note_targets(&self.items_ui.targets);
        }
        self.settle_drafts();
        self.items_ui.looks_on = records()
            .filter(|r| r["categoryId"] == "cosmetic" && r["enabled"] != false)
            .filter_map(|r| Some((r["id"].as_str()?.to_string(), r["slot"].as_str()?.to_string())))
            .collect();
        self.items_ui.looks_new = true;
        if !self.items_loading {
            self.follow_looks(cx);
        }
    }

    /// A look taken off or switched in My mods, by a preset or by the shuffle: the slots still say
    /// what was on before, and are read again, once for each list of the library.
    fn follow_looks(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.items.as_ref() else { return };
        if std::mem::take(&mut self.items_ui.looks_new) && !d.says(&self.items_ui.looks_on) {
            self.load_items(cx);
        }
    }

    /// catalog/lists.ts loadSlotEffects: what each slot of the hero offers on top, read once.
    fn load_effects(&mut self, hero: &str, cx: &mut Context<Self>) {
        let Some(d) = self.items.as_ref() else { return };
        let Some(h) = d.hero(hero) else { return };
        let slots: Vec<&str> =
            h.all.iter().map(|&i| &d.slots[i]).filter(|s| s.effects.is_none()).map(|s| s.slot.as_str()).collect();
        if slots.is_empty() {
            return;
        }
        self.call("cosmetics:effects", vec![json!(slots)], cx, |this, r, _| {
            if let (Ok(v), Some(d)) = (r, this.items.as_mut()) {
                d.read_effects(&v);
            }
        });
    }

    /// The heroes themselves, whichever section the page was left on.
    pub fn open_builder(&mut self, cx: &mut Context<Self>) {
        self.go(crate::Page::Items, cx);
        self.set_choosing(false, cx);
        self.items_ui.world = None;
        self.items_hero = None;
        self.items_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// The colours of an item with a gem, in the changing room of the hero who wears it: the item on
    /// the 3D figure beside them. False when the game has no such item to show.
    pub fn open_gems(&mut self, set: &'static str, cx: &mut Context<Self>) -> bool {
        let back = if self.page == crate::Page::Items { self.items_ui.back } else { Some(self.page) };
        let Some(d) = self.items.as_ref() else {
            if self.dota_path.is_none() {
                return false;
            }
            self.items_ui.gems_wanted = Some(set);
            self.items_ui.back = back;
            self.open_builder(cx);
            if !self.items_loading {
                self.load_items(cx);
            }
            return true;
        };
        let at = d.heroes.iter().find_map(|h| {
            h.slots.iter().find_map(|&i| {
                let item = d.slots[i].options.iter().find(|o| crate::item_gems::gem_set_of(&o.name) == Some(set))?;
                Some((h.id.to_string(), i, item.id.clone()))
            })
        });
        let Some((hero, ix, item)) = at else { return false };
        self.open_builder(cx);
        self.open_hero(hero, cx);
        self.items_ui.back = back;
        self.tab(ItemView::Slot(ix), cx);
        if let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(ix))
            && self.items_ui.drafts.of(slot).item != item
        {
            self.items_ui.drafts.change(slot, |c| c.choose(slot, &item));
        }
        self.items_ui.slot_tab = SlotTab::Gems;
        true
    }

    pub fn open_hero(&mut self, hero: String, cx: &mut Context<Self>) {
        self.items_ui.typing.clear();
        self.load_effects(&hero, cx);
        self.load_gems(&hero, cx);
        self.load_builds(&hero, cx);
        let data = self.items.as_ref();
        let has_sets = data.is_some_and(|d| d.sets_of(&hero).next().is_some());
        let first = data.and_then(|d| d.hero(&hero)).and_then(|h| h.slots.first().copied());
        // views/item-hero.ts: the sets first when the hero has any
        self.items_view = if has_sets { ItemView::Sets } else { first.map_or(ItemView::Sets, ItemView::Slot) };
        self.items_hero = Some(hero);
        self.items_ui.back = None;
        self.items_ui.staged_set = None;
        self.items_ui.slot_tab = SlotTab::Items;
        self.items_ui.random_open = false;
        self.items_ui.drafts.clear();
        self.ward_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// The builds imported once that still dress the hero.
    fn load_builds(&mut self, hero: &str, cx: &mut Context<Self>) {
        self.items_ui.builds = (hero.to_string(), vec![]);
        let asked = hero.to_string();
        self.call("mods:heroBuilds", vec![json!(hero)], cx, move |this, r, cx| {
            let Ok(v) = r else { return };
            if this.items_ui.builds.0 == asked {
                this.items_ui.builds.1 = v["builds"].as_array().into_iter().flatten().filter_map(|n| Some(n.as_str()?.to_string())).collect();
                cx.notify();
            }
        });
    }

    /// The old build's items on this hero, and the way to take them off him alone.
    fn builds_banner(&self, hero_id: &str, label: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (of, names) = &self.items_ui.builds;
        if of != hero_id || names.is_empty() {
            return None;
        }
        let names = names.join("», «");
        let (hero, label) = (hero_id.to_string(), label.to_string());
        let body = vec![Say::Bold(L!("На герое ещё и вещи из «{0}»", names).into()), Say::Plain(L!(": они видны в слотах, которые ты здесь не менял.").into())];
        let go = btn("heroBuildsBtn", Btn::Ghost, Size::Sm, None, L!("Убрать с героя")).on_click(cx.listener(move |this, _, window, cx| {
            let hero = hero.clone();
            let ask = L!("Убрать вещи героя {0} из «{1}»? Остальные герои там не изменятся. Вернуть их можно, только поставив мод заново.", label, names);
            let d = Dialog::confirm(ask, L!("Убрать"), true, move |this, cx| {
                let hero = hero.clone();
                this.call("mods:dropHero", vec![json!(hero)], cx, move |this, r, cx| {
                    match r {
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                        Ok(_) => this.toast(L!("Старые вещи с героя убраны"), ToastKind::Ok, cx),
                    }
                    this.load_builds(&hero, cx);
                    this.load_library(cx);
                });
            });
            this.open_dialog(d, window, cx);
        }));
        Some(self.banner_box(Kind::Info, "layers", body, Some(go.into_any_element())))
    }

    pub fn close_hero(&mut self, cx: &mut Context<Self>) {
        self.items_hero = None;
        if let Some(page) = self.items_ui.back.take() {
            self.go(page, cx);
        }
        cx.notify();
    }

    /// The window goes to the hero beside this one, in the order of the heroes' grid.
    pub(crate) fn step_dressed(&mut self, by: isize, cx: &mut Context<Self>) {
        let (Some(data), Some(now)) = (self.items.as_ref(), self.items_hero.clone()) else { return };
        if self.busy_item.is_some() {
            return;
        }
        let worn_only = self.items_ui.worn_only;
        let mut heroes: Vec<(usize, &str)> = data
            .heroes
            .iter()
            .filter(|h| h.id == now || !worn_only || data.worn(h) > 0)
            .map(|h| (ATTRIBUTES.iter().position(|a| a.0 == h.attr).unwrap_or(ATTRIBUTES.len()), h.id.as_str()))
            .collect();
        heroes.sort_by_key(|h| h.0);
        let ids: Vec<&str> = heroes.into_iter().map(|h| h.1).collect();
        let Some(next) = crate::section_keys::beside(&ids, &now.as_str(), by).map(|i| ids[i].to_string()) else { return };
        if next == now {
            return;
        }
        if !self.waiting(&now).is_empty() {
            self.toast(L!("Сначала надень выбранное или сбрось: у другого героя оно пропадёт"), ToastKind::Info, cx);
            return;
        }
        let back = self.items_ui.back.take();
        self.open_hero(next, cx);
        self.items_ui.back = back;
    }

    /// The part of the hero's window above or below the one open.
    pub(crate) fn step_part(&mut self, by: isize, cx: &mut Context<Self>) {
        let (Some(data), Some(hero)) = (self.items.as_ref(), self.items_hero.as_ref()) else { return };
        if self.page != crate::Page::Items || self.over_hero() {
            return;
        }
        let sets = data.sets_of(hero).next().map(|_| ItemView::Sets);
        let slots = data.hero(hero).into_iter().flat_map(|h| &h.slots).map(|i| ItemView::Slot(*i));
        let parts: Vec<ItemView> = sets.into_iter().chain(slots).chain([ItemView::Pedestal, ItemView::Looks]).collect();
        if let Some(i) = crate::section_keys::beside(&parts, &self.items_view, by) {
            self.tab(parts[i], cx);
        }
    }

    pub(crate) fn tab(&mut self, view: ItemView, cx: &mut Context<Self>) {
        self.items_view = view;
        self.items_ui.slot_tab = SlotTab::Items;
        self.items_ui.gems.open = None;
        if view == ItemView::Pedestal {
            self.load_pedestals(cx);
        }
        self.ward_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    fn settle_drafts(&mut self) {
        if let Some(d) = self.items.as_ref() {
            self.items_ui.drafts.settle(d);
        }
    }

    /// The set chosen among the hero's sets.
    fn staged_set(&self) -> Option<&ItemSet> {
        let id = self.items_ui.staged_set.as_ref()?;
        self.items.as_ref()?.sets.iter().find(|s| &s.id == id)
    }

    /// The choices waiting in a hero's window, in the order of the hero's slots.
    pub(super) fn waiting(&self, hero: &str) -> Vec<serde_json::Value> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        let Some(h) = d.hero(hero) else { return vec![] };
        let mut slots = h.slots.clone();
        // a set can have a piece on a slot the window does not offer now
        for (name, _) in self.staged_set().into_iter().flat_map(|s| &s.wears) {
            slots.extend(d.slots.iter().position(|s| &s.slot == name).filter(|i| !slots.contains(i)));
        }
        self.items_ui.drafts.waiting(d, &slots)
    }

    /// A set's card pressed: its pieces wait on their slots, to be looked at and changed before the
    /// button puts them on. Pressed again, they wait no more.
    fn choose_set(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.busy_item.is_some() {
            return;
        }
        let same = self.staged_set().filter(|s| s.id == id).cloned();
        match same {
            Some(set) => {
                self.items_ui.drafts.drop_set(&set);
                self.items_ui.staged_set = None;
                cx.notify();
            }
            None => self.stage_set(id, cx),
        }
    }

    /// A set to try on in place of the one tried before.
    pub(super) fn stage_set(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(d) = self.items.as_ref().filter(|_| self.busy_item.is_none()) else { return };
        let find = |id: &str| d.sets.iter().find(|s| s.id == id);
        let Some(set) = find(id) else { return };
        self.items_ui.drafts.choose_set(d, set, self.items_ui.staged_set.as_deref().and_then(find));
        self.items_ui.staged_set = Some(id.to_string());
        cx.notify();
    }

    /// item-hero.ts wearAll: every choice waiting goes on at once, the game written once.
    pub(super) fn wear_all(&mut self, hero: &str, cx: &mut Context<Self>) {
        let picks = self.waiting(hero);
        if picks.is_empty() || self.busy_item.is_some() {
            return;
        }
        let word = |p: &serde_json::Value, k: &str| p[k].as_str().unwrap_or("").to_string();
        let set = self.staged_set().cloned();
        let done = match picks.as_slice() {
            _ if set.is_some() => L!("Надето: {0}", set.as_ref().map_or("", |s| s.name.as_ref())),
            [p] if word(p, "itemId").is_empty() => L!("Вернули как в игре"),
            [p] => L!("Надето: {0}", word(p, "name")),
            _ => L!("Надето предметов: {0}", picks.len()),
        };
        // one card turns its hourglass; several have only the button to say so
        self.busy_item = Some(match &set {
            Some(s) => s.id.clone(),
            None if picks.len() == 1 => word(&picks[0], "itemId"),
            None => "*".to_string(),
        });
        let prefix = hero_prefix(&word(&picks[0], "slot")).to_string();
        let mut args = vec![json!(prefix), json!(picks)];
        if let Some(s) = &set {
            args.push(s.wears.iter().map(|(slot, item)| json!({ "slot": slot, "itemId": item })).collect());
        }
        self.call("cosmetics:pickMany", args, cx, move |this, r, cx| {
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
                    this.items_ui.staged_set = None;
                    this.load_items(cx);
                }
            }
            this.load_library(cx);
        });
    }

    /// The chosen card on its slot: an item put on, or the game's own back ("").
    fn wear(&mut self, slot_ix: usize, id: String, cx: &mut Context<Self>) {
        self.wear_in(slot_ix, id, 0, cx);
    }

    /// The same, in one of the item's styles.
    pub(super) fn wear_in(&mut self, slot_ix: usize, id: String, style: usize, cx: &mut Context<Self>) {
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
                        (s.picked_effect, s.picked_target) = Default::default();
                    }
                    // a persona taken off gives the hero its plain slots back
                    if let Some(d) = this.items.as_mut() {
                        d.offer_slots();
                    }
                    this.settle_drafts();
                    this.toast(L!("Вернули как в игре"), crate::chrome::ToastKind::Info, cx);
                }
                this.load_library(cx);
            });
            return;
        }
        let Some(option) = slot.options.iter().find(|o| o.id == id).cloned() else { return };
        // no file stands for the weather or the terrain: a map built with it does, or the item table,
        // as the player likes
        if !self.settings.schema_patch && matches!(slot.slot.as_str(), "weather" | "terrain") {
            let terrain = slot.slot == "terrain";
            return self.ask_weather(WeatherAsk { slot_ix, id, style, terrain }, cx);
        }
        // terrain and the like are read from the item table: with it off, "equipped" on
        // the card would be all there is, so the question comes first and a refusal puts on nothing
        if !self.settings.schema_patch && !mm_core::schema::item_goes_as_files(&slot.slot, &option.name) {
            self.allow_item_table(cx, move |this, yes, cx| {
                if yes {
                    this.wear_in(slot_ix, id, style, cx);
                }
            });
            return;
        }
        self.busy_item = Some(option.id.clone());
        let key = Choice { style, ..Default::default() }.effect_key(slot);
        let args = vec![json!(slot.slot), json!(option.id), json!(option.name.as_ref()), json!(key)];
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
                        (s.picked_effect, s.picked_target) = (key, String::new());
                    }
                    this.settle_drafts();
                    this.toast(L!("Надето: {0}", option.name), crate::chrome::ToastKind::Info, cx);
                    this.gems_follow(cx);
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

    /// What the builder has changed on the hero, as the library's records: the picks on its slots,
    /// its recolour and the colours of the gems it wears.
    fn builder_records(&self, hero: &str) -> Vec<String> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        let Some(h) = d.hero(hero) else { return vec![] };
        let picks = h.all.iter().filter_map(|&i| d.slots[i].record_id.clone());
        // a recolour inside a pack is the pack's
        let paints = self.installed.iter().filter(|m| !m.pack && m.paints.iter().any(|p| p.0 == hero)).map(|m| m.id.clone());
        let worn = self.gems_worn(hero);
        let gems = self.items_ui.gems.palette.iter().flat_map(|p| &p.items).filter(|i| worn.contains(&i.set.as_str())).filter_map(|i| i.record.clone());
        let mut out: Vec<String> = vec![];
        for id in picks.chain(paints).chain(gems) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// Whether the builder has anything of its own on the hero, or waiting for it.
    fn builder_changed(&self, hero: &str) -> bool {
        !self.waiting(hero).is_empty() || self.settings.pedestals.contains_key(hero) || !self.builder_records(hero).is_empty()
    }

    /// Everything the builder did to the hero undone, in one write. A set of the catalog on the hero
    /// is none of it, and stays as it is.
    fn reset_hero(&mut self, hero: &str, cx: &mut Context<Self>) {
        if self.busy_item.is_some() || !self.builder_changed(hero) {
            return;
        }
        let ids = self.builder_records(hero);
        self.items_ui.drafts.clear();
        self.items_ui.staged_set = None;
        self.items_ui.gems.drafts.clear();
        if self.settings.pedestals.contains_key(hero) {
            self.pedestal_off(hero, cx);
        }
        if ids.is_empty() {
            self.toast(L!("Вернули как в игре"), crate::chrome::ToastKind::Info, cx);
            return cx.notify();
        }
        self.busy_item = Some(String::new());
        let hero = hero.to_string();
        self.call("mods:removeMany", vec![json!(ids)], cx, move |this, r, cx| {
            this.items_ui.gems.palette = None;
            this.load_gems(&hero, cx);
            this.after_change(r.map(|_| L!("Вернули как в игре")), cx);
        });
    }

    /// The hero's clothes were written, or were not: say so and read again what is on. The window
    /// stays busy until it is read.
    pub(super) fn after_change(&mut self, r: Result<String, String>, cx: &mut Context<Self>) {
        match r {
            Ok(done) => self.toast(done, crate::chrome::ToastKind::Info, cx),
            Err(e) => self.toast(e, crate::chrome::ToastKind::Error, cx),
        }
        self.items_ui.settling = true;
        self.load_items(cx);
        self.load_library(cx);
    }

    /// item-hero.ts catalogModsOn: the catalog's mods for this hero that are on are drawn over the
    /// slots, id and name. One inside a pack is switched through its pack in My mods.
    pub(super) fn mods_over(&self, hero: &str) -> Vec<(String, SharedString)> {
        let Some(h) = self.items.as_ref().and_then(|d| d.hero(hero)) else { return vec![] };
        self.installed
            .iter()
            .filter(|m| m.category_id == "heroes" && m.enabled && crate::item_looks::names_hero(&m.catalog_name, &h.label))
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect()
    }

    /// Whether match mode keeps something the hero wears out of the game.
    pub(super) fn hero_held(&self, hero: &str) -> bool {
        let Some(d) = self.items.as_ref() else { return false };
        d.hero(hero).is_some_and(|h| {
            h.slots.iter().map(|&i| &d.slots[i]).any(|s| s.picked.is_some() && self.match_now.held(&s.slot))
        })
    }

    fn ask_dress_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = L!("Каждый герой без надетых предметов получит лучшее, что есть в игре: набор из коллекционного сундука или редкий дроп сокровищницы, а поверх него аркану и имморталки, золотые и парами, где они есть. Кто уже что-то носит, останется как есть.");
        let d = Dialog::confirm(text, L!("Одеть всех"), false, |this, cx| this.dress_all(false, cx))
            .under(L!("«Случайно» даст каждому любой из его наборов. Нажми ещё раз, и наборы сменятся."))
            .with_extra(L!("Случайно"), "casino", |this, cx| this.dress_all(true, cx));
        self.open_dialog(d, window, cx);
    }

    /// item-hub.ts undressAll: what "Одеть всех" put on comes off, the player's own picks stay.
    fn ask_undress_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = L!("Снять предметы, которые надела кнопка «Одеть всех»? Что ты выбрал сам, останется.");
        let undress = |this: &mut Self, cx: &mut Context<Self>| {
            if std::mem::replace(&mut this.items_ui.dressing, true) {
                return;
            }
            this.call("cosmetics:undressAll", vec![], cx, |this, r, cx| {
                this.items_ui.dressing = false;
                let said = r.map(|v| L!("Сняты предметы у героев: {0}", v["heroes"].as_u64().unwrap_or(0)));
                match said {
                    Ok(t) => this.toast(t, crate::chrome::ToastKind::Info, cx),
                    Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
                }
                this.load_items(cx);
                this.load_library(cx);
            });
        };
        self.open_dialog(Dialog::confirm(text, L!("Снять"), false, undress), window, cx);
    }

    /// item-hub.ts dressAll: every hero who wears nothing gets the best the game has, or
    /// (`any`) one of their sets by chance.
    fn dress_all(&mut self, any: bool, cx: &mut Context<Self>) {
        if self.items_ui.dressing {
            return;
        }
        self.items_ui.dressing = true;
        self.call("cosmetics:dressAll", vec![json!(true), json!(any)], cx, move |this, r, cx| {
            this.items_ui.dressing = false;
            match r {
                Ok(v) if v["error"].is_string() => {
                    this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx)
                }
                Ok(v) => {
                    let heroes = v["heroes"].as_u64().unwrap_or(0);
                    let text = if heroes == 0 {
                        L!("Все герои уже одеты")
                    } else if any {
                        L!("Одето героев: {0}", heroes)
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
                .child(self.items_rail(window.scale_factor(), cx))
                .child(centered(L!("Читаем схему игры…")))
                .into_any_element();
        }
        self.hero3d_prepare();
        let main = match self.items_ui.world {
            Some(ix) => self.world_screen(ix, window, cx),
            None => self.hub(window, cx),
        };
        div()
            .flex_1()
            .flex()
            .min_w_0()
            .child(self.items_rail(window.scale_factor(), cx))
            .child(self.panel_grip(crate::panels::Bar::Rail, cx))
            .child(main)
            .into_any_element()
    }

    /// The hero's window over the whole window, or nothing (main.rs draws it over the bars too).
    pub fn hero_window_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page != crate::Page::Items || self.items.is_none() || self.paint.is_open() {
            return None;
        }
        let hero = self.items_hero.clone()?;
        Some(self.hero_window(&hero, window, cx))
    }

    /// views/catalog.ts itemsRail: the builder, then "Виды из игры".
    fn items_rail(&mut self, scale: f32, cx: &mut Context<Self>) -> impl IntoElement {
        // the rail's top, a row, the heading
        let [top, row, head] = [14., 31., 35.].map(|v| crate::motion::on_screen(v, scale));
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
                .h(px(31.))
                .flex_none()
                .rounded_full()
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                // the highlight is one for the whole rail and travels (catalog.rs rail)
                .when(on, |d| d.text_color(primary()))
                .when(!on, |d| d.text_color(muted()).hover(|s| s.text_color(text())).lit(surface(), None))
                .child(icon(&ic, 17.).text_color(if on { primary() } else { faint() }))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when(dot, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(installed())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_choosing(false, cx);
                    this.items_ui.world = target;
                    this.items_input.update(cx, |input, cx| input.set_text("", cx));
                    cx.notify();
                }))
        };
        let rail = div()
            .id("itemRail")
            .w(px(crate::panels::rail_w()))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .relative()
            .pt(px(14.))
            .px(px(10.))
            .pb(px(60.))
            .border_r_1()
            .border_color(border())
            .bg(alpha(bg_base(), 0.55));
        let Some(d) = self.items.as_ref() else {
            let pill = active.is_none().then(|| self.motion.pill.at("hub", top));
            if pill.is_none() {
                self.motion.pill.gone();
            }
            return rail.children(pill.map(items_pill)).child(item("rail-hub".into(), None, "checkroom".into(), L!("Конструктор героев"), false, cx));
        };
        let any_worn = d.heroes.iter().any(|h| d.worn(h) > 0);
        let world: Vec<(usize, String, String, bool, String)> = d
            .world
            .iter()
            .map(|&i| &d.slots[i])
            .zip(&d.world)
            .map(|(s, &i)| (i, s.icon.clone(), s.label.to_string(), s.picked.is_some(), s.slot.clone()))
            .collect();
        let hub = !d.heroes.is_empty();
        // where the active row sits: the rail's top, the hub row, the heading, then the world rows
        let at = match active {
            None => hub.then_some(("hub".to_string(), top)),
            Some(w) => world.iter().position(|r| r.0 == w).map(|n| (format!("w{w}"), top + if hub { row } else { 0. } + head + n as f32 * row)),
        };
        let pill = match at {
            Some((key, y)) => Some(self.motion.pill.at(&key, y)),
            None => {
                self.motion.pill.gone();
                None
            }
        };
        let mut rail = rail.children(pill.map(items_pill));
        if !d.heroes.is_empty() {
            rail = rail.child(item("rail-hub".into(), None, "checkroom".into(), L!("Конструктор героев"), any_worn, cx));
        }
        if !world.is_empty() {
            rail = rail.child(
                div()
                    .h(px(35.))
                    .flex_none()
                    .pt(px(14.))
                    .pb(px(5.))
                    .px(px(10.))
                    .text_size(px(10.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(faint())
                    .child(L!("Виды из игры").to_uppercase()),
            );
            for (i, ic, label, dot, slot) in world {
                // while the category shuffles, its sign stands where the dot would
                let roll = self.rail_reshuffle(&slot, cx);
                let line = item(SharedString::from(format!("rail-w{i}")), Some(i), ic, label, dot && roll.is_none(), cx);
                rail = rail.child(line.when(roll.is_some(), |d| d.relative().pr(px(38.))).children(roll));
            }
        }
        rail
    }

    pub(super) fn search_field(&self, input: gpui::Entity<crate::text_input::TextInput>, w: f32) -> impl IntoElement {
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
        // while the hero to play is picked every one is shown, one with nothing on too
        let choosing = self.match_ui.choosing;
        let worn_only = self.items_ui.worn_only && !choosing;
        let tiles: Vec<HeroTile> = data
            .heroes
            .iter()
            .filter(|h| !worn_only || data.worn(h) > 0)
            .map(|h| HeroTile {
                hero: h.label.to_string(),
                id: Some(h.id.clone()),
                attr: ATTRIBUTES.iter().map(|a| a.0).find(|a| *a == h.attr).unwrap_or("other"),
                count: h.slots.len(),
                installed: data.worn(h) > 0,
                held: self.hero_held(&h.id),
                art: None,
                found: self.items_ui.typing.found(&h.id, &h.label),
            })
            .collect();
        let typed = tiles.iter().any(|t| t.found.is_some());
        let narrowed = typed || worn_only;
        let count = if narrowed {
            let n = tiles.iter().filter(|t| t.found != Some(false)).count() as i64;
            format!("{n} {}", crate::i18n::plural(n, "герой", "героя", "героев"))
        } else {
            L!("Начни печатать имя героя").to_string()
        };
        let empty = tiles.is_empty();
        let dressing = self.items_ui.dressing;
        let dressed = self.items_ui.dressed;
        let grid = if empty {
            let clear = |this: &mut Self, cx: &mut Context<Self>| {
                this.items_ui.worn_only = false;
                this.items_input.update(cx, |i, cx| i.set_text("", cx));
            };
            nothing_found("hubReset", worn_only, clear, cx).into_any_element()
        } else {
            self.hero_columns_with(tiles, window, cx, |this, t, cx| {
                if let Some(id) = t.id.clone() {
                    if this.match_ui.choosing { this.plan_hero(&id, cx) } else { this.open_hero(id, cx) }
                }
            })
        };
        let grid = if choosing { choose_frame(grid, cx) } else { grid };
        let page = div()
            .id("itemHub")
            .size_full()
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
                                .when(!choosing, |d| {
                                    d.child(fchip("cosInstalledChip", Some("check_circle"), L!("Надетые"), worn_only).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.items_ui.worn_only = !this.items_ui.worn_only;
                                            cx.notify();
                                        }),
                                    ))
                                })
                                .child(div().text_size(px(12.)).text_color(faint()).child(count))
                                .child(div().flex_1())
                                .when(!choosing, |d| d.child(
                                    btn(
                                        "dressAllBtn",
                                        Btn::Plain,
                                        Size::Md,
                                        Some(if dressing { "hourglass_top" } else { "auto_awesome" }),
                                        if dressing { L!("Одеваю…") } else { L!("Одеть всех") },
                                    )
                                    .when(!dressing, |d| d.on_click(cx.listener(|this, _, window, cx| this.ask_dress_all(window, cx)))),
                                ))
                                .when(dressed && !dressing && !choosing, |d| {
                                    d.child(
                                        btn("undressAllBtn", Btn::Plain, Size::Md, Some("undo"), L!("Снять одетое"))
                                            .on_click(cx.listener(|this, _, window, cx| this.ask_undress_all(window, cx))),
                                    )
                                }),
                        ),
                    )
                    .child(grid),
            );
        div().relative().flex_1().min_w_0().h_full().child(page).children(self.items_ui.typing.letters()).into_any_element()
    }

    /// A world slot from the rail: its looks in a grid, one put on with a press.
    fn world_screen(&mut self, slot_ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return centered(String::new()) };
        let title = slot.label.to_string();
        let name = slot.slot.clone();
        let worn = slot.picked.as_deref().and_then(|id| slot.options.iter().find(|o| o.id == id));
        let table = !mm_core::schema::item_goes_as_files(&name, worn.map_or("", |o| &o.name));
        let every: Vec<String> = slot.options.iter().map(|o| o.id.clone()).collect();
        let avail = f32::from(window.viewport_size().width) - crate::panels::rail_w() - 6. - 52. - 9.;
        let mut options = self.slot_options(slot_ix, &self.items_query);
        let group = group_of(&name);
        let shuffles = can_shuffle(&name);
        let listed = shuffles && !self.shuffle.groups.ids(&group).is_empty();
        let narrowed = shuffles && self.shuffle.filtered(self.items_ui.shuffled_in.as_deref(), &name);
        if narrowed {
            options.retain(|o| self.shuffle.groups.has(&group, &o.id));
        } else {
            self.items_ui.shuffled_in = None;
        }
        let rows = if narrowed && options.is_empty() {
            let clear = |this: &mut Self, cx: &mut Context<Self>| {
                this.items_ui.shuffled_in = None;
                this.items_input.update(cx, |i, cx| i.set_text("", cx));
            };
            nothing_found("worldReset", narrowed, clear, cx).into_any_element()
        } else {
            self.card_rows(slot_ix, SlotTab::Items, options, avail, ITEM_MIN, cx)
        };
        // put on, and not in the game: said here, where the green mark said otherwise
        let unseen = (table && !self.settings.schema_patch && !self.master_off && self.wears_something(slot_ix)).then(|| {
            let go = btn("worldTableBtn", Btn::Primary, Size::Sm, Some("auto_awesome"), L!("Включить"))
                .on_click(cx.listener(|this, _, _, cx| this.allow_item_table(cx, |this, ok, cx| if ok { this.load_library(cx) })));
            let body = vec![
                Self::bold(L!("Этого вида в игре пока не видно")),
                Self::plain(L!(": он выбран, но таблица предметов выключена, а Dota берёт его только из неё.")),
            ];
            div().mb_4().child(self.banner_box(Kind::Info, "auto_awesome", body, Some(go.into_any_element())))
        });
        let filter = listed.then(|| {
            fchip("cosShuffledChip", Some("shuffle"), L!("В смене"), narrowed).flex_none().whitespace_nowrap().on_click(cx.listener(move |this, _, _, cx| {
                this.items_ui.shuffled_in = (!narrowed).then(|| name.clone());
                cx.notify();
            }))
        });
        let styles = self.style_row(slot_ix, cx);
        let hint = if self.shuffle.by_button {
            L!("После каждого «Перемешать» здесь будет другой образ из списка")
        } else {
            L!("После каждого закрытия Dota здесь будет другой образ из списка")
        };
        let bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.search_field(self.items_input.clone(), 240.))
            .children(filter)
            .when(shuffles, |d| {
                // "Shuffle all" means the whole category, whatever the search leaves
                // the two go to the next line together in a narrow window
                d.child(
                    div()
                        .ml_auto()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .children(self.shuffle_all_button(&group, every, table, cx))
                        .child(self.shuffle_switch(&group, hint, table, cx)),
                )
            });
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .pt(px(22.))
            .px(px(26.))
            .child(div().mb_4().child(view_title(title)))
            .children(unseen)
            .child(toolbar().child(bar).children(styles))
            .child(rows)
            .into_any_element()
    }

    /// The styles of the item on a world slot, the worn one lit; a press puts on another.
    fn style_row(&self, slot_ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let slot = self.items.as_ref()?.slots.get(slot_ix)?;
        let worn = option_of(slot, slot.picked.as_deref().filter(|p| !p.is_empty())?)?;
        if worn.styles.len() < 2 {
            return None;
        }
        let now = Choice::live(slot).style;
        let chips = worn.styles.iter().enumerate().map(|(n, name)| {
            let id = worn.id.clone();
            let name = if name.is_empty() { format!("{} {}", L!("Стиль"), n + 1) } else { name.clone() };
            fchip(SharedString::from(format!("worldStyle-{n}")), None, name, n == now).flex_none().whitespace_nowrap().on_click(cx.listener(
                move |this, _, _, cx| {
                    if n != now {
                        this.wear_in(slot_ix, id.clone(), n, cx);
                    }
                },
            ))
        });
        let label = div().flex().flex_none().items_center().gap_1().text_size(px(TEXT_SM)).text_color(faint());
        let row = div().flex().flex_wrap().items_center().gap_2().mt(px(11.)).pt(px(11.)).border_t_1().border_color(border());
        Some(row.child(label.child(icon("palette", 15.)).child(L!("Стиль"))).children(chips).into_any_element())
    }

    /// Something of the player's is on the slot, the game's own look aside.
    fn wears_something(&self, slot_ix: usize) -> bool {
        self.items.as_ref().and_then(|d| d.slots.get(slot_ix)).is_some_and(|s| s.picked.as_deref().is_some_and(|p| !p.is_empty()))
    }

    /// The slot's cards: the game's own first, the empty slot, then its items, by the search.
    pub(super) fn slot_options(&self, slot_ix: usize, q: &str) -> Vec<ItemOption> {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return vec![] };
        let stock = ItemOption { name: L!("Стандартный").into(), ..Default::default() };
        std::iter::once(stock)
            .chain(slot.empty_id().and_then(|id| option_of(slot, id)))
            // while the event hides things, a slot's items are not quite the catalog's (event/hide.ts)
            .chain(self.event_slot_items(slot_ix))
            .filter(|o| matches(q, &o.name))
            .collect()
    }

    /// The search of the hero's window, or of a view of the game, found nothing.
    pub(super) fn nothing_in_window(&self, cx: &Context<Self>) -> AnyElement {
        let clear = |this: &mut Self, cx: &mut Context<Self>| {
            this.ward_input.update(cx, |i, cx| i.set_text("", cx));
            this.items_input.update(cx, |i, cx| i.set_text("", cx));
        };
        nothing_found("wardReset", false, clear, cx).into_any_element()
    }

    /// `.item-pick-grid`: cards in rows, as many across as `min` lets in `width`, drawn near the
    /// screen only. A press chooses (or, outside the hero's window, puts on at once): the item, or
    /// on the other tabs the item it is drawn instead of, or the one whose effect it wears.
    pub(super) fn card_rows(
        &mut self,
        slot_ix: usize,
        tab: SlotTab,
        options: Vec<ItemOption>,
        width: f32,
        min: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if options.is_empty() {
            return self.nothing_in_window(cx);
        }
        let cols = (((width + GRID_GAP) / (min + GRID_GAP)).floor() as usize).max(1);
        let card_w = (width - GRID_GAP * (cols as f32 - 1.)) / cols as f32;
        let media_h = (card_w * 10. / 16.).floor();
        let row_h = media_h + CARD_BODY + 2. + GRID_GAP;
        let in_window = self.items_hero.is_some();
        let count = options.len();
        uniform_list(
            SharedString::from(format!("slot-cards-{slot_ix}-{}", tab as u8)),
            count.div_ceil(cols),
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|row| {
                        let start = row * cols;
                        let end = (start + cols).min(options.len());
                        let mut cards: Vec<AnyElement> = options[start..end]
                            .iter()
                            .enumerate()
                            .map(|(nth, o)| {
                                let Some(slot) = this.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else {
                                    return div().into_any_element();
                                };
                                let choice = this.items_ui.drafts.of(slot);
                                let on = tab == SlotTab::Items && crate::item_choice::Choice::live(slot).item == o.id;
                                let on = Worn::of(on, !o.id.is_empty() && this.match_now.held(&slot.slot));
                                // the game does not read it with the item table off
                                let unseen = !in_window && !o.id.is_empty() && !this.settings.schema_patch;
                                let on = if on == Worn::On && unseen && !mm_core::schema::item_goes_as_files(&slot.slot, &o.name) { Worn::Picked } else { on };
                                let chosen = in_window
                                    && o.id
                                        == *match tab {
                                            SlotTab::Replacement => &choice.target,
                                            SlotTab::Donors => &choice.donor,
                                            _ => &choice.item,
                                        };
                                let busy = tab == SlotTab::Items && this.busy_item.as_deref() == Some(o.id.as_str());
                                let empty = slot.empty_id() == Some(o.id.as_str());
                                let fallback = if empty { "check_box_outline_blank".to_string() } else { slot.icon.clone() };
                                let key = SharedString::from(format!("card-{slot_ix}-{}", o.id));
                                let flag = (!in_window && !o.id.is_empty() && can_shuffle(&slot.slot))
                                    .then(|| this.card_shuffle(&slot.slot, &o.id, key.clone(), cx));
                                let pic = if o.id.is_empty() || empty { None } else { this.item_icon(&o.name, cx) };
                                let id = o.id.clone();
                                item_card(key.clone(), media_h, pic, &fallback, o, on, chosen, busy)
                                    .group(key)
                                    .children(flag)
                                    .enters(CardIn { most: 24, ..this.cards_in() }, start + nth)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // a hidden item looks like any other card; only a keeper's press finds it
                                        if id.starts_with("stash:") {
                                            this.event_seize(&id, cx);
                                            return;
                                        }
                                        if this.items_hero.is_some() {
                                            // held still while it is written: a click then would be
                                            // a choice the write never saw
                                            let slot = this.items.as_ref().and_then(|d| d.slots.get(slot_ix));
                                            if let Some(slot) = slot.filter(|_| this.busy_item.is_none()) {
                                                this.items_ui.drafts.change(slot, |c| match tab {
                                                    SlotTab::Replacement => c.target = id.clone(),
                                                    SlotTab::Donors => c.donor = if c.donor == id { String::new() } else { id.clone() },
                                                    _ => c.choose(slot, &id),
                                                });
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
        .track_scroll(&self.items_ui.grid_scroll)
        .flex_1()
        .lit_room()
        .into_any_element()
    }

    fn hero_sets(&self, hero: &str, q: &str) -> Vec<ItemSet> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        d.sets_of(hero).filter(|s| matches(q, &s.name)).cloned().collect()
    }

    /// HeroModal.tsx `.wardrobe`: one size whatever the tab, only the grid scrolls.
    fn hero_window(&mut self, hero_id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = self.items.as_ref().expect("items read");
        let Some(hero) = data.hero(hero_id) else {
            self.items_hero = None;
            return div().into_any_element();
        };
        let label = hero.label.clone();
        let attr = hero.attr.clone();
        let slot_ixs = hero.slots.clone();
        let changed = data.worn(hero);
        let sets = data.sets_of(hero_id).count();
        let pending = self.waiting(hero_id).len();
        let over = self.mods_over(hero_id);
        let held = self.hero_held(hero_id);
        let busy = self.busy_item.is_some();
        // a slot the hero lost (a persona taken off) leaves its tab for the first one
        if matches!(self.items_view, ItemView::Slot(i) if !slot_ixs.contains(&i)) || (self.items_view == ItemView::Sets && sets == 0) {
            self.items_view = if sets > 0 { ItemView::Sets } else { slot_ixs.first().map_or(ItemView::Looks, |&i| ItemView::Slot(i)) };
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
        } else if self.settings.pedestals.contains_key(hero_id) || !self.builder_records(hero_id).is_empty() {
            // only a recolour, a gem or a pedestal: none of them is a slot
            L!("Изменён")
        } else {
            L!("Всё стандартное")
        };
        // a set of the catalog is not the builder's: only said to be there
        let over: Vec<_> = over.into_iter().map(|(_, name)| name.to_string()).collect();
        let over = (!over.is_empty()).then(|| L!("Надет набор из каталога: {0}", over.join(", ")));
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .min_h(px(40.))
            .child(div().size(px(8.)).flex_none().rounded_full().bg(colour).shadow(vec![shadow_of(alpha(colour, 0.6), 0., 0., 8.)]))
            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(label.clone()))
            .child(div().text_size(px(TEXT_SM)).text_color(faint()).child(state))
            .children(over.map(|t| {
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .child(icon("layers", 16.))
                    .child(div().min_w_0().truncate().child(t))
            }))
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
                        // the panes with items have this button at their bottom
                        .when(matches!(self.items_view, ItemView::Looks | ItemView::Pedestal), |d| {
                            let hero = hero_id.to_string();
                            d.child(
                                btn("wardWearAll", Btn::Primary, Size::Sm, Some("checkroom"), L!("Надеть всё ({0})", pending))
                                    .when(busy, |d| d.opacity(0.45))
                                    .when(!busy, |d| d.on_click(cx.listener(move |this, _, _, cx| this.wear_all(&hero, cx)))),
                            )
                        })
                        .child(
                            btn("wardDiscard", Btn::Ghost, Size::Sm, None, L!("Сбросить"))
                                .when(busy, |d| d.opacity(0.45))
                                .when(!busy, |d| {
                                    d.on_click(cx.listener(|this, _, _, cx| {
                                        this.items_ui.drafts.clear();
                                        this.items_ui.staged_set = None;
                                        cx.notify();
                                    }))
                                }),
                        ),
                )
            })
            .when(held, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(TEXT_SM))
                        .text_color(held_colour())
                        .child(icon("pause_circle", 16.))
                        .child(L!("Приостановлено матч-режимом")),
                )
            })
            .child(div().flex_1())
            .child(close_button("modalCloseBtn").on_click(cx.listener(|this, _, _, cx| this.close_hero(cx))));

        let stage = (!narrow).then(|| self.ward_stage(hero_id, &attr, self.builder_changed(hero_id), stage_w, window, cx));
        let builds = self.builds_banner(hero_id, &label, cx);
        let rail = self.ward_rail(hero_id, &slot_ixs, sets, cx);
        let pane = match self.items_view {
            ItemView::Slot(i) => self.ward_slot(hero_id, i, pane_w, cx),
            ItemView::Sets => self.ward_sets(hero_id, pane_w, cx),
            ItemView::Pedestal => self.ward_pedestal(hero_id, pane_w, cx),
            ItemView::Looks => self.ward_looks(hero_id, pane_w, cx),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(WARD_GAP))
            .children(stage)
            .child(rail)
            .child(div().w(px(pane_w)).flex_none().min_h_0().flex().flex_col().child(pane));

        crate::toast_tray::covering()
            .id("ward-overlay")
            .absolute()
            .size_full()
            .occlude()
            .bg(gpui::rgba(0x030306b2))
            .on_click(cx.listener(|this, _, _, cx| this.close_hero(cx)))
            .child(
                div()
                    .id("wardrobe")
                    .absolute()
                    .left(px((vw - w) / 2.))
                    .top(px((vh - h) / 2.))
                    .w(px(w))
                    .h(px(h))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pt_4()
                    .px_5()
                    .rounded(px(RADIUS_LG))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(win_edge())
                    .shadow(win_light())
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(head)
                    .children(builds)
                    .child(body),
            )
            .into_any_element()
    }

    /// What the hero wears across its slots (item-hero.ts paintPreview -> worn): each dressed slot's
    /// picked item id, or its stock item id, deduplicated.
    pub(super) fn hero_worn_items(&self, hero_id: &str) -> Vec<String> {
        let Some(data) = self.items.as_ref() else { return vec![] };
        let Some(hero) = data.hero(hero_id) else { return vec![] };
        let mut out = Vec::new();
        for &i in &hero.slots {
            let s = &data.slots[i];
            if s.target_id.is_none() || s.ability_fx {
                continue;
            }
            let id = s.picked.as_deref().filter(|v| !v.is_empty()).or(s.target_id.as_deref());
            if let Some(id) = id {
                let id = id.to_string();
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// `.ward-stage`: the portrait over its attribute's colour, and the hero's buttons.
    fn ward_stage(&mut self, hero_id: &str, attr: &str, changed: bool, w: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        // the live 3D view, with the portrait until it is ready (hero3d.rs)
        let stage_view = self.gate3d(Place::Hero, hero_id, portrait, window, cx, |this, portrait, window, cx| {
            this.hero3d_stage(hero_id, portrait, window, cx)
        });
        let busy = self.busy_item.is_some();
        let hero = hero_id.to_string();
        let paint_hero = hero_id.to_string();
        let paint_label = self
            .items
            .as_ref()
            .and_then(|d| d.hero(hero_id))
            .map_or_else(|| hero_id.to_string(), |h| h.label.to_string());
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
                    .child(stage_view),
            )
            .child(
                btn("heroPaintBtn", Btn::Plain, Size::Sm, Some("format_paint"), L!("Перекрасить"))
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let worn = this.hero_worn_items(&paint_hero);
                        this.open_paint(paint_hero.clone(), paint_label.clone(), worn, cx);
                    })),
            )
            .child(self.random_button(hero_id, cx))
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
        let busy = self.busy_item.is_some();
        let mut rows: Vec<AnyElement> = vec![];
        if sets > 0 {
            let staged = self.staged_set().map(|s| s.name.clone());
            let worn = self.items.as_ref().and_then(|d| d.sets_of(hero_id).find(|s| d.set_is_on(s)).map(|s| s.name.clone()));
            let mark = match (&staged, &worn) {
                (Some(_), _) => Mark::Staged,
                (None, Some(_)) => Mark::On,
                (None, None) => Mark::Stock,
            };
            let sub = staged.or(worn).unwrap_or_else(|| format!("{sets} {}", crate::i18n::plural(sets as i64, "набор", "набора", "наборов")).into());
            let active = self.items_view == ItemView::Sets;
            rows.push(
                rail_tab("ward-sets".into(), active, mark, rail_thumb_icon("inventory_2"), L!("Наборы"), Some(sets), sub)
                    .on_click(cx.listener(|this, _, _, cx| this.tab(ItemView::Sets, cx)))
                    .into_any_element(),
            );
            rows.push(rail_sep());
        }
        for &i in slot_ixs {
            let (label, on, in_dota, staged, fallback, count, held) = {
                let s = &self.items.as_ref().expect("items read").slots[i];
                let name_of = |id: &str| option_of(s, id).map(|o| o.name);
                let on = s.picked_name();
                // the player's own item, seen while nothing is picked over it
                let in_dota = s.in_dota.as_deref().filter(|_| on.is_none()).and_then(name_of);
                // chosen here, not on yet: the button at the bottom puts it on with the others
                let staged = self.items_ui.drafts.on(s).map(|id| name_of(id).unwrap_or_else(|| L!("Стандартный").into()));
                (s.label.clone(), on, in_dota, staged, s.icon.clone(), s.options.len(), self.match_now.held(&s.slot))
            };
            let thumb = match on.as_ref().or(in_dota.as_ref()).and_then(|n| self.item_icon(n, cx)) {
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
            let sub: SharedString = match (staged.as_ref().or(on.as_ref()), &in_dota) {
                (Some(n), _) => n.clone(),
                (None, Some(n)) => L!("В Доте: {0}", n).into(),
                (None, None) => format!("{} · {count}", L!("Стандартный")).into(),
            };
            let active = self.items_view == ItemView::Slot(i);
            let mark = match &on {
                _ if staged.is_some() => Mark::Staged,
                Some(_) if held => Mark::Held,
                Some(_) => Mark::On,
                None => Mark::Stock,
            };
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
                            rail_off(format!("ward-off-{i}").into(), "close")
                                .group_hover(group, |s| s.opacity(1.))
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
        let pedestal = self.pedestal_name(hero_id);
        let mark = if pedestal.is_some() { Mark::On } else { Mark::Stock };
        let sub = pedestal.unwrap_or_else(|| L!("Как в игре").into());
        let active = self.items_view == ItemView::Pedestal;
        rows.push(
            rail_tab("ward-pedestal".into(), active, mark, rail_thumb_icon("podium"), L!("Пьедестал"), None, sub)
                .on_click(cx.listener(|this, _, _, cx| this.tab(ItemView::Pedestal, cx)))
                .into_any_element(),
        );
        rows.push(rail_sep());
        let looks = self.looks_of(hero_id).len();
        let sub = match looks {
            0 => L!("Сохрани надетое"),
            n => format!("{n} {}", crate::i18n::plural(n as i64, "образ", "образа", "образов")),
        };
        rows.push(
            rail_tab("ward-looks".into(), self.items_view == ItemView::Looks, Mark::Stock, rail_thumb_icon("bookmarks"), L!("Мои образы"), Some(looks).filter(|n| *n > 0), sub.into())
                .on_click(cx.listener(|this, _, _, cx| this.tab(ItemView::Looks, cx)))
                .into_any_element(),
        );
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

    /// SetsPane.tsx: the hero's sets, one chosen and put on whole with the bar's button.
    fn ward_sets(&mut self, hero: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let q = self.ward_query.clone();
        let all = self.hero_sets(hero, "");
        let total = all.len();
        let toolbar = self.set_toolbar(&all, cx);
        let sets = self.set_filters.apply(self.hero_sets(hero, &q));
        // still chosen when the search or a filter leaves its card out
        let chosen = self.staged_set().cloned();
        let grid = if sets.is_empty() {
            let clear = |this: &mut Self, cx: &mut Context<Self>| {
                this.ward_input.update(cx, |i, cx| i.set_text("", cx));
                this.set_filters_reset(cx);
            };
            div().flex_1().child(nothing_found("setClear", true, clear, cx)).into_any_element()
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
                                .enumerate()
                                .map(|(nth, s)| {
                                    let pic = this.item_icon(&s.name, cx);
                                    let chosen = this.items_ui.staged_set.as_deref() == Some(s.id.as_str());
                                    let busy = this.busy_item.as_deref() == Some(s.id.as_str());
                                    let o = ItemOption {
                                        id: s.id.clone(),
                                        name: s.name.clone(),
                                        rarity: s.rarity.clone(),
                                        ..Default::default()
                                    };
                                    let on = this.items.as_ref().is_some_and(|d| d.set_is_on(s));
                                    let on = Worn::of(on, s.wears.iter().any(|(slot, _)| this.match_now.held(slot)));
                                    let mut meta = format!("{} / {}", s.fit, s.pieces);
                                    if !s.year().is_empty() {
                                        meta = format!("{} · {meta}", s.year());
                                    }
                                    let id = s.id.clone();
                                    item_card(SharedString::from(format!("set-{}", s.id)), media_h, pic, "inventory_2", &o, on, chosen, busy)
                                        .enters(CardIn { most: 24, ..this.cards_in() }, start + nth)
                                        .child(div().absolute().top(px(8.)).right(px(8.)).child(crate::pages::card::mtag(meta)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.choose_set(&id, cx);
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
            .lit_room()
            .into_any_element()
        };
        let busy = self.busy_item.is_some();
        let picks = self.waiting(hero);
        let of_set = |p: &serde_json::Value, s: &ItemSet| s.wears.iter().any(|(slot, item)| p["slot"] == slot.as_str() && p["itemId"] == item.as_str());
        let whole = chosen.as_ref().is_some_and(|s| picks.iter().all(|p| of_set(p, s)));
        let ready = !picks.is_empty() && !busy;
        let (ic, action) = if busy {
            ("hourglass_top", L!("Надеваю скин…"))
        } else if picks.is_empty() && chosen.is_some() {
            ("check", L!("Надето"))
        } else if whole || picks.is_empty() {
            ("checkroom", L!("Надеть набор"))
        } else {
            ("checkroom", L!("Надеть всё ({0})", picks.len()))
        };
        let (styles, style) = match (chosen.as_ref(), self.items.as_ref()) {
            (Some(s), Some(d)) => self.items_ui.drafts.set_styles(d, s),
            _ => (vec![], 0),
        };
        let looks = (styles.len() > 1).then(|| {
            let chips = styles.into_iter().enumerate().map(|(i, name)| {
                fchip(("set-style", i), None, name, i == style).on_click(cx.listener(move |this, _, _, cx| {
                    if let (Some(set), Some(d)) = (this.staged_set().cloned(), this.items.as_ref().filter(|_| this.busy_item.is_none())) {
                        this.items_ui.drafts.style_set(d, &set, i);
                        cx.notify();
                    }
                }))
            });
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_SM))
                .child(div().text_color(muted()).child(L!("Стиль")))
                .children(chips)
        });
        let summary = match &chosen {
            Some(s) => s.name.to_string(),
            None if picks.is_empty() => L!("Выбери набор"),
            None => L!("Не надето: {0}", picks.len()),
        };
        let hint = (chosen.is_some() && !picks.is_empty()).then(|| L!("Любую часть можно заменить в её слоте, наденется всё вместе."));
        let hero = hero.to_string();
        let foot = ward_foot_noted(summary, hint).child(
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
                    .child(pane_title(L!("Наборы")))
                    .child(count_pill(total.to_string()))
                    .child(div().flex_1())
                    .child(self.search_field(self.ward_input.clone(), 220.)),
            )
            .child(toolbar)
            .child(grid)
            .children(looks)
            .child(foot)
            .into_any_element()
    }
}

/// What a card says of itself: not on, on, on and kept out of the game by match mode, or picked
/// where nothing is worn (the pedestal).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Worn {
    Off,
    On,
    Held,
    Picked,
}

/// builder.css `.ward-on.held`: the green of what is on, gone grey
pub(super) fn held_colour() -> gpui::Rgba {
    mix(installed(), 0.45, faint())
}

impl Worn {
    /// Put on, and maybe paused.
    pub(super) fn of(on: bool, held: bool) -> Worn {
        match (on, held) {
            (false, _) => Worn::Off,
            (true, true) => Worn::Held,
            _ => Worn::On,
        }
    }

    /// `.ward-on`
    pub(super) fn mark(self) -> gpui::Div {
        let words = match self {
            Worn::Held => L!("На паузе"),
            Worn::Picked => L!("Выбрано"),
            _ => L!("Надето"),
        };
        div()
            .flex()
            .items_center()
            .gap_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if self == Worn::Held { held_colour() } else { installed() })
            .when(self == Worn::Held, |d| d.child(icon("pause_circle", 16.)))
            .child(words)
    }
}

/// `.card.item-pick-card`: the look's picture 16:10, its name, and what it is or that it is on.
#[allow(clippy::too_many_arguments)]
pub(super) fn item_card(
    id: SharedString,
    media_h: f32,
    pic: Option<std::sync::Arc<gpui::Image>>,
    fallback: &str,
    o: &ItemOption,
    worn: Worn,
    chosen: bool,
    busy: bool,
) -> gpui::Stateful<gpui::Div> {
    let on = worn != Worn::Off;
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
    let year = o.year.clone();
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
        // GPUI draws a shadow under the whole box, and the card is see-through: the soft one only
        .when(chosen, |d| d.shadow(vec![shadow_of(alpha(primary(), 0.2), 0., 0., 18.)]))
        .when(on && !chosen, |d| d.shadow(vec![shadow_of(alpha(installed(), 0.3), 0., 0., 20.)]))
        .hover(move |s| {
            s.bg(surface_hover()).border_color(if chosen { primary() } else { alpha(primary(), 0.5) }).shadow(vec![
                shadow_of(shadow_ink(0.55), 0., 14., 40.),
                shadow_of(hover_glow, 0., 0., 18.),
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
                .child(div().text_size(px(TEXT_SM)).line_height(px(17.)).font_weight(FontWeight::BOLD).line_clamp(2).text_ellipsis().child(o.name.clone()))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(TEXT_XS))
                        .when(on, |d| d.child(worn.mark()))
                        .when(!on, |d| {
                            d.text_color(faint())
                                .when_some(rarity, |d, (name, c)| d.child(div().text_color(c).font_weight(FontWeight::SEMIBOLD).child(name)))
                                .when(!year.is_empty(), |d| d.child(year))
                        }),
                ),
        )
}

/// `.noimg`: the slot's glyph on a soft glow, where the game has no picture.
/// BuilderHub.tsx `.hub-choose-frame`: the whole grid in one lit frame, with what to do at its top.
fn choose_frame(grid: AnyElement, cx: &mut Context<Shell>) -> AnyElement {
    div()
        .rounded(px(RADIUS_LG))
        .border_2()
        .border_color(primary())
        .bg(alpha(primary(), 0.07))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(alpha(primary(), 0.45))
                .rounded_t(px(RADIUS_LG - 2.))
                .bg(mix(primary(), 0.2, surface_solid()))
                .child(icon("ads_click", 20.).text_color(primary()))
                .child(div().flex_1().font_weight(FontWeight::BOLD).child(L!("Выбери героя, за которого будешь играть")))
                .child(
                    btn("hubChoosingCancel", Btn::Ghost, Size::Sm, None, L!("Отмена"))
                        .on_click(cx.listener(|this, _, _, cx| this.set_choosing(false, cx))),
                ),
        )
        .child(div().p_4().child(grid))
        .into_any_element()
}

pub fn noimg(glyph: &str) -> AnyElement {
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
    /// on, and kept out of the game by match mode
    Held,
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
        .when(!active, |d| d.lit(state_hover(), None))
        .when(active, |d| d.child(div().absolute().left_0().top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(primary())))
        .child(div().relative().child(thumb).when(mark != Mark::Stock, |d| {
            let line = match mark {
                Mark::Staged => primary(),
                Mark::Held => mix(installed(), 0.28, alpha(faint(), 0.3)),
                _ => installed(),
            };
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
                            Mark::On | Mark::Held => muted(),
                            Mark::Stock => faint(),
                        })
                        .when(mark == Mark::Staged, |d| d.child(icon("arrow_forward", 14.)))
                        .when(mark == Mark::Held, |d| d.child(icon("pause_circle", 16.).text_color(held_colour())))
                        .child(div().min_w_0().truncate().child(sub)),
                ),
        )
}

/// `.ward-tab-count`
pub(super) fn count_pill(n: String) -> gpui::Div {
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
pub(super) fn pane_title(t: String) -> gpui::Div {
    div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(t)
}

/// `.ward-off`: the small round button at a rail row's end.
fn rail_off(id: SharedString, glyph: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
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
        .hover(|s| s.text_color(danger())).lit(gpui::rgba(0), Some(mix(danger(), 0.5, border())))
        .child(icon(glyph, 16.))
}

/// `.item-picker-foot`: what the press puts on, then the press.
pub(super) fn ward_foot(summary: String) -> gpui::Div {
    ward_foot_noted(summary, None)
}

/// The same with a quiet line under what is chosen.
fn ward_foot_noted(summary: String, note: Option<String>) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .py_3()
        .border_t_1()
        .border_color(border())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().font_weight(FontWeight::BOLD).child(summary))
                .children(note.map(|n| div().truncate().text_size(px(TEXT_XS)).text_color(faint()).child(n))),
        )
}

pub(super) fn close_button(id: &'static str) -> gpui::Stateful<gpui::Div> {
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
        .hover(|s| s.text_color(white())).lit(gpui::rgba(0xe81123d9), None)
        .child(icon("close", 20.))
}

pub(super) fn centered(text: String) -> AnyElement {
    div().flex_1().flex().items_center().justify_center().text_color(faint()).child(text).into_any_element()
}

/// The rail's one highlight (catalog.rs rail), `y` px down it.
fn items_pill(y: f32) -> gpui::Div {
    div()
        .absolute()
        .top(px(y))
        .left(px(10.))
        .right(px(10.))
        .h(px(31.))
        .rounded_full()
        .bg(primary_dim())
        .shadow(vec![shadow_of(alpha(primary(), 0.15), 0., 0., 12.)])
}
