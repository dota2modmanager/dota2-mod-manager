//! One slot of a hero, the right side of its window (renderer/catalog/builder/SlotPane.tsx): tabs
//! over a grid, the slot's items, the one the chosen is drawn instead of, its styles, the effects
//! on top and another item's effect, and the button that puts every slot's choice on. What a press
//! changes is item_choice.rs.

use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, Image, SharedString, div, hsla, prelude::*, px};

use super::items::{GRID_GAP, ITEM_MIN, LitRoom, Worn, count_pill, item_card, pane_title, ward_foot};
use super::widgets::{Btn, Size, btn, fchip, toggle_sw};
use crate::feel::Lit;
use crate::motion::Enters;
use crate::data::matches;
use crate::effect_pictures::effect_picture;
use crate::icons::icon;
use crate::item_choice::{Choice, SHELVES, option_of, shelf};
use crate::items_data::ItemOption;
use crate::theme::*;
use crate::{L, Shell};

/// What a filter of the items asks of one.
type Has = fn(&ItemOption) -> bool;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SlotTab {
    Items,
    Replacement,
    Styles,
    Effects,
    Gems,
    Donors,
}

/// `.fx-grid` minmax(132px, 1fr) and its gap
pub(super) const FX_MIN: f32 = 132.;
pub(super) const FX_GAP: f32 = 8.;

/// Cards laid out `cols` across, the last row filled up with blanks.
pub(super) fn rows_of(cards: Vec<AnyElement>, cols: usize, gap: f32) -> AnyElement {
    let mut cards = cards.into_iter().peekable();
    let mut rows = vec![];
    while cards.peek().is_some() {
        let row: Vec<AnyElement> = cards.by_ref().take(cols).collect();
        let blanks = cols - row.len();
        rows.push(div().flex().gap(px(gap)).children(row).children((0..blanks).map(|_| div().flex_1())));
    }
    div().flex().flex_col().gap(px(gap)).children(rows).into_any_element()
}

/// How many columns at least `min` wide fit, and how wide each is.
pub(super) fn columns(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let cols = (((width + gap) / (min + gap)).floor() as usize).max(1);
    (cols, (width - gap * (cols as f32 - 1.)) / cols as f32)
}

fn shelf_note(text: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .text_size(px(TEXT_XS))
        .text_color(faint())
        .child(div().flex_1().min_w_0().child(text))
}

