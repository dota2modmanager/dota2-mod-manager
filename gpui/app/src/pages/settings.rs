//! Settings (renderer/settings/SettingsScreen.tsx, views/settings.ts): the app's own knobs, in six
//! sections. Each block lives in its own settings_*.rs; this file keeps the one screen state, the
//! layout, and the shared row/section pieces. A switch writes with `settings:set` and reads the
//! whole view back, as views/settings.ts does.

use gpui::{div, prelude::*, px, Context, Div, Entity, FontWeight, SharedString};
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

/// The 3D preview warm-up run (PreviewCacheBlock.tsx).
#[derive(Clone, Default)]
pub struct Warm {
    pub running: bool,
    pub stopping: bool,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    pub partial: usize,
    pub error: String,
}

/// Everything the Settings screen remembers between draws, in one place (one field in Shell).
#[derive(Default)]
pub struct SettingsUi {
    loaded: bool,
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
    pub grid: Option<Value>,
    pub grid_busy: bool,
    pub warm: Option<Warm>,
    pub warm_heroes: Vec<(String, Vec<Value>)>,
    pub warm_stop: bool,
    // privacy / downloads
    pub beta: Beta,
    pub telemetry_on: bool,
    pub ping_open: bool,
    pub ping_text: String,
    // help
    pub repair: Option<Repair>,
    pub patch_trouble: bool,
    pub version: String,
    // appearance: the hero typed to wear its theme (the mascot's face)
    pub hero_input: Option<Entity<TextInput>>,
    pub hero_query: String,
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
/// the right (parts.tsx Row). `wide` puts the control under the text instead.
pub fn row(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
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
                .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_BASE)).child(label.into()))
                .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(hint.into())),
        )
}

/// A wide row: the text across the top, the control under it (parts.tsx Row wide).
pub fn row_wide(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    div()
        .px(px(18.))
        .py(px(11.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .border_t_1()
        .border_color(border())
        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_BASE)).child(label.into()))
        .child(div().text_size(px(TEXT_SM)).text_color(muted()).line_height(gpui::relative(1.45)).child(hint.into()))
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

impl Shell {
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
        self.call("grid:state", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_ui.grid = Some(v);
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

    pub fn settings_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.set_ui.loaded {
            self.load_settings_screen(cx);
        }
        div()
            .id("settings")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(px(860.))
                    .mx_auto()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(super::widgets::view_title(L!("Настройки")))
                    .child(self.settings_game(cx))
                    .child(self.settings_look(cx))
                    .child(self.settings_downloads(cx))
                    .child(self.settings_tools(cx))
                    .child(self.settings_privacy(cx))
                    .child(self.settings_help(cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_reads_as_the_web_fmt_mb() {
        assert_eq!(fmt_mb(0.), "0.0");
        assert_eq!(fmt_mb(1_572_864.), "1.5");
        assert_eq!(fmt_mb(50_331_648.), "48.0");
    }
}
