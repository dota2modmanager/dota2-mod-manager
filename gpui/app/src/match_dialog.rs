//! Match mode in the window (renderer/shell/MatchPill.tsx, MatchDialog.tsx): the status bar's pill with
//! what it is doing, its button and its switch, and the dialog the words open. "Plan to play as" lets
//! the player name their heroes before Dota starts, in the Hero builder's grid (views/item-hub.ts).
//!
//! The switch of the system notification is not here: this window has none to show yet.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    canvas, deferred, div, img, prelude::*, px, AnyElement, Bounds, ClipboardItem, Context, Div, FontWeight, MouseDownEvent,
    Pixels, Stateful, Window,
};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::match_pill::{self, Act, Flag, MAX_PLAN};
use crate::match_state::{short, MatchState};
use crate::theme::*;
use crate::{kept, Page, Shell, L};

/// The launch option Dota needs to report the match.
const LAUNCH_FLAG: &str = "-gamestateintegration";
/// Steam's launch options are read again this often while the dialog is open, in the clock's ticks.
const FLAG_EVERY: u32 = 3;

#[derive(Default)]
pub struct MatchUi {
    pub open: bool,
    open_gen: u64,
    busy: bool,
    /// "Plan to play as" says "New" while this opening of the dialog lasts
    plan_fresh: bool,
    /// the match notification brought the window here for the restart button
    called: bool,
    /// the dialog's sections opened by the player, kept while the app runs
    unfolded: HashSet<&'static str>,
    /// where the pill was last drawn: a click on it is not one beside the dialog
    at: Rc<Cell<Bounds<Pixels>>>,
    /// the player is picking the hero they will play, in the hub's grid, and what they had typed there
    pub choosing: bool,
    own_search: String,
}

/// What hovering a control says while match mode is off.
fn note(words: impl Into<gpui::SharedString>) -> Div {
    div().text_color(muted()).line_height(gpui::relative(1.45)).child(words.into())
}

/// `.md-warn`, `.md-tip`, `.md-ok`, `.md-timer`: a glyph and a line beside it.
fn marked(glyph: &str, colour: gpui::Rgba, words: String, text_colour: gpui::Rgba) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .line_height(gpui::relative(1.45))
        .text_color(text_colour)
        .child(div().mt(px(1.)).child(icon(glyph, 18.).text_color(colour)))
        .child(div().flex_1().min_w_0().child(words))
}

/// A section of the dialog: a line above it.
fn section() -> Div {
    div().flex().flex_col().gap_2().pt_3().border_t_1().border_color(border())
}

/// `.md-plan-btn`, `.md-flag-pill`
fn small_pill(id: &'static str, off: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px_3()
        .min_w_0()
        .flex()
        .items_center()
        .gap_1()
        .rounded_full()
        .border_1()
        .border_color(border_strong())
        .bg(surface_hover())
        .text_color(text())
        .when(off, |d| d.opacity(0.5))
        .when(!off, |d| d.cursor_pointer().hover(|s| s.border_color(primary())))
}

impl Shell {
    /// What the core says of match mode, asked for or told.
    pub fn match_said(&mut self, v: &Value, cx: &mut Context<Self>) {
        self.match_ui.called = false;
        self.match_now = MatchState::from(v);
        // a hero is chosen with Dota closed and match mode on
        if self.match_ui.choosing && !self.match_now.can_plan() {
            self.set_choosing(false, cx);
        }
    }

