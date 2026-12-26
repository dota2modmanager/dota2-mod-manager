//! A hero's own pedestal on the loadout screen, a tab of its window
//! (renderer/catalog/builder/PedestalPane.tsx): the game's pedestals and "as in the game". The
//! choice is kept in the settings, and the core sews it into the hero's loadout animation
//! (mm-core item_builder/hero_pedestals.rs).

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, uniform_list};
use serde_json::{Value, json};

use super::item_slot::columns;
use super::items::{CARD_BODY, GRID_GAP, ITEM_MIN, LitRoom, Worn, centered, item_card, pane_title};
use super::widgets::{Btn, Size, btn, toggle_sw};
use crate::motion::Enters;
use crate::chrome::ToastKind;
use crate::items_data::ItemOption;
use crate::theme::*;
use crate::{L, Shell};

/// A pedestal moves this far from the hero's feet, in the game's units (hero_pedestals.rs LIFT_MAX).
const LIFT: f32 = 64.;

/// The game's pedestals, asked once: they change only with the game.
#[derive(Default)]
pub enum Pedestals {
    #[default]
    Unread,
    Reading,
    Failed,
    Read(Vec<ItemOption>),
}

fn options_from(v: &Value) -> Vec<ItemOption> {
    let list = v["options"].as_array().into_iter().flatten();
    list.filter_map(|o| {
        let name = o["name"].as_str().unwrap_or("").to_string();
        Some(ItemOption { id: o["model"].as_str()?.to_string(), name: name.into(), ..Default::default() })
    })
    .collect()
}

/// A pedestal's name before the list is read: its model's file.
fn file_name(model: &str) -> String {
    model.rsplit('/').next().unwrap_or(model).trim_end_matches(".vmdl").replace('_', " ")
}

fn lift_at(part: f32) -> i64 {
    (part * 2. * LIFT - LIFT).round() as i64
}

impl Shell {
    /// What the rail says of the hero's pedestal: the chosen one's name.
    pub(super) fn pedestal_name(&self, hero: &str) -> Option<SharedString> {
        let model = self.settings.pedestals.get(hero)?;
        let named = match &self.items_ui.pedestals {
            Pedestals::Read(list) => list.iter().find(|o| &o.id == model).map(|o| o.name.clone()),
            _ => None,
        };
        Some(named.unwrap_or_else(|| file_name(model).into()))
    }

