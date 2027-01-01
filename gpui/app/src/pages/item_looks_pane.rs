//! A hero's saved looks, a tab of its window (renderer/catalog/builder/LooksPane.tsx): what it
//! wore, under a name, put on again in one press while everything else comes off; and the random
//! look's button with its menu (renderer/views/item-hero.ts random).

use gpui::{AnyElement, Context, FontWeight, SharedString, Window, anchored, deferred, div, prelude::*, px};
use serde_json::{Value, json};

use super::item_slot::{columns, rows_of};
use super::items::{GRID_GAP, LitRoom, Worn, held_colour, noimg, pane_title};
use super::widgets::{Btn, Size, btn, hung};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::item_drafts::hero_prefix;
use crate::item_looks::{RandomMode, dice, look_id, look_is_on, random_picks, random_set, worn_picks};
use crate::shuffle::hero_group_of;
use crate::theme::*;
use crate::{L, Shell};

/// `.look-grid` minmax(220px, 1fr)
const LOOK_MIN: f32 = 220.;

fn cut_name(name: String) -> String {
    name.chars().take(80).collect()
}

impl Shell {
    /// What a look is filed under: the prefix every slot of the hero carries.
    fn hero_key(&self, hero: &str) -> String {
        let d = self.items.as_ref();
        let first = d.and_then(|d| d.hero(hero)?.all.first().map(|&i| d.slots[i].slot.as_str()));
        hero_prefix(first.unwrap_or("")).to_string()
    }

    /// The hero's looks, the newest last.
    pub(super) fn looks_of(&self, hero: &str) -> Vec<Value> {
        let key = self.hero_key(hero);
        self.items_ui.looks.iter().filter(|l| l["hero"] == key.as_str()).cloned().collect()
    }

    /// The saved looks as the settings have them now. An open preset counts them in its lists.
    pub fn set_looks(&mut self, looks: Vec<Value>) {
        if looks != self.items_ui.looks {
            self.items_ui.looks = looks;
            self.preset_ui.own_rev = self.preset_ui.own_rev.wrapping_add(1);
        }
    }

    fn worn_now(&self, hero: &str) -> Vec<Value> {
        let Some(d) = self.items.as_ref() else { return vec![] };
        d.hero(hero).map_or(vec![], |h| worn_picks(d, &h.slots))
    }

