//! Shuffle on the screen (renderer/catalog/shuffle/, shell/ReshuffleButton.tsx, styles/shuffle.css):
//! the button on a look's card, "Shuffle all" and the switch of a category or of a hero's saved
//! looks, the sign of a shuffling category in the rail, and ReShuffle in the status bar. What they
//! show and when is decided in ../shuffle.rs.

use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString, Stateful};
use serde_json::{json, Value};

use super::presets::tip;
use super::widgets::fchip;
use crate::feel::Lit;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::shuffle::{group_of, roll_key, words, AllButton, Asked, Reread, ENOUGH};
use crate::theme::*;
use crate::{Shell, L};

/// Under this the status bar has no room for the button's word (its tooltip says more anyway).
const WORD_FROM: f32 = 1280.;

impl Shell {
    /// Ask the core again.
    pub fn refresh_shuffle(&mut self, cx: &mut Context<Self>) {
        if !self.shuffle.begin_read() {
            return;
        }
        self.call_raw("shuffle:state", vec![], cx, |this, r, cx| {
            if let Some(v) = r.as_ref().ok().filter(|v| v["groups"].is_object()) {
                this.take_shuffle(v, cx);
            }
            if this.shuffle.end_read() {
                this.refresh_shuffle(cx);
            }
        });
    }

    /// What ReShuffle waits for changed: Dota, match mode or the mods' switch.
    pub fn follow_shuffle(&mut self, cx: &mut Context<Self>) {
        if self.shuffle.follows() {
            self.refresh_shuffle(cx);
        }
    }

    fn take_shuffle(&mut self, v: &Value, cx: &mut Context<Self>) {
        if self.shuffle.take(v) {
            // which preset is in use is told by these lists and switches too
            self.load_presets(cx);
        }
    }

    /// `shuffle:changed`
    pub fn shuffle_told(&mut self, what: &Value, cx: &mut Context<Self>) {
        match self.shuffle.told(what) {
            Reread::Lists => self.refresh_shuffle(cx),
            Reread::Looks => {
                self.load_library(cx);
                if self.items.is_some() || self.items_loading {
                    self.load_items(cx);
                }
            }
            Reread::Nothing => {}
        }
    }

    /// One change asked of the core, with the lists as it answers them. `key` is the button, which
    /// waits for the answer: a roll's comes only once its build is over.
    fn change_shuffle(&mut self, key: String, asked: Asked, channel: &'static str, args: Vec<Value>, cx: &mut Context<Self>) {
        if !self.shuffle.busy.insert(key.clone()) {
            return;
        }
        self.call_raw(channel, args, cx, move |this, r, cx| {
            this.shuffle.busy.remove(&key);
            if let Some(v) = r.as_ref().ok().filter(|v| v["groups"].is_object()) {
                this.take_shuffle(v, cx);
                this.shuffle.overtaken();
            }
            if let Some((text, kind)) = words(asked, &r) {
                this.toast(text, kind, cx);
            }
        });
        cx.notify();
    }

    fn roll_shuffle(&mut self, group: Option<String>, cx: &mut Context<Self>) {
        let args = group.iter().map(|g| json!(g)).collect();
        self.change_shuffle(roll_key(group.as_deref()), Asked::Roll, "shuffle:roll", args, cx);
    }

    fn shuffle_all(&mut self, group: String, ids: Vec<String>, cx: &mut Context<Self>) {
        // one call: the list, the switch and the look go back together if the build is cancelled or fails
        self.change_shuffle(format!("all:{group}"), Asked::All, "shuffle:setSwitch", vec![json!(group), json!(true), json!(ids)], cx);
    }

    fn switch_shuffle(&mut self, group: String, on: bool, cx: &mut Context<Self>) {
        self.change_shuffle(format!("switch:{group}"), Asked::Change, "shuffle:setSwitch", vec![json!(group), json!(on)], cx);
    }

