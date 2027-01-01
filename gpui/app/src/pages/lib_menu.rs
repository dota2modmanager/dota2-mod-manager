//! The row's right-button menu and what it does (views/library/record-actions.ts menuFor,
//! views/library/label.ts, library/labels.ts, library/drag.ts, shell/drop.ts).

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{anchored, deferred, div, prelude::*, px, AnyElement, App, Context, FontWeight, Render, Window};
use serde_json::{json, Value};

use super::lib_data::{BuiltBy, StaleFix};
use super::studio::StudioTool;
use super::widgets::hung;
use crate::feel::Comes;
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::theme::*;
use crate::{Page, Shell, L};

/// One thing the menu can do; the row it does it to is the menu's own id.
#[derive(Clone, Copy)]
pub enum MenuAction {
    Move(i32),
    /// the window that built the mod
    Rebuild,
    Export,
    Unpack,
    Publish,
    Parts,
    Split,
    Update,
    FixStaleMap,
    ClearPrePatch,
    DropIcons,
    Label,
    ClearLabel,
    AddToPack,
    Disband,
    Remove,
}

/// ui/menu.ts MenuItem: a word with an icon, or a line between groups.
#[derive(Clone)]
pub struct MenuEntry {
    pub label: String,
    pub icon: &'static str,
    pub danger: bool,
    pub disabled: bool,
    pub separator: bool,
    pub action: Option<MenuAction>,
}

/// The menu open over the list, at the click's window coordinates.
pub struct RowMenu {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub items: Vec<MenuEntry>,
}

/// What menuFor reads off a record, so the item rules can be tested without a window.
pub struct MenuRec {
    pub pack: bool,
    /// order.ts Place: the zone ends the arrows stop at; None for no place in the order
    pub place: Option<(bool, bool)>,
    pub update_available: bool,
    pub cursor: bool,
    pub lang_dir: bool,
    pub subjects: u64,
    pub no_item_icons: bool,
    /// rec.publish is set: the item to publish it to the catalog is on offer
    pub publish: bool,
    pub heroes_or_imported: bool,
    pub pre_patch: bool,
    pub has_label: bool,
    /// record.partsOff: how many items are switched off inside the pack (mod-parts.ts)
    pub parts_off: usize,
    /// the stale-map fix on offer, if any (terrain-age.ts staleFix)
    pub stale_fix: Option<StaleFix>,
    pub built_by: Option<BuiltBy>,
}

fn entry(label: String, icon: &'static str, action: MenuAction) -> MenuEntry {
    MenuEntry { label, icon, danger: false, disabled: false, separator: false, action: Some(action) }
}

fn separator() -> MenuEntry {
    MenuEntry { label: String::new(), icon: "", danger: false, disabled: false, separator: true, action: None }
}

