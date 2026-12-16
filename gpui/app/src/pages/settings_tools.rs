//! Settings, "Tools" (renderer/settings/CompilerBlock.tsx, GridBlock.tsx, PreviewCacheBlock.tsx,
//! SettingsScreen.tsx tools): the Source 2 picture toolchain, the resource compiler, the hero grids
//! written into the Steam account, and warming the 3D preview cache.

use gpui::{div, prelude::*, px, Context, Div, SharedString};
use serde_json::{json, Value};

use super::settings::{dot, fmt_mb, row, row_wide, section};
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

/// GridBlock.tsx KINDS: the three grids, in the order the web lists them.
const GRID_KINDS: [(&str, &str); 3] = [("winrate", "По проценту побед"), ("attribute", "По атрибутам, лучшие первыми"), ("popular", "Чаще всего берут")];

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
            s = s.child(
                row(L!("Картинки из игры и модов"), hint)
                    .child(action)
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(L!("Картинки предметов приложение берёт из самой игры: точные, без интернета и без ожидания. А моду, который приехал без превью, находит картинку в его же файлах. Без инструмента предметы грузятся из вики (медленнее и есть не для всего), а моды остаются с заглушкой. Удалить можно в любой момент."))),
            );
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

        // warming the 3D preview cache (PreviewCacheBlock.tsx)
        s = s.child(self.preview_cache_row(cx));

        // the resource compiler (CompilerBlock.tsx)
        if let Some(c) = self.set_ui.compiler.clone() {
            s = self.compiler_rows(s, &c, cx);
        }

        // the hero grids (GridBlock.tsx)
        if let Some(g) = self.set_ui.grid.clone() {
            s = self.grid_rows(s, &g, cx);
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

    fn preview_cache_row(&mut self, cx: &mut Context<Self>) -> Div {
        let ready = self.set_ui.vrf.map(|v| v.ready).unwrap_or(false);
        let game = self.set_ui.dota_valid;
        let warm = self.set_ui.warm.clone();
        let running = warm.as_ref().map(|w| w.running).unwrap_or(false);
        let mut notes: Vec<String> = vec![];
        if !ready || !game {
            notes.push(L!("Для выгрузки нужны установленная Dota 2 и инструмент Source 2."));
        }
        if let Some(w) = &warm {
            if w.total > 0 {
                let mut line = L!("Обработано героев: {0} из {1}", w.done, w.total);
                if w.failed > 0 {
                    line.push_str(&format!(" · {}", L!("Ошибки: {0}", w.failed)));
                }
                if w.partial > 0 {
                    line.push_str(&format!(" · {}", L!("Частично: {0}", w.partial)));
                }
                notes.push(line);
            }
            if !w.error.is_empty() {
                notes.push(w.error.clone());
            }
        }
        let hint = if notes.is_empty() {
            L!("По желанию: заранее выгружает GLB и ресурсы частиц для текущего набора каждого героя. При следующем открытии 3D-превью готовые файлы берутся из локального кэша. Выгрузка может занять время и место на диске. Картинки каталога не выгружаются.")
        } else {
            notes.join(" · ")
        };
        let mut controls = div().flex().items_center().gap(px(8.));
        if running {
            let stopping = warm.as_ref().map(|w| w.stopping).unwrap_or(false);
            controls = controls.child(
                btn("warmStop", Btn::Plain, Size::Sm, None, if stopping { L!("Завершаем текущего героя…") } else { L!("Остановить") })
                    .when(!stopping, |d| d.on_click(cx.listener(|this, _, _, cx| {
                        this.set_ui.warm_stop = true;
                        if let Some(w) = &mut this.set_ui.warm {
                            w.stopping = true;
                        }
                        cx.notify();
                    }))),
            );
        }
        let can = ready && game && !running;
        controls = controls.child(
            btn("warmStart", Btn::Plain, Size::Sm, None, L!("Выгрузить модели и эффекты"))
                .when(!can, |d| d.opacity(0.45))
                .when(can, |d| d.on_click(cx.listener(|this, _, _, cx| this.start_warm(cx)))),
        );
        row(L!("Кэш 3D-превью"), hint).child(controls)
    }

    /// PreviewCacheBlock.tsx prepare: the current set of each hero, warmed one hero at a time.
    fn start_warm(&mut self, cx: &mut Context<Self>) {
        if self.set_ui.warm.as_ref().is_some_and(|w| w.running) {
            return;
        }
        self.set_ui.warm_stop = false;
        self.set_ui.warm = Some(super::settings::Warm { running: true, ..Default::default() });
        cx.notify();
        self.call("cosmetics:slots", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                if this.set_ui.warm_stop {
                    if let Some(w) = &mut this.set_ui.warm {
                        w.running = false;
                        w.stopping = false;
                    }
                    return;
                }
                let mut heroes: Vec<(String, Vec<Value>)> = vec![];
                for slot in v["slots"].as_array().into_iter().flatten() {
                    let target = slot["targetId"].as_str().map(str::to_string).or_else(|| slot["targetId"].as_u64().map(|n| n.to_string()));
                    let Some(target) = target.filter(|t| !t.is_empty()) else { continue };
                    if slot["abilityFx"].as_bool() == Some(true) {
                        continue;
                    }
                    for hero in slot["heroIds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        let pick = json!({ "slot": slot["slot"], "stock": target });
                        match heroes.iter_mut().find(|(h, _)| h == hero) {
                            Some((_, picks)) => picks.push(pick),
                            None => heroes.push((hero.to_string(), vec![pick])),
                        }
                    }
                }
                if heroes.is_empty() {
                    this.set_ui.warm = Some(super::settings::Warm { error: L!("Список героев пока недоступен."), ..Default::default() });
                    return;
                }
                this.set_ui.warm_heroes = heroes;
                this.set_ui.warm = Some(super::settings::Warm { running: true, total: this.set_ui.warm_heroes.len(), ..Default::default() });
                this.warm_step(0, cx);
            }
            Err(e) => {
                this.set_ui.warm = Some(super::settings::Warm { error: e.clone(), ..Default::default() });
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    fn warm_step(&mut self, i: usize, cx: &mut Context<Self>) {
        let stop = self.set_ui.warm_stop || i >= self.set_ui.warm_heroes.len();
        if stop {
            if let Some(w) = &mut self.set_ui.warm {
                w.running = false;
                w.stopping = false;
            }
            cx.notify();
            return;
        }
        let (hero, picks) = self.set_ui.warm_heroes[i].clone();
        self.call("preview3d:warm", vec![json!(hero), json!(picks)], cx, move |this, r, cx| {
            let mut error = String::new();
            match r {
                Ok(v) if v["error"].is_string() => error = v["error"].as_str().unwrap_or("").to_string(),
                Ok(v) => {
                    if let Some(w) = &mut this.set_ui.warm {
                        w.done += 1;
                        if v["ok"].as_bool() == Some(false) {
                            w.failed += 1;
                        } else if v["missing"].as_bool() == Some(true) || v["missing"].as_u64().unwrap_or(0) > 0 {
                            w.partial += 1;
                        }
                    }
                }
                Err(e) => error = e,
            }
            if !error.is_empty() {
                if let Some(w) = &mut this.set_ui.warm {
                    w.error = error;
                    w.running = false;
                    w.stopping = false;
                }
                cx.notify();
                return;
            }
            this.warm_step(i + 1, cx);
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
        s = s.child(
            row_wide(L!("Компилятор ресурсов"), L!("Компилятор из Dota 2 Workshop Tools собирает модели и эффекты аркан, для которых ещё нет готовой основы. Workshop Tools ставятся в Steam как бесплатное дополнение к Windows-версии игры: свойства Dota 2, вкладка «Доп. контент», галочка Dota 2 Workshop Tools."))
                .child(path_row)
                .child(buttons),
        );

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
                .child(dot(check_ok))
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

    fn grid_rows(&mut self, mut s: Div, g: &Value, cx: &mut Context<Self>) -> Div {
        let account = g["account"].as_bool().unwrap_or(false);
        let accounts = g["accounts"].as_u64().unwrap_or(0);
        let all = g["all"].as_bool().unwrap_or(false);
        let kinds: Vec<String> = g["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        let busy = self.set_ui.grid_busy;
        let mut hint = if account {
            L!("Сетки появятся в выборе героя рядом с твоими, твои остаются как были. Цифры берутся с OpenDota по всем рангам за последние дни.")
        } else {
            L!("Не нашёл аккаунт Steam, в который заходила Dota 2.")
        };
        if let Some(at) = g["statsAt"].as_f64().filter(|n| *n > 0.)
            && let Some(date) = crate::data::short_date(at / 1000.)
        {
            hint.push_str(&format!(" {}", L!("Цифры от {0}.", date)));
        }
        s = s.child(row(L!("Сетки героев"), hint));
        for (kind, label_key) in GRID_KINDS {
            let on = kinds.iter().any(|k| k == kind);
            let can = !busy && account;
            let kind = kind.to_string();
            s = s.child(
                row(L!(label_key), "").child(
                    div()
                        .id(SharedString::from(format!("grid-{kind}")))
                        .cursor_pointer()
                        .child(toggle_sw(on, false))
                        .when(!can, |d| d.opacity(0.45))
                        .when(can, |d| d.on_click(cx.listener(move |this, _, _, cx| this.flip_grid(kind.clone(), on, cx)))),
                ),
            );
        }
        let can_all = !busy && accounts > 0;
        s = s.child(
            row(L!("Записать во все аккаунты"), L!("Для тех, кто переключает аккаунты Steam: сетки попадут в каждый аккаунт на этом компьютере, где запускали Dota 2 (сейчас таких {0}). Выключишь — останутся только в текущем.", accounts)).child(
                div()
                    .id("grid-all")
                    .cursor_pointer()
                    .child(toggle_sw(all, false))
                    .when(!can_all, |d| d.opacity(0.45))
                    .when(can_all, |d| d.on_click(cx.listener(move |this, _, _, cx| this.flip_grid_all(!all, cx)))),
            ),
        );
        s
    }

    /// GridBlock.tsx flip: the kinds left after this one, written at once (or removed when none).
    fn flip_grid(&mut self, kind: String, on: bool, cx: &mut Context<Self>) {
        let mut kinds: Vec<String> = self.set_ui.grid.as_ref().map(|g| g["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        if on {
            kinds.retain(|k| *k != kind);
        } else {
            kinds.push(kind);
        }
        self.set_ui.grid_busy = true;
        let (channel, args) = if kinds.is_empty() { ("grid:remove", vec![]) } else { ("grid:apply", vec![json!(kinds)]) };
        self.call(channel, args, cx, |this, r, cx| this.grid_done(r, cx));
    }

    fn flip_grid_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.set_ui.grid_busy = true;
        self.call("grid:all", vec![json!(all)], cx, |this, r, cx| this.grid_done(r, cx));
    }

    fn grid_done(&mut self, r: Result<Value, String>, cx: &mut Context<Self>) {
        self.set_ui.grid_busy = false;
        match r {
            Ok(v) if v["error"].is_string() => self.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {}
            Err(e) => self.toast(e, ToastKind::Error, cx),
        }
        self.call("grid:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.grid = Some(v);
            }
        });
    }
}
