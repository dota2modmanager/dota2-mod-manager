//! Settings, "Help" (renderer/settings/Diagnostics.tsx, RepairSteps.tsx, views/settings.ts): mend
//! the app, export a report, take everything out of the game, and the links to the project. The
//! report-a-problem dialog (ui/report.ts) is not ported yet; the export here is the file it attaches.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::Value;

use super::settings::{row, section, Repair, RepairStep};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

impl Shell {
    pub fn settings_help(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("troubleshoot", L!("Помощь"));

        // mend the app (Diagnostics.tsx repair): the patch, the missing files, the pictures
        let busy = self.set_ui.repair.as_ref().map(|r| r.busy).unwrap_or(false);
        s = s.child(
            row("", L!("Починка возвращает патч игры, ищет пропавшие файлы модов и очищает картинки. Моды и пресеты не трогает.")).child(
                btn("repairAppBtn", Btn::Plain, Size::Sm, Some("build"), if busy { L!("Чиню…") } else { L!("Починить приложение") })
                    .when(busy, |d| d.opacity(0.45))
                    .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.repair_app(cx)))),
            ),
        );
        // the lines of the last run (RepairSteps.tsx)
        if let Some(repair) = self.set_ui.repair.clone()
            && !repair.steps.is_empty()
        {
            let mut lines = div().flex().flex_col().gap(px(5.)).px(px(18.)).pb(px(10.));
            let mut any_bad = false;
            for step in &repair.steps {
                let (ic, color) = if step.ok { ("check_circle", success()) } else { any_bad = true; ("error", danger()) };
                let mut line = div()
                    .flex()
                    .items_start()
                    .gap(px(7.))
                    .text_size(px(TEXT_SM))
                    .line_height(gpui::relative(1.45))
                    .child(icon(ic, 17.).text_color(color))
                    .child(div().flex_1().min_w_0().child(step.text.clone()));
                if !step.mods.is_empty() {
                    line = line.child(div().text_color(muted()).child(step.mods.join(", ")));
                }
                lines = lines.child(line);
            }
            s = s.child(lines);
            if any_bad {
                s = s.child(div().px(px(18.)).pb(px(10.)).text_size(px(TEXT_SM)).text_color(muted()).child(L!("Не вышло? Отправь отчёт: в нём видно, на каком шаге.")));
            }
        }

        // export a report (Diagnostics.tsx exportReport)
        s = s.child(
            row("", L!("Путь к игре, список модов и последние записи журнала в одном файле. Пришли его, если что-то не работает.")).child(
                btn("reportProblemBtn", Btn::Primary, Size::Sm, Some("send"), L!("Сообщить о проблеме")).on_click(cx.listener(|this, _, window, cx| this.open_report("", window, cx))),
            ).child(
                btn("diagExportBtn", Btn::Plain, Size::Sm, Some("bug_report"), L!("Экспортировать отчёт")).on_click(cx.listener(|this, _, _, cx| this.export_report(cx))),
            ),
        );

        // take everything out of the game (views/settings.ts removeEverything), asked in words
        s = s.child(
            row("", L!("Все моды и правки файлов игры уходят, приложение остаётся. Так проверяют, виноваты ли моды.")).child(
                btn("removeEverythingBtn", Btn::Danger, Size::Sm, Some("delete_sweep"), L!("Удалить всё, что поставило приложение"))
                    .on_click(cx.listener(|this, _, window, cx| this.remove_everything(window, cx))),
            ),
        );

        // the project: which build this is, and the links (SettingsScreen.tsx about)
        let version = self.set_ui.version.clone();
        s = s.child(
            row(L!("Менеджер модов"), format!("v{version}"))
                .child(btn("repoLink", Btn::Plain, Size::Sm, Some("code"), L!("Исходный код")).on_click(cx.listener(|this, _, _, cx| this.open_external("https://github.com/dota2modmanager/dota2-mod-manager", cx))))
                .child(btn("supportBtn", Btn::Primary, Size::Sm, Some("favorite"), L!("Как поддержать проект")).on_click(cx.listener(|this, _, _, cx| this.open_external("https://dota2modmanager.com", cx)))),
        );
        s = s.child(
            div()
                .px(px(18.))
                .py(px(11.))
                .border_t_1()
                .border_color(border())
                .text_size(px(12.))
                .text_color(faint())
                .child(format!("© 2026 TheFleece · {} © 2026 h6rd, TheFleece · GPL-3.0 · {}", L!("конструктор предметов"), L!("свободная программа без каких-либо гарантий"))),
        );
        s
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

    /// views/settings.ts removeEverything: asked twice in words, nothing here can be undone.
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
