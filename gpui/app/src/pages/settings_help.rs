//! Settings, "Diagnostics" and "About" (renderer/settings/Diagnostics.tsx, RepairSteps.tsx,
//! SettingsScreen.tsx `about`, ui/support.ts, styles/settings.css `.about-*`): mend the app,
//! report a problem, export a report, remove everything, and the project card with support,
//! release notes, credits and licence.

use gpui::{div, prelude::*, px, ClipboardItem, Context, Div, FontWeight, SharedString};
use serde_json::{json, Value};

use super::settings::{row, row_first, section, Repair, RepairStep};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::dialog::{Body, Dialog, Level};
use crate::i18n::{lang, Lang};
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

const REPO_URL: &str = "https://github.com/dota2modmanager/dota2-mod-manager";
const RELEASES_URL: &str = "https://github.com/dota2modmanager/dota2-mod-manager/releases";
const SITE_URL: &str = "https://dota2modmanager.com";

impl Shell {
    /// Settings, "Диагностика" (Diagnostics.tsx, RepairSteps.tsx): four rows from gentlest to full clean.
    pub fn settings_diagnostics(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("troubleshoot", L!("Диагностика"));

        // 1. Repair the app (Diagnostics.tsx:10-13)
        let busy = self.set_ui.repair.as_ref().map(|r| r.busy).unwrap_or(false);
        s = s.child(
            row_first("", L!("Починка возвращает патч игры, ищет пропавшие файлы модов и очищает картинки. Моды и пресеты не трогает.")).child(
                btn("repairAppBtn", Btn::Plain, Size::Sm, Some("build"), if busy { L!("Чиню…") } else { L!("Починить приложение") })
                    .when(busy, |d| d.opacity(0.45))
                    .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.repair_app(cx)))),
            ),
        );
        if let Some(repair) = self.set_ui.repair.clone()
            && !repair.steps.is_empty()
        {
            let mut lines = div().flex().flex_col().gap(px(6.)).pb(px(12.));
            let mut any_bad = false;
            for step in &repair.steps {
                let (ic, color) = if step.ok { ("check_circle", success()) } else { any_bad = true; ("error", warning()) };
                let mut text_col = div().flex_1().min_w_0().flex().flex_col().child(step.text.clone());
                if !step.mods.is_empty() {
                    text_col = text_col.child(div().mt(px(2.)).text_size(px(TEXT_XS)).text_color(muted()).child(step.mods.join(", ")));
                }
                lines = lines.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .text_size(px(TEXT_SM))
                        .line_height(gpui::relative(1.45))
                        .child(icon(ic, 18.).text_color(color))
                        .child(text_col),
                );
            }
            s = s.child(lines);
            if any_bad {
                s = s.child(div().pb(px(12.)).text_size(px(12.5)).text_color(muted()).child(L!("Не вышло? Отправь отчёт: в нём видно, на каком шаге.")));
            }
        }

        // 2. Report a problem (Diagnostics.tsx:14-16)
        s = s.child(
            row("", L!("Опиши, что сломалось, и приложи скриншот. Отчёт о приложении уйдёт вместе с ним, а тебе придёт номер для Discord.")).child(
                btn("reportProblemBtn", Btn::Primary, Size::Sm, Some("send"), L!("Сообщить о проблеме")).on_click(cx.listener(|this, _, window, cx| this.open_report("", window, cx))),
            ),
        );

        // 3. Export diagnostic report (Diagnostics.tsx:17-19)
        s = s.child(
            row("", L!("Путь к игре, список модов и последние записи журнала в одном файле. Пришли его, если что-то не работает.")).child(
                btn("diagExportBtn", Btn::Plain, Size::Sm, Some("bug_report"), L!("Экспортировать отчёт")).on_click(cx.listener(|this, _, _, cx| this.export_report(cx))),
            ),
        );

        // 4. Remove everything the app installed (Diagnostics.tsx:20-22)
        s = s.child(
            row("", L!("Все моды и правки файлов игры уходят, приложение остаётся. Так проверяют, виноваты ли моды.")).child(
                btn("removeEverythingBtn", Btn::Danger, Size::Sm, Some("delete_sweep"), L!("Удалить всё, что поставило приложение"))
                    .on_click(cx.listener(|this, _, window, cx| this.remove_everything(window, cx))),
            ),
        );
        s
    }

    /// Settings, "О программе" (SettingsScreen.tsx:262-298, settings.css `.about-*`): support strip,
    /// version with What's new & Source code, credits table, and licence.
    pub fn settings_about(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("info", L!("О программе"));

        // 1. Tinted support strip (`.about-support`)
        s = s.child(
            div()
                .mt(px(12.))
                .p(px(16.))
                .rounded(px(RADIUS_MD))
                .bg(primary_dim())
                .border_1()
                .border_color(alpha(primary(), 0.35))
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(16.))
                .child(icon("favorite", 28.).text_color(primary()))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(L!("Поддержи проект")))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.5)).child(L!("Звезда на GitHub и пара слов о нас в интернете. Бесплатно и занимает минуту."))),
                )
                .child(btn("supportBtn", Btn::Primary, Size::Md, None, L!("Как поддержать проект")).on_click(cx.listener(|this, _, _, cx| {
                    this.set_ui.support_open = true;
                    cx.notify();
                }))),
        );

        // 2. App name, version, What's new & Source code (`.about-app`)
        let version = self.set_ui.version.clone();
        s = s.child(
            div()
                .mt(px(24.))
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(8.))
                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("Менеджер модов")))
                .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("v{version}")))
                .child(div().flex_1())
                .child(btn("whatsNewBtn", Btn::Plain, Size::Sm, Some("auto_awesome"), L!("Что нового")).on_click(cx.listener(|this, _, window, cx| this.open_whats_new(window, cx))))
                .child(btn("repoLink", Btn::Plain, Size::Sm, Some("code"), L!("Исходный код")).on_click(cx.listener(|this, _, _, cx| this.open_external(REPO_URL, cx)))),
        );

        // 3. Credits (`.about-sub` + `.about-credits`)
        let credits: [(&'static str, String, &'static str, &'static str, &'static str); 4] = [
            ("builderLink", L!("Конструктор предметов"), "h6rd, TheFleece", "github.com/h6rd", "https://github.com/h6rd"),
            ("arcanaCreditLink", L!("Арканы в конструкторе"), "J0nathan550", "github.com/J0nathan550", "https://github.com/J0nathan550"),
            ("harlordLink", L!("Идеи 3D-просмотра и сборки файлами"), "Harlord", "dota-studio.lol", "https://dota-studio.lol/"),
            ("thanksLink", L!("Видео о менеджере"), "hanta", "youtube.com/@hqnta", "https://www.youtube.com/@hqnta"),
        ];
        let mut table = div().mt(px(12.)).flex().flex_col().gap(px(8.)).text_size(px(TEXT_SM));
        for (id, role, people, label, url) in credits {
            table = table.child(
                div()
                    .flex()
                    .items_baseline()
                    .flex_wrap()
                    .gap(px(24.))
                    .child(div().w(px(270.)).flex_none().text_color(muted()).child(role))
                    .child(div().w(px(130.)).flex_none().child(people))
                    .child(
                        div()
                            .id(id)
                            .cursor_pointer()
                            .text_color(primary())
                            .hover(|st| st.underline())
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| this.open_external(url, cx))),
                    ),
            );
        }
        s = s
            .child(div().mt(px(24.)).pt(px(16.)).border_t_1().border_color(border()).text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(L!("Авторы и благодарности")))
            .child(table);

        // 4. Legal notice (`.about-legal`)
        s = s.child(
            div()
                .mt(px(24.))
                .mb(px(12.))
                .text_size(px(TEXT_XS))
                .line_height(gpui::relative(1.5))
                .text_color(faint())
                .child(format!("© 2026 TheFleece · {} © 2026 h6rd, TheFleece · GPL-3.0 · {}", L!("конструктор предметов"), L!("свободная программа без каких-либо гарантий"))),
        );
        s
    }

    /// ui/support.ts supportDialog: GitHub star and copy-link steps, closed on button or outside click.
    pub fn support_modal(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let step = |title: String, button: gpui::Stateful<Div>, desc: String| {
            div()
                .p(px(14.))
                .rounded(px(RADIUS_SM))
                .bg(bg_elev())
                .border_1()
                .border_color(border())
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(title))
                .child(button)
                .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.5)).child(desc))
        };
        let star_btn = btn("supportStarBtn", Btn::Primary, Size::Md, Some("star"), L!("Поставить звезду")).on_click(cx.listener(|this, _, _, cx| this.open_external(REPO_URL, cx)));
        let copy_btn = btn("supportCopyBtn", Btn::Plain, Size::Md, Some("link"), L!("Скопировать ссылку")).on_click(cx.listener(|this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(SITE_URL.into()));
            this.toast(L!("Ссылка скопирована"), ToastKind::Ok, cx);
        }));
        div()
            .id("supportOverlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x030306db))
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_ui.support_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("supportBox")
                    .w(px(480.))
                    .p(px(24.))
                    .bg(surface_solid())
                    .border_1()
                    .border_color(border_strong())
                    .rounded(px(RADIUS_LG))
                    .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(icon("favorite", 30.).text_color(primary()))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("Нравится Mod Manager?")))
                                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Две просьбы. Обе бесплатные и занимают минуту."))),
                            ),
                    )
                    .child(step(
                        L!("Поставь звезду на GitHub"),
                        star_btn,
                        L!("Звёзды видят разработчики. По ним они находят проект и приходят добавлять функции, чинить ошибки и улучшать приложение."),
                    ))
                    .child(step(
                        L!("Расскажи о нас"),
                        copy_btn,
                        L!("Пост на Reddit, сообщение в Discord, комментарий под видео про моды: так приложение находят новые люди."),
                    ))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(btn("supportCloseBtn", Btn::Plain, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| {
                                this.set_ui.support_open = false;
                                cx.notify();
                            }))),
                    ),
            )
    }

    /// views/settings.ts whatsNew: opens the release notes dialog for the current version.
    fn open_whats_new(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let points = super::home::all_note_points(&self.home.notes_raw);
        if !points.is_empty() {
            let ver = if !self.set_ui.version.is_empty() { self.set_ui.version.clone() } else { self.home.version.clone() };
            self.show_notes_dialog(ver, points, window, cx);
            return;
        }
        let code = match lang() {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Zh => "zh-CN",
        };
        self.call("app:notes", vec![json!(code)], cx, move |this, r, cx| {
            let raw = r.as_ref().ok().and_then(|v| v["notes"].as_str().map(str::to_string)).unwrap_or_default();
            let ver = r.as_ref().ok().and_then(|v| v["version"].as_str().map(str::to_string)).unwrap_or_else(|| this.set_ui.version.clone());
            let pts = super::home::all_note_points(&raw);
            if pts.is_empty() {
                this.open_external(RELEASES_URL, cx);
                return;
            }
            this.home.notes_raw = raw;
            this.dialog = Some(notes_dialog(ver, pts));
            cx.notify();
        });
    }

    fn show_notes_dialog(&mut self, ver: String, points: Vec<String>, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.open_dialog(notes_dialog(ver, points), window, cx);
    }

    /// views/settings.ts repair: patch:repairApp answers with a line per step.
    fn repair_app(&mut self, cx: &mut Context<Self>) {
        if self.set_ui.repair.as_ref().map(|r| r.busy).unwrap_or(false) {
            return;
        }
        self.set_ui.repair = Some(Repair { busy: true, steps: vec![] });
        cx.notify();
        self.call("patch:repairApp", vec![], cx, |this, r, cx| {
            let steps = match r {
                Ok(Value::Array(list)) => list
                    .iter()
                    .map(|s| RepairStep {
                        ok: s["ok"].as_bool().unwrap_or(false),
                        text: s["text"].as_str().unwrap_or("").to_string(),
                        mods: s["mods"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect(),
                    })
                    .collect(),
                Ok(_) => vec![],
                Err(e) => vec![RepairStep { ok: false, text: e, mods: vec![] }],
            };
            let all_ok = steps.iter().all(|s| s.ok);
            this.set_ui.repair = Some(Repair { busy: false, steps });
            this.toast(if all_ok { L!("Всё в порядке") } else { L!("Починка нашла проблемы") }, if all_ok { ToastKind::Ok } else { ToastKind::Info }, cx);
            this.load_settings_screen(cx);
        });
    }

    pub fn export_report(&mut self, cx: &mut Context<Self>) {
        self.call("diag:export", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"].as_bool() == Some(true) => {}
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => this.toast(L!("Отчёт сохранён"), ToastKind::Ok, cx),
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/settings.ts removeEverything: asked once in words, nothing here can be undone.
    fn remove_everything(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let n = self.installed.len();
        let msg = L!("Удалить все моды ({0}) из папки игры и вернуть файлы Dota, которые меняло приложение? Образы из конструктора тоже удалятся. Вернуть это можно только установкой заново.", n);
        let d = Dialog::confirm(msg, L!("Удалить всё"), true, |this, cx| {
            this.call("mods:removeEverything", vec![], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => {
                    let errors: Vec<&str> = v["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).collect();
                    if let Some(first) = errors.first() {
                        this.toast(L!("Удалено не всё: {0}", first), ToastKind::Info, cx);
                    } else {
                        this.toast(L!("Готово: игра без модов, как после установки"), ToastKind::Ok, cx);
                    }
                    this.load_library(cx);
                    this.load_settings(cx);
                    this.load_settings_screen(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }
}

fn notes_dialog(ver: String, points: Vec<String>) -> Dialog {
    let title = if ver.is_empty() { L!("Что нового") } else { L!("Что нового в {0}", ver) };
    let body = Body::Check {
        icon: "auto_awesome",
        title,
        sub: String::new(),
        lines: points.into_iter().map(|p| (Level::Ok, p)).collect(),
        advice: String::new(),
    };
    Dialog::check(body, L!("Закрыть")).with_extra(SharedString::from("GitHub").to_string(), "open_in_new", |this, cx| {
        this.open_external(RELEASES_URL, cx);
    })
}
