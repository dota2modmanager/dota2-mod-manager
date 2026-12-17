//! The windows a row's pill opens (views/library/covers.ts, pre-patch.ts, stale-map.ts): who covers
//! the row file by file, what a Dota patch touched, and the one click that fixes a terrain the new
//! map left behind. Also the layer that draws whichever of My mods' windows is open, and Escape.

use std::collections::HashSet;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::json;

use super::lib_data::{stale_fix_of, CoversDialog, LibOverlay, PrePatchDialog, StaleFix, StaleMapDialog};
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// covers.ts / pre-patch.ts SHOWN: how many paths a list shows before it says how many more.
const SHOWN: usize = 30;

/// `.tool-head`: a glyph, a title and a line under it.
fn tool_head(ic: &'static str, title: String, sub: String) -> gpui::Div {
    div()
        .flex().items_center().gap_3().mb_4()
        .child(icon(ic, 32.).text_color(primary()))
        .child(
            div().flex_1().min_w_0()
                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
                .child(div().mt_1().text_size(px(TEXT_XS)).text_color(muted()).line_height(gpui::relative(1.45)).child(sub)),
        )
}

/// `.cover-paths`: the summary line and, when open, the paths and how many more there are.
fn paths_view(scroll_id: gpui::SharedString, paths: &[String], total: u64, open: bool) -> gpui::Div {
    let more = total.saturating_sub(paths.len().min(SHOWN) as u64);
    div()
        .mt(px(8.)).text_size(px(TEXT_XS))
        .when(open, |d| {
            d.child(
                div().id(scroll_id).mt(px(8.)).pl(px(16.)).max_h(px(180.)).overflow_y_scroll().flex().flex_col()
                    .children(paths.iter().take(SHOWN).map(|p| {
                        div().font_family(MONO).line_height(gpui::relative(1.6)).child(p.clone())
                    })),
            )
            .when(more > 0, |d| d.child(div().mt(px(4.)).text_color(muted()).child(L!("и ещё {0}", more))))
        })
}

