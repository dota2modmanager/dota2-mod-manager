//! What a preset has, opened from its card: a catalog mod in the mod's own window, a hero in the
//! builder's changing room dressed as the preset dresses him, and the rest as a large picture.

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::Value;

use super::items::ItemView;
use super::lib_data::LibOverlay;
use super::preset_inside::{hero_item, InsideEntry, InsideItem};
use super::widgets::{btn, Btn, Size};
use crate::icons::icon;
use crate::theme::*;
use crate::{Page, Shell, L};

/// A preset's hero asked for before the items were read.
pub struct PresetHero {
    hero: String,
    picks: Vec<Value>,
    slot: Option<String>,
}

impl Shell {
    pub(super) fn open_inside(&mut self, item: &InsideItem, cx: &mut Context<Self>) {
        let adult = self.settings.show_adult;
        let card = item.card.as_ref().and_then(|(cat, name, style)| {
            let card = crate::links::find_linked(&self.catalog, cat, name, adult)?.clone();
            let look = style.as_ref().and_then(|s| card.styles.iter().position(|st| &st.label == s));
            Some((card, look))
        });
        let Some((card, look)) = card else {
            self.lib.overlay = Some(LibOverlay::Inside(item.clone()));
            return cx.notify();
        };
        self.open_mod(card, cx);
        if let (Some(look), Some(m)) = (look, self.modal.as_mut()) {
            m.style = look;
        }
    }

    /// One of the small pictures on a preset's card, by its place: the card shows the mods in the
    /// preset's order, and on the player's own the ones not installed after everything.
    pub(super) fn open_strip(&mut self, own: bool, raw: usize, at: usize, cx: &mut Context<Self>) {
        let entries = if own {
            self.presets.get(raw).map(|p| self.own_inside_entries(p))
        } else {
            let list = self.preset_ui.community.list.as_ref().and_then(|l| l["presets"].as_array());
            list.and_then(|a| a.get(raw)).map(|p| self.community_inside_entries(p))
        };
        let mut items: Vec<InsideItem> = entries.unwrap_or_default().into_iter().map(|e| match e {
            InsideEntry::Mod { item, .. } | InsideEntry::Look { item, .. } => item,
        }).collect();
        items.sort_by_key(|i| i.absent);
        let Some(item) = items.get(at) else { return };
        let slot_of = |i: &InsideItem| i.pick.as_ref().and_then(|p| p["slot"].as_str()).map(str::to_string);
        let Some((hero, _)) = slot_of(item).as_deref().and_then(hero_item) else { return self.open_inside(&item.clone(), cx) };
        let his = |i: &&InsideItem| slot_of(i).as_deref().and_then(hero_item).is_some_and(|(h, _)| h == hero);
        let picks = items.iter().filter(his).filter_map(|i| i.pick.clone()).collect();
        self.open_preset_hero(hero.clone(), picks, slot_of(item), cx);
    }

    /// The hero in the builder in what the preset puts on him: tried on, nothing is written until
    /// the window's own button. The window closes back to the presets.
    pub(super) fn open_preset_hero(&mut self, hero: String, picks: Vec<Value>, slot: Option<String>, cx: &mut Context<Self>) {
        self.open_builder(cx);
        let Some(d) = self.items.as_ref() else {
            self.items_ui.preset_wanted = Some(PresetHero { hero, picks, slot });
            if !self.items_loading {
                self.load_items(cx);
            }
            return;
        };
        let Some(slots) = d.hero(&hero).map(|h| h.slots.clone()) else { return };
        let at = slot.and_then(|name| d.slots.iter().position(|s| s.slot == name));
        self.open_hero(hero, cx);
        self.items_ui.back = Some(Page::Presets);
        if let Some(i) = at {
            self.tab(ItemView::Slot(i), cx);
        }
        if let Some(d) = self.items.as_ref() {
            self.items_ui.drafts.try_preset(d, &slots, &picks);
        }
        cx.notify();
    }

    pub(super) fn preset_hero_waited(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = self.items_ui.preset_wanted.take() {
            self.open_preset_hero(w.hero, w.picks, w.slot, cx);
        }
    }

    /// A look of the world (weather, a courier) among the others of its slot.
    fn open_preset_look(&mut self, item: &InsideItem, cx: &mut Context<Self>) {
        let slot = item.pick.as_ref().and_then(|p| p["slot"].as_str());
        let Some(at) = slot.and_then(|name| self.items.as_ref()?.slots.iter().position(|s| s.slot == name)) else { return };
        self.lib_close_overlay(cx);
        self.open_builder(cx);
        self.items_ui.world = Some(at);
        let name = item.name.clone();
        self.items_input.update(cx, |input, cx| input.set_text(&name, cx));
    }

    pub(super) fn inside_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::Inside(item)) = &self.lib.overlay else { return None };
        let item = item.clone();
        let corners = gpui::Corners::all(px(RADIUS_SM));
        let picture = match (&item.preview, &item.item) {
            (Some(rel), _) => self.cover_in(Some(rel), RADIUS_SM, cx),
            (None, Some(name)) => match self.item_icon(name, cx) {
                Some(p) => crate::whole_in(Some(p), corners),
                None => icon(item.glyph, 64.).text_color(faint()).into_any_element(),
            },
            _ => icon(item.glyph, 64.).text_color(faint()).into_any_element(),
        };
        let kind = match (&item.card, item.pick.as_ref().and_then(|p| p["slot"].as_str())) {
            (Some((cat, ..)), _) => crate::words::cat_name(cat, self.catalog.category(cat).map(|c| c.label.as_str())),
            (None, Some(slot)) => crate::words::cosmetic_meta(slot).0,
            _ => String::new(),
        };
        let kind = if item.absent { format!("{kind} · {}", L!("не установлен")) } else { kind };
        let look = item.pick.is_some().then(|| {
            let item = item.clone();
            btn("insideOpen", Btn::Primary, Size::Md, None, L!("Открыть в конструкторе")).on_click(cx.listener(move |this, _, _, cx| this.open_preset_look(&item, cx)))
        });
        Some(
            crate::toast_tray::covering()
                .id("insideOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("insideBox").w(px(640.)).p(px(20.))
                        .bg(surface_solid()).border_1().border_color(win_edge()).rounded(px(RADIUS_LG))
                        .shadow(win_light())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div().w_full().h(px(337.)).rounded(px(RADIUS_SM)).overflow_hidden().bg(bg_deep())
                                .flex().items_center().justify_center().child(picture),
                        )
                        .child(
                            div().mt(px(14.)).flex().items_center().gap_2()
                                .child(
                                    div().flex_1().min_w_0()
                                        .child(div().truncate().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(item.name.clone()))
                                        .child(div().mt_1().text_size(px(TEXT_XS)).text_color(muted()).child(kind)),
                                )
                                .children(look)
                                .child(btn("insideClose", Btn::Plain, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))),
                        ),
                )
                .into_any_element(),
        )
    }
}