impl Shell {
    pub(super) fn ward_slot(&mut self, hero: &str, slot_ix: usize, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else {
            return div().into_any_element();
        };
        let choice = self.items_ui.drafts.of(slot);
        // with nothing chosen the player's own item from Dota takes the effects (item_drafts.rs)
        let on_own = choice.item.is_empty() && self.items_ui.drafts.on(slot).is_none() && slot.own_item().is_some();
        let chosen = option_of(slot, if on_own { slot.own_item().unwrap_or("") } else { &choice.item });
        // the stock item takes effects too, a slot worn empty has nothing to put them on
        let has_item = slot.empty_id().map_or(!choice.item.is_empty() || on_own, |empty| choice.item != empty);
        let gem = chosen.as_ref().and_then(|o| crate::item_gems::gem_set_of(&o.name));
        let equipped = slot.picked.as_deref() == Some(choice.item.as_str());
        let styles = chosen.as_ref().map_or(vec![], |o| o.styles.clone());
        let effects = slot.effects.clone().unwrap_or_default();
        let donors: Vec<ItemOption> = slot.options.iter().filter(|o| o.fx && o.id != choice.item).cloned().collect();
        let title = slot.label.to_string();
        let items = slot.options.len();
        let listed = slot.options.clone();
        let can_replace = slot.persona.is_none() && !slot.ability_fx && !choice.item.is_empty();
        let name_of = |id: &str| option_of(slot, id).map(|o| o.name.to_string());
        let target_name = name_of(&choice.target).unwrap_or_else(|| L!("Стандартный предмет"));
        let donor_name = name_of(&choice.donor);
        let alone = match choice.action(slot) {
            // what is on is kept out of the game by match mode: the button says so too
            ("check", _) if has_item && self.match_now.held(&slot.slot) => ("pause_circle", "На паузе"),
            action => action,
        };
        let fresh = self.items_ui.drafts.on(slot).is_some();
        let waiting = self.waiting(hero).len();
        let q = self.ward_query.clone();

        // a tab with nothing to show for the item chosen falls back to the items
        let mut tab = self.items_ui.slot_tab;
        if (tab == SlotTab::Styles && styles.is_empty())
            || (tab == SlotTab::Gems && gem.is_none())
            || (tab == SlotTab::Replacement && !can_replace)
            || (!matches!(tab, SlotTab::Items | SlotTab::Replacement) && !has_item)
        {
            tab = SlotTab::Items;
            self.items_ui.slot_tab = tab;
        }

        let on_top = effects.iter().filter(|(id, _)| choice.effects.contains(id)).count();
        let mut tabs = vec![(SlotTab::Items, L!("Предметы"), (items + 1).to_string(), true)];
        if can_replace {
            tabs.push((SlotTab::Replacement, L!("Заменить предмет"), items.to_string(), true));
        }
        if !styles.is_empty() {
            tabs.push((SlotTab::Styles, L!("Стиль"), styles.len().to_string(), true));
        }
        if !effects.is_empty() {
            let all = effects.len();
            let count = if on_top > 0 { format!("{on_top} / {all}") } else { all.to_string() };
            tabs.push((SlotTab::Effects, L!("Эффекты"), count, has_item));
        }
        if gem.is_some() {
            let count = self.items_ui.gems.palette.as_ref().map_or(String::new(), |p| p.gems.len().to_string());
            tabs.push((SlotTab::Gems, L!("Самоцветы"), count, true));
        }
        if !donors.is_empty() {
            tabs.push((SlotTab::Donors, L!("Чужой эффект"), donors.len().to_string(), has_item));
        }
        let bar = self.slot_tabs(tabs, tab, width, cx);

        let grid_w = width - 8.;
        // the filters of the items: one that would leave all of them, or none, is not offered
        let has: [(&str, &str, String, Has); 2] = [
            ("itemsWithFx", "auto_awesome", L!("С эффектами"), |o| o.fx),
            ("itemsWithSound", "volume_up", L!("Со звуками"), |o| o.sound),
        ];
        let kinds: Vec<_> = has
            .into_iter()
            .enumerate()
            .filter(|(_, (.., has))| tab == SlotTab::Items && (1..items).contains(&listed.iter().filter(|o| has(o)).count()))
            .map(|(ix, (id, ic, label, has))| (ix, (id, ic), label, has, self.items_ui.only[ix]))
            .collect();
        let grid = match tab {
            SlotTab::Items => {
                let mut options = self.slot_options(slot_ix, &q);
                options.retain(|o| kinds.iter().all(|(_, _, _, has, on)| !on || has(o)));
                self.card_rows(slot_ix, tab, options, grid_w, ITEM_MIN, cx)
            }
            SlotTab::Replacement => {
                let all = self.items.as_ref().map_or(vec![], |d| d.slots[slot_ix].options.clone());
                // the item being changed is not a target, and the stock one is the target of ""
                let stock = ItemOption { name: L!("Стандартный предмет").into(), ..Default::default() };
                let options = std::iter::once(stock)
                    .chain(all)
                    .filter(|o| o.id != choice.item && matches(&q, &o.name))
                    .collect();
                self.card_rows(slot_ix, tab, options, grid_w, ITEM_MIN, cx)
            }
            SlotTab::Donors => {
                let own = ItemOption { name: L!("Свой эффект").into(), ..Default::default() };
                let found = donors.into_iter().filter(|o| matches(&q, &o.name));
                let options = std::iter::once(own).chain(found).collect();
                self.card_rows(slot_ix, tab, options, grid_w, ITEM_MIN, cx)
            }
            SlotTab::Styles => self.style_grid(slot_ix, &choice, &styles, grid_w, cx),
            SlotTab::Effects => self.effect_shelves(slot_ix, &choice, &effects, &q, grid_w, cx),
            SlotTab::Gems => self.gems_pane(hero, gem.unwrap_or(""), equipped, grid_w, cx),
        };

        // the foot: what is chosen on this slot, and the press, which puts on every slot's choice and
        // says so once another slot has one waiting
        let mut extras: Vec<String> =
            effects.iter().filter(|(id, _)| choice.effects.contains(id)).map(|(_, n)| n.clone()).collect();
        extras.extend(donor_name.map(|n| L!("эффект: {0}", n)));
        extras.extend(choice.pictures.then(|| L!("портрет и иконки")));
        extras.extend(styles.get(choice.style).filter(|_| choice.style > 0).cloned());
        let name = chosen.as_ref().map_or(L!("Стандартный"), |o| o.name.to_string());
        let summary = if extras.is_empty() { name.clone() } else { format!("{name} · {}", extras.join(", ")) };
        let busy = self.busy_item.is_some();
        let ready = waiting > 0 && !busy;
        let (ic, action) = if busy {
            ("hourglass_top", L!("Надеваю…"))
        } else if waiting > usize::from(fresh) {
            ("checkroom", L!("Надеть всё ({0})", waiting))
        } else {
            (alone.0, crate::i18n::tr(alone.1))
        };
        // an arcana's portrait and icons without its model, for a hero in a model of a mod
        let pictures = chosen.as_ref().filter(|o| o.pictures && !on_own).map(|_| {
            let on = choice.pictures;
            div()
                .id("itemPicturesToggle")
                .flex()
                .items_center()
                .gap_3()
                .text_size(px(TEXT_XS))
                .cursor_pointer()
                .child(toggle_sw(on, true))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(L!("Только портрет и иконки")))
                        .child(div().text_color(faint()).child(L!(
                            "Без модели, эффектов и анимаций предмета. Для героя, у которого своя модель из мода."
                        ))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.change_choice(slot_ix, |c| c.pictures = !on, cx)))
        });
        // built as files alone, not through the item table, a pick is another look: unnoted
        let note = chosen.and_then(|o| o.note).filter(|_| self.settings.schema_patch);
        let hero = hero.to_string();
        // the prankster's vote to hide the chosen item (event/hide.ts hideVote)
        let vote = self.event_hide_vote(slot_ix, &choice.item).map(|v| {
            let item = choice.item.clone();
            btn("itemHideBtn", if v.on { Btn::Plain } else { Btn::Ghost }, Size::Md, Some(v.icon), v.label)
                .when(v.off, |d| d.opacity(0.45))
                .when(!v.off, |d| d.on_click(cx.listener(move |this, _, _, cx| this.event_cast_hide(slot_ix, item.clone(), cx))))
        });
        let foot = ward_foot(summary).children(vote).child(
            btn("itemApplyBtn", Btn::Primary, Size::Md, Some(ic), action)
                .when(!ready, |d| d.opacity(0.45))
                .when(ready, |d| d.on_click(cx.listener(move |this, _, _, cx| this.wear_all(&hero, cx)))),
        );
        let filters: Vec<_> = kinds
            .iter()
            .map(|(ix, (id, ic), label, _, on)| {
                let ix = *ix;
                fchip(*id, Some(ic), label.clone(), *on).flex_none().whitespace_nowrap().on_click(cx.listener(move |this, _, _, cx| {
                    this.items_ui.only[ix] ^= true;
                    cx.notify();
                }))
            })
            .collect();
        let search = (!matches!(tab, SlotTab::Styles | SlotTab::Gems)).then(|| self.search_field(self.ward_input.clone(), 220.));
        // with filters there is no room for it by the tabs: they share a row of their own
        let (beside, under) = if filters.is_empty() { (search, None) } else { (None, search) };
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
                    .child(bar)
                    .child(div().flex_1())
                    .children(beside),
            )
            .when(!filters.is_empty(), |d| {
                d.child(div().flex().flex_wrap().items_center().gap_2().children(under).children(filters))
            })
            .when(tab == SlotTab::Replacement, |d| {
                let flow = div().flex().items_center().gap_2().font_weight(FontWeight::BOLD);
                let words = L!("Этот вид увидишь только ты; он будет у всех, кто носит заменяемый предмет.");
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(TEXT_XS))
                        .child(flow.child(name).child(icon("arrow_forward", 14.)).child(target_name))
                        .child(div().text_color(faint()).child(words)),
                )
            })
            .when(tab == SlotTab::Donors, |d| {
                d.child(shelf_note(L!(
                    "Частицы этого предмета на выбранном. Эффект, который держится на точке своей модели, может сесть иначе."
                )))
            })
            .child(grid)
            .when_some(note, |d, (_, words)| {
                d.child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(TEXT_XS))
                        .text_color(warning())
                        .child(icon("warning", 16.))
                        .child(div().flex_1().min_w_0().child(words)),
                )
            })
            .children(pictures)
            .child(foot)
            .into_any_element()
    }

    /// `.ward-tabs`: the tab, its words, its count, and whether it can be opened yet.
    fn slot_tabs(
        &self,
        tabs: Vec<(SlotTab, String, String, bool)>,
        open: SlotTab,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs: Vec<AnyElement> = tabs
            .into_iter()
            .enumerate()
            .map(|(ix, (t, label, count, live))| {
                let active = t == open;
                div()
                    .id(("ward-tab", t as usize))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .px_3()
                    .rounded_full()
                    .whitespace_nowrap()
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::MEDIUM)
                    .when(active, |d| d.bg(primary_dim()).text_color(text()))
                    .when(!active, |d| d.text_color(muted()))
                    .when(!live, |d| d.opacity(0.45))
                    .when(live && !active, |d| d.cursor_pointer().hover(|s| s.text_color(text())).lit(state_hover(), None))
                    .child(label)
                    .when(!count.is_empty(), |d| d.child(count_pill(count)))
                    .when(!live, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.toast(L!("Сначала выбери предмет: эффект ложится на него"), crate::chrome::ToastKind::Info, cx)
                        }))
                    })
                    .when(live, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.items_ui.slot_tab = t;
                            this.items_ui.gems.open = None;
                            // one cut off by the bar's end is brought in whole
                            this.items_ui.tabs_scroll.scroll_to_item(ix);
                            this.ward_input.update(cx, |input, cx| input.set_text("", cx));
                            cx.notify();
                        }))
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .id("ward-tabs")
            .flex()
            .max_w(px(width))
            .overflow_x_scroll()
            .track_scroll(&self.items_ui.tabs_scroll)
            .gap(px(1.))
            .p(px(1.))
            .rounded_full()
            .bg(surface())
            .children(tabs)
            .into_any_element()
    }

    /// Change the open slot's choice; held still while one is being written.
    fn change_choice(&mut self, slot_ix: usize, change: impl FnOnce(&mut Choice), cx: &mut Context<Self>) {
        let slot = self.items.as_ref().and_then(|d| d.slots.get(slot_ix));
        if let Some(slot) = slot.filter(|_| self.busy_item.is_none()) {
            self.items_ui.drafts.change(slot, change);
            cx.notify();
        }
    }

    fn style_grid(
        &mut self,
        slot_ix: usize,
        choice: &Choice,
        styles: &[String],
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (cols, card_w) = columns(width, ITEM_MIN, GRID_GAP);
        let media_h = (card_w * 10. / 16.).floor();
        let name = self.items.as_ref().and_then(|d| option_of(&d.slots[slot_ix], &choice.item)).map(|o| o.name);
        let pic = name.and_then(|n| self.item_icon(&n, cx));
        let cards = styles
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let o = ItemOption { id: i.to_string(), name: s.clone().into(), ..Default::default() };
                item_card(format!("style-{i}").into(), media_h, pic.clone(), "palette", &o, Worn::Off, i == choice.style, false)
                    .enters(self.cards_in(), i)
                    .on_click(cx.listener(move |this, _, _, cx| this.change_choice(slot_ix, |c| c.style = i, cx)))
                    .into_any_element()
            })
            .collect();
        let rows = rows_of(cards, cols, GRID_GAP);
        div().id("styleGrid").flex_1().min_h_0().overflow_y_scroll().lit_room().child(rows).into_any_element()
    }

    /// `.ward-shelves`: the effects by what the game draws them for, each shelf under its title.
    fn effect_shelves(
        &mut self,
        slot_ix: usize,
        choice: &Choice,
        effects: &[(String, String)],
        q: &str,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (cols, card_w) = columns(width, FX_MIN, FX_GAP);
        let media_h = (card_w * 9. / 16.).floor();
        let mut shelves: Vec<AnyElement> = vec![];
        for (group, title) in SHELVES {
            let list = shelf(effects, group, q);
            if list.is_empty() {
                continue;
            }
            let head = div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .child(crate::i18n::tr(title))
                .child(count_pill(list.len().to_string()));
            let cards = list
                .into_iter()
                .map(|(id, name)| {
                    let on = choice.effects.contains(&id);
                    let picture = effect_picture(&id).or_else(|| self.drawn_effect(&id, cx));
                    fx_card(&id, name, on, media_h, picture)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_choice(slot_ix, |c| c.toggle_effect(&id), cx)
                        }))
                        .into_any_element()
                })
                .collect();
            shelves.push(
                div().flex().flex_col().gap_2().child(head).child(rows_of(cards, cols, FX_GAP)).into_any_element(),
            );
        }
        if shelves.is_empty() {
            return self.nothing_in_window(cx);
        }
        let none = (!choice.effects.is_empty()).then(|| {
            btn("fxNone", Btn::Ghost, Size::Sm, Some("block"), L!("Без эффектов"))
                .on_click(cx.listener(move |this, _, _, cx| this.change_choice(slot_ix, |c| c.toggle_effect(""), cx)))
        });
        div()
            .id("effectGrid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .lit_room()
            .flex()
            .flex_col()
            .gap_3()
            .pb_4()
            .child(shelf_note(L!("Можно выбрать несколько. Названия как в игре.")).children(none))
            .children(shelves)
            .child(shelf_note(L!("Свечение глаз не садится на предмет, поэтому его здесь нет.")))
            .into_any_element()
    }
}

