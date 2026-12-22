//! The banners over My mods (renderer/library/Banners.tsx, FolderBanners.tsx,
//! views/library/build.ts banners(), views/library/actions.ts banner, styles/feedback.css .banner):
//! why mods are not in the game, each with at most one thing to do about it.

use std::ops::Range;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, HighlightStyle, SharedString, StyledText, Window};
use serde_json::{json, Value};

use super::lib_data::is_delisted;
use super::lib_folder::{folder_banners, folder_model, FolderAction, FolderModel};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::data::TagKind;
use crate::dialog::Dialog;
use crate::i18n::plural;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// A piece of what a banner says.
pub(super) enum Say {
    Bold(SharedString),
    Plain(SharedString),
    Code(SharedString),
    /// drawn by whoever asked, alone in its banner
    Own(AnyElement),
}

/// The pieces as one text and which of it stands out: apart, each was a block of its own, the comma
/// after the bold words began a line and a long sentence ran out of the banner.
fn joined(body: &[Say]) -> (String, Vec<(Range<usize>, bool)>) {
    let (mut all, mut marked) = (String::new(), vec![]);
    for say in body {
        let from = all.len();
        let (words, strong) = match say {
            Say::Bold(s) => (s, Some(true)),
            Say::Code(s) => (s, Some(false)),
            Say::Plain(s) => (s, None),
            Say::Own(_) => continue,
        };
        all.push_str(words);
        if let Some(bold) = strong.filter(|_| !words.is_empty()) {
            marked.push((from..all.len(), bold));
        }
    }
    (all, marked)
}

/// What the banners read beyond the list: `patch:state`, signed config marks, `settings:get` and `patch:repairState`.
#[derive(Default)]
pub struct BannerFacts {
    pub patch: Value,
    pub issues: Vec<Value>,
    pub settings: Value,
    pub repair: Value,
    /// bumped whenever any banner input changes, so `gpui::list` remeasures `Item::Head`
    pub rev: u64,
}

/// build.ts banners(): the patch's part of it.
#[derive(Debug, PartialEq, Default)]
pub struct PatchFacts {
    pub table_off: u64,
    /// the first three conflicts' mods, and how many more there are
    pub conflicts: Option<(Vec<Vec<String>>, usize)>,
    pub foreign: Option<String>,
    pub vanilla_bad: bool,
}

