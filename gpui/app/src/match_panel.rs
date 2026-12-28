//! Match mode's window over the status bar (MatchDialog.tsx). It says what to do now and nothing
//! else: off, what the mode is for; on with Dota closed, who the player will play; on with Dota
//! open, what it waits for or the restart. What the mode does is in mm-core schema/match_hold.rs:
//! only the item builder's hero looks are held back, never the catalog's mods.

use gpui::{div, img, prelude::*, px, AnyElement, ClipboardItem, Context, Div, FontWeight, MouseDownEvent, ObjectFit, Stateful};
use serde_json::json;

use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::match_pill::{self, Act, Flag, Pill, MAX_PLAN};
use crate::pages::widgets::{btn, tile, Btn, Size};
use crate::theme::*;
use crate::{Shell, L};

/// The launch option Dota needs to report the match.
const LAUNCH_FLAG: &str = "-gamestateintegration";
/// The heroes of the picture that explains the mode; the first is the player's.
const EXAMPLE: [&str; 5] = ["juggernaut", "luna", "axe", "lina", "pudge"];

fn note(words: impl Into<gpui::SharedString>) -> Div {
    div().text_color(muted()).line_height(gpui::relative(1.5)).child(words.into())
}

fn strong(words: impl Into<gpui::SharedString>) -> Div {
    div().text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).line_height(gpui::relative(1.35)).child(words.into())
}

/// A glyph and a line beside it.
fn marked(glyph: &str, colour: gpui::Rgba, words: String) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .line_height(gpui::relative(1.45))
        .child(div().mt(px(1.)).flex_none().child(icon(glyph, 17.).text_color(colour)))
        .child(div().flex_1().min_w_0().text_color(muted()).child(words))
}

/// The one thing to do now.
fn card(loud: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(16.))
        .rounded(px(RADIUS_MD))
        .border_1()
        .map(|d| if loud { d.bg(alpha(primary(), 0.12)).border_color(alpha(primary(), 0.4)) } else { d.bg(surface()).border_color(border()) })
}

fn step(n: usize, words: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .size(px(22.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(alpha(primary(), 0.18))
                .text_color(primary())
                .text_size(px(TEXT_XS))
                .font_weight(FontWeight::BOLD)
                .child(n.to_string()),
        )
        .child(div().flex_1().min_w_0().line_height(gpui::relative(1.4)).child(words))
}

/// The frame of a window hung over the status bar, above the button it opens from: a lit edge, a
/// head with its name, and what is under it.
pub(crate) fn bar_window(id: &'static str, width: f32, glyph: &str, title: String, about: String, body: AnyElement) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .bottom(px(34. + 8.))
        .right_0()
        .w(px(width))
        .occlude()
        .p(px(1.5))
        .rounded(px(RADIUS_LG))
        .bg(gpui::linear_gradient(135., gpui::linear_color_stop(primary(), 0.), gpui::linear_color_stop(alpha(accent(), 0.35), 1.)))
        .shadow(vec![light_of(shadow_ink(0.6), 0., 16., 48.), light_of(alpha(primary(), 0.22), 0., 0., 50.)])
        .text_size(px(TEXT_SM))
        .text_color(text())
        .child(
            div()
                .flex()
                .flex_col()
                .rounded(px(RADIUS_LG - 1.5))
                .bg(surface_solid())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .px(px(20.))
                        .py(px(14.))
                        .rounded_t(px(RADIUS_LG - 1.5))
                        .border_b_1()
                        .border_color(alpha(primary(), 0.25))
                        .bg(gpui::linear_gradient(100., gpui::linear_color_stop(alpha(primary(), 0.26), 0.), gpui::linear_color_stop(alpha(accent(), 0.05), 1.)))
                        .child(tile(glyph, 40., primary()))
                        .child(
                            div()
                                .child(div().font_weight(FontWeight::BOLD).font_family(HEAD).text_size(px(TEXT_LG)).line_height(gpui::relative(1.3)).child(title))
                                .child(note(about)),
                        ),
                )
                .child(body),
        )
}

/// A switch with what it does under its name; the caller gives it its press.
pub(crate) fn switch_row(id: &'static str, title: String, about: String, on: bool, ready: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(14.))
        .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).child(title)).child(note(about).text_size(px(TEXT_XS))))
        .child(toggle(on))
        .when(!ready, |d| d.opacity(0.5))
        .when(ready, |d| d.cursor_pointer())
}

/// Over the panel's body: the title bar, the panel's header and the gaps.
const ABOVE_BODY: f32 = 48. + 72. + 8. + 8.;

