//! The install queue (renderer/ui/queue.ts, catalog/queueing.ts, views/catalog/install.ts,
//! styles/modal.css `.queue-*`): cards add mods to an in-memory list, the title bar counts them,
//! and one button installs them sequentially through `mods:install`. With Dota open the list waits:
//! the game holds its files, so the install starts by itself once it has closed.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use super::mod_window_actions::reasons;
use super::mod_window_info::target_of;
use super::widgets::{btn, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::data::{CatalogData, ModCard};
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{Shell, L};

/// ui/queue.ts SEARCH_FROM: above this many rows the list gets a search field.
const SEARCH_FROM: usize = 8;

/// core/keys.ts keyOf: category, name, style.
pub fn key_of(cat: &str, name: &str, style_label: Option<&str>) -> String {
    format!("{cat}|{name}|{}", style_label.unwrap_or(""))
}

/// catalog/queueing.ts QueueEntry: one mod (and the look shown on its card) waiting to install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueEntry {
    pub key: String,
    pub cat_id: String,
    pub cat_label: SharedString,
    pub name: SharedString,
    pub label: Option<String>,
    pub title: String,
    pub file: Option<String>,
    pub preview_name: Option<String>,
    pub preview: Option<String>,
}

/// catalog/queueing.ts canQueue: guides and packs cannot queue, and the catalog's own
/// `addToCartRules` hide some categories or narrow a category to a shortlist.
pub fn can_queue(catalog: &CatalogData, m: &ModCard) -> bool {
    if catalog.queue_hidden_cats.contains(&m.cat_id) {
        return false;
    }
    if m.is_pack || m.is_guide {
        return false;
    }
    if let Some(allowed) = catalog.queue_allowed_mods.get(&m.cat_id)
        && !allowed.iter().any(|n| n.eq_ignore_ascii_case(&m.name))
    {
        return false;
    }
    m.can_be_installed()
}

/// catalog/queueing.ts queueEntry: snapshot of the look currently on show on the card.
pub fn queue_entry(m: &ModCard, style_ix: usize) -> QueueEntry {
    let style = m.styles.get(style_ix);
    let label = style.map(|s| s.label.clone()).filter(|s| !s.is_empty());
    let title = match &label {
        Some(l) => format!("{} · {l}", m.name),
        None => m.name.to_string(),
    };
    QueueEntry {
        key: key_of(&m.cat_id, &m.name, label.as_deref()),
        cat_id: m.cat_id.clone(),
        cat_label: m.cat_label.clone(),
        name: m.name.clone(),
        label,
        title,
        file: style.and_then(|s| s.file.clone()).or_else(|| m.file.clone()),
        preview_name: style.and_then(|s| s.preview_name.clone()).or_else(|| m.preview_name.clone()),
        preview: style.and_then(|s| s.preview.clone()).or_else(|| m.preview.clone()),
    }
}

fn translated_title(entry: &QueueEntry) -> String {
    let name = crate::words::catalog_name(&entry.name);
    match &entry.label {
        Some(label) => format!("{name} · {}", crate::words::catalog_label(label)),
        None => name,
    }
}

/// ui/queue.ts matching: case-insensitive substring across title and category name.
pub fn queue_matches(entry: &QueueEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!("{} {} {}", entry.title, entry.cat_label, translated_title(entry)).to_lowercase();
    hay.contains(&q)
}

/// views/catalog/install.ts foldedToast: what the shared pack absorbed to free pakNN slots.
pub fn folded_toast_text(names: &[String]) -> Option<String> {
    match names.len() {
        0 => None,
        1 => Some(L!(
            "Слоты pakNN почти кончились, поэтому «{0}» теперь лежит в «Общем паке». В игре он работает как раньше, включать и выключать его можно в «Моих модах».",
            names[0]
        )),
        n => Some(L!(
            "Слоты pakNN почти кончились, поэтому {0} модов теперь лежат в «Общем паке». В игре они работают как раньше, включать и выключать их можно в «Моих модах».",
            n
        )),
    }
}

