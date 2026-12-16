//! Settings, "Game" (renderer/settings/GameFilesBlock.tsx, ModFolderRow.tsx, views/settings.ts):
//! the Dota 2 folder, the folder mods are kept in, the item table the game reads, and the game's
//! own language. Turning the table on asks the question ui/game-files.ts asks; turning it off asks
//! before giving the files back.

use gpui::{div, prelude::*, px, Context, Div};
use serde_json::json;

use super::settings::{dot, row, row_more, row_wide, section, value_pill};
use super::widgets::{btn, toggle_sw, Btn, Choice, Size};
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::theme::*;
use crate::{L, Shell};

impl Shell {
    pub fn settings_game(&mut self, cx: &mut Context<Self>) -> Div {
        let path = self.settings.game_path.clone().unwrap_or_else(|| L!("не найден"));
        let valid = self.set_ui.dota_valid;
        let lang = self.settings.game_lang.clone();
        let table_on = self.settings.schema_patch;
        // the mods switched off take the edit with them on purpose
        let trouble = self.set_ui.patch_trouble && !self.master_off;

        let mut s = section("sports_esports", L!("Игра"));

        // the Dota 2 folder: where the mods are installed (views/settings.ts detect / browse)
        s = s.child(
            row_wide(L!("Путь к Dota 2"), "")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(div().flex_1().min_w_0().font_family(MONO).text_size(px(12.)).text_color(muted()).truncate().child(path))
                        .child(dot(valid)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(btn("detectBtn", Btn::Plain, Size::Sm, Some("search"), L!("Найти автоматически")).on_click(cx.listener(|this, _, _, cx| this.detect_dota(cx))))
                        .child(btn("browseBtn", Btn::Plain, Size::Sm, Some("folder_open"), L!("Указать вручную")).on_click(cx.listener(|this, _, _, cx| this.browse_dota(cx)))),
                ),
        );

        // the folder mods are kept in (ModFolderRow.tsx): auto follows the game, or a kept folder
        let now = lang.clone();
        let mut choices = vec![Choice { value: "auto".into(), label: L!("Как у игры (сейчас dota_{0})", now) }];
        let mut folders = self.set_ui.mod_folders.clone();
        if let Some(lock) = &self.set_ui.lang_lock
            && !folders.contains(lock)
        {
            folders.push(lock.clone());
        }
        for f in folders {
            choices.push(Choice { value: f.clone(), label: format!("dota_{f}") });
        }
        let lock_value = self.set_ui.lang_lock.clone().unwrap_or_else(|| "auto".into());
        let more = self.more("modFolderMore", L!("По умолчанию моды идут в папку языка, которую читает игра, и «-language» в параметрах запуска Steam переносит их туда при запуске приложения. Выбери папку, чтобы моды оставались в ней: пока в параметрах стоит другой язык, игра их не увидит, а когда уберёшь его, они на месте. Папки других языков Доты, которые есть на диске (например dota_dutch от Minify), тоже в списке: игра читает такую папку, только пока в параметрах запуска стоит «-language» с этим языком. Папку с выдуманным именем вроде dota_123 игра не читает."), cx);
        s = s.child(
            row_more(L!("Папка модов"), "", Some(more))
                .child(self.dropdown("modFolderSelect", "folder", &lock_value, None, None, choices, |this, v, cx| this.keep_mods_in(v, cx), cx)),
        );

        // the game's own language: the folder Dota mounts (read-only, as the web leaves it)
        s = s.child(row(L!("Язык"), L!("Dota сейчас берёт файлы из папки dota_{0}", lang.clone())).child(value_pill(format!("dota_{lang}"))));

        // the item table (GameFilesBlock.tsx): on means the game reads it, off gives the files back
        let state_hint = if table_on { L!("работает") } else { L!("выключена, файлы игры как у Valve") };
        let more = self.more(
            "itemTableMore",
            format!(
                "{}\n\n{}",
                L!("Приложение ставит моды двумя способами. VPK-моды кладёт в папку, которую Dota читает сама, и файлы игры не трогает. Предметы героев идут туда же. Остальные виды из игры и эффекты модов работают через таблицу предметов: ради неё приложение вписывает свою папку в gameinfo_branchspecific.gi и подписывает его в dota.signatures."),
                L!("Это и есть «небезопасный режим» прошлых версий. Выключишь его, и приложение вернёт gameinfo и dota.signatures как у Valve, а VPK-моды продолжат работать."),
            ),
            cx,
        );
        s = s.child(
            row_more(L!("Таблица предметов"), state_hint, Some(more)).child(
                div()
                    .id("itemTableSwitch")
                    .cursor_pointer()
                    .child(toggle_sw(table_on, false))
                    .on_click(cx.listener(move |this, _, window, cx| this.flip_item_table(table_on, window, cx))),
            ),
        );
        if trouble {
            s = s.child(
                div()
                    .px(px(18.))
                    .pb(px(11.))
                    .text_size(px(TEXT_SM))
                    .text_color(warning())
                    .line_height(gpui::relative(1.45))
                    .child(L!("Правку в файлах игры стёрло обновление Dota или проверка файлов Steam. Приложение впишет её заново при запуске игры кнопкой «Играть» или по кнопке «Починить приложение» ниже.")),
            );
        }

        // packing mods together when the slots run out (views/settings.ts autoPack)
        let auto_pack = self.settings.toggles.iter().find(|t| t.key == "autoPack").map(|t| t.on).unwrap_or(true);
        s = s.child(
            row(L!("Общий пак, когда кончаются слоты"), L!("Dota читает не больше 99 паков, и примерно на шестидесятом моде место кончается. Тогда приложение само сложит выключенные и самые новые моды в «Общий пак»: он занимает один слот, а каждый мод в нём включается и выключается по отдельности в «Моих модах». Выключи, если следишь за слотами сам.")).child(
                div()
                    .id("autoPackToggle")
                    .cursor_pointer()
                    .child(toggle_sw(auto_pack, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_flag("autoPack", !auto_pack, cx))),
            ),
        );
        s
    }

