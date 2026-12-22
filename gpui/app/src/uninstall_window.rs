//! The window the uninstaller opens on its way out (renderer/uninstall.html, uninstall.js,
//! styles/modal.css `.uninstall-*`): what to take along with the program. mm-core's owner_uninstall
//! does the removing and answers with the exit code the uninstaller reads: 0 the program alone, 4 its
//! data folder too, 3 stop and remove nothing. Closing the window is not an answer, so it is a 3.

use std::time::Duration;

use futures::StreamExt;
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, size, svg, App, Bounds, Context, FontWeight, MouseButton, Render,
    SharedString, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowOptions,
};
use mm_core::uninstall::UNINSTALL_CANCELLED;
use serde_json::{json, Value};

use crate::backend::Backend;
use crate::chrome::TB_H;
use crate::hands::{self, Mark, Named};
use crate::pages::widgets::{btn, check_box, Btn, Size};
use crate::theme::*;
use crate::L;

/// How long a cancelled run waits for the owner, which may still be starting, before it just ends.
const CANCEL_WAIT: Duration = Duration::from_secs(3);

/// One of the questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// the game's own files put back
    Revert,
    Mods,
    Data,
}

/// What is ticked. The game's files are put back unless the person says no: a game left carrying the
/// app's edit with the one program that can undo it gone is what nobody can fix afterwards. The other
/// two cannot be undone, so they are the person's to tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Choices {
    revert: bool,
    mods: bool,
    data: bool,
}

impl Choices {
    fn first(plan: &Value) -> Choices {
        Choices { revert: plan["patched"] == true, ..Default::default() }
    }

    fn flip(&mut self, ask: Ask) {
        match ask {
            Ask::Revert => self.revert = !self.revert,
            Ask::Mods => self.mods = !self.mods,
            Ask::Data => self.data = !self.data,
        }
    }

    /// The bytes the ticked ones free.
    fn frees(&self, plan: &Value) -> u64 {
        let bytes = |on: bool, key: &str| if on { plan[key].as_u64().unwrap_or(0) } else { 0 };
        bytes(self.mods, "modBytes") + bytes(self.data, "dataBytes")
    }

    /// The line beside the buttons.
    fn total(&self, plan: &Value) -> String {
        match self.frees(plan) {
            0 if self.revert => L!("Игра вернётся к своим файлам"),
            0 => L!("Удалится только сама программа"),
            bytes => L!("Освободится {0} МБ", megabytes(bytes)),
        }
    }
}

fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.;
    if bytes > 10_485_760 { format!("{mb:.0}") } else { format!("{mb:.1}") }
}

enum Step {
    /// the owner starts and counts what there is
    Reading,
    Asking,
    Removing,
    /// some of it could not be removed: said, and the button only lets go
    Failed(Vec<String>),
}

struct Removal {
    backend: Backend,
    plan: Value,
    choices: Choices,
    step: Step,
    leaving: bool,
}

/// The run from its window to its exit code; never comes back to a running app.
pub fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(560.), px(520.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some(crate::NAME.into()), appears_transparent: true, traffic_light_position: None }),
        window_decorations: Some(WindowDecorations::Client),
        app_owns_titlebar_drag: true,
        is_resizable: false,
        focus: !hands::on(),
        app_id: Some(crate::LINUX_APP_ID.into()),
        ..Default::default()
    };
    // a quit that went past the window (the system's menu on macOS) is no answer either
    cx.on_window_closed(|_, _| std::process::exit(UNINSTALL_CANCELLED)).detach();
    let opened = cx.open_window(options, |window, cx| {
        let removal = cx.new(Removal::new);
        let weak = removal.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = weak.update(cx, |this, cx| this.closed(cx));
            false
        });
        removal.update(cx, |_, cx| {
            cx.observe_keystrokes(|this, e, _, cx| {
                if e.keystroke.key == "escape" {
                    this.cancel(cx);
                }
            })
            .detach();
        });
        hands::start(removal.read(cx).backend.clone(), window, cx);
        removal
    });
    cx.spawn(async move |_| match opened.await {
        Ok(_) => crate::startup_failure::started(),
        Err(e) => crate::startup_failure::fail(&format!("{e:#}")),
    })
    .detach();
    if !hands::on() {
        cx.activate(true);
    }
}

