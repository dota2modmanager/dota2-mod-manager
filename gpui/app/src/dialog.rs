//! The window's small dialogs (renderer/ui/dialog.ts, styles/modal.css `.confirm-overlay`): a
//! question with Cancel and a word for yes, the same with a line to type in, and a titled box of
//! lines (My mods' check). One at a time, over everything; a click outside is Cancel.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};

use crate::feel::Lit;
use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::pages::widgets::{btn, foot, framed, headed, tile, Btn, Size};
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{Shell, L};

type Closed = Box<dyn Fn(&mut Shell, &mut Context<Shell>)>;
type Then = Box<dyn Fn(&mut Shell, Option<String>, &mut Context<Shell>)>;

/// A line of a checklist: fine, worth knowing, or the reason something is wrong.
#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Ok,
    Warn,
    Bad,
}

pub enum Body {
    /// `.confirm-msg`
    Text(String),
    /// something is in the way: what, and under it why and what can be done
    Stuck { title: String, why: String },
    /// mods about to be deleted (pages/removal.rs)
    Remove(crate::pages::removal::Removal),
    /// `.tool-head` with a title and a line under it, `.check-list`, and the advice after
    Check { icon: &'static str, title: String, sub: String, lines: Vec<(Level, String)>, advice: String },
    /// the app closed with an error last time (crash.rs): what the player did comes first, the error
    /// itself is small print
    Crash { title: String, sub: String, question: String, error: String },
    /// what a release brought (pages/release_notes.rs)
    Notes { version: String, releases: Vec<crate::pages::release_notes::Release> },
}

pub struct Dialog {
    pub body: Body,
    /// a prompt's line to type in
    pub input: Option<Entity<TextInput>>,
    pub ok: String,
    /// the plain button beside yes, none for a box with one way out
    pub cancel: Option<String>,
    pub danger: bool,
    /// a third button on the left of the two, with what it does
    pub extra: Option<(String, &'static str, Then)>,
    /// a choice to tick above the buttons: its words, the line under them, whether it is ticked
    pub tick: Option<(String, String, Rc<Cell<bool>>)>,
    /// promptDialog's allowEmpty: an emptied line is an answer too
    empty_ok: bool,
    then: Then,
    /// what follows however the box was closed
    closed: Option<Closed>,
}

impl Dialog {
    /// confirmDialog: Cancel, and `ok` in red (or the theme's colour when not `danger`).
    pub fn confirm(text: String, ok: String, danger: bool, then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        Dialog { body: Body::Text(text), input: None, ok, cancel: Some(L!("Отмена")), danger, extra: None, tick: None, empty_ok: false, then: Box::new(move |s, _, cx| then(s, cx)), closed: None }
    }

    /// A line under the question: what stays, or that it cannot be undone.
    pub fn under(mut self, why: String) -> Self {
        if let Body::Text(title) = self.body {
            self.body = Body::Stuck { title, why };
        }
        self
    }

    /// Dota closed on the screen while its process stayed (pages/queue.rs `ask_left_over`). There is
    /// no window left to lose anything in, so ending it is no red button.
    pub fn left_over(then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        let mut d = Dialog::confirm(String::new(), L!("Завершить Dota"), false, then);
        d.body = Body::Stuck {
            title: L!("Dota не закрылась до конца"),
            why: L!("Окна уже нет, но игра ещё работает в фоне и не даёт ставить моды. Завершить её?"),
        };
        d
    }

    /// promptDialog: the line comes back trimmed, and an empty one is a Cancel.
    pub fn prompt(
        text: String,
        input: Entity<TextInput>,
        ok: String,
        then: impl Fn(&mut Shell, String, &mut Context<Shell>) + 'static,
    ) -> Self {
        Dialog {
            body: Body::Text(text),
            input: Some(input),
            ok,
            cancel: Some(L!("Отмена")),
            danger: false,
            extra: None, tick: None,
            empty_ok: false,
            then: Box::new(move |s, v, cx| {
                if let Some(v) = v {
                    then(s, v.trim().to_string(), cx)
                }
            }),
            closed: None,
        }
    }

    /// A box of lines with one button to close it.
    pub fn check(body: Body, ok: String) -> Self {
        Dialog { body, input: None, ok, cancel: None, danger: false, extra: None, tick: None, empty_ok: false, then: Box::new(|_, _, _| {}), closed: None }
    }

    /// The crash question: no key and no press outside answers it, and Enter is a new line in its field.
    pub fn by_buttons_only(&self) -> bool {
        matches!(self.body, Body::Crash { .. })
    }

    pub fn allow_empty(mut self) -> Self {
        self.empty_ok = true;
        self
    }