    fn detect_dota(&mut self, cx: &mut Context<Self>) {
        self.call("settings:detectDota", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                if let Some(found) = v.as_str().filter(|s| !s.is_empty()) {
                    this.toast(L!("Dota 2 найдена: {0}", found), ToastKind::Ok, cx);
                } else {
                    this.toast(L!("Не нашёл автоматически — укажи вручную"), ToastKind::Info, cx);
                }
                this.load_settings(cx);
                this.load_settings_screen(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn browse_dota(&mut self, cx: &mut Context<Self>) {
        self.call("settings:browseDota", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                if v["path"].as_str().is_some() {
                    this.toast(L!("Путь сохранён"), ToastKind::Ok, cx);
                }
                this.load_settings(cx);
                this.load_settings_screen(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// mod-folder.ts keepModsIn: null follows the game again, a folder keeps the mods there.
    fn keep_mods_in(&mut self, value: String, cx: &mut Context<Self>) {
        let lock = if value == "auto" { None } else { Some(value.clone()) };
        if lock == self.set_ui.lang_lock {
            return;
        }
        self.call("settings:set", vec![json!("langFolderLock"), json!(lock)], cx, move |this, r, cx| match r {
            Ok(_) => {
                this.toast(if value == "auto" { L!("Моды снова следуют за языком игры") } else { L!("Моды остаются в dota_{0}", value) }, ToastKind::Ok, cx);
                this.load_settings(cx);
                this.load_settings_screen(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// GameFilesBlock.tsx flip: on asks ui/game-files.ts's question, off asks before giving back.
    fn flip_item_table(&mut self, on: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !on {
            if !self.set_ui.dota_valid {
                self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
                return;
            }
            let msg = format!(
                "{}\n\n{}\n\n{}\n\n{}",
                L!("Включить виды из игры и эффекты"),
                L!("Предметы героев ставятся файлами и таблицы не просят. Она нужна для остального: видов из игры вроде погоды и курьеров, эффектов модов и тех частей предметов, которые файлом не передать. Чтобы Dota её прочитала, приложение впишет свою папку в два файла игры:"),
                L!("Спрашиваем один раз. Оригиналы сохраняются: в настройках, раздел «Файлы игры», они возвращаются байт в байт. После обновления Dota приложение впишет правку заново само."),
                L!("Правку файлов игры в моддинге Dota считают небезопасной. За 8+ лет мы не знаем ни одного бана за это. Гарантий всё равно не даём."),
            );
            let d = Dialog::confirm(msg, L!("Включить"), false, move |this, cx| this.set_item_table(true, cx));
            self.open_dialog(d, window, cx);
        } else {
            let d = Dialog::confirm(
                L!("Вернуть файлы игры к оригиналу? Виды из игры и эффекты модов перестанут работать, VPK-моды останутся."),
                L!("Вернуть"),
                false,
                move |this, cx| this.set_item_table(false, cx),
            );
            self.open_dialog(d, window, cx);
        }
    }

    /// ui/game-files.ts setItemTable: patch:setEnabled, then the words for what it left.
    fn set_item_table(&mut self, on: bool, cx: &mut Context<Self>) {
        self.call("patch:setEnabled", vec![json!(on)], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.settings.schema_patch = on;
                this.toast(
                    if on { L!("Готово: виды из игры и эффекты модов работают") } else { L!("Файлы игры вернулись к оригиналу. Виды из игры и эффекты модов выключены, VPK-моды работают как работали.") },
                    ToastKind::Ok,
                    cx,
                );
                this.load_settings(cx);
                this.load_settings_screen(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }
}
