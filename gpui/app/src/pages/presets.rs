//! Presets (renderer/presets/, styles/presets.css): what is on now saved under a name, and put
//! back with one press. A card leads with the mods' pictures and a line of counts by category,
//! as PresetCard.tsx does; a received preset waits to be installed. Renaming, updating and the
//! ways to send one to somebody else are views/presets.ts's.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, AnyView, App, Context, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use super::preset_community::PAGE;
use super::widgets::{btn, view_title, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::i18n::plural;
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::words::{cat_icon, cat_name, cosmetic_meta};
use crate::{L, Shell};

/// Pictures on a card before the rest is a count (views/presets.ts STRIP).
const STRIP: usize = 12;

/// A themed hover tooltip for preset tags, buttons and hero item icons.
struct Tip(SharedString);

impl gpui::Render for Tip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(FONT)
            .max_w(px(320.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(RADIUS_XS))
            .bg(surface_solid())
            .border_1()
            .border_color(border_strong())
            .text_size(px(12.))
            .line_height(gpui::relative(1.4))
            .text_color(text())
            .shadow(vec![shadow_of(shadow_ink(0.5), 0., 6., 18.)])
            .child(self.0.clone())
    }
}

pub fn tip(text: String) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |_window, cx| cx.new(|_| Tip(text.clone())).into()
}

