//! The signed config's switches and `minSupported` lock as the window sees them
//! (mm-core catalog/remote_config.rs, owner/switches.rs). Read with `config:state` at start and
//! updated live by `config:changed`.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use serde_json::{json, Value};

use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::pages::widgets::{btn, framed, tile, Btn, Size};
use crate::theme::*;
use crate::{Shell, L};

const RELEASES_LATEST: &str = "https://github.com/dota2modmanager/dota2-mod-manager/releases/latest";
const MAC_RELEASE: &str = "https://github.com/dota2modmanager/dota2-mod-manager/releases/tag/mac-v";

/// `minSupported` when it locks this copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Required {
    pub version: String,
    pub newest: Option<String>,
    pub text: String,
}

/// Everything switched off right now, and the minimum-version lock when active.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Switches {
    pub off: HashMap<String, String>,
    pub required: Option<Required>,
    pub turning_off_mods: bool,
}

impl Switches {
    pub fn read(v: &Value) -> (HashMap<String, String>, Option<Required>) {
        let mut off = HashMap::new();
        if let Some(map) = v.get("off").and_then(Value::as_object) {
            for (k, val) in map {
                off.insert(k.clone(), val.as_str().unwrap_or("").to_string());
            }
        }
        let required = v.get("required").and_then(Value::as_object).and_then(|r| {
            let version = r.get("version").and_then(Value::as_str).filter(|s| !s.is_empty())?.to_string();
            let newest = r.get("newest").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
            let text = r.get("text").and_then(Value::as_str).unwrap_or("").to_string();
            Some(Required { version, newest, text })
        });
        (off, required)
    }

    pub fn note_of(&self, name: &str) -> Option<String> {
        self.off.get(name).map(|n| if n.is_empty() { L!("Временно отключено") } else { n.clone() })
    }
}

/// Where the "Open release page" fallback points when this copy cannot update itself.
pub fn release_page_url(req: &Required, macos: bool) -> String {
    if macos {
        let v = req.newest.as_deref().unwrap_or(&req.version);
        format!("{MAC_RELEASE}{v}")
    } else {
        RELEASES_LATEST.into()
    }
}

/// Quiet inline notice in place of a switched-off feature inside a screen or window.
pub fn off_inline(note: String) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(RADIUS_SM))
        .border_1()
        .border_color(border())
        .bg(surface())
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .child(icon("info", 16.).flex_none().text_color(faint()))
        .child(div().flex_1().min_w_0().child(note))
        .into_any_element()
}

/// Quiet pill laid over a fallback picture when 3D is switched off.
pub fn off_badge(note: String) -> AnyElement {
    div()
        .px_3()
        .py_1()
        .rounded_full()
        .bg(shadow_ink(0.72))
        .border_1()
        .border_color(border())
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .child(note)
        .into_any_element()
}

/// Quiet centered page shown when an entire tab is switched off (the tab stays in the bar).
pub fn off_page(title: String, note: String) -> AnyElement {
    let card = div()
        .max_w(px(460.))
        .w_full()
        .p(px(24.))
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(border())
        .bg(surface())
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(icon("info", 28.).text_color(faint()))
        .when(!title.is_empty(), |d| {
            d.child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).text_color(text()).child(title))
        })
        .child(div().text_size(px(TEXT_BASE)).text_color(muted()).text_center().child(note));
    div().flex_1().size_full().flex().items_center().justify_center().p(px(28.)).child(card).into_any_element()
}

impl Shell {
    /// The note when `name` is switched off by the signed config, or None when it is on.
    pub fn off(&self, name: &str) -> Option<String> {
        self.switches.note_of(name)
    }

    /// Apply `{ off, required }` from `config:state` or a live `config:changed` event.
    pub fn apply_switches(&mut self, v: &Value, cx: &mut Context<Self>) {
        if v.get("off").is_none() && v.get("required").is_none() {
            return;
        }
        let (off, required) = Switches::read(v);
        if self.switches.off == off && self.switches.required == required {
            return;
        }
        self.switches.off = off;
        self.switches.required = required;
        if self.off("movies").is_some() {
            self.mod_info.movie.stop();
            self.hero_faces.stop();
            self.studio.portraits.movie.stop();
            self.clip = None;
        }
        if self.off("minigames").is_some() {
            self.event.play = None;
        }
        cx.notify();
    }