/// record-actions.ts menuFor: the items, their order and their conditions, less the unported ones.
pub fn menu_entries(r: &MenuRec) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = vec![];
    let naming = |out: &mut Vec<MenuEntry>| {
        out.push(entry(L!("Подписать"), "edit", MenuAction::Label));
        if r.has_label {
            out.push(entry(L!("Убрать подпись"), "label_off", MenuAction::ClearLabel));
        }
    };
    // orderItems: on offer for every mod with a place, stopped at the ends of its zone
    let order = |out: &mut Vec<MenuEntry>| {
        if let Some((first, last)) = r.place {
            let mut up = entry(L!("Загружать раньше"), "keyboard_arrow_up", MenuAction::Move(-1));
            up.disabled = first;
            let mut down = entry(L!("Загружать позже"), "keyboard_arrow_down", MenuAction::Move(1));
            down.disabled = last;
            out.push(up);
            out.push(down);
        }
    };
    if r.pack {
        out.push(entry(L!("Добавить моды в пак"), "add", MenuAction::AddToPack));
        out.push(entry(L!("Разобрать на отдельные моды"), "call_split", MenuAction::Disband));
        if r.lang_dir {
            out.push(entry(L!("Сохранить одним файлом"), "save", MenuAction::Export));
            if r.lang_dir && r.publish {
                out.push(entry(L!("Опубликовать в каталог"), "publish", MenuAction::Publish));
            }
        }
        naming(&mut out);
        if r.place.is_some() {
            out.push(separator());
        }
        order(&mut out);
        out.push(separator());
    } else {
        // record-actions.ts staleItem: a terrain the new map left behind, when a fix is on offer
        let stale = r.stale_fix.filter(|f| f.actionable());
        if let Some(fix) = stale {
            let label = if fix == StaleFix::Update { L!("Обновить под новую карту") } else { L!("Пересобрать под новую карту") };
            out.push(entry(label, "history", MenuAction::FixStaleMap));
        }
        if r.update_available {
            out.push(entry(L!("Обновить до новой версии"), "upgrade", MenuAction::Update));
        }
        if stale.is_some() || r.update_available {
            out.push(separator());
        }
        // another colour or look is chosen in the window that built it, not here
        if let Some(by) = r.built_by.as_ref() {
            let (label, ic) = match by {
                BuiltBy::Arcana(..) => (L!("Перекрасить"), "palette"),
                BuiltBy::Paint(_) => (L!("Перекрасить"), "format_paint"),
                BuiltBy::Sounds(_) => (L!("Изменить звуки"), "graphic_eq"),
                BuiltBy::Icons(_) | BuiltBy::ItemIcons => (L!("Изменить иконки"), "imagesmode"),
                BuiltBy::Tool(StudioTool::Background) => (L!("Изменить фон"), "wallpaper"),
                BuiltBy::Tool(StudioTool::Hud) => (L!("Изменить размер"), "aspect_ratio"),
                BuiltBy::Tool(StudioTool::Cursor) => (L!("Изменить курсор"), "arrow_selector_tool"),
                BuiltBy::Tool(StudioTool::Rank) => (L!("Изменить ранг и уровни"), "military_tech"),
                BuiltBy::Tool(StudioTool::AbilityTexts) => (L!("Изменить тексты"), "text_fields"),
                BuiltBy::Tool(StudioTool::Font) => (L!("Изменить шрифт"), "font_download"),
                BuiltBy::Tool(_) => (L!("Изменить вид"), "tune"),
            };
            out.push(entry(label, ic, MenuAction::Rebuild));
            out.push(separator());
        }
        order(&mut out);
        if r.place.is_some() {
            out.push(separator());
        }
        if r.cursor || r.lang_dir {
            let label = if r.cursor { L!("Сохранить курсор архивом") } else { L!("Сохранить одним файлом") };
            out.push(entry(label, "save", MenuAction::Export));
        }
        if r.lang_dir {
            out.push(entry(L!("Распаковать в папку"), "folder_open", MenuAction::Unpack));
            if r.publish {
                out.push(entry(L!("Опубликовать в каталог"), "publish", MenuAction::Publish));
            }
            // record-actions.ts: the pack's items with their switches (mod-parts.ts)
            let label = if r.parts_off > 0 { L!("Предметы пака (выключено: {0})", r.parts_off) } else { L!("Предметы пака") };
            out.push(entry(label, "checklist", MenuAction::Parts));
        }
        if r.subjects >= 2 {
            out.push(entry(L!("Разобрать по героям"), "call_split", MenuAction::Split));
        }
        if r.lang_dir && !r.no_item_icons && r.heroes_or_imported {
            out.push(entry(L!("Убрать иконки предметов"), "hide_image", MenuAction::DropIcons));
        }
        if r.pre_patch {
            out.push(entry(L!("Убрать метку «до патча»"), "done", MenuAction::ClearPrePatch));
        }
        naming(&mut out);
        out.push(separator());
    }
    let mut remove = entry(L!("Удалить"), "delete", MenuAction::Remove);
    remove.danger = true;
    out.push(remove);
    out
}

/// order.ts loadOrder: each ordered row's index and whether it stands at an end of its zone.
pub fn order_places(ordered: &[(String, bool)]) -> HashMap<String, (usize, bool, bool)> {
    ordered
        .iter()
        .enumerate()
        .map(|(i, (id, zone))| {
            let first = i == 0 || ordered[i - 1].1 != *zone;
            let last = i + 1 == ordered.len() || ordered[i + 1].1 != *zone;
            (id.clone(), (i, first, last))
        })
        .collect()
}