/// One tile in a preset card's cover strip (already truncated to STRIP before pictures are asked for).
#[derive(Clone)]
pub enum StripTile {
    Mod { preview: Option<String>, glyph: &'static str },
    Look { item: String, glyph: &'static str },
    Absent { glyph: &'static str, title: String },
}

/// The covers a card of the person's own preset shows, in its order (preset_picture.rs draws them).
pub fn covers_of(cards: &[std::sync::Arc<CachedPreset>], id: &str) -> Vec<String> {
    let own = cards.iter().find_map(|c| match &**c {
        CachedPreset::Own(o) if o.id == id => Some(o),
        _ => None,
    });
    own.into_iter()
        .flat_map(|o| &o.strip)
        .filter_map(|t| match t {
            StripTile::Mod { preview, .. } => preview.clone(),
            _ => None,
        })
        .collect()
}

/// Precomputed own preset card (views/presets.ts ownCard), cached until presets/library/catalog/lang change.
pub struct CachedOwn {
    raw_index: usize,
    id: String,
    name: String,
    on: Option<String>,
    count: String,
    absent_count: usize,
    absent_title: String,
    done: bool,
    empty: bool,
    link_title: String,
    strip: Vec<StripTile>,
    rest: usize,
    chips: Vec<(String, &'static str, usize)>,
}

/// Precomputed received preset card (views/presets.ts sharedCard).
pub struct CachedShared {
    id: String,
    name: String,
    tag: String,
    total: String,
    note: Option<String>,
    mods_line: String,
    warn: Option<String>,
}

pub enum CachedPreset {
    Own(CachedOwn),
    Shared(CachedShared),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PresetRow {
    Head,
    OwnEmpty,
    Own(usize),
    CommHead,
    CommEmpty,
    Comm(usize),
    CommMore(usize),
    Tail,
}

/// Virtualised list state for the Presets screen, kept in PresetUi across frames.
pub struct PresetListState {
    rows: Vec<PresetRow>,
    sig: u64,
    state: gpui::ListState,
}

/// views/presets.ts mods(n): a count in the window's own plural.
fn mods(n: usize) -> String {
    format!("{n} {}", plural(n as i64, "мод", "мода", "модов"))
}

/// Index of the first row that differs between the old and new virtualised lists, so `splice`
/// preserves measured heights and scroll position above the change (e.g. clicking "Показать ещё"
/// or typing in the community search box keeps `CommHead` in place).
fn diff_prefix(old: &[PresetRow], new: &[PresetRow]) -> usize {
    old.iter().zip(new.iter()).position(|(a, b)| a != b).unwrap_or(old.len().min(new.len()))
}

impl Shell {
    pub fn load_presets(&mut self, cx: &mut Context<Self>) {
        self.call("presets:list", vec![], cx, |this, r, _| {
            if let Ok(Value::Array(list)) = r {
                this.presets = list;
                this.preset_ui.own_rev = this.preset_ui.own_rev.wrapping_add(1);
            }
        });
    }

    /// views/presets.ts save: an empty name is a word, not a call; the field clears on success.
    fn save_preset(&mut self, cx: &mut Context<Self>) {
        let name = self.preset_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.toast(L!("Введи название пресета"), ToastKind::Info, cx);
            return;
        }
        self.call("presets:save", vec![json!(name.clone())], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(_) => {
                this.preset_input.update(cx, |i, cx| i.set_text("", cx));
                this.toast(L!("Пресет «{0}» сохранён", name), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets.ts apply and resolve: the same words for what went on, and a channel that
    /// rejects must not leave the button lying about it.
    fn preset_action(&mut self, channel: &'static str, id: String, cx: &mut Context<Self>) {
        if self.busy_preset.is_some() {
            return;
        }
        // views/presets.ts apply: a preset with looks from the game asks for the item table first;
        // a "not now" still applies the mods (ui/game-files.ts allowItemTable)
        let waits = channel == "presets:apply"
            && self.presets.iter().find(|p| p["id"] == id.as_str()).is_some_and(|p| {
                p["picks"].as_array().into_iter().flatten().any(|x| !mm_core::schema::item_goes_as_files(x["slot"].as_str().unwrap_or(""), x["name"].as_str().unwrap_or("")))
            });
        if waits {
            self.allow_item_table(cx, move |this, _, cx| this.preset_action_now(channel, id, cx));
        } else {
            self.preset_action_now(channel, id, cx);
        }
    }

    /// The apply or resolve call itself, after the table question when one was needed.
    fn preset_action_now(&mut self, channel: &'static str, id: String, cx: &mut Context<Self>) {
        // tableLooks: the waiting word after a refusal, as views/presets.ts says it
        let waits = channel == "presets:apply"
            && !self.settings.schema_patch
            && self.presets.iter().find(|p| p["id"] == id.as_str()).is_some_and(|p| {
                p["picks"].as_array().into_iter().flatten().any(|x| !mm_core::schema::item_goes_as_files(x["slot"].as_str().unwrap_or(""), x["name"].as_str().unwrap_or("")))
            });
        self.busy_preset = Some(id.clone());
        cx.notify();
        self.call(channel, vec![json!(id)], cx, move |this, r, cx| {
            this.busy_preset = None;
            match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(v) => {
                    let n = v["installed"].as_u64().unwrap_or(0);
                    let text = if channel == "presets:resolve" {
                        L!("Установлено и применено: {0} {1}", n, plural(n as i64, "мод", "мода", "модов"))
                    } else if n > 0 {
                        L!("Пресет применён · доустановлено {0} {1}", n, plural(n as i64, "мод", "мода", "модов"))
                    } else {
                        L!("Пресет применён")
                    };
                    this.toast(text, ToastKind::Ok, cx);
                    let missing: Vec<&str> = v["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    if !missing.is_empty() {
                        this.toast(L!("Своих модов нет на этом компьютере, из каталога их не вернуть: {0}", missing.join(", ")), ToastKind::Info, cx);
                    }
                    for e in v["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).take(3) {
                        this.toast(e.to_string(), ToastKind::Info, cx);
                    }
                    if waits {
                        this.toast(L!("Виды из игры в этом пресете ждут разрешения на таблицу предметов"), ToastKind::Info, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            this.load_library(cx);
            // a preset can switch a shuffle on or off and move no look
            this.refresh_shuffle(cx);
        });
    }

    /// views/presets.ts remove: asked once, in a dialog, not by a second press of the same button.
    pub fn delete_preset(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let d = Dialog::confirm(L!("Удалить пресет «{0}»?", name), L!("Удалить"), true, move |this, cx| {
            this.call("presets:delete", vec![json!(id)], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(_) => this.load_presets(cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d.under(L!("Моды из него останутся. Сам пресет вернуть не получится.")), window, cx);
    }

    /// views/presets.ts menu: promptDialog with the name it has now.
    pub fn rename_preset(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_field(String::new(), cx);
        input.update(cx, |i, cx| i.set_text(&name, cx));
        let d = Dialog::prompt(L!("Новое название пресета"), input, L!("Переименовать"), move |this, name, cx| {
            this.call("presets:rename", vec![json!(id), json!(name)], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
                Ok(_) => this.load_presets(cx),
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// views/presets.ts menu: the preset takes in what is on now.
    pub fn update_preset(&mut self, id: String, cx: &mut Context<Self>) {
        self.call("presets:update", vec![json!(id)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                let n = v["count"].as_u64().unwrap_or(0);
                this.toast(L!("Пресет обновлён: {0} {1}", n, plural(n as i64, "мод", "мода", "модов")), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets.ts importFile and handlePresetImport: a received one waits to be installed.
    fn import_preset(&mut self, cx: &mut Context<Self>) {
        self.call("presets:importDialog", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["cancelled"] == true => {}
            Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), ToastKind::Error, cx),
            Ok(v) => {
                this.toast(L!("Пресет «{0}» добавлен — нажми «Установить»", v["preset"]["name"].as_str().unwrap_or("")), ToastKind::Ok, cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// One 62x39 cover tile in a preset's strip (`.preset-thumb` / `.preset-thumb-absent`).
    pub(super) fn strip_tile(&mut self, tile: &StripTile, elem_id: String, cx: &mut Context<Self>) -> AnyElement {
        let frame = |pic: AnyElement| {
            div()
                .w(px(62.))
                .h(px(39.))
                .flex_none()
                .rounded(px(RADIUS_XS))
                .overflow_hidden()
                .bg(bg_elev())
                .flex()
                .items_center()
                .justify_center()
                .child(pic)
                .into_any_element()
        };
        match tile {
            StripTile::Mod { preview, glyph } => match preview.as_deref() {
                Some(rel) => frame(self.cover_in(Some(rel), RADIUS_XS, cx)),
                None => frame(icon(glyph, 20.).text_color(faint()).into_any_element()),
            },
            StripTile::Look { item, glyph } => match self.item_icon(item, cx) {
                Some(img) => frame(crate::cover_of(Some(img), gpui::Corners::all(px(RADIUS_XS)))),
                None => frame(icon(glyph, 20.).text_color(faint()).into_any_element()),
            },
            StripTile::Absent { glyph, title } => div()
                .id(SharedString::from(elem_id))
                .w(px(62.))
                .h(px(39.))
                .flex_none()
                .rounded(px(RADIUS_XS))
                .border_1()
                .border_dashed()
                .border_color(border_strong())
                .flex()
                .items_center()
                .justify_center()
                .tooltip(tip(title.clone()))
                .child(icon(glyph, 20.).text_color(faint()))
                .into_any_element(),
        }
    }

    /// Rebuild cached own/shared preset cards only when presets, library, catalog or language changed.
    fn ensure_own_cache(&mut self) {
        let cat_count = self.catalog.categories.len();
        let mod_count: usize = self.catalog.categories.iter().map(|c| c.mods.len()).sum();
        let key = (self.preset_ui.own_rev, self.lib_gen, cat_count, mod_count, crate::i18n::lang() as u8);
        if self.preset_ui.own_cache_key == key && (self.preset_ui.own_cache.len() == self.presets.len()) {
            return;
        }
        let by_id: HashMap<&str, &crate::data::Installed> = self.installed.iter().map(|m| (m.id.as_str(), m)).collect();
        self.preset_ui.own_cache = self
            .presets
            .iter()
            .enumerate()
            .map(|(raw_index, p)| {
                Arc::new(if p["wanted"].is_null() {
                    CachedPreset::Own(self.build_own_card(raw_index, p, &by_id))
                } else {
                    CachedPreset::Shared(self.build_shared_card(p))
                })
            })
            .collect();
        self.preset_ui.own_cache_key = key;
        self.preset_ui.inside_cache.retain(|k, _| k.starts_with("comm:"));
    }

    fn build_own_card(&self, raw_index: usize, p: &Value, by_id: &HashMap<&str, &crate::data::Installed>) -> CachedOwn {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let name = p["name"].as_str().unwrap_or("").to_string();
        let on = p["on"].as_str().map(str::to_string);
        let mod_ids = p["modIds"].as_array().map_or(&[][..], Vec::as_slice);
        let absent = p["absent"].as_array().map_or(&[][..], Vec::as_slice);
        let picks = p["picks"].as_array().map_or(&[][..], Vec::as_slice);

        let members: Vec<&crate::data::Installed> = mod_ids.iter().filter_map(Value::as_str).filter_map(|mid| by_id.get(mid).copied()).collect();
        let n = members.len() + absent.len();
        let done = on.as_deref() == Some("active") && absent.is_empty();
        let count = [
            (n > 0 || picks.is_empty()).then(|| mods(n)),
            (!picks.is_empty()).then(|| L!("виды из игры: {0}", picks.len())),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        let absent_title = absent.iter().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ");
        let link_count = p["link"]["count"].as_u64().unwrap_or(0);
        let link_skipped = p["link"]["skipped"].as_array().map_or(0, Vec::len);
        let link_title = if link_count == 0 {
            L!("В пресете только свои моды — ссылка их не донесёт, отправь файлом")
        } else if link_skipped > 0 {
            L!("Ссылка донесёт {0} из каталога; свои моды ({1}) в неё не влезут — для них нужен файл", link_count, link_skipped)
        } else {
            L!("Скопировать короткую ссылку на пресет")
        };

        let mut groups: Vec<(String, usize)> = vec![];
        let mut push_group = |k: String| match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, c)) => *c += 1,
            None => groups.push((k, 1)),
        };
        for m in &members {
            push_group(m.category_id.clone());
        }
        for a in absent {
            push_group(a["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other").to_string());
        }
        for pick in picks {
            let slot = pick["slot"].as_str().unwrap_or("");
            push_group(format!("cosmetic:{}", if slot.starts_with("item:") { "items" } else { slot }));
        }
        groups.sort_by_key(|a| std::cmp::Reverse(a.1));
        let chips: Vec<(String, &'static str, usize)> = groups
            .into_iter()
            .map(|(kind, c)| {
                let (label, ic) = match kind.strip_prefix("cosmetic:") {
                    Some(slot) => cosmetic_meta(slot),
                    None => (cat_name(&kind, self.catalog.category(&kind).map(|x| x.label.as_str())), cat_icon(&kind)),
                };
                (label, ic, c)
            })
            .collect();

        // `.preset-strip`: installed covers lead, then looks, then absent — truncated to STRIP
        // before any picture is requested so large presets never fetch dozens of hidden covers.
        let total_tiles = members.len() + picks.len() + absent.len();
        let mut strip: Vec<StripTile> = Vec::with_capacity(STRIP.min(total_tiles));
        for m in &members {
            if strip.len() >= STRIP {
                break;
            }
            strip.push(StripTile::Mod { preview: m.preview.clone(), glyph: cat_icon(&m.category_id) });
        }
        for pick in picks {
            if strip.len() >= STRIP {
                break;
            }
            let slot = pick["slot"].as_str().unwrap_or("");
            let glyph = cosmetic_meta(if slot.starts_with("item:") { "items" } else { slot }).1;
            strip.push(StripTile::Look { item: pick["name"].as_str().unwrap_or("").to_string(), glyph });
        }
        for a in absent {
            if strip.len() >= STRIP {
                break;
            }
            let cat = a["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other");
            let aname = a["name"].as_str().unwrap_or("");
            strip.push(StripTile::Absent { glyph: cat_icon(cat), title: format!("{aname} — {}", L!("не установлен")) });
        }
        CachedOwn {
            raw_index,
            id,
            name,
            on,
            count,
            absent_count: absent.len(),
            absent_title,
            done,
            empty: n == 0 && picks.is_empty() && p["shuffle"].as_object().is_none_or(|s| s.is_empty()),
            link_title,
            strip,
            rest: total_tiles.saturating_sub(STRIP),
            chips,
        }
    }

    fn build_shared_card(&self, p: &Value) -> CachedShared {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let name = p["name"].as_str().unwrap_or("").to_string();
        let s = &p["status"];
        let num = |k: &str| s[k].as_u64().unwrap_or(0);
        let (installed, download, embedded, free) = (num("installed"), num("download"), num("embedded"), num("free"));
        let unavailable: Vec<&str> = s["unavailable"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let total = installed + download + embedded + free + unavailable.len() as u64;
        let mut bits: Vec<String> = vec![];
        if installed > 0 {
            bits.push(L!("{0} уже стоят", installed));
        }
        if download > 0 {
            bits.push(L!("{0} скачать из каталога", download));
        }
        if embedded > 0 {
            bits.push(L!("{0} внутри файла", embedded));
        }
        if free > 0 {
            bits.push(L!("виды из игры: {0}", free));
        }
        let mods_line = if bits.is_empty() { L!("нечего устанавливать") } else { bits.join(" · ") };
        let author = p["source"]["author"].as_str().unwrap_or("");
        let tag = if author.is_empty() { L!("получен") } else { format!("{} · {author}", L!("получен")) };
        let note = p["source"]["note"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
        let warn = (!unavailable.is_empty()).then(|| {
            let shown = unavailable.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if unavailable.len() > 5 { "…" } else { "" };
            format!("{} {shown}{more}", L!("Не найдены ни у тебя, ни в файле:"))
        });
        CachedShared { id, name, tag, total: mods(total as usize), note, mods_line, warn }
    }

    /// Virtualised presets screen (like catalog.rs and my_mods.rs): only rows near the viewport
    /// are built and laid out each frame, from cached card data.
    pub fn presets_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_own_cache();
        let comm_on = self.prepare_community(cx);

        let mut rows: Vec<PresetRow> = vec![PresetRow::Head];
        if self.preset_ui.own_cache.is_empty() {
            rows.push(PresetRow::OwnEmpty);
        } else {
            rows.extend((0..self.preset_ui.own_cache.len()).map(PresetRow::Own));
        }
        if comm_on {
            rows.push(PresetRow::CommHead);
            let shown = self.preset_ui.community.shown.max(PAGE);
            let order = &self.preset_ui.community.order;
            if order.is_empty() {
                rows.push(PresetRow::CommEmpty);
            } else {
                rows.extend(order.iter().take(shown).copied().map(PresetRow::Comm));
                let rest = order.len().saturating_sub(shown);
                if rest > 0 {
                    rows.push(PresetRow::CommMore(rest));
                }
            }
        }
        rows.push(PresetRow::Tail);

        // Signature of everything that can change row heights or contents without changing `rows`.
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            window.viewport_size().width.to_f64().round() as i32,
            self.preset_ui.own_cache_key,
            self.preset_ui.community.cache_rev,
            &self.preset_ui.community.order_key,
            self.preset_ui.community.loading,
            self.preset_ui.community.error.as_deref(),
            self.preset_ui.community.take_busy.as_deref(),
            self.busy_preset.as_deref(),
            self.open_dropdown,
            self.account.as_ref().and_then(|a| a.name.as_deref()),
        )
            .hash(&mut h);
        // Hash sets in a deterministic order so iteration order never causes spurious remeasures.
        let mut open_hash: u64 = 0;
        for id in &self.preset_ui.inside_open {
            let mut ih = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut ih);
            open_hash ^= ih.finish();
        }
        let mut all_hash: u64 = 0;
        for id in &self.preset_ui.inside_all_heroes {
            let mut ih = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut ih);
            all_hash ^= ih.finish();
        }
        (self.preset_ui.inside_open.len(), open_hash, self.preset_ui.inside_all_heroes.len(), all_hash).hash(&mut h);
        let sig = h.finish();

        let state = match &mut self.preset_ui.list {
            Some(prev) if prev.rows == rows => {
                if prev.sig != sig {
                    prev.sig = sig;
                    prev.state.remeasure();
                }
                prev.state.clone()
            }
            Some(prev) => {
                let at = diff_prefix(&prev.rows, &rows);
                if at > 0 {
                    prev.state.splice(at..prev.rows.len(), rows.len() - at);
                } else {
                    prev.state.reset(rows.len());
                }
                if prev.sig != sig {
                    prev.state.remeasure();
                }
                prev.rows = rows.clone();
                prev.sig = sig;
                prev.state.clone()
            }
            None => {
                let st = gpui::ListState::new(rows.len(), gpui::ListAlignment::Top, px(800.));
                self.preset_ui.list = Some(PresetListState { rows: rows.clone(), sig, state: st.clone() });
                st
            }
        };

        let avail_w = (f32::from(window.viewport_size().width) - 52. - 32. - 2.).max(300.);
        let list = gpui::list(
            state,
            cx.processor(move |this, ix: usize, window, cx| {
                let Some(row) = rows.get(ix).copied() else {
                    return div().into_any_element();
                };
                match row {
                    PresetRow::Head => div().px(px(26.)).child(this.presets_head(window, cx)).into_any_element(),
                    PresetRow::OwnEmpty => div().px(px(26.)).child(this.presets_empty()).into_any_element(),
                    PresetRow::Own(i) => div().px(px(26.)).pb(px(12.)).child(this.preset_card_row(i, avail_w, cx)).into_any_element(),
                    PresetRow::CommHead => div().px(px(26.)).child(this.community_head_row(window, cx)).into_any_element(),
                    PresetRow::CommEmpty => div().px(px(26.)).child(this.community_empty_row()).into_any_element(),
                    PresetRow::Comm(card_ix) => div().px(px(26.)).pb(px(12.)).child(this.community_card_row(card_ix, avail_w, cx)).into_any_element(),
                    PresetRow::CommMore(rest) => div().px(px(26.)).child(this.community_more_row(rest, cx)).into_any_element(),
                    PresetRow::Tail => div().h(px(90.)).into_any_element(),
                }
            }),
        )
        .flex_1();

        div().id("presets").flex_1().min_w_0().flex().flex_col().child(list)
    }

    fn presets_head(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let input_focused = self.preset_input.read(cx).is_focused(window);
        div()
            .pt(px(22.))
            .flex()
            .flex_col()
            .child(div().mb(px(16.)).child(view_title(L!("Пресеты"))))
            // base.css .view-intro: 13px muted, margin-bottom 16px
            .child(
                div()
                    .mb(px(16.))
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .child(L!("Пресет хранит моды и виды из игры. Применённый, он включает ровно их, а всё остальное выключает: ничего не удаляется.")),
            )
            // presets.css .preset-new + controls.css .input
            .child(
                div()
                    .mb(px(18.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(480.))
                            .px(px(12.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .rounded(px(RADIUS_XS))
                            .bg(bg_elev())
                            .border_1()
                            .border_color(if input_focused { primary() } else { border() })
                            .child(self.preset_input.clone()),
                    )
                    .child(
                        btn("savePresetBtn", Btn::Primary, Size::Md, Some("save"), L!("Сохранить текущее состояние"))
                            .on_click(cx.listener(|this, _, _, cx| this.save_preset(cx))),
                    )
                    .child(
                        btn("importPresetBtn", Btn::Plain, Size::Md, Some("upload_file"), L!("Открыть .d2mm"))
                            .on_click(cx.listener(|this, _, _, cx| this.import_preset(cx))),
                    ),
            )
            .into_any_element()
    }

    fn presets_empty(&self) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .py(px(48.))
            .text_color(muted())
            .child(icon("bookmarks", 44.).text_color(faint()))
            .child(
                div()
                    .font_family(HEAD)
                    .text_size(px(TEXT_MD))
                    .font_weight(FontWeight::BOLD)
                    .text_color(text())
                    .child(L!("Пресетов пока нет")),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_size(px(TEXT_SM))
                    .text_center()
                    .line_height(gpui::relative(1.5))
                    .child(L!("Пресет запоминает, какие моды включены: применил — эти включились, остальные выключились. Готовым можно поделиться ссылкой или файлом, а полученный .d2mm достаточно перетащить сюда.")),
            )
            .into_any_element()
    }

    fn preset_card_row(&mut self, i: usize, avail_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(cached) = self.preset_ui.own_cache.get(i).cloned() else {
            return div().into_any_element();
        };
        match cached.as_ref() {
            CachedPreset::Own(card) => self.own_preset_card(card, avail_w, cx),
            CachedPreset::Shared(card) => self.shared_preset_card(card, cx),
        }
    }

    /// `.preset-card`: the head PresetCard.tsx draws, the covers and the counts by category.
    fn own_preset_card(&mut self, card: &CachedOwn, avail_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id.clone();
        let on = card.on.as_deref();
        let busy = self.busy_preset.as_deref() == Some(id.as_str());
        let done = card.done;
        let raw_at = card.raw_index;

        let tiles: Vec<AnyElement> = card
            .strip
            .iter()
            .enumerate()
            .map(|(i, tile)| {
                let tile = self.strip_tile(tile, format!("othumb-{id}-{i}"), cx);
                div()
                    .id(SharedString::from(format!("oopen-{id}-{i}")))
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_strip(true, raw_at, i, cx)))
                    .child(tile)
                    .into_any_element()
            })
            .collect();

        let chips: Vec<AnyElement> = card
            .chips
            .iter()
            .map(|(label, ic, n)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(bg_elev())
                    .border_1()
                    .border_color(border())
                    .text_size(px(11.5))
                    .text_color(muted())
                    .child(icon(ic, 13.).text_color(primary()))
                    .child(label.clone())
                    .child(div().font_weight(FontWeight::BOLD).text_color(text()).child(n.to_string()))
                    .into_any_element()
            })
            .collect();

        let badge = match on {
            Some("active") => Some((L!("Выбран"), "check_circle", primary(), primary_dim(), L!("Сейчас включено ровно то, что в этом пресете"))),
            Some("changed") => Some((L!("Изменён"), "edit", muted(), bg_elev(), L!("Применён последним, но с тех пор что-то включили или выключили"))),
            _ => None,
        };
        let apply_label = if done {
            L!("Применён")
        } else if on == Some("changed") {
            L!("Вернуть")
        } else {
            L!("Применить")
        };
        let apply_id = id.clone();
        let apply = btn(SharedString::from(format!("apply-{id}")), if done { Btn::Plain } else { Btn::Primary }, Size::Sm, None, apply_label)
            .when(busy || done, |d| d.opacity(0.45))
            .when(!busy && !done, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.preset_action("presets:apply", apply_id.clone(), cx)))
            });

        // PresetCard.tsx: one door to the ways to send it; the rest is the right-button menu
        let share_id = id.clone();
        let share = btn(SharedString::from(format!("pshare-{id}")), Btn::Plain, Size::Sm, Some("ios_share"), L!("Поделиться"))
            .tooltip(tip(card.link_title.clone()))
            .on_click(cx.listener(move |this, _, _, cx| this.open_share(share_id.clone(), cx)));
        let menu_id = id.clone();
        let raw_ix = card.raw_index;
        let inside = (!card.empty).then(|| {
            self.preset_inside_view(
                &id,
                |this| this.presets.get(raw_ix).map(|p| (this.own_inside_entries(p), p["shuffle"].clone())).unwrap_or_default(),
                avail_w,
                cx,
            )
        });

        div()
            .id(SharedString::from(format!("preset-{id}")))
            // views/presets.ts menu: the card's own menu at the right button's click
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| this.open_preset_menu(&menu_id, e.position, cx)))
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .py(px(14.))
            .px(px(16.))
            .rounded(px(RADIUS_SM))
            .bg(surface())
            .border_1()
            .border_color(if on == Some("active") { primary() } else if on == Some("changed") { border_strong() } else { border() })
            .when(on != Some("active"), |d| d.lit(gpui::rgba(0), Some(border_strong())))
            .when(on == Some("changed"), |d| d.border_dashed())
            .when(on == Some("active"), |d| {
                d.shadow(vec![gpui::BoxShadow { color: primary().into(), offset: gpui::point(px(3.), px(0.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(card.name.clone()))
                    .when_some(badge, |d, (label, ic, color, bg, hint)| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("pon-{id}")))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(bg)
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color)
                                .tooltip(tip(hint))
                                .child(icon(ic, 15.))
                                .child(label),
                        )
                    })
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(card.count.clone()))
                    .when(card.absent_count > 0, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("pabs-{id}")))
                                .px(px(8.))
                                .rounded_full()
                                .border_1()
                                .border_color(alpha(warning(), 0.32))
                                .text_size(px(TEXT_XS))
                                .text_color(warning())
                                .tooltip(tip(card.absent_title.clone()))
                                .child(L!("{0} не установлено", card.absent_count)),
                        )
                    })
                    .child(apply)
                    .child(share),
            )
            .when(card.empty, |d| {
                d.child(div().mt(px(8.)).text_size(px(12.5)).text_color(muted()).child(L!("пусто (всё будет выключено)")))
            })
            .when(!tiles.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(12.))
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(tiles)
                        .when(card.rest > 0, |d| {
                            d.child(
                                div()
                                    .w(px(62.))
                                    .h(px(39.))
                                    .flex_none()
                                    .rounded(px(RADIUS_XS))
                                    .border_1()
                                    .border_dashed()
                                    .border_color(border_strong())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted())
                                    .child(format!("+{}", card.rest)),
                            )
                        }),
                )
            })
            .when(!chips.is_empty(), |d| d.child(div().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(chips)))
            // presets/PresetInside.tsx: what is in it, opened under the card (hidden when empty)
            .children(inside)
            .into_any_element()
    }

    /// `.preset-card.shared` (PresetCard.tsx SharedPresetCard): what installing it would cost,
    /// before anything downloads.
    fn shared_preset_card(&mut self, card: &CachedShared, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id.clone();
        let busy = self.busy_preset.as_deref() == Some(id.as_str());

        let resolve_id = id.clone();
        let install = btn(SharedString::from(format!("apply-{id}")), Btn::Primary, Size::Sm, Some("download"), L!("Установить"))
            .when(busy, |d| d.opacity(0.45))
            .when(!busy, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.preset_action("presets:resolve", resolve_id.clone(), cx)))
            });
        let (del_id, del_name) = (id.clone(), card.name.clone());
        let delete = btn(SharedString::from(format!("pdel-{id}")), Btn::Danger, Size::Sm, None, L!("Удалить"))
            .on_click(cx.listener(move |this, _, window, cx| this.delete_preset(del_id.clone(), del_name.clone(), window, cx)));

        div()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .gap(px(8.))
            .py(px(14.))
            .px(px(16.))
            .rounded(px(RADIUS_SM))
            .bg(primary_dim())
            .border_1()
            .border_color(primary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(card.name.clone()))
                    // library.css .lib-tag
                    .child(
                        div()
                            .flex_none()
                            .px(px(9.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(alpha(primary(), 0.12))
                            .border_1()
                            .border_color(alpha(primary(), 0.28))
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(primary())
                            .child(card.tag.clone()),
                    )
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(card.total.clone()))
                    .child(install)
                    .child(delete),
            )
            .when_some(card.note.clone(), |d, note| d.child(div().text_size(px(12.5)).text_color(text()).opacity(0.85).child(note)))
            .child(div().text_size(px(12.5)).text_color(muted()).child(card.mods_line.clone()))
            .when_some(card.warn.clone(), |d, w| {
                d.child(div().flex().items_center().gap(px(7.)).text_size(px(12.)).text_color(warning()).child(icon("warning", 16.)).child(w))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_prefix_preserves_unchanged_rows_on_show_more_and_search() {
        let old = vec![PresetRow::Head, PresetRow::Own(0), PresetRow::CommHead, PresetRow::Comm(0), PresetRow::CommMore(10), PresetRow::Tail];
        let more = vec![PresetRow::Head, PresetRow::Own(0), PresetRow::CommHead, PresetRow::Comm(0), PresetRow::Comm(1), PresetRow::CommMore(9), PresetRow::Tail];
        let done = vec![PresetRow::Head, PresetRow::Own(0), PresetRow::CommHead, PresetRow::Comm(0), PresetRow::Comm(1), PresetRow::Tail];
        let filtered = vec![PresetRow::Head, PresetRow::Own(0), PresetRow::CommHead, PresetRow::Comm(2), PresetRow::Tail];
        // "Показать ещё" splices only from CommMore onwards
        assert_eq!(diff_prefix(&old, &more), 4);
        assert_eq!(diff_prefix(&old, &done), 4);
        // filtering community presets keeps Head, Own cards and CommHead intact
        assert_eq!(diff_prefix(&old, &filtered), 3);
    }
}