impl Removal {
    fn new(cx: &mut Context<Self>) -> Self {
        let (backend, mut events) = Backend::start_removal();
        cx.spawn(async move |_, _| {
            while let Some(event) = events.next().await {
                if event.channel == "app.exit" {
                    let code = event.args.first().and_then(Value::as_i64).unwrap_or(0);
                    std::process::exit(code as i32);
                }
            }
        })
        .detach();
        let me = Removal { backend, plan: Value::Null, choices: Choices::default(), step: Step::Reading, leaving: false };
        me.ask("uninstall:plan", vec![], cx, |this, answer, cx| match answer {
            Ok(plan) => {
                this.choices = Choices::first(&plan);
                this.plan = plan;
                this.step = Step::Asking;
            }
            // nothing could be read, so there is nothing to offer: the program is removed alone
            Err(e) => {
                log::warn!("uninstall:plan: {e}");
                this.done(false, cx);
            }
        });
        me
    }

    fn ask(
        &self,
        channel: &'static str,
        args: Vec<Value>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { backend.call(channel, args) }).await;
            let _ = this.update(cx, |this, cx| {
                then(this, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Changed their mind. Not while the removal runs, and not after it: what is gone is gone.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.leaving || matches!(self.step, Step::Removing | Step::Failed(_)) {
            return;
        }
        self.leaving = true;
        self.ask("uninstall:cancel", vec![], cx, |_, _, _| {});
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(CANCEL_WAIT).await;
            std::process::exit(UNINSTALL_CANCELLED);
        })
        .detach();
        cx.notify();
    }

    /// The window closed by its cross or the system: a cancel, or after a removal that left something
    /// the end of it.
    fn closed(&mut self, cx: &mut Context<Self>) {
        if matches!(self.step, Step::Failed(_)) && !self.leaving {
            self.done(false, cx);
        } else {
            self.cancel(cx);
        }
    }

