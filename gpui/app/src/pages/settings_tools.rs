//! Settings, "Tools" (renderer/settings/CompilerBlock.tsx, SettingsScreen.tsx tools): the Source 2
//! picture toolchain and the resource compiler. PreviewCacheBlock.tsx has no place here: this 3D view reads the game's files itself.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::{json, Value};

use super::settings::{dot, fmt_mb, row, row_more, row_wide, section};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::chrome::ToastKind;
use crate::theme::*;
use crate::{L, Shell};

/// CompilerBlock.tsx checkText: how the last check went, in words.
fn check_text(check: &Value) -> String {
    if check.is_null() {
        return L!("Не проверен");
    }
    if check["ok"].as_bool() == Some(true) {
        L!("Работает: пустая модель собрана за {0} с", format!("{:.1}", check["seconds"].as_f64().unwrap_or(0.)))
    } else {
        L!("Не собирает: {0}", check["message"].as_str().unwrap_or(""))
    }
}

impl Shell {
    pub fn settings_tools(&mut self, cx: &mut Context<Self>) -> Div {
        let mut s = section("construction", L!("Инструменты"));

        // the picture toolchain (SettingsScreen.tsx vrf): installed, or a real download to ask for
        if let Some(vrf) = self.set_ui.vrf {
            let ready = vrf.ready;
            let state_word = if ready { L!("Инструмент установлен") } else { L!("Инструмент не скачан") };
            let hint = format!("{state_word} · {} MB", fmt_mb(vrf.bytes));
            let action = if ready {
                btn("toolRemoveBtn", Btn::Plain, Size::Sm, Some("delete"), L!("Удалить")).on_click(cx.listener(|this, _, _, cx| this.tool_action(false, cx)))
            } else {
                btn("toolInstallBtn", Btn::Primary, Size::Sm, Some("download"), L!("Скачать")).on_click(cx.listener(|this, _, _, cx| this.tool_action(true, cx)))
            };
            let more = self.more("vrfMore", L!("Картинки предметов приложение берёт из самой игры: точные, без интернета и без ожидания. А моду, который приехал без превью, находит картинку в его же файлах. Без инструмента предметы грузятся из вики (медленнее и есть не для всего), а моды остаются с заглушкой. Удалить можно в любой момент."), cx);
            s = s.child(row_more(L!("Картинки из игры и модов"), hint, Some(more)).child(action));
        }

        // 3D preview in the mod window (views/settings.ts preview3d)
        let p3d = self.settings.toggles.iter().find(|t| t.key == "modPreview3d").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(L!("3D-превью в окне мода"), L!("Мод героя или предмета показывается на герое в 3D. Выключено — в окне мода картинка, как раньше.")).child(
                div()
                    .id("preview3dToggle")
                    .cursor_pointer()
                    .child(toggle_sw(p3d, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("modPreview3d", !p3d, cx))),
            ),
        );