    /// What yes does, for a box of lines that has one.
    pub fn on_yes(mut self, then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        self.then = Box::new(move |s, _, cx| then(s, cx));
        self
    }

    pub fn on_closed(mut self, closed: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        self.closed = Some(Box::new(closed));
        self
    }

    pub fn with_extra(mut self, label: String, ic: &'static str, then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        self.extra = Some((label, ic, Box::new(move |s, _, cx| then(s, cx))));
        self
    }

    pub fn with_tick(mut self, label: String, under: String, on: Rc<Cell<bool>>) -> Self {
        self.tick = Some((label, under, on));
        self
    }
}

impl Shell {
    /// The field a `Dialog::prompt` asks in, with `hint` in it while it is empty: one for them all.
    pub fn prompt_field(&self, hint: String, cx: &mut Context<Self>) -> Entity<TextInput> {
        self.prompt_input.update(cx, |i, cx| i.set_placeholder(hint, cx));
        self.prompt_input.clone()
    }

    pub fn open_dialog(&mut self, d: Dialog, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(input) = &d.input {
            input.read(cx).focus_handle.clone().focus(window, cx);
        }
        self.dialog = Some(d);
        cx.notify();
    }

    /// Escape and a press outside: Cancel, but the crash question is answered by its own buttons only.
    pub fn dismiss_dialog(&mut self, cx: &mut Context<Self>) {
        if !self.dialog.as_ref().is_some_and(Dialog::by_buttons_only) {
            self.close_dialog(false, cx);
        }
    }

    pub fn close_dialog(&mut self, yes: bool, cx: &mut Context<Self>) {
        let Some(d) = self.dialog.take() else { return };
        if yes {
            let v = d.input.as_ref().map(|i| i.read(cx).text().to_string());
            if d.empty_ok || v.as_ref().is_none_or(|v| !v.trim().is_empty()) {
                (d.then)(self, v, cx);
            }
        }
        if let Some(closed) = &d.closed {
            closed(self, cx);
        }
        cx.notify();
    }