    fn done(&mut self, data: bool, cx: &mut Context<Self>) {
        self.leaving = true;
        self.ask("uninstall:done", vec![json!(data)], cx, |_, _, _| {});
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.leaving {
            return;
        }
        let c = self.choices;
        match self.step {
            Step::Failed(_) => self.done(c.data, cx),
            Step::Asking => {
                self.step = Step::Removing;
                self.ask("uninstall:run", vec![json!({ "revert": c.revert, "mods": c.mods, "data": c.data })], cx, move |this, answer, cx| {
                    let errors: Vec<String> = match answer {
                        Ok(v) => v["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_string)).collect(),
                        Err(e) => vec![e],
                    };
                    // what could not be removed is said and then let go: the uninstaller takes the
                    // program either way
                    if errors.is_empty() {
                        this.done(c.data, cx);
                    } else {
                        this.step = Step::Failed(errors);
                    }
                });
                cx.notify();
            }
            Step::Reading | Step::Removing => {}
        }
    }

    /// `.uninstall-opt`: a box, what it does, what it holds.
    #[allow(clippy::too_many_arguments)]
    fn question(&self, ask: Ask, on: bool, there: bool, title: String, note: String, bytes: Option<u64>, first: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = there && matches!(self.step, Step::Asking) && !self.leaving;
        let name = match ask {
            Ask::Revert => "optRevert",
            Ask::Mods => "optMods",
            Ask::Data => "optData",
        };
        div()
            .id(name)
            .named(|| Mark::new(name).on(on).off(!open).text(format!("{title}: {note} {}", bytes.map(megabytes).unwrap_or_default())))
            .flex()
            .items_start()
            .gap_3()
            .p_4()
            // the list clips to a square: its end rows are rounded themselves, for the hover's sake
            .when(first, |d| d.rounded_t(px(RADIUS_MD - 1.)))
            .when(ask == Ask::Data, |d| d.rounded_b(px(RADIUS_MD - 1.)))
            .when(!first, |d| d.border_t_1().border_color(border()))
            .when(open, |d| d.cursor_pointer().hover(|s| s.bg(surface_hover())))
            .when(open, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.choices.flip(ask);
                    cx.notify();
                }))
            })
            .child(div().mt(px(1.)).when(!there, |d| d.opacity(0.4)).child(check_box(on, false)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).when(!there, |d| d.text_color(muted())).child(title))
                    .child(div().text_size(px(TEXT_SM)).text_color(if there { muted() } else { faint() }).child(note)),
            )
            .children(bytes.map(|b| {
                div()
                    .flex_none()
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { text() } else { muted() })
                    .child(format!("{} {}", megabytes(b), L!("МБ")))
            }))
    }

    fn questions(&self, cx: &mut Context<Self>) -> gpui::Div {
        let (plan, c) = (&self.plan, self.choices);
        let patched = plan["patched"] == true;
        let mods = plan["mods"].as_u64().unwrap_or(0);
        let revert = patched.then(|| {
            let note = L!("Безопасный режим сейчас выключен. gameinfo и подписи вернутся байт в байт, без следов.");
            self.question(Ask::Revert, c.revert, true, L!("Вернуть файлы игры как были"), note, None, true, cx)
        });
        let about_mods = if mods > 0 {
            L!("{0} шт. в папке игры. Иначе останутся лежать там, и управлять ими будет нечем.", mods)
        } else {
            L!("Модов не установлено.")
        };
        let held = (mods > 0).then(|| plan["modBytes"].as_u64().unwrap_or(0));
        let about_data = L!("Настройки, библиотека, кэш картинок и скачанные инструменты.");
        div()
            .mt(px(20.))
            .border_1()
            .border_color(border())
            .rounded(px(RADIUS_MD))
            .bg(surface())
            .overflow_hidden()
            .children(revert)
            .child(self.question(Ask::Mods, c.mods, mods > 0, L!("Удалить установленные моды"), about_mods, held, !patched, cx))
            .child(self.question(Ask::Data, c.data, true, L!("Удалить данные приложения"), about_data, plan["dataBytes"].as_u64(), false, cx))
    }

    /// `.uninstall-bar`: the app's title bar cut down to the mark and a close.
    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("uninstallBar")
            .h(px(TB_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            // macOS draws its own buttons on the left
            .pl(px(if cfg!(target_os = "macos") { 84. } else { 16. }))
            .border_b_1()
            .border_color(border())
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                #[cfg(windows)]
                crate::win_frame::drag(window);
                #[cfg(not(windows))]
                window.start_window_move();
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(svg().path("logo.svg").size(px(18.)).text_color(primary()))
                    .child(div().font_family(HEAD).font_weight(FontWeight::BOLD).text_size(px(TEXT_SM)).child("Mod Manager")),
            )
            .when(!cfg!(target_os = "macos"), |d| {
                d.child(
                    div()
                        .id("uninstallClose")
                        .w(px(44.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(surface_hover()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(svg().path("win-close.svg").size(px(12.)).text_color(muted()))
                        .on_click(cx.listener(|this, _, _, cx| this.closed(cx))),
                )
            })
    }
}

impl Render for Removal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        hands::frame();
        let busy = self.leaving || matches!(self.step, Step::Reading | Step::Removing);
        let (total, colour) = match &self.step {
            Step::Reading => (String::new(), muted()),
            Step::Failed(errors) => {
                let said = errors.iter().take(2).cloned().collect::<Vec<_>>().join("; ");
                (L!("Не удалось убрать {0}: {1}", errors.len(), said), danger())
            }
            _ => (self.choices.total(&self.plan), muted()),
        };
        let yes = match self.step {
            Step::Removing => L!("Удаляю…"),
            Step::Failed(_) => L!("Продолжить"),
            _ => L!("Удалить"),
        };
        let stuck = self.leaving || matches!(self.step, Step::Removing | Step::Failed(_));
        let asked = !matches!(self.step, Step::Reading);
        div()
            .id("uninstall")
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(linear_gradient(155., linear_color_stop(bg_base(), 0.), linear_color_stop(bg_deep(), 1.)))
            .font_family(FONT)
            .line_height(gpui::relative(1.5))
            .text_size(px(TEXT_BASE))
            .text_color(text())
            .child(self.bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(px(24.))
                    .py(px(20.))
                    .child(div().font_family(HEAD).text_size(px(TEXT_LG)).line_height(gpui::relative(1.2)).font_weight(FontWeight::BOLD).child(L!("Удалить Dota 2 Mod Manager")))
                    .child(div().mt_2().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Программа будет удалена. Отметь, что забрать вместе с ней.")))
                    .when(asked, |d| d.child(self.questions(cx)))
                    .child(div().flex_1())
                    .child(
                        div()
                            .pt(px(20.))
                            .flex()
                            .items_center()
                            .gap_4()
                            .child(div().flex_1().min_w_0().text_size(px(TEXT_SM)).text_color(colour).named(|| Mark::new("uninstallTotal").text(total.clone())).child(SharedString::from(total)))
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .gap_2()
                                    .child(
                                        btn("uninstallNo", Btn::Plain, Size::Md, None, L!("Отмена"))
                                            .named(|| Mark::new("uninstallNo").off(stuck))
                                            .when(stuck, |d| d.opacity(0.5))
                                            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                                    )
                                    .child(
                                        btn("uninstallYes", Btn::DangerSolid, Size::Md, None, yes)
                                            .named(|| Mark::new("uninstallYes").off(busy))
                                            .when(busy, |d| d.opacity(0.5))
                                            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
                                    ),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_048_576;

    #[test]
    fn only_putting_the_game_back_is_ticked_for_the_person() {
        let c = Choices::first(&json!({ "patched": true, "mods": 3 }));
        assert_eq!(c, Choices { revert: true, mods: false, data: false });
        assert_eq!(Choices::first(&json!({ "patched": false })), Choices::default());
        assert_eq!(Choices::first(&Value::Null), Choices::default());
    }

    #[test]
    fn the_total_counts_what_is_ticked() {
        let plan = json!({ "patched": true, "mods": 3, "modBytes": 4 * MB, "dataBytes": 300 * MB });
        let mut c = Choices::first(&plan);
        assert_eq!(c.frees(&plan), 0);
        c.flip(Ask::Mods);
        assert_eq!(c.frees(&plan), 4 * MB);
        c.flip(Ask::Data);
        assert_eq!(c.frees(&plan), 304 * MB);
        c.flip(Ask::Mods);
        c.flip(Ask::Revert);
        assert_eq!((c.frees(&plan), c.revert), (300 * MB, false));
    }

    #[test]
    fn small_sizes_keep_a_decimal() {
        assert_eq!(megabytes(3 * MB / 2), "1.5");
        assert_eq!(megabytes(276 * MB + MB / 4), "276");
        assert_eq!(megabytes(0), "0.0");
    }

    #[test]
    fn every_word_of_the_window_has_its_english_and_chinese() {
        for ru in [
            "Удалить Dota 2 Mod Manager",
            "Программа будет удалена. Отметь, что забрать вместе с ней.",
            "Вернуть файлы игры как были",
            "Безопасный режим сейчас выключен. gameinfo и подписи вернутся байт в байт, без следов.",
            "Удалить установленные моды",
            "{0} шт. в папке игры. Иначе останутся лежать там, и управлять ими будет нечем.",
            "Модов не установлено.",
            "Удалить данные приложения",
            "Настройки, библиотека, кэш картинок и скачанные инструменты.",
            "Освободится {0} МБ",
            "Игра вернётся к своим файлам",
            "Удалится только сама программа",
            "Удаляю…",
            "Не удалось убрать {0}: {1}",
            "Продолжить",
            crate::ELECTRON_OPEN,
            crate::NO_ANSWER,
            crate::CLOSE_FIRST,
        ] {
            assert!(crate::i18n::table_has("en", ru) && crate::i18n::table_has("zh", ru), "{ru}");
        }
    }
}