impl Shell {
    /// The one window open over My mods, drawn over everything (modal.css `.confirm-overlay`).
    pub fn lib_overlay_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if matches!(self.lib.overlay, Some(LibOverlay::Parts(_))) {
            return self.parts_layer(cx);
        }
        if matches!(self.lib.overlay, Some(LibOverlay::Pick(_))) {
            return self.pick_layer(cx);
        }
        if matches!(self.lib.overlay, Some(LibOverlay::Covers(_))) {
            return self.covers_layer(cx);
        }
        if matches!(self.lib.overlay, Some(LibOverlay::PrePatch(_))) {
            return self.prepatch_layer(cx);
        }
        if matches!(self.lib.overlay, Some(LibOverlay::StaleMap(_))) {
            return self.stalemap_layer(cx);
        }
        None
    }

    pub(crate) fn lib_close_overlay(&mut self, cx: &mut Context<Self>) {
        self.lib.overlay = None;
        cx.notify();
    }

    /// core/terrain-age.ts askCatalog: the catalog's ages, asked once while a stale row waits.
    pub(crate) fn ensure_ages(&mut self, cx: &mut Context<Self>) {
        if self.lib.ages_asked || !self.installed.iter().any(|m| self.lib.extras.get(&m.id).is_some_and(|e| e.stale_map)) {
            return;
        }
        self.lib.ages_asked = true;
        self.call("catalog:terrainAges", vec![], cx, |this, r, _| {
            this.lib.ages = Some(match r {
                Ok(v) => super::lib_data::Ages::from(&v),
                Err(_) => Default::default(),
            });
        });
    }

    /// The fix on offer for a row, as the pill and the menu read it.
    pub(crate) fn row_stale_fix(&self, id: &str) -> StaleFix {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return StaleFix::NotStale };
        let Some(e) = self.lib.extras.get(id) else { return StaleFix::NotStale };
        stale_fix_of(e.stale_map, &m.category_id, e.file_ref.as_deref(), e.generated_map.as_ref(), self.lib.ages.as_ref())
    }

    // ---- covers --------------------------------------------------------------------------------

    /// covers.ts showCovers: open the window for the row this key names, managed or foreign.
    pub(crate) fn open_covers(&mut self, key: String, cx: &mut Context<Self>) {
        let order = self.lib_order();
        let row_place = order.iter().any(|(id, _)| *id == key);
        let (name, covers, movable) = if let Some(m) = self.installed.iter().find(|m| m.id == key) {
            (m.name.to_string(), self.lib.extras.get(&key).map(|e| e.covered_by.clone()).unwrap_or_default(), true)
        } else if let Some(f) = self.external.iter().find(|f| f.key == key) {
            (f.name.clone(), self.lib.ext_covers.get(&key).cloned().unwrap_or_default(), false)
        } else {
            return;
        };
        if covers.is_empty() {
            return;
        }
        let targets = covers
            .iter()
            .map(|c| {
                if movable && row_place {
                    c.key.as_ref().and_then(|k| order.iter().position(|(id, _)| id == k))
                } else {
                    None
                }
            })
            .collect();
        let mut open = HashSet::new();
        if covers.len() == 1 {
            open.insert(0);
        }
        self.lib.overlay = Some(LibOverlay::Covers(CoversDialog { key, name, covers, targets, open }));
        cx.notify();
    }

    /// actions.ts covers: move this row above the winner, to its place in the load order.
    fn covers_move(&mut self, key: String, to: usize, cx: &mut Context<Self>) {
        self.lib.overlay = None;
        cx.notify();
        self.call("mods:reorder", vec![json!(key), json!(to)], cx, |this, r, cx| {
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
            this.load_library(cx);
        });
    }

    pub(crate) fn covers_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::Covers(d)) = &self.lib.overlay else { return None };
        let (key, name, covers, targets, open) = (d.key.clone(), d.name.clone(), d.covers.clone(), d.targets.clone(), d.open.clone());
        let mut blocks: Vec<AnyElement> = vec![];
        for (i, c) in covers.iter().enumerate() {
            let is_open = open.contains(&i);
            let target = targets[i];
            let move_key = key.clone();
            let head = div()
                .flex().items_center().gap_2().flex_wrap()
                .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(c.name.clone()))
                .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("файлов: {0}", c.files)))
                .when_some(target, |h, to| {
                    h.child(btn(("coverMove", i), Btn::Plain, Size::Sm, None, L!("Загружать раньше него"))
                        .on_click(cx.listener(move |this, _, _, cx| this.covers_move(move_key.clone(), to, cx))))
                });
            let summary_key = i;
            blocks.push(
                div().border_1().border_color(border()).rounded(px(RADIUS_SM)).p_3()
                    .child(head)
                    .child(
                        div().id(("coverPaths", i)).mt(px(8.)).text_size(px(TEXT_XS)).text_color(muted()).cursor_pointer()
                            .child(L!("Какие файлы"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(LibOverlay::Covers(d)) = &mut this.lib.overlay
                                    && !d.open.remove(&summary_key)
                                {
                                    d.open.insert(summary_key);
                                }
                                cx.notify();
                            })),
                    )
                    .child(paths_view(format!("coverPathsList-{i}").into(), &c.paths, c.files, is_open))
                    .into_any_element(),
            );
        }
        Some(
            div()
                .id("coversOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("coversBox").w(px(520.)).max_h(px(760.)).overflow_y_scroll()
                        .pt(px(24.)).px(px(26.)).pb(px(20.))
                        .bg(surface_solid()).border_1().border_color(border_strong()).rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(tool_head("layers", L!("Кто перекрывает «{0}»", name), L!("Игра берёт файл у мода, который загружается раньше. Остальные копии этого файла она не видит.")))
                        .child(div().flex().flex_col().gap_3().mb_4().children(blocks))
                        .child(div().flex().justify_end().child(btn("coversClose", Btn::Plain, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx))))),
                )
                .into_any_element(),
        )
    }

    // ---- pre-patch -----------------------------------------------------------------------------

    /// pre-patch.ts showPrePatch: open the window for a record with a pre-patch mark.
    pub(crate) fn open_prepatch(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let Some(e) = self.lib.extras.get(&id) else { return };
        let Some(patch) = e.pre_patch.clone() else { return };
        let (name, update_available, enabled) = (m.name.to_string(), m.update_available, m.enabled);
        // pre-patch.ts pathList: the changed list opens unless there is a removed one, and vice versa
        let (open_changed, open_removed) = (patch.removed == 0, patch.changed == 0);
        self.lib.overlay = Some(LibOverlay::PrePatch(PrePatchDialog {
            id, name, patch, update_available, enabled,
            open_changed, open_removed,
        }));
        cx.notify();
    }

    /// actions.ts prePatch: update, switch off, or take the mark off, then read main again.
    fn prepatch_choice(&mut self, id: String, choice: &'static str, cx: &mut Context<Self>) {
        self.lib.overlay = None;
        cx.notify();
        let name = self.installed.iter().find(|m| m.id == id).map(|m| m.name.to_string()).unwrap_or_default();
        match choice {
            "update" => {
                self.call("mods:update", vec![json!(id)], cx, move |this, r, cx| {
                    match r {
                        Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
                        Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                        Ok(v) => {
                            if v["staleOff"].as_array().is_some_and(|a| !a.is_empty()) {
                                this.toast(L!("Обновлён, но остался выключенным: новый файл всё ещё собран под прежнюю карту."), ToastKind::Info, cx);
                            } else {
                                this.toast(L!("«{0}» обновлён", name), ToastKind::Ok, cx);
                            }
                        }
                    }
                    this.load_library(cx);
                });
            }
            "off" => {
                self.call("mods:setEnabled", vec![json!(id), json!(false)], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                    this.load_library(cx);
                });
            }
            _ => {
                self.call("mods:clearPrePatch", vec![json!(id)], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                    this.load_library(cx);
                });
            }
        }
    }

    pub(crate) fn prepatch_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::PrePatch(d)) = &self.lib.overlay else { return None };
        let (id, name, p, update, enabled) = (d.id.clone(), d.name.clone(), d.patch.clone(), d.update_available, d.enabled);
        let (open_changed, open_removed) = (d.open_changed, d.open_removed);
        let build = p.since.as_ref().map(|s| format!(" {s}")).unwrap_or_default();
        let advice = if update {
            L!("У автора есть новая версия: обнови мод, он встанет на то же место.")
        } else {
            L!("Новой версии в каталоге нет. Если в игре что-то сломалось, выключи мод и напиши автору, какие файлы поменялись.")
        };
        let sub = format!("{} {advice}", L!("Dota{0} обновила файлы, которые подменяет этот мод. Мод возвращает их старые версии.", build));
        let mut lists: Vec<AnyElement> = vec![];
        if p.changed > 0 {
            lists.push(self.patch_paths("changed", L!("Изменены: {0}", p.changed), &p.changed_paths, p.changed, open_changed, cx));
        }
        if p.removed > 0 {
            lists.push(self.patch_paths("removed", L!("Убраны из игры: {0}", p.removed), &p.removed_paths, p.removed, open_removed, cx));
        }
        let (uid, oid, fid) = (id.clone(), id.clone(), id.clone());
        Some(
            div()
                .id("prepatchOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("prepatchBox").w(px(520.)).max_h(px(760.)).overflow_y_scroll()
                        .pt(px(24.)).px(px(26.)).pb(px(20.))
                        .bg(surface_solid()).border_1().border_color(border_strong()).rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(tool_head("history", L!("Что патч задел в «{0}»", name), sub))
                        .child(div().border_1().border_color(border()).rounded(px(RADIUS_SM)).p_3().mb_4().flex().flex_col().children(lists))
                        .child(
                            div().flex().justify_end().flex_wrap().gap(px(10.))
                                .when(update, |r| r.child(btn("preUpdate", Btn::Primary, Size::Md, None, L!("Обновить мод")).on_click(cx.listener(move |this, _, _, cx| this.prepatch_choice(uid.clone(), "update", cx)))))
                                .when(!update && enabled, |r| r.child(btn("preOff", Btn::Plain, Size::Md, None, L!("Выключить")).on_click(cx.listener(move |this, _, _, cx| this.prepatch_choice(oid.clone(), "off", cx)))))
                                .child(btn("preFine", Btn::Plain, Size::Md, None, L!("В игре всё в порядке")).on_click(cx.listener(move |this, _, _, cx| this.prepatch_choice(fid.clone(), "fine", cx))))
                                .child(btn("preClose", Btn::Plain, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// One of the pre-patch window's two path lists, with its summary toggle.
    fn patch_paths(&mut self, which: &'static str, title: String, paths: &[String], total: u64, open: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .child(
                div().id(("prePaths", if which == "changed" { 0usize } else { 1usize })).text_size(px(TEXT_XS)).text_color(muted()).cursor_pointer()
                    .child(title)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(LibOverlay::PrePatch(d)) = &mut this.lib.overlay {
                            if which == "changed" {
                                d.open_changed = !d.open_changed;
                            } else {
                                d.open_removed = !d.open_removed;
                            }
                        }
                        cx.notify();
                    })),
            )
            .child(paths_view(format!("prePathsList-{which}").into(), paths, total, open))
            .into_any_element()
    }

    // ---- stale map -----------------------------------------------------------------------------

    /// stale-map.ts showStaleMap: open only when a fix is on offer.
    pub(crate) fn open_stalemap(&mut self, id: String, cx: &mut Context<Self>) {
        let fix = self.row_stale_fix(&id);
        if !fix.actionable() {
            return;
        }
        let Some(m) = self.installed.iter().find(|m| m.id == id) else { return };
        let name = m.name.to_string();
        self.lib.overlay = Some(LibOverlay::StaleMap(StaleMapDialog { id, name, fix }));
        cx.notify();
    }

    /// record-actions.ts fixStaleMap: the catalog's new build into the slot, or a rebuild of one's own.
    fn stalemap_fix(&mut self, id: String, fix: StaleFix, cx: &mut Context<Self>) {
        self.lib.overlay = None;
        cx.notify();
        let name = self.installed.iter().find(|m| m.id == id).map(|m| m.name.to_string()).unwrap_or_default();
        if fix == StaleFix::Update {
            self.call("mods:update", vec![json!(id)], cx, move |this, r, cx| {
                match r {
                    Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
                    Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                    Ok(v) => {
                        let stale_off = v["staleOff"].as_array().is_some_and(|a| !a.is_empty());
                        if !stale_off && v["record"]["enabled"] == false {
                            let (id2, name2) = (id.clone(), name.clone());
                            this.call("mods:setEnabled", vec![json!(id2), json!(true)], cx, move |this, r, cx| {
                                match r {
                                    Err(e) => this.toast(e, ToastKind::Error, cx),
                                    Ok(_) => this.toast(L!("«{0}» обновлён под новую карту и включён", name2), ToastKind::Ok, cx),
                                }
                                this.load_library(cx);
                            });
                        } else {
                            if stale_off {
                                this.toast(L!("Обновлён, но остался выключенным: новый файл всё ещё собран под прежнюю карту."), ToastKind::Info, cx);
                            } else {
                                this.toast(L!("«{0}» обновлён", name), ToastKind::Ok, cx);
                            }
                            this.load_library(cx);
                        }
                    }
                }
            });
        } else {
            let names = self.lib.extras.get(&id).and_then(|e| e.generated_map.clone()).unwrap_or_default();
            if names.is_empty() {
                return self.toast(L!("Пересобрать не выйдет: запись потеряла свои настройки"), ToastKind::Info, cx);
            }
            self.toast(L!("Пересобираю «{0}»…", name), ToastKind::Info, cx);
            self.call("decor:install", vec![json!(names), json!(""), json!(""), json!("map")], cx, move |this, r, cx| {
                match r {
                    Err(e) => this.toast(format!("{name}: {e}"), ToastKind::Error, cx),
                    Ok(v) if v["error"].is_string() => this.toast(format!("{name}: {}", v["error"].as_str().unwrap_or("")), ToastKind::Error, cx),
                    Ok(v) => {
                        if v["record"]["enabled"] == false {
                            this.toast(L!("Пересобрана, но осталась выключенной: её основа всё ещё собрана под прежнюю карту."), ToastKind::Info, cx);
                        } else {
                            this.toast(L!("«{0}» пересобрана под новую карту и включена", name), ToastKind::Ok, cx);
                        }
                    }
                }
                this.load_library(cx);
            });
        }
    }

    pub(crate) fn stalemap_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(LibOverlay::StaleMap(d)) = &self.lib.overlay else { return None };
        let (id, name, fix) = (d.id.clone(), d.name.clone(), d.fix);
        let (label, advice) = if fix == StaleFix::Update {
            (L!("Обновить и включить"), L!("Автор выложил сборку для новой карты: обнови ландшафт, и он включится обратно."))
        } else {
            (L!("Пересобрать"), L!("Карту можно пересобрать под новую с теми же настройками — и она включится обратно."))
        };
        let sub = format!("{} {advice}", L!("Dota обновила карту, а ландшафт собран под прежнюю: с ним пропадают деревья, падает FPS и может не работать поиск матча. Он выключен."));
        Some(
            div()
                .id("stalemapOverlay").absolute().inset_0().flex().items_center().justify_center()
                .bg(gpui::rgba(0x030306db)).occlude()
                .on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))
                .child(
                    div()
                        .id("stalemapBox").w(px(520.)).max_h(px(760.)).overflow_y_scroll()
                        .pt(px(24.)).px(px(26.)).pb(px(20.))
                        .bg(surface_solid()).border_1().border_color(border_strong()).rounded(px(RADIUS_LG))
                        .shadow(vec![shadow_of(gpui::rgba(0x00000099), 0., 24., 60.)])
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(tool_head("history", L!("Карта в игре новее ландшафта «{0}»", name), sub))
                        .child(
                            div().flex().justify_end().flex_wrap().gap(px(10.))
                                .child(btn("staleFix", Btn::Primary, Size::Md, None, label).on_click(cx.listener(move |this, _, _, cx| this.stalemap_fix(id.clone(), fix, cx))))
                                .child(btn("staleClose", Btn::Plain, Size::Md, None, L!("Закрыть")).on_click(cx.listener(|this, _, _, cx| this.lib_close_overlay(cx)))),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// The pre-patch pill's title (rows.ts prePatchTag): what the patch changed and removed.
pub(crate) fn pre_patch_title(p: &super::lib_data::PrePatch) -> String {
    let build = p.since.as_ref().map(|s| format!(" {s}")).unwrap_or_default();
    let mut bits: Vec<String> = vec![];
    if p.changed > 0 {
        bits.push(L!("Dota{0} поменяла файлы, которые подменяет этот мод: {1}. Мод возвращает их старые версии, и если в игре что-то выглядит не так, начни с него. Автору пора пересобрать мод.", build, p.changed));
    }
    if p.removed > 0 {
        bits.push(L!("Dota{0} убрала файлы, которые подменяет этот мод: {1}. Эта часть мода больше ни на что не действует.", build, p.removed));
    }
    bits.join(" ")
}
