//! Settings (renderer/settings/SettingsScreen.tsx, views/settings.ts, styles/settings.css): the
//! app's own knobs, in sections listed down the left. Each block lives in its own settings_*.rs;
//! this file keeps the one screen state, the layout, and the shared row/section pieces. A switch
//! writes with `settings:set` and reads the whole view back, as views/settings.ts does.

use std::collections::HashSet;

use gpui::{div, prelude::*, px, AnyElement, Context, Div, Entity, FontWeight, ScrollHandle, SharedString, Window};
use serde_json::{json, Value};

use super::settings_look::clamp_scale;
use super::settings_themes::{load_stored_theme, CustomTheme};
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
pub struct SettingsUi {
    loaded: bool,
    pub scroll: ScrollHandle,
    /// the long explanations unfolded (parts.tsx "Подробнее")
    more_open: HashSet<&'static str>,
    /// the action whose new keys are waited for (settings_keys.rs)
    pub key_asked: Option<crate::hotkeys::Do>,
    /// interface scale in percent (70..=250, step 5; settings.json `uiScale`)
    pub scale_pct: i32,
    /// custom theme loaded from a JSON file (ThemesBlock.tsx)
    pub custom_theme: Option<CustomTheme>,
    pub secret_on: bool,
    pub blood_on: bool,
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
    // diagnostics & about
    pub repair: Option<Repair>,
    pub patch_trouble: bool,
    pub version: String,
    pub support_open: bool,
    // game: facts settings:get carries that SettingsView does not keep
    pub mod_folders: Vec<String>,
    pub lang_lock: Option<String>,
    pub dota_valid: bool,
}

impl Default for SettingsUi {
    fn default() -> Self {
        Self {
            loaded: false,
            scroll: ScrollHandle::default(),
            more_open: HashSet::new(),
            key_asked: None,
            scale_pct: 100,
            custom_theme: None,
            secret_on: false,
            blood_on: false,
            catalog_at: 0.,
            cache_bytes: 0.,
            cache_files: vec![],
            cache_open: false,
            proxy_input: None,
            proxy_value: String::new(),
            vrf: None,
            compiler: None,
            compiler_busy: false,
            beta: Beta::default(),
            telemetry_on: true,
            ping_open: false,
            ping_text: String::new(),
            repair: None,
            patch_trouble: false,
            version: String::new(),
            support_open: false,
            mod_folders: vec![],
            lang_lock: None,
            dota_valid: false,
        }
    }
}

/// ui/format.ts fmtMB: a size in MB, one decimal.
pub fn fmt_mb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1024. / 1024.)
}

/// A section card with its heading (parts.tsx Section, settings.css `.set-section`, `.set-title`).
pub fn section(ic: &str, title: String) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(border())
        .px(px(24.))
        .pt(px(16.))
        .pb(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mb(px(4.))
                .child(icon(ic, 18.).text_color(primary()))
                .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(title)),
        )
}

fn row_inner(sep: bool, label: impl Into<SharedString>, hint: impl Into<SharedString>, more: Option<AnyElement>) -> Div {
    let (label, hint) = (label.into(), hint.into());
    div()
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(24.))
        .when(sep, |d| d.border_t_1().border_color(border()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .when(!label.is_empty(), |d| d.child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_SM)).child(label)))
                .when(!hint.is_empty(), |d| d.child(hint_line(hint)))
                .children(more),
        )
}

/// One setting row: its name and a line under it on the left, the control added by the caller on
/// the right (parts.tsx Row). An empty name or line takes no room.
pub fn row(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    row_inner(true, label, hint, None)
}

/// First row right under a section heading (settings.css `.set-title + .set-row { border-top: none }`).
pub fn row_first(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    row_inner(false, label, hint, None)
}

/// A row with its whole explanation folded under the line (`Shell::more`).
pub fn row_more(label: impl Into<SharedString>, hint: impl Into<SharedString>, more: Option<AnyElement>) -> Div {
    row_inner(true, label, hint, more)
}

/// First row under a heading with a folded explanation.
pub fn row_more_first(label: impl Into<SharedString>, hint: impl Into<SharedString>, more: Option<AnyElement>) -> Div {
    row_inner(false, label, hint, more)
}

