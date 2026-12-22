//! The window's small dialogs (renderer/ui/dialog.ts, styles/modal.css `.confirm-overlay`): a
//! question with Cancel and a word for yes, the same with a line to type in, and a titled box of
//! lines (My mods' check). One at a time, over everything; a click outside is Cancel.

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};

use crate::hands::{Mark, Named};
use crate::icons::icon;
use crate::pages::widgets::{btn, Btn, Size};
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
    /// `.tool-head` with a title and a line under it, `.check-list`, and the advice after
    Check { icon: &'static str, title: String, sub: String, lines: Vec<(Level, String)>, advice: String },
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
    /// promptDialog's allowEmpty: an emptied line is an answer too
    empty_ok: bool,
    then: Then,
    /// what follows however the box was closed
    closed: Option<Closed>,
}

impl Dialog {
    /// confirmDialog: Cancel, and `ok` in red (or the theme's colour when not `danger`).
    pub fn confirm(text: String, ok: String, danger: bool, then: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> Self {
        Dialog { body: Body::Text(text), input: None, ok, cancel: Some(L!("Отмена")), danger, extra: None, empty_ok: false, then: Box::new(move |s, _, cx| then(s, cx)), closed: None }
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
            extra: None,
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
        Dialog { body, input: None, ok, cancel: None, danger: false, extra: None, empty_ok: false, then: Box::new(|_, _, _| {}), closed: None }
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
}

impl Shell {
    pub fn open_dialog(&mut self, d: Dialog, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(input) = &d.input {
            input.read(cx).focus_handle.clone().focus(window, cx);
        }
        self.dialog = Some(d);
        cx.notify();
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

    /// The overlay and its box, when a dialog is open.
    pub fn dialog_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.dialog.as_ref()?;
        let wide = matches!(d.body, Body::Check { .. });
        let body: AnyElement = match &d.body {
            Body::Text(t) => div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).mb(px(20.)).child(t.clone()).into_any_element(),
            Body::Check { icon: ic, title, sub, lines, advice } => div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .mb_4()
                        .child(icon(ic, 32.).text_color(primary()))
                        .child(
                            div()
                                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title.clone()))
                                .child(div().mt_1().text_size(px(TEXT_XS)).text_color(muted()).child(sub.clone())),
                        ),
                )
                .child(div().flex().flex_col().gap_2().mb_4().children(lines.iter().map(|(level, text)| {
                    let (ic, c) = match level {
                        Level::Ok => ("check_circle", success()),
                        Level::Warn => ("info", warning()),
                        Level::Bad => ("error", danger()),
                    };
                    div().flex().items_start().gap_2().line_height(gpui::relative(1.45)).child(icon(ic, 18.).text_color(c)).child(div().flex_1().min_w_0().child(text.clone()))
                })))
                .child(div().mb_4().text_size(px(TEXT_XS)).text_color(muted()).child(advice.clone()))
                .into_any_element(),
        };
        let input = d.input.clone().map(|i| {
            div()
                .mt_4()
                .mb_1()
                .mb(px(20.))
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
        Some(
            div()
                .id("dialogOverlay")
                .named(|| {
                    let (Body::Text(said) | Body::Check { title: said, .. }) = &d.body;
                    Mark::new("dialog").text(said).over()
                })
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                // lite.css: with no backdrop blur the scrim is darker, as Electron draws it in lite mode
                .bg(gpui::rgba(0x030306db))
                .on_click(cx.listener(|this, _, _, cx| this.close_dialog(false, cx)))
                .child(
                    div()
                        .id("dialogBox")
                        .w(px(if wide { 520. } else { 400. }))
                        .max_h(px(760.))
                        .overflow_y_scroll()
                        .pt(px(24.))
                        .px(px(26.))
                        .pb(px(20.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(border_strong())
                        .rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.), shadow_of(alpha(primary(), 0.10), 0., 0., 50.)])
                        // a press in the box is not a click on the overlay behind it, wherever the button is let go
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(body)
                        .children(input)
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .flex_wrap()
                                .gap(px(10.))
                                .when_some(d.extra.as_ref(), |row, (label, ic, _)| {
                                    row.child(btn("dlgExtra", Btn::Plain, Size::Md, Some(ic), SharedString::from(label.clone())).on_click(cx.listener(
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
                                .child(btn("dlgYes", ok_kind, Size::Md, None, d.ok.clone()).named(|| Mark::new("dialog-yes").text(&d.ok)).on_click(cx.listener(|this, _, _, cx| this.close_dialog(true, cx)))),
                        ),
                )
                .into_any_element(),
        )
    }
}