    /// With `check`, Steam's launch options are read again.
    pub fn refresh_match(&mut self, check: bool, cx: &mut Context<Self>) {
        self.call("match:state", vec![json!(check)], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.match_said(&v, cx);
            }
        });
    }

    fn match_run(&mut self, channel: &'static str, arg: Value, cx: &mut Context<Self>) {
        self.match_ui.busy = true;
        self.call(channel, vec![arg], cx, |this, r, cx| {
            this.match_ui.busy = false;
            match r {
                // the answer is the state itself beside `ok`
                Ok(v) if v.get("on").is_some() => this.match_said(&v, cx),
                Ok(_) => {}
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
        cx.notify();
    }

    pub fn open_match_dialog(&mut self, open: bool, cx: &mut Context<Self>) {
        if open == self.match_ui.open {
            return;
        }
        self.match_ui.open = open;
        if open {
            // new until the dialog that holds it was opened once (shell/match-new.ts)
            self.match_ui.plan_fresh = !self.kept.flag(kept::PLAN_SEEN);
            self.kept.set(kept::PLAN_SEEN, json!(true));
        }
        self.match_ui.open_gen = self.match_ui.open_gen.wrapping_add(1);
        let seq = self.match_ui.open_gen;
        cx.notify();
        if !open {
            return;
        }
        // its countdowns, and the flag: a player adding it in Steam sees the line turn by itself
        cx.spawn(async move |this, cx| {
            for tick in 0u32.. {
                let alive = this.update(cx, |this, cx| {
                    let active = this.match_ui.open && this.match_ui.open_gen == seq;
                    if active {
                        if this.match_now.on && tick % FLAG_EVERY == 0 {
                            this.refresh_match(true, cx);
                        }
                        cx.notify();
                    }
                    active
                });
                if !alive.unwrap_or(false) {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
    }

    /// Restart & play closes the game and the player has to reconnect, so it asks first.
    fn match_act(&mut self, act: Act, label: String, why: String, cx: &mut Context<Self>) {
        if act == Act::Force {
            return self.match_run("match:restart", json!(true), cx);
        }
        let words = format!("{why} {}", L!("Перезапуск занимает время, можно потерять игровое время."));
        self.dialog =
            Some(Dialog::confirm(words, label, false, |this, cx| this.match_run("match:restart", json!(false), cx)));
        cx.notify();
    }

    /// The match notification was used (MatchPill.tsx onFocusRestart): its button presses Restart &
    /// play, when that is on offer, and the same question is asked, not a second time over one already
    /// open; a click elsewhere on it only marks the button until the next change.
    pub fn restart_called(&mut self, press: bool, cx: &mut Context<Self>) {
        self.match_ui.called = true;
        cx.notify();
        if !press || self.master_off || self.match_ui.busy || self.dialog.is_some() {
            return;
        }
        if let Some((Act::Restart, label, why)) = match_pill::pill(&self.match_now).action {
            self.match_act(Act::Restart, label, why, cx);
        }
    }

    /// "Plan to play as": the hub's grid opens for the player to pick the hero in. Their own search and
    /// "worn" chip wait, and are as they were once it is over (catalog/builder/choose.ts).
    pub fn set_choosing(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.match_ui.choosing == on {
            return;
        }
        self.match_ui.choosing = on;
        let own = if on {
            self.open_match_dialog(false, cx);
            self.modal = None;
            self.items_hero = None;
            self.paint.hero = None;
            self.paint.picker = None;
            self.items_ui.world = None;
            self.page = Page::Items;
            self.match_ui.own_search = self.items_query.clone();
            String::new()
        } else {
            std::mem::take(&mut self.match_ui.own_search)
        };
        self.items_input.update(cx, |input, cx| input.set_text(&own, cx));
        cx.notify();
    }

    /// The hero picked in the grid joins the plan, up to five; a narrowing that came from Restart &
    /// play is not a plan and is replaced.
    pub fn plan_hero(&mut self, id: &str, cx: &mut Context<Self>) {
        self.set_choosing(false, cx);
        let now = &self.match_now;
        let mut heroes = if now.said["planned"] == true { now.applied.clone() } else { vec![] };
        let hero = short(id);
        if !heroes.contains(&hero) && heroes.len() < MAX_PLAN {
            heroes.push(hero);
            self.match_run("match:plan", json!(heroes), cx);
        }
    }

    /// The status bar's group: the words, the button when there is one, the switch.
    pub fn match_pill(&mut self, cx: &mut Context<Self>) -> Div {
        let mut m = match_pill::pill(&self.match_now);
        let mods_off = self.master_off;
        let plan_new = !self.kept.flag(kept::PLAN_SEEN);
        // with the plan still new, the switch opens the dialog that holds it before it turns on
        m.explain |= plan_new && !m.on;
        let open = self.match_ui.open;
        let face = m.hero.as_deref().and_then(|h| self.portrait(h, cx));
        let part = |id: &'static str| {
            div()
                .id(id)
                .h_full()
                .px_4()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                // GPUI clips the group to its box, not its round ends
                .rounded_full()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .when(!mods_off, |d| d.cursor_pointer().hover(|s| s.bg(surface_hover()).text_color(text())))
        };
        let line = || div().w(px(1.)).flex_none().bg(border());
        let words = (m.on || !m.text.is_empty()).then(|| {
            part("matchStatus")
                .max_w(px(280.))
                .when(!m.pending && !m.busy, |d| d.text_color(text()))
                .children(face.map(|p| img(p).h(px(22.)).w(px(15.)).flex_none().rounded(px(4.)).when(m.ended, |d| d.grayscale(true).opacity(0.7))))
                .when(m.done, |d| d.child(icon("check_circle", 16.).text_color(success())))
                .child(div().min_w_0().truncate().child(m.text.clone()))
                .when(m.warn.is_some(), |d| d.child(icon("warning", 18.).text_color(warning())))
                .child(icon(if open { "expand_more" } else { "expand_less" }, 17.).text_color(faint()))
                .when(!mods_off, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_match_dialog(!open, cx))))
        });
        let busy = self.match_ui.busy;
        let action = m.action.clone().map(|(act, label, why)| {
            let (glyph, colour) = if act == Act::Force { ("cancel", warning()) } else { ("restart_alt", primary()) };
            part("matchAction")
                .text_color(colour)
                .font_weight(FontWeight::BOLD)
                .gap_1()
                .when(self.match_ui.called, |d| d.bg(primary_dim()))
                .child(icon(glyph, 17.))
                .child(label.clone())
                .when(busy, |d| d.opacity(0.5))
                .when(!busy && !mods_off, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| this.match_act(act, label.clone(), why.clone(), cx)))
                })
        });
        let off = busy || m.busy || mods_off;
        let on = m.on;
        let switch = part("matchSwitch").child(L!("Матч-режим")).child(toggle(on)).when(busy || m.busy, |d| d.opacity(0.5)).when(!off, |d| {
            d.on_click(cx.listener(move |this, _, _, cx| {
                let (turn, show) = match_pill::switch_click(&m, this.match_ui.open);
                this.open_match_dialog(show, cx);
                if let Some(turn) = turn {
                    this.match_run("match:setEnabled", json!(turn), cx);
                }
            }))
        });
        let mut parts: Vec<AnyElement> = vec![];
        parts.extend(words.map(|w| w.into_any_element()));
        parts.extend(action.map(|a| a.into_any_element()));
        parts.push(switch.into_any_element());
        let mut group = div()
            .flex()
            .items_stretch()
            .h(px(34.))
            .rounded_full()
            .border_1()
            .border_color(border())
            .bg(surface())
            .overflow_hidden()
            .when(mods_off, |d| d.opacity(0.5));
        for (i, p) in parts.into_iter().enumerate() {
            group = group.when(i > 0, |d| d.child(line())).child(p);
        }
        let at = self.match_ui.at.clone();
        div()
            .relative()
            .child(group)
            .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| {}).absolute().size_full())
            // shell.css .match-new-dot
            .when(plan_new && !mods_off, |d| d.child(div().absolute().top(px(-3.)).right(px(-2.)).child(crate::chrome::new_dot())))
            .when(open && !mods_off, |d| d.child(deferred(self.match_dialog(cx)).with_priority(1)))
    }

    /// A section that folds: what it is for stays on its title line, its text is under it.
    fn match_fold(&self, key: &'static str, title: String, aside: AnyElement, below: Option<Div>, body: Vec<Div>, cx: &mut Context<Self>) -> Div {
        let open = self.match_ui.unfolded.contains(key);
        section()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .id(key)
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .font_weight(FontWeight::BOLD)
                            .child(icon(if open { "expand_more" } else { "chevron_right" }, 18.).text_color(muted()))
                            .child(div().min_w_0().child(title))
                            .when(key == "plan" && self.match_ui.plan_fresh, |d| d.child(crate::pages::widgets::new_tag().ml_1()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.match_ui.unfolded.remove(key) {
                                    this.match_ui.unfolded.insert(key);
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().flex().flex_none().items_center().gap_2().child(aside)),
            )
            .children(below)
            .when(open, |d| d.children(body))
    }

    fn match_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64);
        let waits = match_pill::waits(&self.match_now, now);
        let bold = |w: String| div().font_weight(FontWeight::BOLD).child(w);
        let steps = |path: String, words: String| div().line_height(gpui::relative(1.5)).child(format!("{path} {words}"));
        let at = self.match_ui.at.clone();
        div()
            .id("matchDialog")
            .absolute()
            .bottom(px(34. + 8.))
            .right_0()
            .w(px(420.))
            .occlude()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(border())
            .bg(surface_solid())
            .shadow(vec![shadow_of(shadow_ink(0.6), 0., 16., 48.)])
            .text_size(px(TEXT_SM))
            .text_color(text())
            // a click beside it closes it; one on the pill is the pill's own
            .on_mouse_down_out(cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if !at.get().contains(&e.position) {
                    this.open_match_dialog(false, cx);
                }
            }))
            .child(bold(L!("Матч-режим")).text_size(px(TEXT_BASE)))
            .child(note(L!("Образы остаются только у твоего героя.")))
            .child(bold(L!("Ничего не приостановлено, пока ты не выберешь героя: сейчас или во время драфта.")).line_height(gpui::relative(1.45)))
            .child(note(L!("Тогда все остальные герои в матче показывают свои внутриигровые предметы, то есть без модов.")))
            .when(!waits.is_empty(), |d| d.child(section().children(waits.into_iter().map(|w| marked("timer", muted(), w, muted())))))
            .child(
                section()
                    .child(bold(L!("Как это работает:")))
                    .child(steps(L!("Заранее:"), L!("Включи матч-режим → Выбери героя → Запусти Dota")))
                    .child(steps(L!("В драфте:"), L!("Включи матч-режим → Выбери героя → Перезапусти из приложения → Переподключись")))
                    .child(marked("warning", warning(), L!("Перезапуск занимает время, можно потерять игровое время."), warning()))
                    .child(marked("lightbulb", primary(), L!("Перезапускай сразу после выбора героя."), muted())),
            )
            .child(self.match_plan(cx))
            .child(self.match_plan_stock(cx))
            .child(self.match_notify(cx))
            .children(match_pill::launch_flag(&self.match_now).map(|f| self.match_flag(f, cx)))
            .into_any_element()
    }

    /// "Plan to play as": up to five heroes the player may play, named before Dota starts.
    fn match_plan(&mut self, cx: &mut Context<Self>) -> Div {
        let heroes: Vec<(String, String)> = {
            let names = self.match_now.names("appliedNames", "appliedName");
            let named = |i: usize, id: &String| names.get(i).unwrap_or(id).clone();
            self.match_now.applied.iter().enumerate().map(|(i, id)| (id.clone(), named(i, id))).collect()
        };
        let ready = self.match_now.can_plan() && !self.match_ui.busy;
        let full = heroes.len() >= MAX_PLAN;
        let (glyph, label) = match heroes.len() {
            0 => ("ads_click", L!("Выбрать героя")),
            n if full => ("add", format!("{n}/{MAX_PLAN}")),
            _ => ("add", L!("Добавить")),
        };
        let choose = small_pill("matchPlanChoose", !ready || full)
            .child(icon(glyph, 16.).text_color(muted()))
            .child(label)
            .when(ready && !full, |d| d.on_click(cx.listener(|this, _, _, cx| this.set_choosing(true, cx))));
        let clear = (!heroes.is_empty()).then(|| {
            small_pill("matchPlanClear", !ready)
                .w(px(28.))
                .px_0()
                .justify_center()
                .text_color(danger())
                .child(icon("close", 18.))
                .when(ready, |d| d.on_click(cx.listener(|this, _, _, cx| this.match_run("match:plan", json!([]), cx))))
        });
        let mut pills: Vec<AnyElement> = vec![];
        for (id, name) in &heroes {
            let face = self.portrait(id, cx);
            let gone = id.clone();
            pills.push(
                div()
                    .h(px(26.))
                    .pl(px(6.))
                    .pr_1()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded_full()
                    .border_1()
                    .border_color(border_strong())
                    .bg(surface_hover())
                    .text_size(px(TEXT_XS))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match face {
                        Some(p) => img(p).h(px(18.)).w(px(12.)).rounded(px(3.)).into_any_element(),
                        None => icon("person", 16.).text_color(faint()).into_any_element(),
                    })
                    .child(div().max_w(px(120.)).truncate().child(name.clone()))
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!("plan-out-{id}")))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .text_color(muted())
                            .child(icon("close", 14.))
                            .when(!ready, |d| d.opacity(0.45))
                            .when(ready, |d| {
                                d.cursor_pointer().hover(|s| s.text_color(danger()).bg(alpha(danger(), 0.14))).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let left: Vec<String> = this.match_now.applied.iter().filter(|h| **h != gone).cloned().collect();
                                        this.match_run("match:plan", json!(left), cx);
                                    },
                                ))
                            }),
                    )
                    .into_any_element(),
            );
        }
        let mut body = vec![note(L!(
            "Ставит на паузу надетые предметы всех остальных героев (до 5 выбранных), пока Dota не закроется или ты не сбросишь выбор."
        ))];
        if self.match_now.on && self.match_now.said["dotaRunning"] == true {
            body.push(marked("warning", warning(), L!("Закрой Dota, чтобы выбрать героя."), warning()));
        }
        let aside = div().flex().items_center().gap_2().child(choose).children(clear).into_any_element();
        let below = (!pills.is_empty()).then(|| div().flex().flex_wrap().gap_1().children(pills));
        self.match_fold("plan", L!("Планирую играть за"), aside, below, body, cx)
    }

    /// While a plan is on, every other hero in the game's own items, dressed ones too.
    fn match_plan_stock(&mut self, cx: &mut Context<Self>) -> Div {
        let on = self.match_now.on;
        let wanted = self.match_now.said["planStockOthers"] == true;
        let ready = on && !self.match_ui.busy && self.match_now.said["step"].is_null();
        let aside = div()
            .id("matchPlanStock")
            .py_1()
            .child(toggle(wanted))
            .when(!ready, |d| d.opacity(0.5))
            .when(ready, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if !wanted {
                        this.match_ui.unfolded.insert("stock");
                    }
                    this.match_run("match:setPlanStock", json!(!wanted), cx);
                }))
            })
            .into_any_element();
        let mut body = vec![note(L!(
            "Пока активен план, все герои кроме выбранных отображаются в стандартных предметах, даже те, кого ты одел в конструкторе."
        ))];
        if on && self.match_now.said["schemaPatch"] == false {
            let words = L!("Для этого нужна включённая «Таблица предметов» в настройках.");
            body.push(marked("warning", warning(), words, warning()));
        }
        self.match_fold("stock", L!("Остальные в стандартной косметике, включая моих одетых"), aside, None, body, cx)
    }

    /// The heads-up over the game once the hero is picked (match_note.rs). Off until the player turns it on.
    fn match_notify(&mut self, cx: &mut Context<Self>) -> Div {
        let on = self.match_now.on;
        let wanted = self.match_now.said["notify"] == true;
        let aside = div()
            .id("matchNotify")
            .py_1()
            .child(toggle(wanted))
            .when(!on, |d| d.opacity(0.5))
            .when(on, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if !wanted {
                        this.match_ui.unfolded.insert("notify");
                    }
                    this.match_run("match:setNotify", json!(!wanted), cx);
                }))
            })
            .into_any_element();
        let mut body = vec![note(L!("Говорит, когда выбран твой герой, чтобы перезапустить и играть, не следя за приложением."))];
        // on Windows it is a reminder, which shows over any game and through Do not disturb
        if !cfg!(windows) {
            body.push(note(L!("Чтобы уведомление показалось:")));
            body.push(marked("warning", warning(), L!("Запускай Dota в окне без рамки или в оконном режиме, не на весь экран."), muted()));
            body.push(marked("warning", warning(), L!("Держи режим «Не беспокоить» выключенным."), muted()));
        }
        self.match_fold("notify", L!("Уведомлять, когда выбран герой"), aside, None, body, cx)
    }

    /// The launch option Dota needs: one click copies it and opens Steam's page for it.
    fn match_flag(&mut self, flag: Flag, cx: &mut Context<Self>) -> Div {
        let off = flag == Flag::Off;
        let aside = small_pill("matchFlag", off)
            .gap_2()
            .child(div().font_family(MONO).text_size(px(TEXT_XS)).child(LAUNCH_FLAG))
            .child(icon("content_copy", 16.).text_color(muted()))
            .child(icon("open_in_new", 16.).text_color(muted()))
            .when(!off, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(LAUNCH_FLAG.into()));
                    this.toast(L!("Скопировано: {0}. Вставь в параметры запуска Dota 2.", LAUNCH_FLAG), ToastKind::Ok, cx);
                    this.call("game:steamProperties", vec![], cx, |_, _, _| {});
                }))
            })
            .into_any_element();
        let why = || {
            note(L!("Dota может сообщать о состоянии матча, только если в параметрах запуска есть следующий флаг. Если при запуске прямо из Steam приложение не распознаёт состояние матча, добавь его."))
        };
        let missing = || L!("Нет флага в параметрах запуска. Добавь его, только если состояние матча не распознаётся.");
        let body = match flag {
            Flag::Off => vec![why()],
            Flag::Missing => vec![why(), marked("warning", warning(), missing(), warning())],
            Flag::Found => vec![marked("check_circle", success(), L!("Флаг найден в параметрах запуска"), success())],
        };
        self.match_fold("flag", L!("Флаг параметра запуска"), aside, None, body, cx)
    }

    /// What the window itself tells: its coming back to the front, and Escape, which closes what is on
    /// top. A text field that has the key keeps it.
    pub fn follow_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::match_note::in_front(window.is_window_active());
        cx.observe_window_activation(window, |this, window, cx| {
            crate::match_note::in_front(window.is_window_active());
            // the player may have edited the launch options in Steam
            if window.is_window_active() && this.match_now.on {
                this.refresh_match(true, cx);
            }
        })
        .detach();
        cx.observe_keystrokes(|this, e, window, cx| {
            // ui/dialog.ts: a dialog has both keys, also from its own line to type in; elsewhere a
            // text field that used Escape keeps it
            let asking = this.dialog.is_some();
            match e.keystroke.key.as_str() {
                "escape" if !asking && this.close_clip(window, cx) => {}
                "escape" if asking || e.action.is_none() => this.escape(cx),
                "enter" if this.dialog.as_ref().is_some_and(|d| d.input.is_some()) => this.close_dialog(true, cx),
                _ => {}
            }
        })
        .detach();
    }

    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.close_dialog(false, cx);
        } else if self.event_escape() {
            // the gift on show closes (event_reveal.rs)
        } else if self.lib.menu.is_some() {
            // ui/menu.ts: Escape closes the row menu too
            self.lib.menu = None;
        } else if self.lib_overlay_open() {
            self.lib_close_overlay(cx);
        } else if self.profile.menu_open {
            // titlebar.ts: Escape closes the account menu
            self.profile.menu_open = false;
        } else if self.match_ui.open {
            self.open_match_dialog(false, cx);
        } else if self.help_open || self.open_dropdown.is_some() {
            self.help_open = false;
            self.open_dropdown = None;
        } else if self.creator_escape(cx) {
            // the author's desk closes on Escape
        } else if self.studio.tool.is_some() {
            self.studio_close(cx);
        } else if self.queue_escape() {
            // ui/queue.ts: Escape closes the install queue panel
        } else if self.modal.is_some() {
            self.close_mod(cx);
        } else if self.paint_escape(cx) {
            // the hero recolour window or its colour picker closes on Escape
        } else if self.items_hero.is_some() {
            self.close_hero(cx);
        } else if self.match_ui.choosing {
            self.set_choosing(false, cx);
        } else if self.page == crate::Page::MyMods && !self.lib.sel.is_empty() {
            self.lib.sel.clear();
            self.lib.anchor.clear();
        }
        cx.notify();
    }
}