/// The quiet line under a setting's name (`.set-text .settings-hint`).
pub fn hint_line(text: SharedString) -> Div {
    div().text_size(px(12.5)).text_color(muted()).line_height(gpui::relative(1.5)).child(text)
}

fn row_wide_inner(sep: bool, label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    let hint = hint.into();
    div()
        .py(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .when(sep, |d| d.border_t_1().border_color(border()))
        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_SM)).child(label.into()))
        .when(!hint.is_empty(), |d| d.child(hint_line(hint)))
}

/// A wide row: the text across the top, the control under it (parts.tsx Row wide).
pub fn row_wide(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    row_wide_inner(true, label, hint)
}

/// First wide row right under a section heading (no top border).
pub fn row_wide_first(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    row_wide_inner(false, label, hint)
}

/// A monospace path box (settings.css `.mono.grow`).
pub fn mono_box(v: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .bg(bg_elev())
        .border_1()
        .border_color(border())
        .px(px(10.))
        .py(px(6.))
        .rounded(px(RADIUS_XS))
        .font_family(mono())
        .text_size(px(12.))
        .text_color(text())
        .truncate()
        .child(v.into())
}

/// The dot beside a path: green with a soft glow when valid, red when not (shell.css `.dot.ok`/`.bad`).
pub fn dot(ok: bool) -> Div {
    div()
        .size(px(7.))
        .flex_none()
        .rounded_full()
        .bg(if ok { success() } else { danger() })
        .when(ok, |d| d.shadow(vec![shadow_of(gpui::rgba(0x34d39980), 0., 0., 8.)]))
}

