//! What a mod's window says about a Dota update that reached the mod after its upload
//! (renderer/catalog/patch-mark.ts, core/patch-impact.ts, ModModal.tsx patch note): asked of the
//! core once a session, read by the window only; the catalog's cards say nothing. Nothing is sent
//! from here: the report is text on the clipboard and the catalog's Discord opened.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context};
use serde_json::Value;

use super::mod_window_info::fmt_date;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::theme::*;
use crate::{Shell, L};

/// api/content.ts PatchMark, the part the window reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub level: String,
    pub build: i64,
    pub date: f64,
    pub uploaded: f64,
    pub changed: i64,
    pub removed: i64,
    pub layout: i64,
    pub models: i64,
}

#[derive(Default)]
pub struct PatchMarks {
    asked: bool,
    marks: HashMap<String, Mark>,
}

fn mark_of(v: &Value) -> Mark {
    let n = |k: &str| v[k].as_i64().or_else(|| v[k].as_f64().map(|f| f as i64)).unwrap_or(0);
    Mark {
        level: v["level"].as_str().unwrap_or("").to_string(),
        build: n("build"),
        date: v["date"].as_f64().unwrap_or(0.),
        uploaded: v["uploaded"].as_f64().unwrap_or(0.),
        changed: n("changed"),
        removed: n("removed"),
        layout: n("layout"),
        models: n("models"),
    }
}

/// patch-mark.ts reportText: English, the one language every author reads; nothing about the player.
pub fn report_text(category: &str, name: &str, look: Option<&str>, m: &Mark) -> String {
    let iso = |ms: f64| fmt_iso(ms);
    let what = match m.level.as_str() {
        "layout" => format!("{} interface (layout or script)", m.layout),
        "models" => format!("{} model", m.models),
        _ => (m.changed + m.removed).to_string(),
    };
    let look = look.map(|l| format!(" [{l}]")).unwrap_or_default();
    [
        format!("Mod after a Dota update: {name}{look} ({category})"),
        format!("Dota {} ({}) changed {what} file(s) this mod replaces; the catalog file is from {}.", m.build, iso(m.date), iso(m.uploaded)),
        "Does it still work for you? It may need a rebuild on the new game files.".to_string(),
    ]
    .join("\n")
}

/// A date in ms as YYYY-MM-DD (UTC).
fn fmt_iso(ms: f64) -> String {
    if !ms.is_finite() {
        return String::new();
    }
    let z = (ms / 1000. / 86_400.).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

impl Shell {
    /// core/patch-impact.ts ask: once a session; a failure is quiet (a note missing is the way to fail).
    pub fn patch_ask(&mut self, cx: &mut Context<Self>) {
        if self.patch_marks.asked {
            return;
        }
        self.patch_marks.asked = true;
        // call_raw: offline, mm-core returns cached `marks` alongside `"error"` (owner_mods.rs:633)
        self.call_raw("catalog:patchImpact", vec![], cx, |this, r, cx| {
            // offline or an error: no marks, no note
            if let Ok(v) = r {
                this.patch_marks.marks = v["marks"].as_object().into_iter().flatten().map(|(k, m)| (k.clone(), mark_of(m))).collect();
            }
            cx.notify();
        });
    }

    /// ModModal.tsx: the note under the mod's states, for a layout change only (patchNote).
    pub fn patch_note(&mut self, category: &str, name: &str, look: Option<String>, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.patch_ask(cx);
        if category == "tools" {
            return None;
        }
        let m = self.patch_marks.marks.get(&format!("{category}|{name}|")).filter(|m| m.level == "layout").cloned()?;
        let text = L!(
            "Dota {0} ({1}) поменяла файлы интерфейса, которые подменяет этот мод: {2}. Мод загружен раньше ({3}). Многие такие моды работают и дальше; если меню выглядит не так или Dota не запускается с ним, причина может быть в этом, и автору стоит об этом знать.",
            m.build,
            fmt_date(m.date / 1000.),
            m.layout,
            fmt_date(m.uploaded / 1000.)
        );
        let report = report_text(category, name, look.as_deref(), &m);
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(warning())
                .bg(surface())
                .text_size(px(13.))
                .text_color(muted())
                .child(icon("history", 18.).flex_none().text_color(warning()))
                .child(div().flex_1().min_w_0().child(text))
                .child(btn("modPatchReport", Btn::Plain, Size::Sm, None, L!("Сообщить автору")).on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(report.clone()));
                    this.toast(L!("Текст для автора скопирован: вставь его в Discord каталога"), ToastKind::Ok, cx);
                    let url = this.catalog.news_url("discord.").unwrap_or_else(|| "https://discord.gg/PBvG8D9MxT".into());
                    let _ = crate::backend::open_with_system(&url);
                })))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn report() {
        let m = mark_of(&json!({"level": "layout", "build": 7, "date": 1_700_000_000_000.0, "uploaded": 1_600_000_000_000.0, "layout": 2}));
        let t = report_text("huds", "Pure", Some("Red"), &m);
        assert!(t.starts_with("Mod after a Dota update: Pure [Red] (huds)\nDota 7 (2023-11-14) changed 2 interface (layout or script) file(s)"));
        assert!(t.contains("is from 2020-09-13."));
    }
}