pub fn patch_facts(patch: &Value, schema_patch: bool, master_off: bool) -> PatchFacts {
    let n = |k: &str| patch[k].as_u64().unwrap_or(0);
    let list = patch["conflicts"].as_array().cloned().unwrap_or_default();
    let conflicts = (!list.is_empty()).then(|| {
        let lists = list.iter().take(3).map(|c| c["mods"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect()).collect();
        (lists, list.len().saturating_sub(3))
    });
    PatchFacts {
        table_off: if schema_patch || master_off { 0 } else { n("mods") + n("cosmeticsPicked") },
        conflicts,
        foreign: patch["foreign"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        vanilla_bad: patch.is_object() && patch["vanillaOk"] == false,
    }
}

/// Banners.tsx nameList: three mods by name, the rest counted.
pub fn name_list(names: &[String]) -> String {
    let shown = names.iter().take(3).map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ");
    if names.len() > 3 { format!("{shown} {}", L!("и ещё {0}", names.len() - 3)) } else { shown }
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Off,
    Info,
    Warn,
    /// `.banner.note`: advice, not news
    Quiet,
}

/// Which banners are up, in the order they stand (also what the check window reads).
#[derive(Default)]
pub struct Model {
    pub master_off: bool,
    pub patch: PatchFacts,
    pub matched: usize,
    pub updates: Vec<String>,
    /// id, name, the mark's words
    pub revoked: Vec<(String, String, String)>,
    pub delisted: Vec<String>,
    pub near_limit: Option<(u64, u64)>,
    pub folder: FolderModel,
}

impl Shell {
    /// Read again after every `mods:list`: the patch, the config's marks, the folder settings and repair state.
    pub(crate) fn ask_banners(&mut self, cx: &mut Context<Self>) {
        if self.lib.banners_asked {
            return;
        }
        self.lib.banners_asked = true;
        // call_raw: patch:state and patch:repairState return state fields alongside `"error"`
        self.call_raw("patch:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.lib.banners.patch = v;
                this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
            }
        });
        self.call("config:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.lib.banners.issues = v["issues"].as_array().cloned().unwrap_or_default();
                this.news_said(&v);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
        self.call("settings:get", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.lib.banners.settings = v;
                this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
            }
        });
        self.call_raw("patch:repairState", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.lib.banners.repair = v;
                this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
            }
        });
    }

    /// delisted.ts configIssue: the config's mark on an installed catalog mod, if it has one.
    pub(crate) fn config_issue(&self, i: usize) -> Option<(bool, String)> {
        let m = &self.installed[i];
        if m.pack || m.category_id.is_empty() || m.catalog_name.is_empty() {
            return None;
        }
        let hit = self.lib.banners.issues.iter().find(|x| x["cat"] == m.category_id.as_str() && x["mod"] == m.catalog_name.as_str())?;
        Some((hit["revoked"] == true, hit["text"].as_str().unwrap_or("").to_string()))
    }

    pub(crate) fn banner_model(&self) -> Model {
        let our_mods = self.installed.iter().filter(|x| x.category_id != "tools").count();
        let mut m = Model {
            master_off: self.master_off,
            patch: patch_facts(&self.lib.banners.patch, self.settings.schema_patch, self.master_off),
            matched: self.installed.iter().filter(|x| x.category_id != "tools" && x.matched).count() + self.lib.ext_matched,
            near_limit: self.slots.filter(|(s, _)| *s >= 90),
            folder: folder_model(&self.lib.banners.settings, &self.lib.banners.repair, &self.lib.stuck, our_mods),
            ..Default::default()
        };
        for (i, x) in self.installed.iter().enumerate() {
            if x.category_id == "tools" {
                continue;
            }
            if x.update_available {
                m.updates.push(x.name.to_string());
            }
            match self.config_issue(i) {
                Some((true, text)) => m.revoked.push((x.id.clone(), x.name.to_string(), text)),
                _ => {
                    let fr = self.lib.extras.get(&x.id).and_then(|e| e.file_ref.as_deref());
                    if is_delisted(&self.catalog, &x.category_id, &x.catalog_name, fr, x.pack) {
                        m.delisted.push(x.name.to_string());
                    }
                }
            }
        }
        m
    }

    /// Banner.tsx: an icon, what it says, at most one button.
    pub(super) fn banner_box(&self, kind: Kind, glyph: &'static str, body: Vec<Say>, action: Option<AnyElement>) -> AnyElement {
        let (words, marked) = joined(&body);
        let own = body.into_iter().filter_map(|s| if let Say::Own(e) = s { Some(e) } else { None });
        let marked: Vec<_> = marked
            .into_iter()
            .map(|(r, bold)| (r, HighlightStyle { color: Some(text().into()), font_weight: bold.then_some(FontWeight::BOLD), ..Default::default() }))
            .collect();
        let said = (!words.is_empty()).then(|| StyledText::new(words).with_highlights(marked));
        let (bg, bd, ic) = match kind {
            Kind::Warn => (alpha(gpui::rgb(0xfbbf24), 0.11), alpha(gpui::rgb(0xfbbf24), 0.32), warning()),
            Kind::Off => (alpha(gpui::rgb(0xfb7185), 0.1), alpha(gpui::rgb(0xfb7185), 0.3), danger()),
            Kind::Info => (primary_dim(), primary(), primary()),
            Kind::Quiet => (gpui::rgba(0), border(), muted()),
        };
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .rounded(px(RADIUS_SM))
            .px(px(16.))
            .py(px(12.))
            .mb(px(14.))
            .text_size(px(13.))
            .text_color(muted())
            .border_1()
            .border_color(bd)
            .bg(bg)
            .child(icon(glyph, 20.).text_color(ic).flex_none())
            .child(div().flex_1().min_w_0().children(said).children(own))
            .children(action)
            .into_any_element()
    }

    pub(super) fn bold(s: impl Into<SharedString>) -> Say {
        Say::Bold(s.into())
    }

    pub(super) fn plain(s: impl Into<SharedString>) -> Say {
        Say::Plain(s.into())
    }

    fn code(s: impl Into<SharedString>) -> Say {
        Say::Code(s.into())
    }

    pub(crate) fn lib_banners(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.ask_banners(cx);
        let b = self.banner_model();
        // the notice first, as LibraryScreen.tsx has it
        let mut out: Vec<AnyElement> = self.news_banner(cx).into_iter().collect();
        if b.master_off {
            out.push(self.banner_box(
                Kind::Off,
                "bolt",
                vec![Self::bold(L!("Моды выключены")), Self::plain(L!(" мастер-переключателем внизу справа — игра запустится ванильной. Включи, чтобы менять моды по отдельности."))],
                None,
            ));
        }
        if b.patch.table_off > 0 {
            let go = btn("allowTableBtn", Btn::Primary, Size::Sm, Some("auto_awesome"), L!("Включить"))
                .on_click(cx.listener(|this, _, _, cx| this.allow_item_table(cx, |this, ok, cx| if ok { this.load_library(cx) })));
            out.push(self.banner_box(
                Kind::Info,
                "auto_awesome",
                vec![
                    Self::bold(L!("Виды из игры и эффекты модов не работают")),
                    Self::plain(L!(": {0} в списке ждут таблицу предметов. Игра читает её, только если приложение впишет свою папку в файлы Dota.", b.patch.table_off)),
                ],
                Some(go.into_any_element()),
            ));
        }
        if b.matched > 0 {
            let go = btn("adoptAllBtn", Btn::Primary, Size::Sm, Some("library_add_check"), L!("Привязать все")).on_click(cx.listener(|this, _, _, cx| this.adopt_all(cx)));
            let words = plural(b.matched as i64, "файл опознан", "файла опознаны", "файлов опознаны");
            out.push(self.banner_box(
                Kind::Info,
                "library_add_check",
                vec![
                    Self::bold(b.matched.to_string()),
                    Self::plain(format!(" {words}{}", L!(" как моды из каталога — привяжи, чтобы получить превью и управлять как обычными."))),
                ],
                Some(go.into_any_element()),
            ));
        }
        if !b.updates.is_empty() {
            let one = b.updates.len() == 1;
            let go = btn("updateAllBtn", Btn::Primary, Size::Sm, Some("upgrade"), if one { L!("Обновить") } else { L!("Обновить все") })
                .when(self.lib.banner_busy, |d| d.opacity(0.45))
                .on_click(cx.listener(|this, _, _, cx| this.update_all(cx)));
            out.push(self.banner_box(
                Kind::Info,
                "upgrade",
                vec![
                    Self::bold(if one { L!("Вышла новая версия мода") } else { L!("Вышли новые версии модов") }),
                    Self::plain(format!(": {}{}", name_list(&b.updates), L!(". Место в порядке загрузки и включённость останутся как есть."))),
                ],
                Some(go.into_any_element()),
            ));
        }
        if !b.revoked.is_empty() {
            let one = b.revoked.len() == 1;
            let go = btn("removeRevokedBtn", Btn::Primary, Size::Sm, Some("delete"), L!("Удалить"))
                .on_click(cx.listener(|this, _, window, cx| this.remove_revoked(window, cx)));
            let list = b.revoked.iter().map(|(_, n, t)| format!("{n} ({t})")).collect::<Vec<_>>().join("; ");
            let tail = if one { L!(". Те, кто ведёт каталог, советуют его удалить.") } else { L!(". Те, кто ведёт каталог, советуют их удалить.") };
            out.push(self.banner_box(
                Kind::Warn,
                "gpp_bad",
                vec![Self::bold(if one { L!("Мод отозван") } else { L!("Моды отозваны") }), Self::plain(format!(": {list}{tail}"))],
                Some(go.into_any_element()),
            ));
        }
        if !b.delisted.is_empty() {
            let one = b.delisted.len() == 1;
            out.push(self.banner_box(
                Kind::Info,
                "block",
                vec![
                    Self::bold(if one { L!("Мод убран из каталога") } else { L!("Моды убраны из каталога") }),
                    Self::plain(format!(": {}{}", name_list(&b.delisted), L!(". Их сняли автор или каталог, обновлений не будет. Если в игре что-то не так (чёрный экран, вылет), начни с них: удали или выключи."))),
                ],
                None,
            ));
        }
        if let Some((slots, ceil)) = b.near_limit.filter(|_| !b.master_off) {
            let go = btn("combineHintBtn", Btn::Primary, Size::Sm, Some("merge"), L!("Объединить")).on_click(cx.listener(|this, _, _, cx| this.combine_hint(cx)));
            out.push(self.banner_box(
                Kind::Warn,
                "warning",
                vec![
                    Self::plain(format!("{} ", L!("Занято"))),
                    Self::bold(slots.to_string()),
                    Self::plain(L!(" из {0} слотов. Игра не грузит больше ~99 отдельных паков — объедини моды в один, чтобы уместить больше.", ceil)),
                ],
                Some(go.into_any_element()),
            ));
        }
        if let Some((lists, more)) = &b.patch.conflicts {
            let list = lists.iter().map(|m| format!("«{}»", m.join("» / «"))).collect::<Vec<_>>().join(", ");
            let more = if *more > 0 { format!(" {}", L!("и ещё {0}", more)) } else { String::new() };
            out.push(self.banner_box(
                Kind::Warn,
                "warning",
                vec![
                    Self::bold(L!("Моды спорят за один предмет")),
                    Self::plain(format!(": {list}{more}{}", L!(". В таблицу попадёт правка того мода, что установлен последним — выключи лишний."))),
                ],
                None,
            ));
        }
        if let Some(f) = &b.patch.foreign {
            out.push(self.banner_box(
                Kind::Warn,
                "warning",
                vec![
                    Self::bold(L!("В gameinfo уже прописан другой патчер")),
                    Self::plain(format!(": {f}")),
                    Self::plain(L!(". Два патчера в одном файле уживаются плохо — включай наш только если тем не пользуешься.")),
                ],
                None,
            ));
        }
        if b.patch.vanilla_bad {
            out.push(self.banner_box(
                Kind::Warn,
                "warning",
                vec![
                    Self::bold(L!("Файл игры не совпадает с подписью Dota")),
                    Self::plain(L!(". Пока так, клиент может не пускать в матчмейкинг — и моды тут ни при чём. Приложение не смогло восстановить оригинал само: проверь целостность файлов Dota 2 через Steam, это чинит за минуту.")),
                ],
                None,
            ));
        }
        for fb in folder_banners(&b.folder) {
            let mut body = vec![Self::bold(fb.bold)];
            if let Some(err) = fb.code {
                body.push(Self::plain(": "));
                body.push(Self::code(err));
            }
            body.push(Self::plain(fb.rest));
            let action = fb.action.map(|a| match a {
                FolderAction::MoveFrom(suffix) => btn(SharedString::from(format!("moveFrom-{suffix}")), Btn::Primary, Size::Sm, Some("drive_file_move"), L!("Перенести сюда"))
                    .on_click(cx.listener(move |this, _, _, cx| this.move_lang_from(suffix.clone(), cx)))
                    .into_any_element(),
                FolderAction::RussianVoiceSeen => btn("russianVoiceSeenBtn", Btn::Ghost, Size::Sm, None, L!("Понятно"))
                    .on_click(cx.listener(|this, _, _, cx| this.mark_russian_voice_seen(cx)))
                    .into_any_element(),
                FolderAction::ReinstallStuck => btn("reinstallStuckBtn", Btn::Primary, Size::Sm, Some("download"), L!("Поставить заново"))
                    .when(self.lib.banner_busy, |d| d.opacity(0.45))
                    .on_click(cx.listener(|this, _, _, cx| this.reinstall_stuck(cx)))
                    .into_any_element(),
                FolderAction::RepairNow { label } => btn("repairNowBtn", Btn::Primary, Size::Sm, Some("refresh"), label)
                    .when(self.lib.banner_busy, |d| d.opacity(0.45))
                    .on_click(cx.listener(|this, _, _, cx| this.repair_now(cx)))
                    .into_any_element(),
                FolderAction::RepairSeen => btn("repairSeenBtn", Btn::Ghost, Size::Sm, None, L!("Понятно"))
                    .on_click(cx.listener(|this, _, _, cx| this.repair_seen(cx)))
                    .into_any_element(),
            });
            out.push(self.banner_box(if fb.warn { Kind::Warn } else { Kind::Info }, fb.icon, body, action));
        }
        out
    }

    /// actions.ts updateAll: one after another, then the list again.
    fn update_all(&mut self, cx: &mut Context<Self>) {
        if self.lib.banner_busy {
            return;
        }
        let ids: Vec<String> = self.installed.iter().filter(|m| m.update_available).map(|m| m.id.clone()).collect();
        self.lib.banner_busy = true;
        self.update_next(ids, cx);
    }

    fn update_next(&mut self, mut ids: Vec<String>, cx: &mut Context<Self>) {
        if ids.is_empty() {
            self.lib.banner_busy = false;
            self.load_library(cx);
            return;
        }
        let id = ids.remove(0);
        let name = self.installed.iter().find(|m| m.id == id).map(|m| m.name.to_string()).unwrap_or_default();
        self.call("mods:update", vec![json!(id)], cx, move |this, r, cx| {
            match r {
                Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                Ok(_) => {}
                Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
            }
            this.update_next(ids, cx);
        });
    }

    /// actions.ts adoptAll: the recognised records, then the recognised foreign files, one at a time.
    fn adopt_all(&mut self, cx: &mut Context<Self>) {
        if self.lib.banner_busy {
            return;
        }
        let mut jobs: Vec<(&'static str, Vec<Value>)> =
            self.installed.iter().filter(|m| m.matched).map(|m| ("mods:adoptMod", vec![json!(m.id), Value::Null])).collect();
        for f in self.external.iter().filter(|f| !f.dup && !f.own && f.tags.iter().any(|t| t.kind == TagKind::Match)) {
            jobs.push(match f.icon {
                "arrow_selector_tool" => ("mods:adoptCursor", vec![Value::Null]),
                "text_fields" => ("mods:adoptFont", vec![json!(f.name), Value::Null]),
                _ => ("mods:adoptExternal", vec![json!(f.key), Value::Null]),
            });
        }
        if jobs.is_empty() {
            return;
        }
        self.lib.banner_busy = true;
        let total = jobs.len();
        self.adopt_next(jobs, total, cx);
    }

    fn adopt_next(&mut self, mut jobs: Vec<(&'static str, Vec<Value>)>, total: usize, cx: &mut Context<Self>) {
        if jobs.is_empty() {
            self.lib.banner_busy = false;
            self.toast(L!("Привязано: {0}", total), ToastKind::Ok, cx);
            self.load_library(cx);
            return;
        }
        let (channel, args) = jobs.remove(0);
        self.call(channel, args, cx, move |this, r, cx| {
            match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(_) => {}
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.adopt_next(jobs, total, cx);
        });
    }

    /// actions.ts removeRevoked: asked first.
    fn remove_revoked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.banner_model().revoked.into_iter().map(|r| r.0).collect();
        if ids.is_empty() {
            return;
        }
        let d = Dialog::confirm(L!("Удалить отозванные моды ({0})?", ids.len()), L!("Удалить"), true, move |this, cx| {
            this.call("mods:removeMany", vec![json!(ids.clone())], cx, |this, r, cx| {
                match r {
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                    Ok(v) => match v["errors"].as_array().and_then(|a| a.first()).and_then(Value::as_str) {
                        Some(e) => this.toast(e.to_string(), ToastKind::Error, cx),
                        None => this.toast(L!("Удалено"), ToastKind::Ok, cx),
                    },
                }
                this.load_library(cx);
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// A call that only needs the list read again: what it answered wrong is said first.
    pub(crate) fn reloaded(&mut self, r: Result<Value, String>, cx: &mut Context<Self>) {
        match r {
            Err(e) => self.toast(e, ToastKind::Error, cx),
            Ok(v) => {
                if let Some(e) = v["error"].as_str().or_else(|| v["errors"].as_array().and_then(|a| a.first()).and_then(Value::as_str)) {
                    self.toast(e.to_string(), ToastKind::Error, cx);
                }
            }
        }
        self.load_library(cx);
    }

    /// actions.ts combine: the picker is not ported, so the mods that can go into a pack are ticked
    /// and the bulk bar offers "Объединить в пак".
    fn combine_hint(&mut self, cx: &mut Context<Self>) {
        self.lib.sel = self.installed.iter().filter(|m| m.packable).map(|m| m.id.clone()).collect();
        cx.notify();
    }

    /// actions.ts moveFrom: pull stranded mods from another `dota_<suffix>` folder into ours.
    fn move_lang_from(&mut self, suffix: String, cx: &mut Context<Self>) {
        self.call("settings:moveLangFiles", vec![json!(suffix)], cx, |this, r, cx| {
            match r {
                Err(e) => this.toast(e, ToastKind::Error, cx),
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => this.toast(L!("Перенесено файлов: {0}", v["moved"].as_u64().unwrap_or(0)), ToastKind::Ok, cx),
            }
            this.load_library(cx);
        });
    }

    /// actions.ts russianVoiceSeen: dismiss the Russian voice notice permanently.
    fn mark_russian_voice_seen(&mut self, cx: &mut Context<Self>) {
        self.call("settings:set", vec![json!("russianVoiceSeen"), json!(true)], cx, |this, r, cx| {
            match r {
                Ok(v) => {
                    this.lib.banners.settings = v;
                    this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// actions.ts reinstallStuck: download again each font/cursor Steam reverted without a cached archive.
    fn reinstall_stuck(&mut self, cx: &mut Context<Self>) {
        if self.lib.banner_busy {
            return;
        }
        let jobs: Vec<(String, Value)> = self
            .lib
            .stuck
            .iter()
            .filter_map(|(id, _)| {
                let rec = self.installed.iter().find(|r| &r.id == id)?;
                let extra = self.lib.extras.get(&rec.id);
                let payload = json!({
                    "categoryId": rec.category_id,
                    "name": rec.catalog_name,
                    "styleLabel": rec.style_label,
                    "fileRef": extra.and_then(|e| e.file_ref.as_deref()),
                    "preview": extra.and_then(|e| e.preview.as_deref()),
                });
                Some((rec.name.to_string(), payload))
            })
            .collect();
        if jobs.is_empty() {
            return;
        }
        self.lib.banner_busy = true;
        self.reinstall_next(jobs, cx);
    }

    fn reinstall_next(&mut self, mut jobs: Vec<(String, Value)>, cx: &mut Context<Self>) {
        if jobs.is_empty() {
            self.lib.banner_busy = false;
            self.load_library(cx);
            return;
        }
        let (name, payload) = jobs.remove(0);
        self.call("mods:install", vec![payload], cx, move |this, r, cx| {
            match r {
                Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                Ok(_) => {}
                Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
            }
            this.reinstall_next(jobs, cx);
        });
    }

    /// actions.ts repairNow: re-run patch repair on demand ("I closed the game, try again").
    fn repair_now(&mut self, cx: &mut Context<Self>) {
        if self.lib.banner_busy {
            return;
        }
        self.lib.banner_busy = true;
        // call_raw: a failed repair returns `{ state: "failed", error }` and must update the banner
        self.call_raw("patch:repairNow", vec![], cx, |this, r, cx| {
            this.lib.banner_busy = false;
            match r {
                Ok(v) => {
                    if v["state"] == "waiting" {
                        this.toast(L!("Dota всё ещё запущена — закрой её полностью"), ToastKind::Info, cx);
                    }
                    this.lib.banners.repair = v;
                    this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// actions.ts repairSeen: dismiss the "Dota updated" banner.
    fn repair_seen(&mut self, cx: &mut Context<Self>) {
        self.call("patch:repairSeen", vec![], cx, |this, r, cx| {
            match r {
                Ok(v) => {
                    this.lib.banners.repair = v;
                    this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_banner_says_is_one_text() {
        let (words, marked) = joined(&[Say::Bold("Dota".into()), Say::Plain(", папка ".into()), Say::Code("ru".into()), Say::Plain("".into())]);
        assert_eq!(words, "Dota, папка ru");
        assert_eq!(marked.iter().map(|(r, b)| (&words[r.clone()], *b)).collect::<Vec<_>>(), [("Dota", true), ("ru", false)]);
    }

    #[test]
    fn the_table_is_asked_for_only_when_it_is_off_and_mods_are_on() {
        let p = json!({ "mods": 2, "cosmeticsPicked": 1 });
        assert_eq!(patch_facts(&p, false, false).table_off, 3);
        assert_eq!(patch_facts(&p, true, false).table_off, 0);
        assert_eq!(patch_facts(&p, false, true).table_off, 0);
    }

    #[test]
    fn conflicts_show_three_and_count_the_rest() {
        let c: Vec<Value> = (0..5).map(|i| json!({ "mods": [format!("a{i}"), "b"] })).collect();
        let f = patch_facts(&json!({ "conflicts": c }), true, false);
        let (lists, more) = f.conflicts.unwrap();
        assert_eq!((lists.len(), more), (3, 2));
        assert_eq!(lists[0], vec!["a0".to_string(), "b".to_string()]);
    }

    #[test]
    fn a_bad_signature_needs_a_patch_state_that_said_so() {
        assert!(!patch_facts(&Value::Null, true, false).vanilla_bad);
        assert!(!patch_facts(&json!({ "vanillaOk": true }), true, false).vanilla_bad);
        assert!(patch_facts(&json!({ "vanillaOk": false, "foreign": "x" }), true, false).vanilla_bad);
        assert_eq!(patch_facts(&json!({ "foreign": "" }), true, false).foreign, None);
    }
}