/// settings.css `.set-layout`: `grid-template-columns: 188px minmax(0, 820px); gap: var(--space-5);`
const NAV_W: f32 = 188.;
const NAV_GAP: f32 = 24.;
const BODY_W: f32 = 820.;
/// base.css `#view-root { padding: 22px 26px 90px; }`
const PAD_X: f32 = 26.;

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
                    .gap(px(2.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(primary())
                    .child(L!("Подробнее"))
                    .child(super::widgets::chevron(open, 0., 2., 16., primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.set_ui.more_open.remove(id) {
                            this.set_ui.more_open.insert(id);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |d| d.child(crate::feel::Comes::comes(hint_line(text.into()).w_full().relative(), id)))
            .into_any_element()
    }

    /// Which section index is currently being read, based on scroll position.
    fn active_section(&self, count: usize, first_item: usize) -> (usize, f32) {
        let scroll = &self.set_ui.scroll;
        let view = scroll.bounds();
        // the wheel takes the offset past the page's edge, and GPUI brings it back only while it lays
        // the page out, after this: the menu would jump there without the page
        let seen = (-f32::from(scroll.offset().y)).clamp(0., f32::from(scroll.max_offset().y).max(0.));
        let tops: Vec<f32> = (0..count).map(|i| scroll.bounds_for_item(i + first_item).map_or(f32::MAX, |b| f32::from(b.top() - view.top()))).collect();
        let end = tops.last().is_some_and(|t| *t < f32::MAX) && seen > 0. && seen >= f32::from(scroll.max_offset().y) - 2.;
        let read = section_read(&tops, seen + f32::from(view.size.height) / 4., end);
        let first_top = tops.first().copied().filter(|t| *t < f32::MAX).unwrap_or(70.);
        (read, (first_top - seen).max(16.))
    }

    fn nav_button(&self, i: usize, first_item: usize, ic: &'static str, title: String, on: bool, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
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
            .relative()
            .child(crate::feel::slid("lit", f32::from(u8::from(on)), |t| div().absolute().size_full().top_0().left_0().rounded(px(RADIUS_SM)).bg(alpha(primary_dim(), t)).into_any_element()))
            .when(on, |d| d.children(palette().glow.map(crate::theme_fx::nav_light)))
            .when(!on, |d| d.hover(|st| st.text_color(text())).child(crate::feel::veil(surface_hover(), None, Some(RADIUS_SM))))
            .child(icon(ic, 16.).text_color(if on { primary() } else { faint() }))
            .child(title)
            .on_click(cx.listener(move |this, _, _, cx| {
                let scroll = &this.set_ui.scroll;
                if let Some(b) = scroll.bounds_for_item(i + first_item) {
                    let to = (b.top() - scroll.bounds().top() - px(16.)).min(scroll.max_offset().y).max(px(0.));
                    crate::feel::scroll_to(scroll, -f32::from(to));
                }
                cx.notify();
            }))
    }

    /// The sections down the left (parts.tsx SectionNav): sticky below the title, active section lit.
    fn settings_nav(&self, left: f32, sections: &[(&'static str, String)], cx: &mut Context<Self>) -> Div {
        let (read, top) = self.active_section(sections.len(), 1);
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(NAV_W))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(sections.iter().enumerate().map(|(i, (ic, title))| self.nav_button(i, 1, ic, title.clone(), i == read, cx)))
    }

    /// Read everything the screen shows that `settings:get` does not carry (views/settings.ts
    /// renderSettings: the cache, the toolchain, the compiler, beta, the patch state).
    pub fn load_settings_screen(&mut self, cx: &mut Context<Self>) {
        self.set_ui.loaded = true;
        if self.set_ui.custom_theme.is_none()
            && let Some(t) = load_stored_theme()
        {
            set_custom_palette(Some(t.palette));
            if self.settings.theme == "custom" {
                set_theme("custom");
            }
            self.set_ui.custom_theme = Some(t);
        }
        // facts settings:get carries that SettingsView does not keep (ModFolderRow.tsx, scale, optional themes)
        self.call("settings:get", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.set_ui.lang_lock = v["langFolderLock"].as_str().map(str::to_string);
                this.set_ui.mod_folders = v["modFolders"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                this.set_ui.dota_valid = v["dotaPathValid"].as_bool().unwrap_or(false);
                this.set_ui.scale_pct = clamp_scale((v["uiScale"].as_f64().unwrap_or(1.) * 100.).round() as i32);
                this.set_ui.secret_on = v["secret"].as_bool().unwrap_or(false);
                this.set_ui.blood_on = v["blood"].as_bool().unwrap_or(false);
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
        // settings.css `@media (max-width: 860px)` collapses the left nav into a wrapping row
        let nav = width >= 860.;
        let beside = if nav { NAV_W + NAV_GAP } else { 0. };
        let pane_w = (NAV_W + NAV_GAP + BODY_W).min((width - PAD_X * 2.).max(200.));
        let left = ((width - pane_w) / 2.).max(PAD_X);
        let body_w = (pane_w - beside).max(200.);

        // SettingsScreen.tsx SECTIONS, with GPUI-only 3D-превью kept right after Инструменты
        let names = [
            ("tune", L!("Основное")),
            ("palette", L!("Темы")),
            ("sports_esports", L!("Игра")),
            ("grid_view", L!("Каталог")),
            ("download", L!("Загрузки")),
            ("construction", L!("Инструменты")),
            ("view_in_ar", L!("3D-превью")),
            ("keyboard", L!("Клавиши")),
            ("shield", L!("Приватность")),
            ("troubleshoot", L!("Диагностика")),
            ("info", L!("О программе")),
        ];
        let sections = [
            self.settings_look(cx),
            self.settings_themes(body_w, cx),
            self.settings_game(cx),
            self.settings_catalog(cx),
            self.settings_downloads(cx),
            self.settings_tools(cx),
            self.settings_3d(cx),
            self.settings_keys(body_w, cx),
            self.settings_privacy(cx),
            self.settings_diagnostics(cx),
            self.settings_about(cx),
        ];

        let narrow_nav = (!nav).then(|| {
            let (read, _) = self.active_section(names.len(), 2);
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .gap(px(2.))
                .w(px(body_w))
                .children(names.iter().enumerate().map(|(i, (ic, title))| self.nav_button(i, 2, ic, title.clone(), i == read, cx)))
        });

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
                    .gap(px(14.))
                    .pt(px(22.))
                    .pb(px(90.))
                    .pl(px(left))
                    .pr(px(PAD_X))
                    .child(div().flex_none().pb(px(2.)).child(super::widgets::view_title(L!("Настройки"))))
                    .children(narrow_nav)
                    .children(sections.into_iter().map(|s| div().flex_none().pl(px(beside)).child(s.w(px(body_w))))),
            )
            .when(nav, |d| d.child(self.settings_nav(left, &names, cx)))
            .when(self.set_ui.support_open, |d| d.child(self.support_modal(cx)))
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