    /// The looks saved whole under `itemLooks`. They are read again first: the settings are the
    /// Electron app's too.
    fn change_looks(
        &mut self,
        done: Option<String>,
        change: impl FnOnce(&mut Vec<Value>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.call("settings:get", vec![], cx, move |this, r, cx| {
            let mut list = match r {
                Ok(v) => v["itemLooks"].as_array().cloned().unwrap_or_default(),
                Err(e) => return this.toast(e, ToastKind::Error, cx),
            };
            let had = list.len();
            change(&mut list);
            let fewer = list.len() < had;
            this.call("settings:set", vec![json!("itemLooks"), json!(list)], cx, move |this, r, cx| match r {
                Ok(_) => {
                    this.set_looks(list);
                    // a deleted look leaves its hero's shuffle list with it
                    if fewer {
                        this.refresh_shuffle(cx);
                    }
                    if let Some(t) = done {
                        this.toast(t, ToastKind::Info, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
    }

    fn save_look(&mut self, hero: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (key, picks) = (self.hero_key(hero), self.worn_now(hero));
        if picks.is_empty() {
            return;
        }
        let name = L!("Образ {0}", self.looks_of(hero).len() + 1);
        let input = self.prompt_field(String::new(), cx);
        input.update(cx, |i, cx| i.set_text(&name, cx));
        let d = Dialog::prompt(L!("Как назвать образ?"), input, L!("Сохранить"), move |this, name, cx| {
            let name = cut_name(name);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let at = now.map_or(0, |d| d.as_millis() as u64);
            let look = json!({ "id": look_id(at), "hero": key, "name": name, "picks": picks, "at": at });
            this.change_looks(Some(L!("Образ сохранён: {0}", name)), |l| l.push(look), cx);
        });
        self.open_dialog(d, window, cx);
    }

    fn rename_look(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_field(String::new(), cx);
        input.update(cx, |i, cx| i.set_text(&name, cx));
        let d = Dialog::prompt(L!("Новое название образа"), input, L!("Сохранить"), move |this, name, cx| {
            let (id, name) = (id.clone(), cut_name(name));
            let rename = move |l: &mut Vec<Value>| {
                for look in l.iter_mut().filter(|l| l["id"] == id.as_str()) {
                    look["name"] = json!(name);
                }
            };
            this.change_looks(None, rename, cx);
        });
        self.open_dialog(d, window, cx);
    }

    fn delete_look(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let text = L!("Удалить образ «{0}»?", name);
        let d = Dialog::confirm(text, L!("Удалить"), true, move |this, cx| {
            let id = id.clone();
            this.change_looks(None, move |l| l.retain(|look| look["id"] != id.as_str()), cx);
        });
        self.open_dialog(d.under(L!("Надетые предметы останутся.")), window, cx);
    }

    /// `cosmetics:wearLook`: the look whole, the hero's other picks off. `done` words the answer.
    fn wear_look(
        &mut self,
        hero: &str,
        picks: Value,
        done: impl FnOnce(u64, u64) -> String + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy_item.is_some() {
            return;
        }
        self.busy_item = Some("*".into());
        let key = self.hero_key(hero);
        self.call("cosmetics:wearLook", vec![json!(key), picks], cx, move |this, r, cx| {
            let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
            this.after_change(r.map(|v| done(n(&v, "applied"), n(&v, "picks"))), cx);
        });
    }

    /// A look drawn for the hero, tried on in the 3D view: the window's button puts it on.
    fn random_look(&mut self, hero: &str, mode: RandomMode, cx: &mut Context<Self>) {
        let noted = self.settings.schema_patch;
        let d = self.items.as_ref();
        let picks = d.and_then(|d| random_picks(d, &d.hero(hero)?.slots, mode, noted, &mut dice()));
        let none = match (picks, mode) {
            (Some(p), _) => {
                if let Some(d) = self.items.as_ref() {
                    self.items_ui.drafts.try_on(d, &p);
                }
                self.items_ui.staged_set = None;
                return cx.notify();
            }
            (None, RandomMode::Fill) => L!("Пустых слотов нет"),
            (None, RandomMode::All) => L!("Слотам нечего предложить"),
            (None, RandomMode::Top) => L!("У героя нет аркан и имморталок"),
        };
        self.toast(none, ToastKind::Info, cx);
    }

    /// The random look button under the portrait, and its menu over it.
    pub(super) fn random_button(&self, hero: &str, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.busy_item.is_some();
        let button = btn("dressRandom", Btn::Ghost, Size::Sm, Some("casino"), L!("Примерить случайный"))
            .w_full()
            .when(busy, |d| d.opacity(0.45))
            .when(!busy, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.items_ui.random_open = !this.items_ui.random_open;
                    cx.notify();
                }))
            });
        let menu = (self.items_ui.random_open && !busy).then(|| self.random_menu(hero, cx));
        div().flex().flex_col().children(menu).child(button).into_any_element()
    }

    fn random_menu(&self, hero: &str, cx: &mut Context<Self>) -> AnyElement {
        let d = self.items.as_ref();
        let empty = d.is_some_and(|d| d.hero(hero).is_some_and(|h| h.slots.len() > d.worn(h)));
        let sets = d.is_some_and(|d| random_set(d, hero, &mut || 0.).is_some());
        let rows = [
            ("add_circle", L!("Дополнить пустые слоты"), empty, Some(RandomMode::Fill)),
            ("shuffle", L!("Перетряхнуть весь образ"), true, Some(RandomMode::All)),
            ("auto_awesome", L!("Только арканы и имморталки"), true, Some(RandomMode::Top)),
            ("inventory_2", L!("Случайный набор"), sets, None),
        ];
        let mut list = div()
            .id("random-menu")
            .occlude()
            .min_w(px(230.))
            .p_1()
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.items_ui.random_open = false;
                cx.notify();
            }));
        for (i, (ic, label, live, mode)) in rows.into_iter().enumerate() {
            if mode.is_none() {
                list = list.child(div().h(px(1.)).my_1().bg(border()));
            }
            let hero = hero.to_string();
            let row = div()
                .id(("random", i))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(7.))
                .rounded(px(RADIUS_XS))
                .text_size(px(TEXT_SM))
                .when(!live, |d| d.opacity(0.45))
                .child(icon(ic, 16.).text_color(muted()))
                .child(label);
            list = list.child(row.when(live, |d| {
                d.cursor_pointer().lit(state_hover(), None).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.items_ui.random_open = false;
                    if let Some(m) = mode {
                        this.random_look(&hero, m, cx);
                    } else if let Some(set) = this.items.as_ref().and_then(|d| {
                        let mut dice = dice();
                        // another than the one tried on now, when the hero has another
                        let draw = |_| random_set(d, &hero, &mut dice);
                        let mut drawn: Vec<_> = (0..8).filter_map(draw).collect();
                        let at = drawn.iter().position(|s| Some(&s.id) != this.items_ui.staged_set.as_ref()).unwrap_or(0);
                        (!drawn.is_empty()).then(|| drawn.swap_remove(at))
                    }) {
                        this.stage_set(&set.id, cx);
                    }
                    cx.notify();
                }))
            }));
        }
        // the button is at the window's bottom: the menu opens upwards
        let at = anchored().anchor(gpui::Anchor::BottomLeft).snap_to_window_with_margin(px(8.));
        deferred(at.child(hung(list, |this, _| this.items_ui.random_open = false, cx))).with_priority(2).into_any_element()
    }

    pub(super) fn ward_looks(&mut self, hero: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let worn = self.worn_now(hero);
        let looks = self.looks_of(hero);
        let can_save =
            self.busy_item.is_none() && !worn.is_empty() && !looks.iter().any(|l| look_is_on(l, &worn));
        let key = hero.to_string();
        let save = btn("lookSave", Btn::Plain, Size::Sm, Some("bookmark_add"), L!("Сохранить надетое"))
            .when(!can_save, |d| d.opacity(0.45))
            .when(can_save, |d| d.on_click(cx.listener(move |this, _, window, cx| this.save_look(&key, window, cx))));
        let group = hero_group_of(&self.hero_key(hero));
        let every: Vec<String> = looks.iter().filter_map(|l| l["id"].as_str().map(str::to_string)).collect();
        // a narrow window has no room for all three beside the title: they wrap
        let mut actions = div().flex_1().min_w_0().flex().flex_wrap().items_center().justify_end().gap_2().child(save);
        if !looks.is_empty() {
            let hint = if self.shuffle.by_button {
                L!("После каждого «Перемешать» на герое будет другой образ из списка")
            } else {
                L!("После каждого закрытия Dota на герое будет другой образ из списка")
            };
            actions = actions
                .children(self.shuffle_all_button(&group, every, false, cx))
                .child(self.shuffle_switch(&group, hint, false, cx));
        }
        let head = div().flex().items_center().gap_3().child(pane_title(L!("Мои образы")).flex_none()).child(actions);
        let body: AnyElement = if looks.is_empty() {
            let words = L!("Собери героя и сохрани: потом образ надевается одним нажатием, а остальное снимается.");
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(48.))
                .gap_3()
                .text_size(px(TEXT_SM))
                .text_color(muted())
                .child(icon("bookmarks", 48.).text_color(faint()))
                .child(div().max_w(px(380.)).text_center().child(words))
                .into_any_element()
        } else {
            let (cols, card_w) = columns(width - 8., LOOK_MIN, GRID_GAP);
            let cards = looks.iter().map(|l| self.look_card(hero, l, look_is_on(l, &worn), card_w, cx)).collect();
            div()
                .id("lookGrid")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .lit_room()
                .pb_4()
                .child(rows_of(cards, cols, GRID_GAP))
                .into_any_element()
        };
        div().flex_1().min_h_0().flex().flex_col().gap_3().child(head).child(body).into_any_element()
    }

    /// `.look-card`: its first four items, its name, and what can be done with it.
    fn look_card(&mut self, hero: &str, look: &Value, on: bool, w: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = look["id"].as_str().unwrap_or("").to_string();
        let name = look["name"].as_str().unwrap_or("").to_string();
        let picks = look["picks"].clone();
        let names: Vec<String> =
            picks.as_array().into_iter().flatten().filter_map(|p| p["name"].as_str().map(str::to_string)).collect();
        let shown = names.len().min(4);
        let (across, down) = (if shown < 2 { 1. } else { 2. }, if shown > 2 { 2. } else { 1. });
        let media_h = (w * 10. / 16.).floor();
        let tiles: Vec<AnyElement> = names
            .iter()
            .take(4)
            .map(|n| {
                let pic = match self.item_icon(n, cx) {
                    Some(p) => crate::cover_of(Some(p), gpui::Corners::all(px(0.))),
                    None => noimg("checkroom"),
                };
                div()
                    .w(px((w - 2. - (across - 1.)) / across))
                    .h(px((media_h - (down - 1.)) / down))
                    .overflow_hidden()
                    .bg(bg_elev())
                    .child(pic)
                    .into_any_element()
            })
            .collect();
        let count = format!(
            "{} {}",
            names.len(),
            crate::i18n::plural(names.len() as i64, "предмет", "предмета", "предметов")
        );
        let small = |glyph: &'static str, what: &str| {
            div()
                .id(SharedString::from(format!("{what}-{id}")))
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_color(muted())
                .cursor_pointer()
                .hover(|s| s.text_color(text())).lit(surface_hover(), None)
                .child(icon(glyph, 16.))
        };
        let (of, old) = (id.clone(), name.clone());
        let rename = small("edit", "look-edit")
            .on_click(cx.listener(move |this, _, window, cx| this.rename_look(of.clone(), old.clone(), window, cx)));
        let (of, old) = (id.clone(), name.clone());
        let delete = small("delete", "look-del")
            .on_click(cx.listener(move |this, _, window, cx| this.delete_look(of.clone(), old.clone(), window, cx)));
        let wear: AnyElement = if on && self.hero_held(hero) {
            Worn::Held.mark().text_size(px(TEXT_SM)).text_color(held_colour()).into_any_element()
        } else if on {
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(installed())
                .child(icon("check", 16.))
                .child(L!("Надет"))
                .into_any_element()
        } else {
            let busy = self.busy_item.is_some();
            let (hero, look_name) = (hero.to_string(), name.clone());
            let wear = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                let name = look_name.clone();
                let done = move |applied, all| {
                    if applied == all { L!("Надето: {0}", name) } else { L!("Надето {0} из {1}", applied, all) }
                };
                this.wear_look(&hero, picks.clone(), done, cx);
            });
            btn(SharedString::from(format!("look-wear-{id}")), Btn::Primary, Size::Sm, None, L!("Надеть"))
                .when(busy, |d| d.opacity(0.45))
                .when(!busy, |d| d.on_click(wear))
                .into_any_element()
        };
        let on_list = self.shuffle.groups.has(&hero_group_of(&self.hero_key(hero)), &id);
        let flag = self
            .shuffle_toggle(hero_group_of(&self.hero_key(hero)), id.clone(), cx)
            .when(!on_list, |d| d.hover(|s| s.text_color(text())).lit(surface_hover(), None))
            .child(icon("shuffle", 16.));
        let buttons = div().mt_2().flex().items_center().gap_1().child(wear).child(div().flex_1());
        div()
            .w(px(w))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(if on { installed() } else { border() })
            .child(div().h(px(media_h)).flex_none().flex().flex_wrap().gap(px(1.)).bg(border()).children(tiles))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).truncate().child(name))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(count))
                    .child(buttons.child(flag).child(rename).child(delete)),
            )
            .into_any_element()
    }
}