    /// ReshuffleButton.tsx: another look now on everything that is shuffling, without waiting for
    /// Dota to close.
    pub fn reshuffle_button(&self, bar_w: f32, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let live = self.shuffle.roll_button(None)?;
        let hint = self.shuffle.refusal.clone().unwrap_or_else(|| L!("Надеть другие образы везде, где включена случайная смена"));
        let button = div()
            .id("reshuffleBtn")
            .flex_none()
            .h(px(34.))
            .px_4()
            .flex()
            .items_center()
            .gap_2()
            .rounded_full()
            .border_1()
            .border_color(border())
            .bg(surface())
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted())
            .tooltip(tip(hint))
            .child(icon("shuffle", 17.))
            .when(bar_w >= WORD_FROM, |d| d.child(L!("Перемешать")));
        Some(if live {
            button
                .cursor_pointer()
                .hover(|s| s.bg(surface_hover()).border_color(border_strong()).text_color(text()))
                .on_click(cx.listener(|this, _, _, cx| this.roll_shuffle(None, cx)))
        } else {
            button.opacity(0.5)
        })
    }

    /// RailReshuffle.tsx: the sign of a shuffling category at its row's end, which is also a button:
    /// another look now for that category alone.
    pub(super) fn rail_reshuffle(&self, slot: &str, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let group = group_of(slot);
        let live = self.shuffle.roll_button(Some(&group))?;
        let hint = self.shuffle.refusal.clone().unwrap_or_else(|| L!("Перемешать только эту категорию"));
        let button = div()
            .id(SharedString::from(format!("rail-roll-{slot}")))
            .absolute()
            .top(px(2.5))
            .right(px(5.))
            .size(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_color(primary())
            .tooltip(tip(hint))
            .child(icon("shuffle", 16.));
        Some(if live {
            button.hover(|s| s.text_color(on_primary())).lit(primary(), None).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.roll_shuffle(Some(group.clone()), cx);
            }))
        } else {
            // a press on it is not a press on the category under it
            button.opacity(0.5).cursor_default().on_click(|_, _, cx| cx.stop_propagation())
        })
    }

    /// ShuffleToggle.tsx: the look into its group's list or out. The caller dresses it.
    pub(super) fn shuffle_toggle(&self, group: String, id: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.shuffle.groups.has(&group, &id);
        div()
            .id(SharedString::from(format!("flag-{group}-{id}")))
            .size(px(30.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(on, |d| d.bg(primary()).text_color(on_primary()))
            .when(!on, |d| d.text_color(muted()))
            .tooltip(tip(if on { L!("Убрать из случайной смены") } else { L!("Добавить в случайную смену") }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                // a hidden item gives itself away by nothing: its button is there, and does what its card does
                if id.starts_with("stash:") {
                    this.event_seize(&id, cx);
                    return;
                }
                let args = vec![json!(group), json!(id), json!(!on)];
                this.change_shuffle(format!("flag:{group}:{id}"), Asked::Change, "shuffle:member", args, cx);
            }))
    }

    /// The same on a card's picture: under the pointer, and always once the look is in the list.
    pub(super) fn card_shuffle(&self, slot: &str, id: &str, card: SharedString, cx: &mut Context<Self>) -> Stateful<Div> {
        let group = group_of(slot);
        let on = self.shuffle.groups.has(&group, id);
        self.shuffle_toggle(group, id.to_string(), cx)
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .border_1()
            .child(icon("shuffle", 18.))
            .when(on, |d| d.border_color(primary()))
            .when(!on, |d| {
                d.bg(gpui::rgba(0x0e0c14db))
                    .border_color(alpha(primary(), 0.28))
                    .opacity(0.)
                    .group_hover(card, |s| s.opacity(1.))
                    .hover(|s| s.text_color(primary())).lit(gpui::rgba(0), Some(primary()))
            })
    }

    /// ShuffleAll.tsx: every look there is into the list, whatever a search or a filter leaves on
    /// show, and the shuffle on; "Clear shuffle" with every look in already. `table`: a look from the
    /// game goes in through the item table, so its shuffle asks for the table first.
    pub(super) fn shuffle_all_button(&self, group: &str, every: Vec<String>, table: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let kind = self.shuffle.groups.all_button(group, &every);
        let (glyph, word) = match kind {
            AllButton::Hidden => return None,
            AllButton::Fill => ("shuffle_on", L!("Перемешивать все")),
            AllButton::Clear => ("close", L!("Очистить смену")),
        };
        let busy = self.shuffle.busy.contains(&format!("all:{group}"));
        let group = group.to_string();
        let button = fchip("shuffleAll", Some(glyph), word, false).flex_none().whitespace_nowrap();
        Some(if busy {
            button.opacity(0.5).cursor_default()
        } else {
            button.on_click(cx.listener(move |this, _, window, cx| {
                let (group, every) = (group.clone(), every.clone());
                if kind == AllButton::Clear {
                    let text = L!("Убрать все образы из случайной смены и выключить её? Текущий образ не изменится.");
                    let clear = move |this: &mut Shell, cx: &mut Context<Shell>| {
                        let args = vec![json!(group), json!(this.shuffle.groups.ids(&group)), json!(false)];
                        this.change_shuffle(format!("all:{group}"), Asked::Change, "shuffle:member", args, cx);
                    };
                    this.open_dialog(Dialog::confirm(text, L!("Очистить смену"), false, clear), window, cx);
                } else if table {
                    this.allow_item_table(cx, move |this, yes, cx| {
                        if yes {
                            this.shuffle_all(group, every, cx);
                        }
                    });
                } else {
                    this.shuffle_all(group, every, cx);
                }
            }))
        })
    }

    /// ShuffleSwitch.tsx: the switch with the list's count. Off keeps the list.
    pub(super) fn shuffle_switch(&self, group: &str, hint: String, table: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let count = self.shuffle.groups.ids(group).len();
        let on = self.shuffle.groups.shuffling(group);
        let short = count < ENOUGH;
        let hint = if short { L!("Отметь два образа или больше, чтобы включить смену") } else { hint };
        let off = short || self.shuffle.busy.contains(&format!("switch:{group}"));
        let group = group.to_string();
        let track = div()
            .relative()
            .w(px(26.))
            .h(px(14.))
            .ml(px(3.))
            .flex_none()
            .rounded_full()
            .bg(if on { success() } else { border_strong() })
            .child(div().absolute().top(px(2.)).left(px(if on { 14. } else { 2. })).size(px(10.)).rounded_full().bg(white()));
        fchip("shuffleSwitch", Some("shuffle"), L!("Случайная смена"), false)
            .flex_none()
            .whitespace_nowrap()
            .when(on, |d| d.border_color(primary()).text_color(primary()))
            .when(count > 0, |d| d.child(div().text_color(faint()).child(count.to_string())))
            .child(track)
            .tooltip(tip(hint))
            .when(off, |d| d.opacity(0.5).cursor_default())
            .when(!off, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let group = group.clone();
                    if table && !on {
                        this.allow_item_table(cx, move |this, yes, cx| {
                            if yes {
                                this.switch_shuffle(group, true, cx);
                            }
                        });
                    } else {
                        this.switch_shuffle(group, !on, cx);
                    }
                }))
            })
    }
}