/// views/catalog/install.ts queue summary toast text and kind.
pub fn queue_summary(ok: usize, skip: usize, failed: &[(String, String)]) -> (String, ToastKind) {
    if !failed.is_empty() {
        let errs: Vec<String> = failed.iter().map(|(_, e)| e.clone()).collect();
        let text = L!(
            "Список: установлено {0}, не установились {1}: они остались в списке. {2}",
            ok,
            failed.len(),
            reasons(&errs)
        );
        (text, ToastKind::Info)
    } else {
        let skipped = if skip > 0 { L!(", пропущено {0}", skip) } else { String::new() };
        (L!("Список: установлено {0}{1}", ok, skipped), ToastKind::Ok)
    }
}

/// Sequential batch run state for the install queue (install.ts installMany).
pub struct QueueRun {
    left: Vec<QueueEntry>,
    ok: usize,
    skip: usize,
    failed: Vec<(String, String)>,
    folded: Vec<String>,
}

#[derive(Default)]
pub struct QueueUi {
    pub open: bool,
    pub items: Vec<QueueEntry>,
    pub failures: HashMap<String, String>,
    pub search: String,
    search_input: Option<Entity<TextInput>>,
    pub run: Option<QueueRun>,
    /// the list was asked to install while Dota was open, and goes in when the game closes
    pub waiting: bool,
}

impl QueueUi {
    pub fn is_queued(&self, key: &str) -> bool {
        self.items.iter().any(|it| it.key == key)
    }

    pub fn busy(&self) -> bool {
        self.run.is_some()
    }

    /// Dota was open when an install was asked for: the mod is kept (once) for when it closes.
    pub fn wait_with(&mut self, entry: Option<QueueEntry>) {
        if let Some(entry) = entry.filter(|e| !self.is_queued(&e.key)) {
            self.items.push(entry);
        }
        self.waiting = !self.items.is_empty();
    }

    /// Dota has closed: whether the list goes in now. Asked for once.
    pub fn take_wait(&mut self) -> bool {
        std::mem::take(&mut self.waiting) && !self.items.is_empty()
    }
}

impl Shell {
    /// ui/queue.ts toggleQueued: put a mod in the install list or take it out.
    pub fn queue_toggle(&mut self, entry: QueueEntry, cx: &mut Context<Self>) {
        crate::feel::pop(&format!("queue:{}", entry.key));
        crate::feel::pop("queueBtn");
        if let Some(at) = self.queue.items.iter().position(|it| it.key == entry.key) {
            self.queue.items.remove(at);
            self.queue.failures.remove(&entry.key);
        } else {
            self.queue.items.push(entry);
        }
        if self.queue.items.is_empty() {
            self.queue.waiting = false;
            self.queue.search.clear();
        }
        cx.notify();
    }

    /// ui/queue.ts dropFromQueue: remove one item (e.g. when installed directly from its window).
    pub fn queue_drop(&mut self, key: &str, cx: &mut Context<Self>) {
        let before = self.queue.items.len();
        self.queue.items.retain(|it| it.key != key);
        self.queue.failures.remove(key);
        if self.queue.items.is_empty() {
            self.queue.waiting = false;
            self.queue.search.clear();
            if let Some(inp) = self.queue.search_input.clone() {
                inp.update(cx, |i, cx| i.set_text("", cx));
            }
        }
        if self.queue.items.len() != before {
            cx.notify();
        }
    }

    /// An install the open game refused: the list waits for it to close (`game:running`).
    pub fn queue_after_dota(&mut self, entry: Option<QueueEntry>, cx: &mut Context<Self>) {
        self.queue.wait_with(entry);
        let words = L!("Dota открыта. Поставлю сам, когда игра закроется: в списке {0}", self.queue.items.len());
        self.toast_for(words, ToastKind::Info, 6000, cx);
        self.ask_left_over(false, cx);
    }

