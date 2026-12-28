//! Match mode in the window (renderer/shell/MatchPill.tsx, MatchDialog.tsx): the status bar's pill with
//! what it is doing, its button and its switch, and what the dialog the words open (match_panel.rs) does. "Plan to play as" lets
//! the player name their heroes before Dota starts, in the Hero builder's grid (views/item-hub.ts).
//!
//! The switch of the system notification is not here: this window has none to show yet.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    canvas, deferred, div, img, prelude::*, px, AnyElement, Bounds, Context, Div, FontWeight,
    Pixels, Window,
};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::match_pill::{self, Act, MAX_PLAN};
use crate::match_state::{short, MatchState};
use crate::pages::widgets::Part;
use crate::theme::*;
use crate::{kept, Page, Shell, L};

/// Steam's launch options are read again this often while the dialog is open, in the clock's ticks.
const FLAG_EVERY: u32 = 3;

#[derive(Default)]
pub struct MatchUi {
    pub open: bool,
    open_gen: u64,
    pub busy: bool,
    /// the match notification brought the window here for the restart button
    called: bool,
    /// the help on a Dota that reports nothing, opened by the player
    pub unfolded: bool,
    /// a state put up to look at (ui_live.rs): the core's own waits
    #[cfg(feature = "ui-live")]
    pub posed: bool,
    /// where the pill was last drawn: a click on it is not one beside the dialog
    pub at: Rc<Cell<Bounds<Pixels>>>,
    /// the player is picking the hero they will play, in the hub's grid, and what they had typed there
    pub choosing: bool,
    own_search: String,
}

impl Shell {
    /// What the core says of match mode, asked for or told.
    pub fn match_said(&mut self, v: &Value, cx: &mut Context<Self>) {
        #[cfg(feature = "ui-live")]
        if self.match_ui.posed {
            return;
        }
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

    pub fn match_run(&mut self, channel: &'static str, arg: Value, cx: &mut Context<Self>) {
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
        if open
            && let Some(note) = self.off("match_mode")
        {
            self.toast(note, ToastKind::Info, cx);
            return;
        }
        if open == self.match_ui.open {
            return;
        }
        self.match_ui.open = open;
        if open {
            // one window over the status bar at a time
            self.shuffle_ui.open = false;
            // new until the dialog that holds it was opened once (shell/match-new.ts)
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
    pub fn match_act(&mut self, act: Act, label: String, why: String, cx: &mut Context<Self>) {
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
        // back to the window they came from, which says what is left to do
        self.open_match_dialog(true, cx);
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
        // the words, the button when there is something to press, and the switch
        let told = m.on || !m.text.is_empty();
        let n = 1 + usize::from(told) + usize::from(m.action.is_some());
        let part = |id: &'static str, nth: usize| {
            let end = Part::of(nth, n);
            // GPUI clips the group to its box, not its round ends
            end.round(div())
                .id(id)
                .relative()
                .h_full()
                .px_4()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted())
                .when(!mods_off, |d| d.cursor_pointer().hover(|s| s.text_color(text())).child(end.lit()))
        };
        let line = || div().w(px(1.)).flex_none().bg(border());
        let words = told.then(|| {
            part("matchStatus", 0)
                .max_w(px(280.))
                .flex_shrink(1.)
                .min_w(px(70.))
                .when(!m.pending && !m.busy, |d| d.text_color(text()))
                .children(face.map(|p| img(p).h(px(22.)).w(px(15.)).flex_none().rounded(px(4.)).when(m.ended, |d| d.grayscale(true).opacity(0.7))))
                .when(m.done, |d| d.child(icon("check_circle", 16.).text_color(success())))
                .child(div().min_w_0().truncate().child(m.text.clone()))
                .when(m.warn.is_some(), |d| d.child(icon("warning", 18.).text_color(warning())))
                .child(crate::pages::widgets::chevron(open, 2., 0., 17., faint()))
                .when(!mods_off, |d| d.on_click(cx.listener(move |this, _, _, cx| this.open_match_dialog(!open, cx))))
        });
        let busy = self.match_ui.busy;
        let action = m.action.clone().map(|(act, label, why)| {
            let (glyph, colour) = if act == Act::Force { ("cancel", warning()) } else { ("restart_alt", primary()) };
            part("matchAction", n - 2)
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
        let switch = part("matchSwitch", n - 1).child(L!("Матч-режим")).child(toggle(on)).when(busy || m.busy, |d| d.opacity(0.5)).when(!off, |d| {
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
            .min_w_0()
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
            .min_w_0()
            .child(group)
            .child(canvas(move |b, _, _| at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            // shell.css .match-new-dot
            .when(plan_new && !mods_off, |d| d.child(div().absolute().top(px(-3.)).right(px(-2.)).child(crate::chrome::new_dot())))
            .when(open && !mods_off, |d| d.child(deferred(self.match_dialog(cx)).with_priority(1)))
    }

    /// What the window itself tells: its coming back to the front, and Escape, which closes what is on
    /// top. A text field that has the key keeps it.
    pub fn follow_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::match_note::in_front(window.is_window_active());
        cx.observe_window_activation(window, |this, window, cx| {
            crate::match_note::in_front(window.is_window_active());
            this.follow_rest(window, cx);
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
                "enter" if this.dialog.as_ref().is_some_and(|d| d.input.is_some() && !d.by_buttons_only()) => this.close_dialog(true, cx),
                _ => {}
            }
        })
        .detach();
    }

    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.dismiss_dialog(cx);
        } else if self.offer.is_some() {
            // a question of the start is answered by its buttons, and nothing under it closes either
        } else if self.toast_log.open {
            self.close_toast_log(cx);
        } else if self.report_close(cx) {
            // both stand over any window (main.rs), so they close before it
        } else if self.preset_ui.weather_ask.is_some() {
            self.close_weather_ask(cx);
        } else if self.preset_ui.table_ask.is_some() {
            self.answer_table(false, cx);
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
        } else if self.shuffle_ui.open {
            self.open_shuffle_popup(false, cx);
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