    pub(super) fn load_pedestals(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.items_ui.pedestals, Pedestals::Unread | Pedestals::Failed) {
            return;
        }
        self.items_ui.pedestals = Pedestals::Reading;
        self.call("cosmetics:pedestals", vec![], cx, |this, r, _| {
            this.items_ui.pedestals = r.map_or(Pedestals::Failed, |v| Pedestals::Read(options_from(&v)));
        });
    }

    /// One setting written: a hero's entry of `key` (none: taken out), or with no hero the whole of
    /// it. The settings are read again first: they are the Electron app's too.
    fn save_pedestal(&mut self, key: &'static str, hero: Option<&str>, value: Option<Value>, cx: &mut Context<Self>) {
        if self.items_ui.pedestal_busy {
            return;
        }
        self.items_ui.pedestal_busy = true;
        let hero = hero.map(str::to_string);
        self.call("settings:get", vec![], cx, move |this, r, cx| {
            let next = r.map(|v| match hero {
                None => value.unwrap_or(Value::Null),
                Some(hero) => {
                    let mut all = v[key].as_object().cloned().unwrap_or_default();
                    match value {
                        Some(v) => all.insert(hero, v),
                        None => all.remove(&hero),
                    };
                    Value::Object(all)
                }
            });
            let next = match next {
                Ok(next) => next,
                Err(e) => {
                    this.items_ui.pedestal_busy = false;
                    this.items_ui.lift = None;
                    return this.toast(e, ToastKind::Error, cx);
                }
            };
            this.call("settings:set", vec![json!(key), next.clone()], cx, move |this, r, cx| {
                this.items_ui.pedestal_busy = false;
                this.items_ui.lift = None;
                match r {
                    Ok(_) => this.settings.note_pedestal(key, &next),
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                }
            });
        });
        cx.notify();
    }

    /// The game's own pedestal back under the hero.
    pub(super) fn pedestal_off(&mut self, hero: &str, cx: &mut Context<Self>) {
        self.save_pedestal("heroPedestals", Some(hero), None, cx);
    }

    pub(super) fn ward_pedestal(&mut self, hero: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.items_ui.pedestal_busy;
        let note = |t: String| div().text_size(px(TEXT_XS)).text_color(faint()).child(t);
        let hide = self.settings.pedestal_hide_base;
        let base = if self.settings.schema_patch {
            note(L!("Пьедестал игры под героем скрывается через таблицу предметов, только у героев со своим пьедесталом."))
        } else {
            let words = if hide {
                L!("Включено: пьедестал игры пропадает у всех героев. Свой стоит у тех, кому ты его выбрал, остальные остаются без пьедестала.")
            } else {
                L!("Выключено: свой пьедестал ставится поверх пьедестала игры. Таблица предметов выключена, поэтому скрыть пьедестал игры у одного героя нельзя.")
            };
            let switch = div()
                .id("pedestalHideBase")
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_SM))
                .text_color(text())
                .child(toggle_sw(hide, true))
                .child(L!("Скрыть пьедестал игры у всех героев"))
                .when(busy, |d| d.opacity(0.45))
                .when(!busy, |d| {
                    d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        this.save_pedestal("pedestalHideBase", None, Some(json!(!hide)), cx);
                    }))
                });
            div().flex().flex_col().gap_1().child(switch).child(note(words))
        };

        // the height is kept when the slider is let go, not on every step it passes
        let saved = self.settings.pedestal_heights.get(hero).copied().unwrap_or(0);
        let lift = self.items_ui.lift.unwrap_or(saved);
        let key = hero.to_string();
        let slider = self.slider("pedestalLift", (lift as f32 + LIFT) / (2. * LIFT), busy, cx, move |this, x, done, cx| {
            let n = lift_at(x);
            this.items_ui.lift = Some(n);
            if !done {
                return;
            }
            if n == saved {
                this.items_ui.lift = None;
            } else {
                this.save_pedestal("heroPedestalHeights", Some(&key), (n != 0).then(|| json!(n)), cx);
            }
        });
        let key = hero.to_string();
        let reset = (lift != 0).then(|| {
            btn("pedestalLiftReset", Btn::Ghost, Size::Sm, None, L!("Сбросить"))
                .when(busy, |d| d.opacity(0.45))
                .when(!busy, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.items_ui.lift = Some(0);
                        this.save_pedestal("heroPedestalHeights", Some(&key), None, cx);
                    }))
                })
        });
        let shown = if lift > 0 { format!("+{lift}") } else { lift.to_string() };
        let height = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_size(px(TEXT_SM))
            .text_color(muted())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(28.))
                    .child(format!("{} {shown}", L!("Высота пьедестала")))
                    .children(reset),
            )
            .child(slider);

        let grid = match &self.items_ui.pedestals {
            Pedestals::Failed => div()
                .flex_1()
                .text_size(px(TEXT_XS))
                .text_color(warning())
                .child(L!("Не удалось прочитать пьедесталы из файлов игры."))
                .into_any_element(),
            Pedestals::Read(list) => {
                let game = ItemOption { name: L!("Как в игре").into(), ..Default::default() };
                let options = std::iter::once(game).chain(list.iter().cloned()).collect();
                self.pedestal_rows(hero, options, width - 8., cx)
            }
            _ => centered(L!("Загрузка…")),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(pane_title(L!("Пьедестал")))
            .child(note(L!("Пьедестал вшивается в анимацию героя на экране снаряжения и в матче не виден. Если тут ничего не выбрано, аркана со своим пьедесталом ставит его сама.")))
            .child(base)
            .child(height)
            .child(grid)
            .into_any_element()
    }

    fn pedestal_rows(&mut self, hero: &str, options: Vec<ItemOption>, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let (cols, card_w) = columns(width, ITEM_MIN, GRID_GAP);
        let media_h = (card_w * 10. / 16.).floor();
        let row_h = media_h + CARD_BODY + 2. + GRID_GAP;
        let hero = hero.to_string();
        let rows = options.len().div_ceil(cols);
        let draw = move |this: &mut Shell, range: std::ops::Range<usize>, _: &mut gpui::Window, cx: &mut Context<Shell>| {
            let chosen = this.settings.pedestals.get(&hero).cloned().unwrap_or_default();
            let busy = this.items_ui.pedestal_busy;
            range
                .map(|row| {
                    let start = row * cols;
                    let end = (start + cols).min(options.len());
                    let cards = options[start..end].iter().enumerate().map(|(nth, o)| {
                        let picked = o.id == chosen;
                        let pic = if o.id.is_empty() { None } else { this.pedestal_picture(&o.id, cx) };
                        let (hero, model) = (hero.clone(), o.id.clone());
                        let id = SharedString::from(format!("pedestal-{}", o.id));
                        let worn = if picked { Worn::Picked } else { Worn::Off };
                        item_card(id, media_h, pic, "podium", o, worn, picked, false)
                            .enters(this.cards_in(), start + nth)
                            .when(busy, |d| d.opacity(0.45))
                            .when(!busy && !picked, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    let value = (!model.is_empty()).then(|| json!(model));
                                    this.save_pedestal("heroPedestals", Some(&hero), value, cx);
                                }))
                            })
                            .into_any_element()
                    });
                    let mut cards: Vec<AnyElement> = cards.collect();
                    cards.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                    div().w_full().h(px(row_h)).pb(px(GRID_GAP)).flex().gap(px(GRID_GAP)).children(cards)
                })
                .collect()
        };
        uniform_list("pedestalGrid", rows, cx.processor(draw)).flex_1().lit_room().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_reaches_both_ends_and_rests_at_nought() {
        assert_eq!([lift_at(0.), lift_at(0.5), lift_at(1.)], [-64, 0, 64]);
    }

    #[test]
    fn a_pedestal_is_named_by_its_file_until_the_list_is_read() {
        assert_eq!(file_name("models/a/hero_stand_01.vmdl"), "hero stand 01");
        let read = options_from(&json!({ "options": [{ "model": "m.vmdl", "name": "Stand", "itemId": null }] }));
        assert_eq!((read[0].id.as_str(), read[0].name.as_ref()), ("m.vmdl", "Stand"));
    }
}
