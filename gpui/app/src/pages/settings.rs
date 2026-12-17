//! Settings (renderer/settings/SettingsScreen.tsx, views/settings.ts): the app's own knobs, in
//! sections listed down the left. Each block lives in its own settings_*.rs; this file keeps the one screen state, the
//! layout, and the shared row/section pieces. A switch writes with `settings:set` and reads the
//! whole view back, as views/settings.ts does.

use std::collections::HashSet;

use gpui::{div, point, prelude::*, px, AnyElement, Context, Div, Entity, FontWeight, ScrollHandle, SharedString, Window};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Shell};

/// One archive in the download cache (misc:cacheList, installer_downloads.rs CachedDownload).
#[derive(Clone)]
pub struct CacheFile {
    pub key: String,
    pub name: String,
    pub cat_id: String,
    pub bytes: f64,
}

/// The Source 2 toolchain's vrf entry (tools:state), as the tools row shows it.
#[derive(Clone, Copy, Default)]
pub struct Vrf {
    pub ready: bool,
    pub bytes: f64,
}

/// beta:state / beta:set.
#[derive(Clone, Copy, Default)]
pub struct Beta {
    pub eligible: bool,
    pub on: bool,
}

/// One line of "Repair the app" (patch:repairApp, RepairSteps.tsx).
#[derive(Clone)]
pub struct RepairStep {
    pub ok: bool,
    pub text: String,
    pub mods: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Repair {
    pub busy: bool,
    pub steps: Vec<RepairStep>,
}

/// Everything the Settings screen remembers between draws, in one place (one field in Shell).
#[derive(Default)]
pub struct SettingsUi {
    loaded: bool,
    scroll: ScrollHandle,
    /// the long explanations unfolded (parts.tsx "Подробнее")
    more_open: HashSet<&'static str>,
    /// when the catalog on this computer was fetched, in milliseconds
    pub catalog_at: f64,
    // downloads
    pub cache_bytes: f64,
    pub cache_files: Vec<CacheFile>,
    pub cache_open: bool,
    pub proxy_input: Option<Entity<TextInput>>,
    pub proxy_value: String,
    // tools
    pub vrf: Option<Vrf>,
    pub compiler: Option<Value>,
    pub compiler_busy: bool,
    // privacy / downloads
    pub beta: Beta,
    pub telemetry_on: bool,
    pub ping_open: bool,
    pub ping_text: String,
    // help
    pub repair: Option<Repair>,
    pub patch_trouble: bool,
    pub version: String,
    // game: facts settings:get carries that SettingsView does not keep
    pub mod_folders: Vec<String>,
    pub lang_lock: Option<String>,
    pub dota_valid: bool,
}

/// ui/format.ts fmtMB: a size in MB, one decimal.
pub fn fmt_mb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1024. / 1024.)
}

/// A section card with its heading (parts.tsx Section, `.set-title`).
pub fn section(ic: &str, title: String) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(border())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(18.))
                .pt(px(15.))
                .pb(px(9.))
                .child(icon(ic, 19.).text_color(primary()))
                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title)),
        )
}

/// One setting row: its name and a line under it on the left, the control added by the caller on
/// the right (parts.tsx Row). An empty name or line takes no room.
pub fn row(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    row_more(label, hint, None)
}

/// A row with its whole explanation folded under the line (`Shell::more`).
pub fn row_more(label: impl Into<SharedString>, hint: impl Into<SharedString>, more: Option<AnyElement>) -> Div {
    let (label, hint) = (label.into(), hint.into());
    div()
        .px(px(18.))
        .py(px(11.))
        .flex()
        .items_center()
        .gap(px(14.))
        .border_t_1()
        .border_color(border())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(!label.is_empty(), |d| d.child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_BASE)).child(label)))
                .when(!hint.is_empty(), |d| d.child(hint_line(hint)))
                .children(more),
        )
}

/// The quiet line under a setting's name (`.settings-hint`).
fn hint_line(text: SharedString) -> Div {
    div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(text)
}

/// A wide row: the text across the top, the control under it (parts.tsx Row wide).
pub fn row_wide(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    let hint = hint.into();
    div()
        .px(px(18.))
        .py(px(11.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .border_t_1()
        .border_color(border())
        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_BASE)).child(label.into()))
        .when(!hint.is_empty(), |d| d.child(hint_line(hint)))
}

/// A small read-only pill showing a value (the path, the language).
pub fn value_pill(v: impl Into<SharedString>) -> Div {
    div()
        .px(px(11.))
        .h(px(28.))
        .flex()
        .items_center()
        .rounded_full()
        .bg(surface_solid())
        .border_1()
        .border_color(border())
        .text_size(px(TEXT_SM))
        .child(v.into())
}