    /// "Dota is open" with no Dota in sight: its process stayed behind, and nothing in the app could
    /// end it. Asked about when an install was refused, and on a press of the status bar's words;
    /// `pressed` says so when it is a real, open game.
    pub fn ask_left_over(&mut self, pressed: bool, cx: &mut Context<Self>) {
        self.call("game:leftOver", vec![], cx, move |this, r, cx| {
            if r != Ok(Value::Bool(true)) {
                if pressed {
                    this.toast(L!("Dota 2 открыта: закрой её, чтобы ставить моды"), ToastKind::Info, cx);
                }
                return;
            }
            this.dialog = Some(crate::dialog::Dialog::left_over(|this, cx| {
                this.call("game:endLeftOver", vec![], cx, |this, r, cx| {
                    if let Err(e) = r {
                        this.toast(e, ToastKind::Error, cx);
                    }
                });
            }));
            cx.notify();
        });
    }

    /// `game:running` said Dota has closed.
    pub fn queue_dota_closed(&mut self, cx: &mut Context<Self>) {
        if self.queue.take_wait() {
            self.queue_install_start(cx);
        }
    }

    pub fn open_queue(&mut self, cx: &mut Context<Self>) {
        if self.queue.items.is_empty() && !self.queue.busy() {
            return;
        }
        self.queue_ensure_input(cx);
        self.queue.open = true;
        cx.notify();
    }

    pub fn close_queue(&mut self, cx: &mut Context<Self>) {
        self.queue.open = false;
        cx.notify();
    }

    /// Escape closes the queue panel; returns true if handled.
    pub fn queue_escape(&mut self) -> bool {
        if self.queue.open {
            self.queue.open = false;
            true
        } else {
            false
        }
    }

    fn queue_ensure_input(&mut self, cx: &mut Context<Self>) {
        if self.queue.search_input.is_some() {
            return;
        }
        let inp = cx.new(|cx| TextInput::new(L!("Найти в списке…"), cx).with_size(13.));
        cx.subscribe(&inp, |this, input, _: &text_input::Changed, cx| {
            this.queue.search = input.read(cx).text().to_string();
            cx.notify();
        })
        .detach();
        self.queue.search_input = Some(inp);
    }

    fn queue_clear(&mut self, cx: &mut Context<Self>) {
        if self.queue.busy() {
            return;
        }
        self.queue.items.clear();
        self.queue.waiting = false;
        self.queue.failures.clear();
        self.queue.search.clear();
        if let Some(inp) = self.queue.search_input.clone() {
            inp.update(cx, |i, cx| i.set_text("", cx));
        }
        cx.notify();
    }

    fn queue_entry_installed(&self, entry: &QueueEntry) -> bool {
        self.installed.iter().any(|r| {
            let own = r.category_id == entry.cat_id
                && r.catalog_name == entry.name.as_ref()
                && (entry.label.is_none() || r.style_label.as_deref() == entry.label.as_deref());
            own || (r.pack
                && r.members.iter().any(|m| {
                    m.category_id == entry.cat_id
                        && m.name == entry.name.as_ref()
                        && (entry.label.is_none() || m.style_label.as_deref() == entry.label.as_deref())
                }))
        })
    }

    /// ui/queue.ts runInstall + install.ts installMany: sequential `mods:install` calls.
    fn queue_install_start(&mut self, cx: &mut Context<Self>) {
        if self.queue.busy() || self.queue.items.is_empty() {
            return;
        }
        if !self.settings.dota_path_valid && self.queue.items.iter().any(|it| it.cat_id != "tools") {
            self.toast(L!("Сначала укажи путь к Dota 2 в настройках"), ToastKind::Info, cx);
            return;
        }
        let left = self.queue.items.clone();
        self.queue.run = Some(QueueRun { left, ok: 0, skip: 0, failed: vec![], folded: vec![] });
        cx.notify();
        self.queue_install_step(cx);
    }