/// `.fx-card`: the effect's picture, or a tile coloured by its name, and the tick of a chosen one.
fn fx_card(id: &str, name: String, on: bool, media_h: f32, picture: Option<Arc<Image>>) -> gpui::Stateful<gpui::Div> {
    let r = px(RADIUS_LG - 1.);
    let top = gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) };
    let media = match picture {
        Some(p) => crate::cover_of(Some(p), top),
        None => {
            let hue = name.chars().fold(7u32, |h, c| (h * 31 + c as u32) % 360) as f32 / 360.;
            let glyph = if id.starts_with("kinetic-") { "directions_run" } else { "auto_awesome" };
            div()
                .size_full()
                .rounded_t(r)
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::linear_gradient(
                    0.,
                    gpui::linear_color_stop(hsla(hue, 0.5, 0.36, 1.), 0.),
                    gpui::linear_color_stop(hsla(hue, 0.4, 0.18, 1.), 1.),
                ))
                .child(icon(glyph, 24.).text_color(hsla(hue, 0.9, 0.85, 1.)))
                .into_any_element()
        }
    };
    let tick = on.then(|| {
        div().absolute().top(px(4.)).right(px(4.)).child(icon("check_circle", 20.).text_color(primary()))
    });
    div()
        .id(SharedString::from(format!("fx-{id}")))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(if on { primary() } else { border() })
        .when(on, |d| d.shadow(vec![shadow_of(alpha(primary(), 0.2), 0., 0., 18.)]))
        .cursor_pointer()
        .lit(surface_hover(), Some(if on { primary() } else { alpha(primary(), 0.5) }))
        .child(div().w_full().h(px(media_h)).flex_none().relative().child(media).children(tick))
        .child(div().p_2().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(div().truncate().child(name)))
}