/// The dot beside a path: green when it is valid, red when not (`.dot.ok` / `.dot.bad`).
pub fn dot(ok: bool) -> Div {
    div().size(px(9.)).flex_none().rounded_full().bg(if ok { success() } else { danger() })
}

/// The list down the left and the gap beside it, shown when the window has the room.
const NAV_W: f32 = 200.;
const NAV_GAP: f32 = 24.;
const BODY_W: f32 = 860.;

/// SectionNav: the section being read is the last one whose top has gone past `line`; at the end
/// of the page it is the last one, which is too short to get there.
fn section_read(tops: &[f32], line: f32, at_end: bool) -> usize {
    if at_end {
        return tops.len().saturating_sub(1);
    }
    tops.iter().rposition(|t| *t <= line).unwrap_or(0)
}

impl Shell {
    /// A setting's whole explanation, folded until asked for (parts.tsx Row `more`).
    pub fn more(&self, id: &'static str, text: String, cx: &mut Context<Self>) -> AnyElement {
        let open = self.set_ui.more_open.contains(id);
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .child(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .cursor_pointer()
                    .text_size(px(TEXT_SM))
                    .text_color(primary())
                    .child(L!("Подробнее"))
                    .child(icon(if open { "expand_less" } else { "expand_more" }, 16.).text_color(primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.set_ui.more_open.remove(id) {
                            this.set_ui.more_open.insert(id);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |d| d.child(hint_line(text.into()).w_full()))
            .into_any_element()
    }

    /// The sections down the left (parts.tsx SectionNav): a click goes to one, the one read is lit.
    fn settings_nav(&self, left: f32, sections: &[(&'static str, String)], cx: &mut Context<Self>) -> Div {
        let scroll = &self.set_ui.scroll;
        let view = scroll.bounds();
        let seen = -f32::from(scroll.offset().y);
        // the first child is the page's title, the sections come after it
        let tops: Vec<f32> = (0..sections.len()).map(|i| scroll.bounds_for_item(i + 1).map_or(f32::MAX, |b| f32::from(b.top() - view.top()))).collect();
        let end = tops.last().is_some_and(|t| *t < f32::MAX) && seen > 0. && seen >= f32::from(scroll.max_offset().y) - 2.;
        let read = section_read(&tops, seen + f32::from(view.size.height) / 4., end);
        div().absolute().left(px(left)).top(px(76.)).w(px(NAV_W)).flex().flex_col().gap(px(1.)).children(sections.iter().enumerate().map(|(i, (ic, title))| {
            let on = i == read;
            div()
                .id(SharedString::from(format!("set-nav-{i}")))
                .px(px(12.))
                .py(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(RADIUS_SM))
                .cursor_pointer()
                .text_size(px(TEXT_SM))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { text() } else { muted() })
                .when(on, |d| d.bg(primary_dim()))
                .when(!on, |d| d.hover(|st| st.bg(state_hover())))
                .child(icon(ic, 18.).text_color(if on { primary() } else { faint() }))
                .child(title.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let scroll = &this.set_ui.scroll;
                    if let Some(b) = scroll.bounds_for_item(i + 1) {
                        let to = (b.top() - scroll.bounds().top() - px(16.)).min(scroll.max_offset().y).max(px(0.));
                        scroll.set_offset(point(px(0.), -to));
                    }
                    cx.notify();
                }))
        }))
    }

    /// Read everything the screen shows that `settings:get` does not carry (views/settings.ts
    /// renderSettings: the cache, the toolchain, the compiler, the grids, beta, the patch state).
    pub fn load_settings_screen(&mut self, cx: &mut Context<Self>) {
        self.set_ui.loaded = true;
        // the folder lock and the folders on disk, which SettingsView does not keep (ModFolderRow.tsx)
        self.call("settings:get", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.set_ui.lang_lock = v["langFolderLock"].as_str().map(str::to_string);
                this.set_ui.mod_folders = v["modFolders"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                this.set_ui.dota_valid = v["dotaPathValid"].as_bool().unwrap_or(false);
                let prev = this.set_ui.proxy_value.clone();
                let next = v["downloadProxy"].as_str().unwrap_or("").to_string();
                this.set_ui.proxy_value = next.clone();
                if let Some(input) = this.set_ui.proxy_input.clone()
                    && input.read(cx).text() == prev
                {
                    input.update(cx, |i, cx| i.set_text(&next, cx));
                }
                this.set_ui.telemetry_on = v["telemetry"].as_bool().unwrap_or(true);
            }
        });
        self.load_catalog_date(cx);
        self.call("misc:cacheSize", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.cache_bytes = v.as_f64().unwrap_or(0.);
            }
        });
        self.call("misc:cacheList", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.set_ui.cache_files = list
                    .iter()
                    .map(|f| CacheFile {
                        key: f["key"].as_str().unwrap_or("").to_string(),
                        name: f["name"].as_str().unwrap_or("").to_string(),
                        cat_id: f["categoryId"].as_str().unwrap_or("").to_string(),
                        bytes: f["bytes"].as_f64().unwrap_or(0.),
                    })
                    .collect();
            }
        });
        self.call("tools:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.vrf = v["tools"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|t| t["name"] == "vrf" && t["available"].as_bool() != Some(false))
                    .map(|t| Vrf {
                        ready: t["ready"].as_bool().unwrap_or(false),
                        bytes: if t["ready"].as_bool() == Some(true) { t["installedBytes"].as_f64().unwrap_or(0.) } else { t["downloadBytes"].as_f64().unwrap_or(0.) },
                    });
            }
        });
        self.call("compiler:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.compiler = Some(v);
            }
        });
        self.call("beta:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.beta = Beta { eligible: v["eligible"].as_bool().unwrap_or(false), on: v["on"].as_bool().unwrap_or(false) };
            }
        });
        self.call("patch:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                // GameFilesBlock.tsx trouble(): the edit fell off or half-landed
                this.set_ui.patch_trouble = this.settings.schema_patch
                    && (v["stale"].as_bool().unwrap_or(false)
                        || !v["patched"].as_bool().unwrap_or(false)
                        || (v["signable"].as_bool().unwrap_or(false) && !v["signed"].as_bool().unwrap_or(false))
                        || v["foreign"].as_bool().unwrap_or(false));
            }
        });
        self.call("app:version", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.version = v.as_str().map(str::to_string).unwrap_or_else(|| v["version"].as_str().unwrap_or("").to_string());
            }
        });
    }

    /// When the catalog was fetched, for the "Обновлён" row.
    pub fn load_catalog_date(&mut self, cx: &mut Context<Self>) {
        self.call("catalog:load", vec![json!(false)], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.catalog_at = v["fetchedAt"].as_f64().unwrap_or(0.);
            }
        });
    }

    /// views/settings.ts flip + set: show the new position at once, write it, read the view back.
    pub fn set_flag(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        if let Some(t) = self.settings.toggles.iter_mut().find(|t| t.key == key) {
            t.on = on;
        }
        self.call("settings:set", vec![json!(key), json!(on)], cx, move |this, r, cx| match r {
            Ok(_) => this.load_settings(cx),
            Err(e) => {
                if let Some(t) = this.settings.toggles.iter_mut().find(|t| t.key == key) {
                    t.on = !on;
                }
                this.toast(e, ToastKind::Error, cx);
            }
        });
    }

    pub fn settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.set_ui.loaded {
            self.load_settings_screen(cx);
        }
        let width = f32::from(window.viewport_size().width);
        let nav = width >= 1000.;
        let beside = if nav { NAV_W + NAV_GAP } else { 0. };
        let left = ((width - beside - BODY_W) / 2.).max(24.);
        let names = [
            ("tune", L!("Основное")),
            ("sports_esports", L!("Игра")),
            ("grid_view", L!("Каталог")),
            ("download", L!("Загрузки")),
            ("construction", L!("Инструменты")),
            ("view_in_ar", L!("3D-превью")),
            ("shield", L!("Приватность")),
            ("troubleshoot", L!("Помощь")),
        ];
        let sections = [
            self.settings_look(cx),
            self.settings_game(cx),
            self.settings_catalog(cx),
            self.settings_downloads(cx),
            self.settings_tools(cx),
            self.settings_3d(cx),
            self.settings_privacy(cx),
            self.settings_help(cx),
        ];
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .child(
                div()
                    .id("settings")
                    .track_scroll(&self.set_ui.scroll)
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .py_6()
                    .pl(px(left + beside))
                    .pr_6()
                    .child(div().flex_none().child(super::widgets::view_title(L!("Настройки"))))
                    .children(sections.into_iter().map(|s| s.flex_none().w_full().max_w(px(BODY_W)))),
            )
            .when(nav, |d| d.child(self.settings_nav(left, &names, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_read_is_the_last_one_past_the_line() {
        let tops = [80., 500., 900., 1000.];
        assert_eq!(section_read(&tops, 200., false), 0);
        assert_eq!(section_read(&tops, 520., false), 1);
        assert_eq!(section_read(&tops, 950., true), 3);
        // nothing measured yet, on the first frame
        assert_eq!(section_read(&[f32::MAX; 4], 0., false), 0);
    }

    #[test]
    fn a_size_reads_as_the_web_fmt_mb() {
        assert_eq!(fmt_mb(0.), "0.0");
        assert_eq!(fmt_mb(1_572_864.), "1.5");
        assert_eq!(fmt_mb(50_331_648.), "48.0");
    }
}