/// drag.ts: the drop place counts the other rows, the dragged one out of the list; the pointer
/// over a row's top half lands before it, over its bottom half after it.
pub fn drop_index(from: usize, at: usize, before: bool) -> usize {
    if at == from {
        return from;
    }
    let row = if at > from { at - 1 } else { at };
    if before { row } else { row + 1 }
}

/// labels.ts LABEL_MAX: a row has room for a name, not a note.
pub const LABEL_MAX: usize = 80;

/// labels.ts recLabelKey.
pub fn rec_label_key(id: &str) -> String {
    format!("rec:{id}")
}

/// labels.ts fileLabelKey: the name in the folder, without the .off a switched-off file carries.
pub fn file_label_key(name: &str) -> String {
    let lower = name.to_lowercase();
    let bare = lower.strip_suffix(".off").unwrap_or(&lower);
    format!("file:{bare}")
}

/// labels.ts withLabel's cleaning: whitespace collapsed, trimmed, cut to LABEL_MAX.
pub fn clean_label(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LABEL_MAX).collect()
}

/// labels.ts withLabel: the map with one label set, or taken away by an empty one.
pub fn with_label(map: &HashMap<String, String>, key: &str, text: Option<&str>) -> HashMap<String, String> {
    let mut next = map.clone();
    let clean = clean_label(text.unwrap_or(""));
    if clean.is_empty() {
        next.remove(key);
    } else {
        next.insert(key.to_string(), clean);
    }
    next
}

/// The modLabels map as settings:get has it.
pub fn labels_from(v: &Value) -> HashMap<String, String> {
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str().filter(|s| !s.is_empty())?.to_string())))
        .collect()
}

/// format.ts fmtMB.
fn fmt_mb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1024. / 1024.)
}

/// drop.ts baseName.
fn base_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or("")
}

/// drop.ts isPresetName.
pub fn is_preset_name(name: &str) -> bool {
    name.to_lowercase().ends_with(".d2mm")
}

/// drop.ts isModName: a .vpk, a .zip, or a folder (no extension) the core walks for .vpk files.
pub fn is_mod_name(name: &str) -> bool {
    let l = name.to_lowercase();
    if l.ends_with(".vpk") || l.ends_with(".zip") {
        return true;
    }
    match l.rfind('.') {
        Some(at) => {
            let ext = &l[at + 1..];
            ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric())
        }
        None => true,
    }
}

/// drag.ts: the row carried by its grip; `from` is its place in the whole load order.
pub struct DragMod {
    pub id: String,
    pub from: usize,
}

/// The dragged row under the pointer (drag.ts: the row follows, it does not snap between slots).
pub struct DragGhost {
    pub name: String,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            // drawn outside the window's root, whose font it does not get: without this it takes the
            // system's, and GPUI ends the app on a Linux that has none it knows (report 67DNQY)
            .font_family(FONT)
            .max_w(px(320.))
            .truncate()
            .px(px(14.))
            .py(px(8.))
            .rounded(px(RADIUS_SM))
            .bg(surface_solid())
            .border_1()
            .border_color(primary())
            .text_size(px(13.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(text())
            .shadow(vec![shadow_of(shadow_ink(0.55), 0., 8., 24.)])
            .child(self.name.clone())
    }
}

impl Shell {
    /// order.ts loadOrder: the rows with a pakNN, in the order the game loads them, with zones.
    pub fn lib_order(&self) -> Vec<(String, bool)> {
        let mut rows: Vec<&crate::data::Installed> = self.installed.iter().filter(|m| m.pak_no.is_some()).collect();
        rows.sort_by_key(|m| m.pak_no.unwrap_or(u32::MAX));
        rows.into_iter().map(|m| (m.id.clone(), m.zone_priority)).collect()
    }