        // the resource compiler (CompilerBlock.tsx)
        if let Some(c) = self.set_ui.compiler.clone() {
            s = self.compiler_rows(s, &c, cx);
        }
        s
    }

    fn tool_action(&mut self, install: bool, cx: &mut Context<Self>) {
        if install {
            self.toast(L!("Скачиваю инструмент — это разово"), ToastKind::Ok, cx);
        }
        let channel = if install { "tools:install" } else { "tools:remove" };
        self.call(channel, vec![json!("vrf")], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.toast(if install { L!("Готово — картинки теперь берутся из игры") } else { L!("Инструмент удалён — картинки снова из вики") }, ToastKind::Ok, cx);
                this.reload_tools(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn reload_tools(&mut self, cx: &mut Context<Self>) {
        self.call("tools:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.vrf = v["tools"].as_array().into_iter().flatten().find(|t| t["name"] == "vrf").map(|t| super::settings::Vrf {
                    ready: t["ready"].as_bool().unwrap_or(false),
                    bytes: if t["ready"].as_bool() == Some(true) { t["installedBytes"].as_f64().unwrap_or(0.) } else { t["downloadBytes"].as_f64().unwrap_or(0.) },
                });
            }
        });
    }

    fn compiler_rows(&mut self, mut s: Div, c: &Value, cx: &mut Context<Self>) -> Div {
        let exe = c["exe"].as_str().unwrap_or("");
        let has_exe = !exe.is_empty();
        let chosen = c["chosen"].as_bool().unwrap_or(false);
        let needs_wine = c["needsWine"].as_bool().unwrap_or(false);
        let busy = self.set_ui.compiler_busy;

        let path_row = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .child(div().flex_1().min_w_0().font_family(MONO).text_size(px(12.)).text_color(muted()).truncate().child(if has_exe { exe.to_string() } else { L!("не найден") }))
            .child(dot(has_exe));
        let mut buttons = div().flex().gap(px(8.));
        if !has_exe {
            buttons = buttons.child(btn("compilerSteamBtn", Btn::Plain, Size::Sm, None, L!("Открыть в Steam")).on_click(cx.listener(|this, _, _, cx| {
                this.call("game:steamProperties", vec![], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                });
            })));
        }
        buttons = buttons.child(btn("compilerBrowseBtn", Btn::Plain, Size::Sm, None, L!("Указать вручную")).on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:browse", cx))));
        if chosen {
            buttons = buttons.child(btn("compilerForgetBtn", Btn::Plain, Size::Sm, None, L!("Сбросить")).on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:forget", cx))));
        }
        let mut about = L!("Компилятор из Dota 2 Workshop Tools собирает модели и эффекты аркан, для которых ещё нет готовой основы. Workshop Tools ставятся в Steam как бесплатное дополнение к Windows-версии игры: свойства Dota 2, вкладка «Доп. контент», галочка Dota 2 Workshop Tools.");
        if needs_wine {
            about = format!(
                "{about}\n\n{}\n\n{}",
                L!("Steam удаляет Workshop Tools, когда Dota переключают обратно на Linux-версию, поэтому приложение хранит их копию вместе с Windows-файлами самой Dota и работает с ней. Остальная игра не копируется."),
                L!("На Linux Workshop Tools ставятся, только когда Dota запущена через Proton (Свойства → Совместимость). Компилятор запускается через Wine в отдельном префиксе приложения, твой ~/.wine не трогается."),
            );
        }
        let more = self.more("compilerMore", about, cx);
        s = s.child(row_wide(L!("Компилятор ресурсов"), "").child(path_row).child(buttons).child(more));

        if needs_wine {
            let wine = c["wine"].as_str().unwrap_or("");
            let prefix_ready = c["prefixReady"].as_bool().unwrap_or(false);
            let mut wine_row = div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(div().flex_1().min_w_0().font_family(MONO).text_size(px(12.)).text_color(muted()).truncate().child(if wine.is_empty() { L!("не найден") } else { wine.to_string() }));
            if prefix_ready {
                wine_row = wine_row.child(dot(true));
            } else {
                let can = !wine.is_empty() && has_exe && !busy;
                wine_row = wine_row.child(
                    btn("compilerPrepareBtn", Btn::Plain, Size::Sm, None, L!("Подготовить Wine"))
                        .when(!can, |d| d.opacity(0.45))
                        .when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:prepare", cx)))),
                );
            }
            s = s.child(row_wide("Wine", "").child(wine_row));

            let kept = &c["kept"];
            let keepable = c["keepable"].as_bool().unwrap_or(false);
            let kept_outdated = c["keptOutdated"].as_bool().unwrap_or(false);
            if kept_outdated && kept.is_null() && !keepable {
                s = s.child(div().px(px(18.)).pb(px(10.)).text_size(px(TEXT_SM)).text_color(warning()).line_height(gpui::relative(1.45)).child(L!("Копию Workshop Tools нужно сделать заново: прежняя не взяла файлы Windows-версии самой Dota. Переключи Dota на Proton один раз, приложение скопирует всё само.")));
            }
            if !kept.is_null() || keepable {
                let has_kept = !kept.is_null();
                let label = if has_kept { L!("Копия Workshop Tools: {0} MB", (kept["bytes"].as_f64().unwrap_or(0.) / 1_048_576.).round()) } else { L!("Копии Workshop Tools нет") };
                let mut kb = div().flex().gap(px(8.));
                if keepable {
                    kb = kb.child(
                        btn("compilerKeepBtn", Btn::Plain, Size::Sm, None, if has_kept { L!("Обновить копию") } else { L!("Сохранить копию") })
                            .when(busy, |d| d.opacity(0.45))
                            .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:keep", cx)))),
                    );
                }
                if has_kept {
                    kb = kb.child(
                        btn("compilerRemoveKeptBtn", Btn::Plain, Size::Sm, None, L!("Удалить копию"))
                            .when(busy, |d| d.opacity(0.45))
                            .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:removeKept", cx)))),
                    );
                }
                s = s.child(row(label, "").child(kb));
            }
        }

        // the check: a empty model built and removed, the game untouched (CompilerBlock.tsx)
        let check = &c["check"];
        let check_ok = check["ok"].as_bool() == Some(true);
        let label = if busy { L!("Проверяю…") } else { check_text(check) };
        let can_check = has_exe && !busy;
        s = s.child(
            row(label, L!("Проверка собирает пустую модель во временном аддоне и сразу его удаляет: игра не меняется."))
                .when(!check.is_null(), |d| d.child(dot(check_ok)))
                .child(
                    btn("compilerCheckBtn", Btn::Plain, Size::Sm, None, L!("Проверить"))
                        .when(!can_check, |d| d.opacity(0.45))
                        .when(can_check, |d| d.on_click(cx.listener(|this, _, _, cx| this.compiler_action("compiler:check", cx)))),
                ),
        );
        s
    }

    /// views/settings.ts compiler actions: each answers with the state it left.
    fn compiler_action(&mut self, channel: &'static str, cx: &mut Context<Self>) {
        if self.set_ui.compiler_busy {
            return;
        }
        if matches!(channel, "compiler:prepare" | "compiler:check" | "compiler:keep" | "compiler:removeKept") {
            self.set_ui.compiler_busy = true;
            cx.notify();
        }
        self.call_raw(channel, vec![], cx, move |this, r, cx| {
            this.set_ui.compiler_busy = false;
            match r {
                Ok(v) => {
                    if let Some(state) = v.get("state").filter(|s| s.is_object()) {
                        this.set_ui.compiler = Some(state.clone());
                    }
                    if let Some(err) = v["error"].as_str() {
                        this.toast(err.to_string(), ToastKind::Error, cx);
                    } else if channel == "compiler:browse" && v["ok"].as_bool() != Some(true) {
                        // dialog cancelled: owner_compiler answers null
                    } else {
                        let word = match channel {
                            "compiler:browse" => L!("Компилятор выбран"),
                            "compiler:prepare" => L!("Wine готов"),
                            "compiler:check" => L!("Компилятор работает"),
                            "compiler:keep" => L!("Копия Workshop Tools сохранена"),
                            "compiler:removeKept" => L!("Копия Workshop Tools удалена"),
                            _ => String::new(),
                        };
                        if !word.is_empty() {
                            this.toast(word, ToastKind::Ok, cx);
                        }
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }
}