    fn required_disable_mods(&mut self, cx: &mut Context<Self>) {
        if self.master_off || self.switches.turning_off_mods {
            return;
        }
        self.switches.turning_off_mods = true;
        cx.notify();
        // mods:setMaster takes `enabled`: false switches every mod off
        self.call("mods:setMaster", vec![json!(false)], cx, |this, r, cx| {
            this.switches.turning_off_mods = false;
            match r {
                Ok(_) => {
                    this.master_off = true;
                    this.toast(L!("Все моды выключены"), ToastKind::Ok, cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    /// Full-window non-closable lock when this copy is below `minSupported`.
    pub fn required_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let req = self.switches.required.as_ref()?;
        let body_text = if req.text.is_empty() {
            L!("Эта версия больше не поддерживается. Обнови приложение, чтобы продолжить.")
        } else {
            req.text.clone()
        };
        let (update_label, update_busy) = self.required_update_button();
        let mods_off = self.master_off;
        let mods_busy = self.switches.turning_off_mods;
        let mods_label = if mods_off {
            L!("Моды выключены")
        } else if mods_busy {
            L!("Выключаю моды…")
        } else {
            L!("Выключить моды")
        };
        let version_line = match &req.newest {
            Some(n) => format!("v{n}"),
            None => format!("v{}", req.version),
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(tile("system_update_alt", 48., primary()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(L!("Нужно обновление")))
                    .child(div().text_size(px(TEXT_SM)).text_color(faint()).child(version_line)),
            );
        let update_btn = btn("requiredUpdateBtn", Btn::Primary, Size::Md, Some("system_update_alt"), update_label)
            .w_full()
            .justify_center()
            .when(update_busy, |d| d.opacity(0.55).cursor_default())
            .when(!update_busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.required_update_pressed(cx))));
        let mods_btn = btn("requiredModsOffBtn", Btn::Ghost, Size::Sm, Some("toggle_off"), mods_label)
            .when(mods_off || mods_busy, |d| d.opacity(0.5).cursor_default())
            .when(!mods_off && !mods_busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.required_disable_mods(cx))));
        // it lies over the title bar and its cross
        let close_btn = btn("requiredCloseBtn", Btn::Ghost, Size::Sm, Some("close"), L!("Закрыть")).on_click(|_, window, _| window.remove_window());
        let content = div()
            .p(px(26.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(head)
            .child(div().text_size(px(14.)).line_height(gpui::relative(1.5)).text_color(muted()).child(body_text))
            .child(update_btn)
            .child(div().flex().justify_center().gap(px(8.)).pt(px(2.)).child(mods_btn).child(close_btn));
        Some(
            crate::toast_tray::covering()
                .id("requiredOverlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x030306e6))
                .occlude()
                .child(framed("requiredBox", 480., vec![content.into_any_element()]))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_off_map_and_required_payload_with_default_note_fallback() {
        let v = json!({
            "off": {
                "preview3d": "3D paused",
                "movies": "",
            },
            "required": {
                "version": "6.12.0",
                "newest": "6.12.1",
                "text": "Update now",
            }
        });
        let (off, required) = Switches::read(&v);
        let sw = Switches { off, required, turning_off_mods: false };
        assert_eq!(sw.note_of("preview3d").as_deref(), Some("3D paused"));
        assert!(sw.note_of("movies").is_some_and(|s| !s.is_empty()));
        assert_eq!(sw.note_of("catalog"), None);
        let req = sw.required.as_ref().unwrap();
        assert_eq!(req.version, "6.12.0");
        assert_eq!(req.newest.as_deref(), Some("6.12.1"));
        assert_eq!(req.text, "Update now");
        assert_eq!(release_page_url(req, true), "https://github.com/dota2modmanager/dota2-mod-manager/releases/tag/mac-v6.12.1");
        assert_eq!(release_page_url(req, false), RELEASES_LATEST);
    }

    #[test]
    fn null_or_empty_required_does_not_lock() {
        let (off, req) = Switches::read(&json!({ "off": {}, "required": null }));
        assert!(off.is_empty());
        assert!(req.is_none());
        let (_, req) = Switches::read(&json!({ "required": { "version": "", "text": "x" } }));
        assert!(req.is_none());
    }
}