    /// The row's menu at the click (ui/menu.ts openMenu): right button or the row's own icon.
    pub fn open_row_menu(&mut self, id: &str, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let r = MenuRec {
            pack: m.pack,
            place: self.lib.order.get(id).map(|&(_, first, last)| (first, last)),
            update_available: m.update_available,
            cursor: m.cursor,
            lang_dir: m.lang_dir,
            subjects: m.subjects,
            no_item_icons: m.no_item_icons,
            publish: !m.publish.is_empty(),
            heroes_or_imported: m.category_id == "heroes" || m.category_id == "imported",
            pre_patch: m.pre_patch,
            has_label: self.lib.labels.get(&rec_label_key(id)).is_some_and(|s| !s.is_empty()),
            parts_off: self.lib.extras.get(id).map_or(0, |e| e.parts_off),
            stale_fix: Some(self.row_stale_fix(id)),
            built_by: self.lib.extras.get(id).and_then(|e| e.built_by.clone()),
        };
        self.lib.menu = Some(RowMenu { id: id.to_string(), x: f32::from(at.x), y: f32::from(at.y), items: menu_entries(&r) });
        cx.notify();
    }

    /// controls.css .ctx-menu: over everything, kept inside the window, a click outside closes it.
    pub fn lib_menu_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.lib.menu.as_ref()?;
        let items = menu.items.clone();
        Some(
            deferred(
                anchored().position(gpui::point(px(menu.x), px(menu.y))).snap_to_window_with_margin(px(8.)).child(hung(
                    div()
                        .id("libRowMenu")
                        .comes("libRowMenu")
                        .occlude()
                        .min_w(px(208.))
                        .p_1()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .bg(surface_solid())
                        .shadow(vec![shadow_of(shadow_ink(0.55), 0., 10., 34.)])
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.lib.menu = None;
                            cx.notify();
                        }))
                        .children(items.into_iter().enumerate().map(|(i, it)| {
                            if it.separator {
                                return div().h(px(1.)).my_1().mx_2().bg(border()).into_any_element();
                            }
                            let (is_danger, disabled) = (it.danger, it.disabled);
                            div()
                                .id(("libMenuItem", i))
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_2()
                                .rounded(px(RADIUS_XS))
                                .text_size(px(TEXT_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .text_color(if is_danger { danger() } else { muted() })
                                .when(disabled, |d| d.opacity(0.45))
                                .when(!disabled, |d| {
                                    d.hover(move |s| {
                                        s.bg(if is_danger { alpha(danger(), 0.14) } else { state_hover() })
                                            .text_color(if is_danger { danger() } else { text() })
                                    })
                                })
                                .child(icon(it.icon, 16.).text_color(if is_danger { danger() } else { primary() }))
                                .child(it.label.clone())
                                .when(!disabled, |d| {
                                    let action = it.action;
                                    d.on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(action) = action {
                                            this.pick_menu(action, window, cx);
                                        }
                                    }))
                                })
                                .into_any_element()
                        })),
                    |this, _| this.lib.menu = None,
                    cx,
                )),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// The picked item: the menu closes first, then the row's action runs.
    fn pick_menu(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.lib.menu.take() else { return };
        cx.notify();
        let id = menu.id;
        match action {
            MenuAction::Move(dir) => {
                // record-actions.ts moveRecord
                self.call("mods:move", vec![json!(id), json!(dir)], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                    this.load_library(cx);
                });
            }
            MenuAction::Rebuild => {
                if let Some(by) = self.lib.extras.get(&id).and_then(|e| e.built_by.clone()) {
                    self.studio_from_library(by, cx);
                }
            }
            MenuAction::Export => self.export_record(id, cx),
            MenuAction::Unpack => self.unpack_record(id, cx),
            MenuAction::Publish => self.publish_record(id, cx),
            MenuAction::Parts => self.open_parts(id, cx),
            MenuAction::Split => self.split_record(id, window, cx),
            MenuAction::Update => self.update_record(id, cx),
            MenuAction::FixStaleMap => self.open_stalemap(id, cx),
            MenuAction::AddToPack => self.open_pick(id, cx),
            MenuAction::ClearPrePatch => {
                self.call("mods:clearPrePatch", vec![json!(id)], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                    this.load_library(cx);
                });
            }
            MenuAction::DropIcons => self.drop_item_icons(id, window, cx),
            MenuAction::Label => self.ask_label(id, window, cx),
            MenuAction::ClearLabel => self.save_label(rec_label_key(&id), None, cx),
            MenuAction::Disband => self.disband_pack(id, window, cx),
            MenuAction::Remove => self.ask_remove(id, window, cx),
        }
    }

    /// record-actions.ts publishRecord: a record that falls short says what it lacks, else its draft opens.
    fn publish_record(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let (verdict, name) = (m.publish.clone(), m.name.to_string());
        if verdict != "ok" {
            return self.toast(verdict, ToastKind::Info, cx);
        }
        self.creator_from_record(id, name, cx);
    }

    fn rec_name(&self, id: &str) -> String {
        self.installed.iter().find(|m| m.id == id).map(|m| m.name.to_string()).unwrap_or_default()
    }

    /// record-actions.ts exportRecord.
    fn export_record(&mut self, id: String, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        self.toast(L!("Собираю «{0}» в один файл…", name), ToastKind::Info, cx);
        self.call("mods:exportSingle", vec![json!(id)], cx, move |this, r, cx| {
            match r {
                Ok(v) if v["cancelled"] == true => {}
                Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                Ok(v) => this.toast(L!("{0} сохранён одним файлом ({1} MB)", name, fmt_mb(v["size"].as_f64().unwrap_or(0.))), ToastKind::Ok, cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// record-actions.ts unpackRecord.
    fn unpack_record(&mut self, id: String, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        self.call("mods:unpackToFolder", vec![json!(id)], cx, move |this, r, cx| {
            match r {
                Ok(v) if v["cancelled"] == true => return,
                Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                Ok(v) => this.toast(
                    L!("«{0}»: распакован, файлов — {1} ({2} MB)", name, v["files"].as_u64().unwrap_or(0), fmt_mb(v["bytes"].as_f64().unwrap_or(0.))),
                    ToastKind::Ok,
                    cx,
                ),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// record-actions.ts splitRecord.
    fn split_record(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        let d = Dialog::confirm(
            L!("Разбить «{0}» на отдельные моды по героям? Исходный файл заменится на отдельные, каждый можно будет включать и удалять по отдельности.", name),
            L!("Разобрать"),
            true,
            move |this, cx| {
                this.call("mods:splitMod", vec![json!(id)], cx, |this, r, cx| {
                    match r {
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                        Ok(v) => {
                            let names: Vec<&str> = v["names"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                            this.toast(L!("Разобрано на {0}: {1}", v["count"], names.join(", ")), ToastKind::Ok, cx);
                        }
                    }
                    this.load_library(cx);
                });
            },
        );
        self.open_dialog(d, window, cx);
    }

    /// record-actions.ts updateRecord: the download shows on the bar like an install.
    fn update_record(&mut self, id: String, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        self.call("mods:update", vec![json!(id)], cx, move |this, r, cx| {
            match r {
                Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                Ok(v) => {
                    if v["staleOff"].as_array().is_some_and(|a| !a.is_empty()) {
                        this.toast(L!("Обновлён, но остался выключенным: новый файл всё ещё собран под прежнюю карту."), ToastKind::Info, cx);
                    } else {
                        this.toast(L!("«{0}» обновлён", name), ToastKind::Ok, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
        });
    }

    /// record-actions.ts dropItemIcons.
    fn drop_item_icons(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        let d = Dialog::confirm(
            L!("Убрать из «{0}» иконки предметов? Блинк, БКБ и другие предметы снова будут с обычными картинками на всех героях. Вернуть их можно, только поставив мод заново.", name),
            L!("Убрать"),
            true,
            move |this, cx| {
                let name = name.clone();
                this.call("mods:dropItemIcons", vec![json!(id)], cx, move |this, r, cx| {
                    match r {
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                        Ok(v) => {
                            if v["dropped"].as_u64().unwrap_or(0) == 0 {
                                this.toast(L!("В этом моде нет иконок предметов"), ToastKind::Info, cx)
                            } else {
                                this.toast(L!("«{0}»: убрано иконок предметов: {1}", name, v["dropped"]), ToastKind::Ok, cx)
                            }
                        }
                    }
                    this.load_library(cx);
                });
            },
        );
        self.open_dialog(d, window, cx);
    }

    /// record-actions.ts disbandPack.
    fn disband_pack(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.rec_name(&id);
        let d = Dialog::confirm(L!("Разобрать пак «{0}» на отдельные моды? Каждый мод снова займёт свой слот.", name), L!("Разобрать"), true, move |this, cx| {
            this.call("packs:disband", vec![json!(id)], cx, |this, r, cx| {
                match r {
                    Err(e) => this.toast(e, ToastKind::Error, cx),
                    Ok(v) => {
                        let names: Vec<&str> = v["names"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                        let mut shown = names.iter().take(4).copied().collect::<Vec<_>>().join(", ");
                        if names.len() > 4 {
                            shown.push('…');
                        }
                        this.toast(L!("Разобрано на {0}: {1}", v["count"], shown), ToastKind::Ok, cx);
                    }
                }
                this.load_library(cx);
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// label.ts askLabel: the row's own name, asked for in a prompt.
    pub fn ask_label(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let what = m.name.to_string();
        self.prompt_label(rec_label_key(&id), what, window, cx);
    }

    /// Rows.tsx ExternalRow's label button: a foreign file is keyed by its name in the folder.
    pub fn ask_label_file(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.external.iter().find(|f| f.key == key) else { return };
        let what = f.file_name.clone().unwrap_or_else(|| f.name.clone());
        self.prompt_label(file_label_key(&key), what, window, cx);
    }

    fn prompt_label(&mut self, key: String, what: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_field(String::new(), cx);
        let now = self.lib.labels.get(&key).cloned().unwrap_or_default();
        input.update(cx, |i, cx| i.set_text(&now, cx));
        let d = Dialog::prompt(
            L!("Своё название для «{0}». Его видно только здесь: файл в игре не переименовывается. Пустое поле вернёт прежнее.", what),
            input,
            L!("Сохранить"),
            move |this, text, cx| this.save_label(key.clone(), Some(text), cx),
        )
        .allow_empty();
        self.open_dialog(d, window, cx);
    }

    /// label.ts save: modLabels read fresh right before the write, so a name kept elsewhere
    /// (the Electron window open on the same data) is not lost.
    pub fn save_label(&mut self, key: String, text: Option<String>, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                let next = with_label(&labels_from(&v["modLabels"]), &key, text.as_deref());
                this.call("settings:set", vec![json!("modLabels"), json!(next)], cx, |this, r, cx| {
                    match r {
                        Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                        Ok(v) => this.lib.labels = labels_from(&v["modLabels"]),
                        Err(e) => this.toast(e, ToastKind::Error, cx),
                    }
                    cx.notify();
                });
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// drag.ts stop / actions.ts reorder: the place counts the other rows; no move onto itself.
    pub fn drop_mod(&mut self, drag: &DragMod, cx: &mut Context<Self>) {
        let Some((at, before)) = self.lib.drag_over.take() else { return };
        let to = drop_index(drag.from, at, before);
        cx.notify();
        if to == drag.from {
            return;
        }
        self.call("mods:reorder", vec![json!(drag.id), json!(to)], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
            this.load_library(cx);
        });
    }

    /// shell/drop.ts dropPaths: the file says what to do with it, not the open tab.
    pub fn files_dropped(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
        if let Some(p) = paths.iter().find(|p| is_preset_name(base_name(p))) {
            let p = p.clone();
            self.call("presets:importFile", vec![json!(p)], cx, |this, r, cx| match r {
                Ok(v) => this.preset_arrived(&v, cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
            return;
        }
        let mods: Vec<String> = paths.into_iter().filter(|p| is_mod_name(base_name(p))).collect();
        if !mods.is_empty() {
            self.go(Page::MyMods, cx);
            self.call("mods:importPaths", vec![json!(mods)], cx, |this, r, cx| {
                this.import_result(r, cx);
            });
            return;
        }
        self.toast(L!("Сюда можно бросить моды (.vpk, архив, папку) или пресет .d2mm"), ToastKind::Info, cx);
    }

    /// feedback.css body.dropping: the hint while files hang over the window.
    pub fn drop_hint(&self, cx: &App) -> Option<AnyElement> {
        if !self.file_drag || !cx.has_active_drag() {
            return None;
        }
        // the cursors' tiles take a picture and light up under it: the hint would lie over them
        if self.studio.tool == Some(super::studio::StudioTool::Cursor) {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .border_2()
                .border_color(primary())
                .rounded(px(RADIUS_LG))
                .bg(gpui::rgba(0x08080dd1))
                .text_color(primary())
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(L!("Сюда можно бросить моды (.vpk, архив, папку) или пресет .d2mm"))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::lib_data::built_by;
    use super::*;

    fn rec() -> MenuRec {
        MenuRec {
            pack: false,
            place: None,
            update_available: false,
            cursor: false,
            lang_dir: false,
            subjects: 0,
            no_item_icons: false,
            publish: false,
            heroes_or_imported: false,
            pre_patch: false,
            has_label: false,
            parts_off: 0,
            stale_fix: None,
            built_by: None,
        }
    }

    fn labels_of(items: &[MenuEntry]) -> Vec<String> {
        items.iter().map(|i| if i.separator { "|".to_string() } else { i.label.clone() }).collect()
    }

    #[test]
    fn a_full_mod_menu_follows_menu_for() {
        let r = MenuRec {
            place: Some((false, false)),
            update_available: true,
            lang_dir: true,
            subjects: 3,
            heroes_or_imported: true,
            pre_patch: true,
            has_label: true,
            ..rec()
        };
        assert_eq!(
            labels_of(&menu_entries(&r)),
            vec![
                L!("Обновить до новой версии"), "|".to_string(),
                L!("Загружать раньше"), L!("Загружать позже"), "|".to_string(),
                L!("Сохранить одним файлом"), L!("Распаковать в папку"), L!("Предметы пака"), L!("Разобрать по героям"),
                L!("Убрать иконки предметов"), L!("Убрать метку «до патча»"),
                L!("Подписать"), L!("Убрать подпись"), "|".to_string(), L!("Удалить"),
            ]
        );
    }

    #[test]
    fn a_bare_mod_offers_only_a_name_and_delete() {
        assert_eq!(labels_of(&menu_entries(&rec())), vec![L!("Подписать"), "|".to_string(), L!("Удалить")]);
    }

    #[test]
    fn a_pack_menu_disbands_and_stops_at_the_zone_end() {
        let r = MenuRec { pack: true, place: Some((true, false)), lang_dir: true, ..rec() };
        let items = menu_entries(&r);
        assert_eq!(
            labels_of(&items),
            vec![
                L!("Добавить моды в пак"), L!("Разобрать на отдельные моды"), L!("Сохранить одним файлом"), L!("Подписать"), "|".to_string(),
                L!("Загружать раньше"), L!("Загружать позже"), "|".to_string(), L!("Удалить"),
            ]
        );
        // zoneFirst disables "earlier", zoneLast leaves "later" live
        assert!(items[5].disabled && !items[6].disabled);
        assert!(items.last().unwrap().danger);
    }

    #[test]
    fn a_mod_the_app_built_opens_the_window_that_built_it() {
        let hero = json!({ "paint": "juggernaut", "label": "Juggernaut", "layers": {} });
        assert_eq!(built_by(&hero), Some(BuiltBy::Paint("juggernaut".into())));
        let gem = json!({ "set": "techies-arcana", "color": [1, 2, 3] });
        assert_eq!(built_by(&gem), Some(BuiltBy::Arcana("techies-arcana", Some([1, 2, 3]))));
        assert_eq!(built_by(&json!({ "hud": 0.9 })), Some(BuiltBy::Tool(StudioTool::Hud)));
        assert_eq!(built_by(&json!({ "abilityTexts": {} })), Some(BuiltBy::Tool(StudioTool::AbilityTexts)));
        assert_eq!(built_by(&json!({ "map": "trees" })), None);
        // no pak of its own, only files over the game's fonts
        let font = MenuRec { built_by: built_by(&json!({ "ownFont": {} })), ..rec() };
        assert_eq!(labels_of(&menu_entries(&font))[0], L!("Изменить шрифт"));
        assert_eq!(built_by(&Value::Null), None);
        let r = MenuRec { built_by: built_by(&hero), place: Some((true, true)), ..rec() };
        assert_eq!(labels_of(&menu_entries(&r))[..3], [L!("Перекрасить"), "|".to_string(), L!("Загружать раньше")]);
        // the map's windows are not the rank's
        for g in [json!({ "map": ["base:winter"] }), json!({ "decor": ["grass"] })] {
            let r = MenuRec { built_by: built_by(&g), ..rec() };
            assert_eq!(labels_of(&menu_entries(&r))[0], L!("Изменить вид"));
        }
    }

    #[test]
    fn the_cursor_exports_as_an_archive_and_icons_stay_off_once_dropped() {
        let r = MenuRec { cursor: true, lang_dir: true, no_item_icons: true, heroes_or_imported: true, ..rec() };
        let labels = labels_of(&menu_entries(&r));
        assert!(labels.contains(&L!("Сохранить курсор архивом")));
        assert!(!labels.contains(&L!("Убрать иконки предметов")));
    }

    #[test]
    fn the_parts_item_counts_what_is_off_and_a_stale_fix_leads_the_menu() {
        let r = MenuRec { lang_dir: true, parts_off: 3, stale_fix: Some(StaleFix::Update), ..rec() };
        let labels = labels_of(&menu_entries(&r));
        assert!(labels.contains(&L!("Предметы пака (выключено: {0})", 3)));
        assert_eq!(labels[0], L!("Обновить под новую карту"));
        let r2 = MenuRec { lang_dir: true, stale_fix: Some(StaleFix::Rebuild), ..rec() };
        assert_eq!(labels_of(&menu_entries(&r2))[0], L!("Пересобрать под новую карту"));
        // a fix that is not on offer does not lead the menu
        let r3 = MenuRec { lang_dir: true, stale_fix: Some(StaleFix::None), ..rec() };
        assert!(!labels_of(&menu_entries(&r3)).contains(&L!("Обновить под новую карту")));
    }

    #[test]
    fn zone_ends_are_where_the_neighbour_changes_zone() {
        let rows: Vec<(String, bool)> = vec![("a".into(), true), ("b".into(), true), ("c".into(), false)];
        let places = order_places(&rows);
        assert_eq!(places["a"], (0, true, false));
        assert_eq!(places["b"], (1, false, true));
        assert_eq!(places["c"], (2, true, true));
    }

    #[test]
    fn the_drop_place_counts_the_other_rows() {
        // drag.ts: others exclude the dragged row; top half before it, bottom half after it
        assert_eq!(drop_index(2, 0, true), 0);
        assert_eq!(drop_index(2, 0, false), 1);
        assert_eq!(drop_index(0, 2, true), 1);
        assert_eq!(drop_index(0, 2, false), 2);
        // onto itself is no move, either half
        assert_eq!(drop_index(1, 1, true), 1);
        assert_eq!(drop_index(1, 1, false), 1);
    }

    #[test]
    fn labels_are_cleaned_and_keyed_as_labels_ts() {
        assert_eq!(clean_label("  Пудж,   красный  "), "Пудж, красный");
        assert_eq!(clean_label(&"x".repeat(120)).chars().count(), LABEL_MAX);
        assert_eq!(rec_label_key("m1"), "rec:m1");
        assert_eq!(file_label_key("Pak33_Dir.vpk.OFF"), "file:pak33_dir.vpk");
        let mut map = HashMap::new();
        map.insert("rec:other".to_string(), "kept".to_string());
        let next = with_label(&map, "rec:m1", Some("  своё  имя "));
        assert_eq!(next["rec:m1"], "своё имя");
        assert_eq!(next["rec:other"], "kept");
        assert!(!with_label(&next, "rec:m1", Some("   ")).contains_key("rec:m1"));
        assert!(!with_label(&next, "rec:m1", None).contains_key("rec:m1"));
    }

    #[test]
    fn dropped_names_route_as_drop_ts() {
        assert!(is_preset_name("set.d2mm") && is_preset_name("SET.D2MM"));
        assert!(!is_preset_name("set.vpk"));
        assert!(is_mod_name("mod.vpk") && is_mod_name("MOD.ZIP") && is_mod_name("Skinchanger pack"));
        assert!(!is_mod_name("notes.txt") && !is_mod_name("photo.png"));
        assert_eq!(base_name("C:\\mods\\a.vpk"), "a.vpk");
        assert_eq!(base_name("/home/u/a.d2mm"), "a.d2mm");
    }
}