    fn queue_install_step(&mut self, cx: &mut Context<Self>) {
        let next = loop {
            let entry = match self.queue.run.as_mut() {
                Some(run) if !run.left.is_empty() => run.left.remove(0),
                Some(_) => break None,
                None => return,
            };
            if target_of(entry.file.as_deref()).is_none() || self.queue_entry_installed(&entry) {
                if let Some(run) = self.queue.run.as_mut() {
                    run.skip += 1;
                }
                continue;
            }
            break Some(entry);
        };
        let Some(entry) = next else {
            self.queue_install_done(cx);
            return;
        };
        let entry_key = entry.key.clone();
        let payload = json!({
            "categoryId": entry.cat_id,
            "name": entry.name.as_ref(),
            "styleLabel": entry.label,
            "fileRef": entry.file,
            "preview": entry.preview_name,
        });
        // call_raw: already-installed entries return `{ error, already: true }` and count as skipped
        self.call_raw("mods:install", vec![payload], cx, move |this, r, cx| {
            // the game is open: what is in is in, and the rest waits for it to close
            if r.as_ref().is_ok_and(|v| v["gameOpen"] == true) {
                if let Some(run) = this.queue.run.take() {
                    let left: Vec<String> = run.left.into_iter().map(|e| e.key).chain([entry_key]).collect();
                    let failed = run.failed.iter().map(|(k, _)| k);
                    let keep: Vec<&String> = left.iter().chain(failed).collect();
                    this.queue.items.retain(|it| keep.contains(&&it.key));
                    if run.ok > 0 {
                        this.load_library(cx);
                    }
                }
                this.queue.open = false;
                this.queue_after_dota(None, cx);
                return;
            }
            if let Some(run) = this.queue.run.as_mut() {
                if let Ok(v) = &r
                    && let Some(arr) = v["folded"].as_array()
                {
                    run.folded.extend(arr.iter().filter_map(|x| x.as_str().map(str::to_string)));
                }
                match r {
                    Ok(v) if v["already"] == true => run.skip += 1,
                    Ok(v) if v["error"].is_string() => {
                        let msg = v["error"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| L!("Не удалось установить"));
                        run.failed.push((entry_key, msg));
                    }
                    Ok(_) => run.ok += 1,
                    Err(e) => run.failed.push((entry_key, e)),
                }
            }
            this.queue_install_step(cx);
        });
    }

    fn queue_install_done(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.queue.run.take() else { return };
        let failed_map: HashMap<String, String> = run.failed.iter().cloned().collect();
        // What went in leaves the list; what failed stays with its reason for another try
        self.queue.items.retain(|it| failed_map.contains_key(&it.key));
        self.queue.failures = self
            .queue
            .items
            .iter()
            .filter_map(|it| failed_map.get(&it.key).map(|e| (it.key.clone(), e.clone())))
            .collect();
        if self.queue.items.is_empty() {
            self.queue.open = false;
            self.queue.search.clear();
            if let Some(inp) = self.queue.search_input.clone() {
                inp.update(cx, |i, cx| i.set_text("", cx));
            }
        }
        if let Some(folded_msg) = folded_toast_text(&run.folded) {
            self.toast(folded_msg, ToastKind::Ok, cx);
        }
        let (summary, kind) = queue_summary(run.ok, run.skip, &run.failed);
        self.toast(summary, kind, cx);
        self.load_library(cx);
        self.refresh_download_counts(cx);
        cx.notify();
    }