    /// The dialog's choice as a row of its own, all of it pressable.
    fn dialog_tick(&self, d: &Dialog, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (label, under, cell) = d.tick.as_ref()?;
        let (on, cell) = (cell.get(), cell.clone());
        Some(
            div()
                .id("dlgTick")
                .flex()
                .items_center()
                .gap(px(16.))
                .p(px(16.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(alpha(primary(), if on { 0.85 } else { 0.45 }))
                .bg(alpha(primary(), if on { 0.22 } else { 0.10 }))
                .cursor_pointer()
                .lit(alpha(primary(), 0.26), Some(primary()))
                .child(
                    div()
                        .size(px(30.))
                        .flex_none()
                        .rounded(px(9.))
                        .border_2()
                        .border_color(primary())
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |d| d.bg(primary()).child(icon("check", 22.).text_color(bg_elev()))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(label.clone()))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(under.clone())),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cell.set(!cell.get());
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The overlay and its box, when a dialog is open.
    pub fn dialog_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // out of the window while it is drawn: its pictures are asked for as it goes
        let d = self.dialog.take()?;
        let drawn = self.dialog_view(&d, cx);
        self.dialog = Some(d);
        Some(drawn)
    }

    fn dialog_view(&mut self, d: &Dialog, cx: &mut Context<Self>) -> AnyElement {
        let input = d.input.clone().map(|i| {
            div()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(RADIUS_XS))
                .bg(bg_elev())
                .border_1()
                .border_color(primary())
                .text_size(px(14.))
                .child(i)
        });
        let ok_kind = if d.danger { Btn::DangerSolid } else { Btn::Primary };
        let actions = div()
                                .flex()
                                .flex_1()
                                .justify_end()
                                .flex_wrap()
                                .gap(px(10.))
                                .when_some(d.extra.as_ref(), |row, (label, ic, _)| {
                                    row.child(btn("dlgExtra", if matches!(d.body, Body::Remove(_)) { Btn::Ghost } else { Btn::Plain }, Size::Md, Some(ic), SharedString::from(label.clone())).when(matches!(d.body, Body::Remove(_)), |b| b.mr_auto().ml(px(-20.))).on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if let Some(d) = this.dialog.take() {
                                                if let Some((_, _, then)) = &d.extra {
                                                    then(this, None, cx);
                                                }
                                                if let Some(closed) = &d.closed {
                                                    closed(this, cx);
                                                }
                                            }
                                            cx.notify();
                                        },
                                    )))
                                })
                                .when_some(d.cancel.clone(), |row, c| {
                                    row.child(btn("dlgNo", Btn::Plain, Size::Md, None, c).named(|| Mark::new("dialog-no")).on_click(cx.listener(|this, _, _, cx| this.close_dialog(false, cx))))
                                })
                                .child(btn("dlgYes", ok_kind, Size::Md, None, d.ok.clone()).named(|| Mark::new("dialog-yes").text(&d.ok)).on_click(cx.listener(|this, _, _, cx| this.close_dialog(true, cx))));
        let framed = match &d.body {
            Body::Remove(r) => self.removal_box(r, actions, cx),
            Body::Notes { version, releases } => crate::pages::release_notes::notes_box(version, releases, actions),
            Body::Text(t) => {
                let (ic, colour) = if d.danger { ("warning", danger()) } else if d.input.is_some() { ("edit", primary()) } else { ("help", primary()) };
                let words = div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(tile(ic, 48., colour))
                    .child(div().flex_1().min_w_0().text_size(px(TEXT_MD)).line_height(gpui::relative(1.4)).font_weight(FontWeight::SEMIBOLD).child(t.clone()));
                let words = div().id("dialogWords").min_h_0().overflow_y_scroll().p(px(26.)).flex().flex_col().gap(px(18.)).child(words).children(input);
                // a preset's name of 56 letters lost its last word in the narrower box
                let wide = if d.input.is_some() { 640. } else { 500. };
                framed("dialogBox", wide, vec![words.into_any_element(), foot(vec![actions.into_any_element()]).into_any_element()]).into_any_element()
            }
            Body::Stuck { title, why } => {
                let words = div()
                    .flex()
                    .items_start()
                    .gap(px(18.))
                    .p(px(26.))
                    .child(if d.danger { tile("delete", 52., danger()) } else { tile("warning", 52., warning()) })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(title.clone()))
                            .child(div().text_size(px(14.)).line_height(gpui::relative(1.5)).text_color(muted()).child(why.clone())),
                    );
                framed("dialogBox", 560., vec![words.into_any_element(), foot(vec![actions.into_any_element()]).into_any_element()]).into_any_element()
            }
            Body::Crash { title, sub, question, error } => {
                let ask = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(question.clone()))
                    .children(input);
                let small = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_size(px(TEXT_XS))
                    .text_color(faint())
                    .child(L!("Текст ошибки, он приложится к отчёту"))
                    .child(div().id("crashError").max_h(px(72.)).overflow_y_scroll().font_family(mono()).line_height(gpui::relative(1.5)).child(error.clone()));
                let mut body = vec![ask.into_any_element(), small.into_any_element()];
                body.extend(self.dialog_tick(d, cx));
                headed("dialogBox", 700., "heart_broken", title.clone(), sub.clone(), body, vec![actions.into_any_element()]).into_any_element()
            }
            Body::Check { icon: ic, title, sub, lines, advice } => {
                let lines = div().flex().flex_col().gap_2().children(lines.iter().map(|(level, text)| {
                    let (ic, c) = match level {
                        Level::Ok => ("check_circle", success()),
                        Level::Warn => ("info", warning()),
                        Level::Bad => ("error", danger()),
                    };
                    div()
                        .flex()
                        .items_start()
                        .gap(px(10.))
                        .px(px(14.))
                        .py(px(11.))
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(alpha(c, 0.28))
                        .bg(alpha(c, 0.07))
                        .text_size(px(14.))
                        .line_height(gpui::relative(1.45))
                        .child(icon(ic, 20.).text_color(c))
                        .child(div().flex_1().min_w_0().child(text.clone()))
                }));
                let mut body = vec![lines.into_any_element()];
                if !advice.is_empty() {
                    body.push(div().text_size(px(TEXT_SM)).text_color(muted()).child(advice.clone()).into_any_element());
                }
                body.extend(input.map(IntoElement::into_any_element));
                headed("dialogBox", 700., ic, title.clone(), sub.clone(), body, vec![actions.into_any_element()]).into_any_element()
            }
        };
        crate::toast_tray::covering()
                .id("dialogOverlay")
                .named(|| {
                    let (Body::Text(said) | Body::Remove(crate::pages::removal::Removal { title: said, .. }) | Body::Stuck { title: said, .. } | Body::Check { title: said, .. } | Body::Crash { title: said, .. } | Body::Notes { version: said, .. }) = &d.body;
                    Mark::new("dialog").text(said).over()
                })
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                // lite.css: with no backdrop blur the scrim is darker, as Electron draws it in lite mode
                .bg(gpui::rgba(0x030306db))
                // the wheel stays in the box, off the page behind it
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.dismiss_dialog(cx)))
                .child(framed)
                .into_any_element()
    }
}