impl Shell {
    pub fn match_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64);
        let waits = match_pill::waits(&self.match_now, now);
        let pill = match_pill::pill(&self.match_now);
        let running = self.match_now.said["dotaRunning"] == true;
        let mut parts: Vec<AnyElement> = if !self.match_now.on {
            self.match_off(cx)
        } else if running || pill.busy || pill.action.is_some() {
            vec![self.match_in_dota(&pill, cx)]
        } else {
            self.match_plan(cx)
        };
        // detection could not be set up: the hero will not be seen
        if let Some(e) = self.match_now.said["error"].as_str().filter(|e| self.match_now.on && !e.is_empty()) {
            parts.push(marked("warning", warning(), e.to_string()).into_any_element());
        }
        parts.extend(waits.into_iter().map(|w| marked("timer", muted(), w).into_any_element()));
        if self.match_now.on {
            parts.push(self.match_extras(cx));
        }
        let at = self.match_ui.at.clone();
        // fifteen heroes are taller than a small window: what is under the header scrolls then
        let room = (f32::from(at.get().top()) - ABOVE_BODY).max(200.);
        let body = div()
            .id("matchBody")
            .max_h(px(room))
            .overflow_y_scroll()
            .child(div().flex().flex_col().gap(px(14.)).px(px(20.)).py(px(18.)).children(parts));
        bar_window("matchDialog", 440., "swords", L!("Матч-режим"), L!("Твои образы только на твоём герое"), body.into_any_element())
            // a click beside it closes it; one on the pill is the pill's own
            .on_mouse_down_out(cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if !at.get().contains(&e.position) {
                    this.open_match_dialog(false, cx);
                }
            }))
            .child(crate::pages::widgets::shuts_on_scroll(|this, cx| this.open_match_dialog(false, cx), cx))
            .into_any_element()
    }

    /// Off: the same five heroes without the mode and with it, and the button.
    fn match_off(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let row = |this: &mut Self, title: String, with: bool, cx: &mut Context<Self>| {
            let faces: Vec<_> = EXAMPLE
                .iter()
                .enumerate()
                .map(|(i, hero)| {
                    let (face, dressed) = (this.portrait(hero, cx), !with || i == 0);
                    div()
                        .relative()
                        .w(px(34.))
                        .h(px(46.))
                        .rounded(px(RADIUS_XS))
                        .border_2()
                        .border_color(if dressed { primary() } else { border() })
                        .bg(surface())
                        .children(face.map(|p| img(p).size_full().rounded(px(RADIUS_XS - 2.)).object_fit(ObjectFit::Cover).when(!dressed, |d| d.opacity(0.55))))
                        .when(dressed, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom(px(-6.))
                                    .right(px(-6.))
                                    .size(px(18.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(primary())
                                    .child(icon("checkroom", 12.).text_color(on_primary())),
                            )
                        })
                })
                .collect();
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().w(px(130.)).font_weight(FontWeight::SEMIBOLD).when(!with, |d| d.text_color(muted())).child(title))
                .child(div().flex().gap(px(11.)).children(faces))
        };
        let picture = card(false)
            .gap(px(18.))
            .pb(px(20.))
            .child(row(self, L!("Обычно"), false, cx))
            .child(row(self, L!("С матч-режимом"), true, cx))
            .into_any_element();
        let busy = self.match_ui.busy;
        vec![
            div()
                .line_height(gpui::relative(1.5))
                .child(L!("Образ из «Предметов» видишь на каждом, кто взял этого героя, даже на чужом игроке. Матч-режим оставит его только тебе, а остальных покажет в их собственных вещах."))
                .into_any_element(),
            picture,
            note(L!("Моды из каталога, курьер, варды и HUD не меняются.")).into_any_element(),
            btn("matchTurnOn", Btn::Primary, Size::Md, Some("swords"), L!("Включить матч-режим"))
                .when(busy, |b| b.opacity(0.5))
                .when(!busy, |b| b.on_click(cx.listener(|this, _, _, cx| this.match_run("match:setEnabled", json!(true), cx))))
                .into_any_element(),
        ]
    }

    /// On, with Dota closed: up to five heroes the player may play, or the draft.
    fn match_plan(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let names = self.match_now.names("appliedNames", "appliedName");
        let heroes: Vec<(String, String)> =
            self.match_now.applied.iter().enumerate().map(|(i, id)| (id.clone(), names.get(i).unwrap_or(id).clone())).collect();
        let ready = self.match_now.can_plan() && !self.match_ui.busy;
        if heroes.is_empty() {
            let choose = btn("matchPlanChoose", Btn::Primary, Size::Md, Some("ads_click"), L!("Выбрать героя"))
                .when(!ready, |b| b.opacity(0.5))
                .when(ready, |b| b.on_click(cx.listener(|this, _, _, cx| this.set_choosing(true, cx))));
            let now = card(true)
                .child(strong(L!("Знаешь, за кого будешь играть?")))
                .child(note(L!("Выбери героя и нажми «Играть». Перезапускать Доту потом не придётся.")))
                .child(div().flex().child(choose));
            let later = card(false)
                .child(strong(L!("Решишь уже в игре?")))
                .child(note(L!("Просто запусти Доту. Когда возьмёшь героя, внизу появится кнопка «Перезапустить и играть».")));
            return vec![now.into_any_element(), later.into_any_element()];
        }
        let (full, several) = (heroes.len() >= MAX_PLAN, heroes.len() > 1);
        let mut pills: Vec<AnyElement> = vec![];
        for (id, name) in heroes {
            let face = self.portrait(&id, cx);
            pills.push(
                div()
                    .h(px(34.))
                    .pl(px(6.))
                    .pr(px(5.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(border_strong())
                    .bg(surface_hover())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match face {
                        Some(p) => img(p).h(px(24.)).w(px(17.)).rounded(px(4.)).into_any_element(),
                        None => icon("person", 18.).text_color(faint()).into_any_element(),
                    })
                    .child(div().max_w(px(130.)).truncate().child(name))
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("plan-out-{id}")))
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .text_color(muted())
                            .child(icon("close", 15.))
                            .when(!ready, |d| d.opacity(0.45))
                            .when(ready, |d| {
                                d.cursor_pointer().hover(|s| s.text_color(danger())).lit(alpha(danger(), 0.14), None).on_click(cx.listener(move |this, _, _, cx| {
                                    let left: Vec<String> = this.match_now.applied.iter().filter(|h| **h != id).cloned().collect();
                                    this.match_run("match:plan", json!(left), cx);
                                }))
                            }),
                    )
                    .into_any_element(),
            );
        }
        if !full {
            pills.push(
                btn("matchPlanChoose", Btn::Ghost, Size::Sm, Some("add"), L!("Ещё герой"))
                    .when(!ready, |b| b.opacity(0.5))
                    .when(ready, |b| b.on_click(cx.listener(|this, _, _, cx| this.set_choosing(true, cx))))
                    .into_any_element(),
            );
        }
        let one = card(true)
            .child(strong(L!("Играешь за")))
            .child(div().flex().flex_wrap().items_center().gap(px(8.)).children(pills))
            .child(note(if several {
                L!("Нажми «Играть»: в игре будут образы только этих героев. Закроешь Доту, и вернутся все.")
            } else {
                L!("Нажми «Играть»: в игре будет образ только этого героя. Закроешь Доту, и вернутся все.")
            }));
        vec![one.into_any_element(), self.match_stock(cx)]
    }

    /// On, with Dota open or a restart under way: what it waits for, or the button.
    fn match_in_dota(&mut self, pill: &Pill, cx: &mut Context<Self>) -> AnyElement {
        let said = &self.match_now.said;
        let word = |k: &str| said[k].as_str().filter(|w| !w.is_empty()).map(str::to_string);
        let named = word("heroName").filter(|_| said["heard"] == true);
        let mine = match_pill::compact(&self.match_now.names("appliedNames", "appliedName"));
        let face = pill.hero.clone().and_then(|h| self.portrait(&h, cx));
        let head = |ic: &str, colour: gpui::Rgba, title: String| {
            let mark = match face.clone() {
                Some(p) => img(p).h(px(46.)).w(px(34.)).flex_none().rounded(px(RADIUS_XS)).object_fit(ObjectFit::Cover).into_any_element(),
                None => tile(ic, 38., colour).into_any_element(),
            };
            div().flex().items_center().gap(px(12.)).child(mark).child(strong(title).flex_1().min_w_0())
        };
        let busy = self.match_ui.busy;
        let button = pill.action.clone().map(|(act, label, why)| {
            let ic = if act == Act::Force { "cancel" } else { "restart_alt" };
            let b = btn("matchDialogAct", Btn::Primary, Size::Md, Some(ic), label.clone());
            div().flex().child(b.when(busy, |b| b.opacity(0.5)).when(!busy, |b| {
                b.on_click(cx.listener(move |this, _, _, cx| {
                    this.open_match_dialog(false, cx);
                    this.match_act(act, label.clone(), why.clone(), cx);
                }))
            }))
        });
        if pill.busy {
            return card(false).child(head("progress_activity", primary(), pill.text.clone())).into_any_element();
        }
        if matches!(pill.action, Some((Act::Force, ..))) {
            return card(true).child(head("warning", warning(), pill.warn.clone().unwrap_or_default())).children(button).into_any_element();
        }
        match (named, button) {
            (Some(hero), Some(button)) => card(true)
                .child(head("person", primary(), L!("Твой герой: {0}", hero)))
                .child(note(L!("Дота перезапустится, и образы останутся только на нём. Потом нажми в Доте «Переподключиться».")))
                .child(marked("warning", warning(), L!("Не тяни: пока Дота перезапускается, матч идёт.")))
                .child(button),
            // switched on under a running Dota, which has not read of it
            (None, Some(button)) => card(true)
                .child(head("restart_alt", primary(), L!("Перезапусти Доту один раз")))
                .child(note(L!("Она запустилась до того, как ты включил матч-режим, и не сообщит, какого героя ты взял. Если матч уже идёт, потом нажми «Переподключиться».")))
                .child(button),
            _ if pill.done => card(false)
                .child(head("check_circle", success(), L!("Готово: {0}", mine)))
                .child(note(L!("На остальных героях твоих образов сейчас нет. Закроешь Доту, и они вернутся."))),
            (Some(hero), None) => card(false)
                .child(head("check_circle", success(), L!("Твой герой: {0}", hero)))
                .child(note(L!("Перезапускать не нужно: других героев ты не одевал."))),
            (None, None) => card(false)
                .child(head("hourglass_empty", primary(), L!("Жду, когда ты возьмёшь героя")))
                .child(step(1, L!("Возьми героя в Доте")))
                .child(step(2, L!("Нажми здесь «Перезапустить и играть»")))
                .child(step(3, L!("В Доте нажми «Переподключиться»"))),
        }
        .into_any_element()
    }

    /// A switch with what it does under its name.
    fn match_switch(&self, title: String, about: String, on: bool, ready: bool, channel: &'static str, cx: &mut Context<Self>) -> Div {
        div().child(
            switch_row(channel, title, about, on, ready)
                .when(ready, |d| d.on_click(cx.listener(move |this, _, _, cx| this.match_run(channel, json!(!on), cx)))),
        )
    }

    /// While a plan is on, every other hero in the game's own items, dressed ones too.
    fn match_stock(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let said = &self.match_now.said;
        let (wanted, table) = (said["planStockOthers"] == true, said["schemaPatch"] != false);
        let ready = !self.match_ui.busy && said["step"].is_null();
        self.match_switch(
            L!("Остальные без косметики"),
            L!("Другие герои в стандартных вещах Доты"),
            wanted,
            ready,
            "match:setPlanStock",
            cx,
        )
        .when(wanted && !table, |d| d.child(marked("warning", warning(), L!("Для этого нужна включённая «Таблица предметов» в настройках.")).mt(px(8.))))
        .into_any_element()
    }

    /// The reminder over the game, and the launch option for a Dota that says nothing.
    fn match_extras(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // on Windows it is a reminder, which shows over any game and through Do not disturb
        let about = if cfg!(windows) {
            L!("Уведомление поверх Доты, когда возьмёшь героя")
        } else {
            L!("Уведомление, когда возьмёшь героя. Видно, если Дота в окне без рамки, а «Не беспокоить» выключен")
        };
        let wanted = self.match_now.said["notify"] == true;
        let remind = self.match_switch(L!("Напомнить о перезапуске"), about, wanted, true, "match:setNotify", cx);
        let silent = self.match_now.said["silent"] == true && self.match_now.said["heard"] != true;
        let open = silent != self.match_ui.unfolded;
        let help = div()
            .id("matchHelp")
            .flex()
            .items_center()
            .gap(px(4.))
            .text_color(if silent { warning() } else { muted() })
            .cursor_pointer()
            .hover(|s| s.text_color(text()))
            .child(crate::pages::widgets::chevron(open, -1., 0., 18., if silent { warning() } else { muted() }))
            .child(L!("Приложение не видит твоего героя?"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.match_ui.unfolded = !this.match_ui.unfolded;
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .pt(px(14.))
            .border_t_1()
            .border_color(border())
            .child(remind)
            .child(div().flex().flex_col().gap(px(10.)).child(help).when(open, |d| d.child(self.match_flag(cx))))
            .into_any_element()
    }

    /// The launch option: one click copies it and opens Steam's page for it.
    fn match_flag(&self, cx: &mut Context<Self>) -> Div {
        if match_pill::launch_flag(&self.match_now) == Some(Flag::Found) {
            return marked("check_circle", success(), L!("Нужный параметр запуска уже стоит. Перезапусти Доту."));
        }
        let copy = btn("matchFlag", Btn::Plain, Size::Sm, Some("content_copy"), L!("Скопировать и открыть Steam")).on_click(cx.listener(|this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(LAUNCH_FLAG.into()));
            this.toast(L!("Скопировано: {0}. Вставь в параметры запуска Dota 2.", LAUNCH_FLAG), ToastKind::Ok, cx);
            this.call("game:steamProperties", vec![], cx, |_, _, _| {});
        }));
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(note(L!("Добавь Доте в Steam этот параметр и перезапусти её:")))
            .child(div().flex().child(div().px(px(10.)).py(px(4.)).rounded(px(RADIUS_XS)).bg(surface_hover()).font_family(mono()).child(LAUNCH_FLAG)))
            .child(div().flex().child(copy))
    }
}