    /// ui/queue.ts + styles/modal.css `.queue-panel`: the overlay over the window.
    pub fn queue_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.queue.open {
            return None;
        }
        self.queue_ensure_input(cx);
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let panel_w = 520f32.min(vw * 0.92);
        let panel_max_h = vh * 0.84;
        let total = self.queue.items.len();
        let busy = self.queue.busy();
        let search = self.queue.search.clone();
        let matching: Vec<QueueEntry> = self.queue.items.iter().filter(|it| queue_matches(it, &search)).cloned().collect();
        let failures = self.queue.failures.clone();

        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .pt(px(16.))
            .px(px(20.))
            .pb(px(12.))
            .border_b_1()
            .border_color(border())
            .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::EXTRA_BOLD).child(L!("Список установки")))
            .child(
                div()
                    .id("queueClose")
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(muted())
                    .cursor_pointer()
                    .hover(|s| s.text_color(text())).lit(surface_hover(), None)
                    .child(icon("close", 20.))
                    .on_click(cx.listener(|this, _, _, cx| this.close_queue(cx))),
            );

        let body: AnyElement = if total == 0 {
            div()
                .py(px(48.))
                .px(px(24.))
                .flex()
                .justify_center()
                .text_center()
                .text_size(px(TEXT_SM))
                .text_color(muted())
                .child(L!("Пусто. Жми плюс на карточке мода, чтобы собрать список."))
                .into_any_element()
        } else {
            let search_box = (total >= SEARCH_FROM).then(|| {
                let inp = self.queue.search_input.clone();
                div()
                    .mx(px(20.))
                    .mt(px(12.))
                    .px(px(12.))
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_full()
                    .border_1()
                    .border_color(border())
                    .bg(bg_elev())
                    .child(icon("search", 16.).text_color(faint()))
                    .children(inp.map(|i| div().flex_1().min_w_0().child(i)))
            });
            let rows_el: AnyElement = if matching.is_empty() {
                div()
                    .py(px(40.))
                    .flex()
                    .justify_center()
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .child(L!("Ничего не найдено"))
                    .into_any_element()
            } else {
                let rows: Vec<AnyElement> = matching
                    .into_iter()
                    .enumerate()
                    .map(|(ix, it)| {
                        let thumb = div()
                            .w(px(64.))
                            .aspect_ratio(16. / 10.)
                            .flex_none()
                            .relative()
                            .rounded(px(RADIUS_XS))
                            .overflow_hidden()
                            .bg(bg_elev())
                            .child(self.cover_in(it.preview.as_deref(), RADIUS_XS, cx));
                        let err = failures.get(&it.key).cloned();
                        let drop_key = it.key.clone();
                        div()
                            .id(("qrow", ix))
                            .flex()
                            .items_center()
                            .gap_3()
                            .p(px(8.))
                            .rounded(px(RADIUS_SM))
                            .lit(surface(), None)
                            .child(thumb)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).truncate().child(translated_title(&it)))
                                    .child(div().text_size(px(TEXT_XS)).text_color(faint()).truncate().child(it.cat_label))
                                    .when_some(err, |d, msg| {
                                        d.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .text_size(px(TEXT_XS))
                                                .text_color(danger())
                                                .child(icon("error", 14.).flex_none())
                                                .child(div().min_w_0().truncate().child(msg)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id(("qdrop", ix))
                                    .size(px(28.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .text_color(faint())
                                    .when(!busy, |d| {
                                        d.cursor_pointer()
                                            .hover(|s| s.text_color(danger())).lit(surface_hover(), None)
                                            .on_click(cx.listener(move |this, _, _, cx| this.queue_drop(&drop_key, cx)))
                                    })
                                    .when(busy, |d| d.opacity(0.4))
                                    .child(icon("close", 16.)),
                            )
                            .into_any_element()
                    })
                    .collect();
                div().id("queueRows").flex_1().min_h_0().overflow_y_scroll().py(px(8.)).px(px(12.)).flex().flex_col().children(rows).into_any_element()
            };
            let clear_btn = {
                let b = btn("queueClear", Btn::Plain, Size::Sm, None, L!("Очистить"));
                if busy { b.opacity(0.5) } else { b.on_click(cx.listener(|this, _, _, cx| this.queue_clear(cx))) }
            };
            let go_label = if busy {
                L!("Установка…")
            } else if self.queue.waiting {
                L!("Ждёт закрытия Dota ({0})", total)
            } else { L!("Установить всё ({0})", total) };
            let go_btn = {
                let b = btn("queueGo", Btn::Primary, Size::Md, Some("download"), go_label);
                if busy { b.opacity(0.5) } else { b.on_click(cx.listener(|this, _, _, cx| this.queue_install_start(cx))) }
            };
            let foot = div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .pt(px(12.))
                .px(px(20.))
                .pb(px(16.))
                .border_t_1()
                .border_color(border())
                .child(clear_btn)
                .child(go_btn);
            div().flex_1().min_h_0().flex().flex_col().children(search_box).child(rows_el).child(foot).into_any_element()
        };

        Some(
            crate::toast_tray::covering()
                .id("queueOverlay")
                .absolute()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x0303_06b3))
                .on_click(cx.listener(|this, _, _, cx| this.close_queue(cx)))
                .child(
                    div()
                        .id("queuePanel")
                        .w(px(panel_w))
                        .max_h(px(panel_max_h))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(18.))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(win_edge())
                        .shadow(win_light())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(head)
                        .child(body),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Style;

    #[test]
    fn can_queue_obeys_pack_guide_and_catalog_rules() {
        let mut cat = CatalogData::default();
        cat.queue_hidden_cats.insert("tools".into());
        cat.queue_allowed_mods.insert("terrains".into(), vec!["Winter".into()]);

        let ok = ModCard { cat_id: "heroes".into(), name: "Axe".into(), file: Some("a.vpk".into()), ..Default::default() };
        assert!(can_queue(&cat, &ok));
        assert!(!can_queue(&cat, &ModCard { is_pack: true, ..ok.clone() }));
        assert!(!can_queue(&cat, &ModCard { is_guide: true, ..ok.clone() }));
        assert!(!can_queue(&cat, &ModCard { file: Some("https://example.com".into()), ..ok.clone() }));
        assert!(!can_queue(&cat, &ModCard { cat_id: "tools".into(), ..ok.clone() }));
        assert!(can_queue(&cat, &ModCard { cat_id: "terrains".into(), name: "winter".into(), ..ok.clone() }));
        assert!(!can_queue(&cat, &ModCard { cat_id: "terrains".into(), name: "Summer".into(), ..ok }));
    }

    #[test]
    fn queue_entry_snapshots_picked_style_and_matches_search() {
        let m = ModCard {
            cat_id: "heroes".into(),
            cat_label: "Герои".into(),
            name: "Arcana".into(),
            styles: vec![
                Style { label: "Red".into(), color: None, file: Some("r.vpk".into()), preview_name: Some("r.png".into()), preview: Some("p/r.png".into()) },
                Style { label: "Blue".into(), color: None, file: Some("b.vpk".into()), preview_name: Some("b.png".into()), preview: Some("p/b.png".into()) },
            ],
            ..Default::default()
        };
        let e = queue_entry(&m, 1);
        assert_eq!(e.key, "heroes|Arcana|Blue");
        assert_eq!(e.title, "Arcana · Blue");
        assert_eq!(e.file.as_deref(), Some("b.vpk"));
        assert!(queue_matches(&e, "blue"));
        assert!(queue_matches(&e, "герои"));
        assert!(!queue_matches(&e, "red"));
    }

    #[test]
    fn a_mod_asked_for_with_dota_open_waits_once_and_goes_in_when_it_closes() {
        let m = ModCard { cat_id: "heroes".into(), name: "Axe".into(), file: Some("a.vpk".into()), ..Default::default() };
        let mut q = QueueUi::default();
        assert!(!q.take_wait(), "a closed game starts nothing by itself");
        q.items.push(queue_entry(&m, 0));
        assert!(!q.take_wait(), "nor a list nobody asked to install");
        q.wait_with(Some(queue_entry(&m, 0)));
        assert_eq!(q.items.len(), 1);
        assert!(q.take_wait() && !q.take_wait());
        q.wait_with(None);
        q.items.clear();
        assert!(!q.take_wait(), "a list emptied meanwhile installs nothing");
    }

    #[test]
    fn summary_and_folded_messages_format_counts() {
        assert_eq!(folded_toast_text(&[]), None);
        assert!(folded_toast_text(&["A".into()]).unwrap().contains("A"));
        assert!(folded_toast_text(&["A".into(), "B".into()]).unwrap().contains("2"));

        let (ok_msg, kind) = queue_summary(3, 1, &[]);
        assert!(matches!(kind, ToastKind::Ok));
        assert!(ok_msg.contains("3") && ok_msg.contains("1"));

        let (err_msg, kind) = queue_summary(1, 0, &[("k1".into(), "no slots".into()), ("k2".into(), "no slots".into())]);
        assert!(matches!(kind, ToastKind::Info));
        assert!(err_msg.contains("no slots (×2)"));
    }
}
