//! The live work on the interface (feature `ui-live`, tools/live/ui; no release has it). With
//! MM_UI_LIVE=<folder>:
//!
//! - Ctrl held lights the element under the pointer, and a click on it adds a line to
//!   `picks.jsonl`: the line of code that drew it and those of what it sits in, its place and size.
//!   The click does nothing else.
//! - `live.json` is read again when it changes: `"text": {"<Russian text in the code>": "<new>"}`.
//!   MM_UI_THEMES names a themes.css read the same way.
//! - `show` names one of WINDOWS, and the window is put up with made-up contents (`ui.py show`).
//! - `state.json` holds where the window is, for the next build to open there (MM_GPUI_PAGE,
//!   MM_UI_SCROLL).

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

use gpui::*;
use serde_json::{Value, json};

use crate::theme::{self, Palette};
use crate::{Page, Shell};

/// Every window the app puts up by itself, in the order a person could meet them, then the common ones
/// a press opens.
const WINDOWS: [&str; 53] = [
    "notes", "support", "adult", "telemetry", "language", "crash", "update", "update-portable", "update-page", "required", "switched-off", "exit-mods", "exit-error",
    "exit-old", "hunt", "hunt-found", "leftover", "toasts", "toasts-run", "toasts-burst", "toasts-errors", "toasts-over", "toast-log", "report", "report-shots", "match", "match-on", "match-plan", "match-wait", "match-early", "match-hero", "match-done", "match-silent", "match-busy", "match-force", "match-full", "match-error", "shuffle", "delete", "delete-own", "delete-pack", "delete-many", "delete-50", "delete-pack-50", "delete-made", "delete-looks", "delete-look", "delete-reward", "delete-gone", "delete-file", "delete-draft", "delete-worn", "delete-preset",
];

/// Puts one of WINDOWS up over whatever was. Nothing it holds is real, and its buttons work: the run
/// is held to a sandbox and reports go nowhere.
fn show(shell: &mut Shell, name: &str, window: &mut Window, cx: &mut Context<Shell>) {
    use crate::chrome::ToastKind;
    use crate::dialog::Dialog;
    use crate::start_offers::Offer;
    // over the window that is up
    if name != "toasts-over" {
        shell.dialog = None;
        shell.offer = None;
        shell.update = Default::default();
        shell.hunt = Default::default();
        shell.apply_switches(&json!({ "off": {}, "required": null }), cx);
        // a run comes on top of what is there, as in life
        if !name.starts_with("toasts-") {
            shell.toasts.clear();
        }
        shell.toast_log.open = false;
        shell.report.open = false;
        shell.open_match_dialog(false, cx);
        shell.open_shuffle_popup(false, cx);
        shell.match_ui.posed = false;
        shell.refresh_match(false, cx);
    }
    let mods = json!([{ "id": "a", "name": "Io Yuno Gasai" }, { "id": "b", "name": "Centipedes Wards" }]);
    match name {
        "notes" => shell.dialog = Some(crate::pages::notes_dialog(shell.home.version.clone(), &shell.home.notes_raw)),
        "support" => shell.show_offer(Offer::Support { at: Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now), answered: false }, cx),
        "adult" => shell.show_offer(Offer::Adult(18), cx),
        "telemetry" => shell.show_offer(Offer::Telemetry { ping: None }, cx),
        "language" => shell.show_offer(Offer::Language(None), cx),
        "crash" => shell.ask_crash_report(vec![json!({ "text": "panicked at app/src/pages/items.rs:481: index out of bounds: the len is 5 but the index is 7" })], cx),
        "update" => shell.update_said(&json!({ "type": "downloaded", "version": "6.2.0" }), cx),
        "update-portable" => shell.update_said(&json!({ "type": "portable", "version": "6.2.0" }), cx),
        "update-page" => shell.update_said(&json!({ "type": "download", "version": "6.2.0" }), cx),
        // everything the signed config can switch off, and the version it no longer supports
        "required" => shell.apply_switches(&json!({ "off": {}, "required": { "version": "6.12.0", "newest": "6.12.0", "text": "В этой версии ошибка, из-за которой моды могут не встать. Обнови программу." } }), cx),
        "switched-off" => {
            let off: serde_json::Map<String, Value> =
                mm_core::owner::switches::FEATURES.iter().map(|f| (f.to_string(), json!(if *f == "presets" { "Пресеты на ремонте до вечера: чиним сервер." } else { "" }))).collect();
            shell.apply_switches(&json!({ "off": off, "required": null }), cx);
        }
        "exit-mods" => shell.dota_closed_early(&json!({ "seconds": 14, "suspects": mods }), cx),
        "exit-error" => shell.dota_closed_early(&json!({ "seconds": 9, "suspects": [mods[0]], "fatal": { "text": "Failed to load map" } }), cx),
        "exit-old" => shell.dota_closed_early(&json!({ "seconds": 21 }), cx),
        "hunt" => shell.hunt_said(&json!({ "step": 2, "on": 6, "total": 24, "pool": 12 }), cx),
        "hunt-found" => shell.hunt_said(&json!({ "step": 5, "on": 23, "total": 24, "pool": 1, "found": { "id": "a", "name": "Io Yuno Gasai" } }), cx),
        // the real one ends Dota's process, and that is not the sandbox's
        "leftover" => shell.dialog = Some(Dialog::left_over(|_, _| {})),
        "toasts" => {
            // a run of installs, one of them refused, as they come in life
            for name in ["Meepo Zxc", "Mld8Nk Megakill", "Centipedes Wards Zxc", "Don Quixote Limbus Mega-Kill"] {
                shell.toast_for(format!("Не получилось скачать {name}: сервер не отвечает"), ToastKind::Error, 600_000, cx);
                shell.toast_for(format!("Установлено: {name}"), ToastKind::Ok, 600_000, cx);
            }
            shell.toast_for("Установлено: Io Yuno Gasai", ToastKind::Ok, 600_000, cx);
        }
        // fifteen of them one after another, each up for as long as in life
        "toasts-run" | "toasts-burst" | "toasts-errors" => {
            let errors = name == "toasts-errors";
            // an error is up for seven seconds: each one comes out and goes back
            let apart = if errors { 9500 } else if name == "toasts-run" { 2500 } else { 0 };
            let run: [(ToastKind, &str); 15] = [
                (ToastKind::Ok, "Установлено: Io Yuno Gasai"),
                (ToastKind::Ok, "Установлено: Meepo Zxc"),
                (ToastKind::Ok, "Установлено: Marci Mask"),
                (ToastKind::Info, "Dota открыта. Поставлю сам, когда игра закроется: в списке 2"),
                (ToastKind::Ok, "Скопировано: ссылка на пресет"),
                (ToastKind::Error, "Не получилось скачать Mld8Nk Megakill: сервер не отвечает"),
                (ToastKind::Ok, "Установлено: Centipedes Wards Zxc 1000-7"),
                (ToastKind::Error, "Не получилось скачать Don Quixote Limbus Mega-Kill: сервер не отвечает"),
                (ToastKind::Ok, "Моды выключены: Dota запустится без них"),
                (ToastKind::Ok, "Моды снова включены"),
                (ToastKind::Info, "Сначала укажи путь к Dota 2 в настройках"),
                (ToastKind::Error, "На диске не хватает места: нужно ещё 1,2 ГБ"),
                (ToastKind::Ok, "Пресет сохранён: Мой набор"),
                (ToastKind::Ok, "Удалено: Meepo Zxc"),
                (ToastKind::Ok, "Запуск Dota 2 с модами…"),
            ];
            cx.spawn(async move |this, cx| {
                for (kind, text) in run.into_iter().filter(|r| !errors || r.0 == ToastKind::Error) {
                    if this.update(cx, |this, cx| this.toast(text, kind, cx)).is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_millis(apart)).await;
                }
            })
            .detach();
        }
        "toasts-over" => {
            shell.toast(crate::L!("Номер скопирован"), ToastKind::Ok, cx);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(2200)).await;
                let _ = this.update(cx, |this, cx| this.toast("Не получилось связаться с сервером. Проверь интернет или сохрани отчёт файлом.", ToastKind::Error, cx));
            })
            .detach();
        }
        "toast-log" => shell.open_toast_log(cx),
        "report" => shell.open_report("", window, cx),
        // the pictures named in shots.txt, a path a line, as if picked in the window
        "report-shots" => {
            shell.open_report("", window, cx);
            let list = std::env::var_os("MM_UI_LIVE").map(|d| std::path::PathBuf::from(d).join("shots.txt"));
            let names = list.and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
            shell.report_files(names.lines().filter(|l| !l.trim().is_empty()).map(|l| l.trim().into()).collect(), cx);
        }
        "match" => shell.open_match_dialog(true, cx),
        // over the sandbox's own lists: the arrow is there only while something shuffles
        "shuffle" => shell.open_shuffle_popup(true, cx),
        "match-on" | "match-plan" | "match-wait" | "match-early" | "match-hero" | "match-done" | "match-silent" | "match-busy" | "match-force" | "match-full" | "match-error" => {
            let hero = json!({ "on": true, "heard": true, "dotaRunning": true, "heroId": "luna", "heroName": "Luna", "others": 3, "phase": "DOTA_GAMERULES_STATE_STRATEGY_TIME" });
            let mut state = match name {
                "match-plan" => json!({ "on": true, "planned": true, "appliedHeroes": ["luna", "axe"], "appliedNames": ["Luna", "Axe"] }),
                "match-wait" => json!({ "on": true, "heard": true, "dotaRunning": true }),
                "match-early" => json!({ "on": true, "restart": true, "dotaRunning": true }),
                "match-silent" => json!({ "on": true, "silent": true, "dotaRunning": true, "flag": false }),
                "match-busy" => json!({ "on": true, "dotaRunning": true, "step": "closing", "appliedNames": ["Luna"], "appliedHeroes": ["luna"] }),
                "match-force" => json!({ "on": true, "dotaRunning": true, "step": "force" }),
                "match-full" => json!({ "on": true, "planned": true, "planStockOthers": true, "schemaPatch": false, "appliedHeroes": ["luna", "axe", "queenofpain", "keeper_of_the_light", "nevermore", "juggernaut", "pudge", "lina", "sven", "invoker", "crystal_maiden", "earthshaker", "phantom_assassin", "rubick", "vengefulspirit"], "appliedNames": ["Luna", "Axe", "Queen of Pain", "Keeper of the Light", "Shadow Fiend", "Juggernaut", "Pudge", "Lina", "Sven", "Invoker", "Crystal Maiden", "Earthshaker", "Phantom Assassin", "Rubick", "Vengeful Spirit"] }),
                "match-error" => json!({ "on": true, "dotaRunning": true, "error": "Матч-режим не видит матч: порты 53176-53185 заняты." }),
                "match-hero" | "match-done" => hero,
                _ => json!({ "on": true }),
            };
            if name == "match-done" {
                state["appliedHeroes"] = json!(["luna"]);
                state["appliedNames"] = json!(["Luna"]);
            }
            shell.open_match_dialog(true, cx);
            shell.match_ui.posed = false;
            shell.match_said(&state, cx);
            shell.match_ui.posed = true;
        }
        // over the sandbox's own mods; nothing is deleted
        "delete" | "delete-own" | "delete-pack" | "delete-many" | "delete-50" | "delete-pack-50" | "delete-made" | "delete-looks" | "delete-look" | "delete-reward" | "delete-gone" => {
            shell.pose_removals(if name.ends_with("50") { 36 } else { 4 });
            let ids = |pick: &dyn Fn(&crate::data::Installed) -> bool| shell.installed.iter().filter(|r| pick(r)).map(|r| r.id.clone()).collect::<Vec<_>>();
            let keys = match name {
                "delete-own" => ids(&|r| r.id == "pose-own"),
                "delete-50" => ids(&|_| true),
                "delete-made" => ids(&|r| r.made && !r.looks_pak),
                "delete-looks" => ids(&|r| r.looks_pak),
                "delete-look" => ids(&|r| r.cosmetic),
                "delete-reward" => ids(&|r| r.id == "pose-reward"),
                "delete-gone" => ids(&|r| r.id == "pose-gone"),
                "delete-pack" | "delete-pack-50" => ids(&|r| r.id == "pose-pack"),
                "delete-many" => ids(&|r| r.id.starts_with("pose-") && !r.pack).into_iter().take(5).collect(),
                _ => ids(&|r| !r.pack && !r.cosmetic && !r.made && r.category_id != "imported"),
            };
            let keys = if matches!(name, "delete-many" | "delete-50") { keys } else { keys.into_iter().take(1).collect() };
            let Some(first) = shell.installed.iter().find(|r| Some(&r.id) == keys.first()) else { return };
            let title = match name {
                "delete-many" | "delete-50" => crate::L!("Удалить выбранное ({0})?", keys.len()),
                "delete-pack" | "delete-pack-50" => crate::L!("Удалить пак «{0}»?", first.name),
                _ => crate::L!("Удалить «{0}»?", first.name),
            };
            shell.dialog = Some(shell.removal_dialog(title, &keys, crate::L!("Удалить"), |_, _| {}));
        }
        "delete-file" => {
            shell.pose_removals(4);
            shell.dialog = Some(shell.removal_dialog(crate::L!("Удалить файл {0}?", "pak42_dir.vpk"), &["ext:pose-stray".to_string()], crate::L!("Удалить"), |_, _| {}));
        }
        "delete-draft" => shell.dialog = Some(Dialog::confirm(crate::L!("Удалить черновик «{0}»?", "Мой первый мод"), crate::L!("Удалить"), true, |_, _| {}).under(crate::L!("Вернуть его не получится."))),
        "delete-worn" => shell.dialog = Some(Dialog::confirm(crate::L!("Удалить образ «{0}»?", "Красный Акс"), crate::L!("Удалить"), true, |_, _| {}).under(crate::L!("Надетые предметы останутся."))),
        "delete-preset" => shell.dialog = Some(Dialog::confirm(crate::L!("Удалить пресет «{0}»?", "Турбо"), crate::L!("Удалить"), true, |_, _| {}).under(crate::L!("Моды из него останутся. Сам пресет вернуть не получится."))),
        _ => log::warn!("show: no window {name:?}, there are {}", WINDOWS.join(", ")),
    }
    cx.notify();
}

const REM: f32 = 16.;
const TICK: Duration = Duration::from_millis(40);
/// How long the box and number of a pick stay on the screen.
const PINNED: Duration = Duration::from_secs(4);
/// What a pick lists above the element itself.
const PARENTS: usize = 14;

static WORDS: LazyLock<RwLock<HashMap<String, String>>> = LazyLock::new(Default::default);
static THEMES: LazyLock<RwLock<HashMap<String, Palette>>> = LazyLock::new(Default::default);

#[derive(Default)]
struct Picking {
    inspector: Option<Entity<Inspector>>,
    clicked: Option<InspectorElementId>,
    /// the one of WINDOWS put up last
    shown: Option<String>,
    pin: Option<(usize, Bounds<Pixels>, Instant)>,
}

thread_local! {
    static PICKING: RefCell<Picking> = RefCell::default();
}

fn folder() -> Option<PathBuf> {
    std::env::var_os("MM_UI_LIVE").map(PathBuf::from)
}

/// The text `live.json` puts in place of one in the code.
pub fn word(ru: &str) -> Option<String> {
    WORDS.read().unwrap().get(ru).cloned()
}

/// A theme's colours out of the themes.css being worked on.
pub fn palette(id: &str) -> Option<Palette> {
    THEMES.read().unwrap().get(id).copied()
}

thread_local! {
    /// frames drawn, and the time their elements took to build
    static BUILT: std::cell::Cell<(u64, Duration)> = const { std::cell::Cell::new((0, Duration::ZERO)) };
}

pub fn built(began: Instant) {
    let (n, all) = BUILT.get();
    BUILT.set((n + 1, all + began.elapsed()));
}

/// The window's content with the pick's box over it. The inspector takes 30 rem of the window for a
/// panel we do not have: while it is on the window's rem is 0, and the content is held to its own.
pub fn root(content: Stateful<Div>) -> Root {
    let pin = PICKING.with_borrow(|p| p.pin);
    let content = content.children(pin.map(|(n, b, _)| {
        div()
            .absolute()
            .left(b.left() - px(2.))
            .top(b.top() - px(2.))
            .w(b.size.width + px(4.))
            .h(b.size.height + px(4.))
            .border_2()
            .border_color(rgb(0xffd54a))
            .rounded(px(4.))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .px(px(6.))
                    .bg(rgb(0xffd54a))
                    .text_color(rgb(0x1a1a1a))
                    .text_size(px(12.))
                    .child(n.to_string()),
            )
    }));
    Root(content.into_any_element())
}

pub struct Root(AnyElement);

impl Element for Root {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (window.with_rem_size(Some(px(REM)), |window| self.0.request_layout(window, cx)), ())
    }
    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_rem_size(Some(px(REM)), |window| self.0.prepaint(window, cx));
    }
    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_rem_size(Some(px(REM)), |window| self.0.paint(window, cx));
    }
}

fn place(id: &InspectorElementId) -> String {
    let at = id.path.source_location;
    format!("{}:{}", at.file().replace('\\', "/"), at.line())
}

fn changed(path: &PathBuf, seen: &mut HashMap<PathBuf, SystemTime>) -> Option<String> {
    let at = std::fs::metadata(path).ok()?.modified().ok()?;
    if seen.get(path) == Some(&at) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    seen.insert(path.clone(), at);
    Some(text)
}

/// Reads again what changed on the disk; true when the window has to be drawn anew.
fn reread(dir: &std::path::Path, seen: &mut HashMap<PathBuf, SystemTime>) -> bool {
    let mut any = false;
    if let Some(text) = changed(&dir.join("live.json"), seen) {
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => {
                let words = v["text"].as_object().into_iter().flatten();
                *WORDS.write().unwrap() = words.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
                any = true;
            }
            Err(e) => log::warn!("live.json: {e}"),
        }
    }
    if let Some(css) = std::env::var_os("MM_UI_THEMES").and_then(|p| changed(&p.into(), seen)) {
        let read = theme::read_themes(&css);
        if read.is_empty() {
            log::warn!("themes.css: no theme in it");
        } else {
            *THEMES.write().unwrap() = read;
            theme::wear_again();
            any = true;
        }
    }
    any
}

/// Where the window is, as MM_GPUI_PAGE names it.
fn state(shell: &Shell) -> Value {
    let page = match shell.page {
        _ if shell.modal.is_some() => {
            let card = &shell.modal.as_ref().unwrap().card;
            format!("mod:{}/{}", card.cat_id, card.name)
        }
        Page::Home => "home".into(),
        Page::Catalog => shell.category.as_ref().map_or("catalog".into(), |c| format!("cat:{c}")),
        Page::Items => shell.items_hero.as_ref().map_or("items".into(), |h| format!("hero:{h}")),
        Page::Workshop => "workshop".into(),
        Page::MyMods => "mymods".into(),
        Page::Presets => "presets".into(),
        Page::Settings => "settings".into(),
        Page::Profile => "profile".into(),
        Page::Event => "event".into(),
    };
    let up = shell.dialog.is_some() || shell.offer.is_some() || shell.report.open || shell.match_ui.open || shell.shuffle_ui.open || shell.update_shown() || shell.hunt.shown() || !shell.toasts.is_empty() || shell.toast_log.open;
    let shown = PICKING.with_borrow(|p| p.shown.clone()).filter(|_| up);
    json!({ "page": page, "scroll": f32::from(shell.set_ui.scroll.offset().y), "show": shown })
}

pub fn start(shell: &Entity<Shell>, window: &mut Window, cx: &mut App) {
    let Some(dir) = folder() else { return };
    let mut seen = HashMap::new();
    reread(&dir, &mut seen);
    if std::env::var("MM_GPUI_PAGE").is_ok_and(|p| p == "workshop") {
        shell.update(cx, |shell, _| shell.page = Page::Workshop);
    }
    cx.set_inspector_renderer(Box::new(|_, _, cx| {
        PICKING.with_borrow_mut(|p| p.inspector = Some(cx.entity()));
        Empty.into_any_element()
    }));
    let shell = shell.downgrade();
    let mut scroll = std::env::var("MM_UI_SCROLL").ok().and_then(|s| s.parse::<f32>().ok()).filter(|y| *y != 0.);
    let born = Instant::now();
    window
        .spawn(cx, async move |cx| {
            let mut last = Value::Null;
            let mut on = false;
            loop {
                cx.background_executor().timer(TICK).await;
                let step = cx.update(|window, cx| {
                    let mut draw = reread(&dir, &mut seen);
                    // `meter`: what the window has drawn so far, for a script to take the difference of
                    if dir.join("meter").exists() {
                        let (n, all) = BUILT.get();
                        let _ = std::fs::write(dir.join("meter"), format!("{n} {}", all.as_secs_f64() * 1000.));
                    }
                    if let Some(shell) = shell.upgrade() {
                        // the settings come in after the first frames, and until then there is nothing to scroll
                        let most = f32::from(shell.read(cx).set_ui.scroll.max_offset().y);
                        if let Some(y) = scroll
                            && (most >= -y || born.elapsed() > Duration::from_secs(3))
                        {
                            shell.read(cx).set_ui.scroll.set_offset(point(px(0.), px(y)));
                            scroll = None;
                            draw = true;
                        }
                        // Home has the notes a moment after the start
                        if born.elapsed() > Duration::from_millis(900)
                            && let Some(name) = changed(&dir.join("show"), &mut seen)
                        {
                            let name = name.trim().to_string();
                            if !name.is_empty() {
                                shell.update(cx, |shell, cx| show(shell, &name, window, cx));
                            }
                            PICKING.with_borrow_mut(|p| p.shown = Some(name).filter(|n| !n.is_empty()));
                        }
                        let now = state(shell.read(cx));
                        if scroll.is_none() && now != last {
                            let _ = std::fs::write(dir.join("state.json"), now.to_string());
                            last = now;
                        }
                    }
                    PICKING.with_borrow_mut(|p| {
                        if p.pin.is_some_and(|(_, _, at)| at.elapsed() > PINNED) {
                            p.pin = None;
                            draw = true;
                        }
                    });
                    if draw {
                        window.refresh();
                    }
                    // a click ends the inspector's picking, and nothing else tells of it
                    let clicked = PICKING.with_borrow(|p| p.inspector.clone()).and_then(|i| {
                        let i = i.read(cx);
                        if i.is_picking() { None } else { i.active_element_id().cloned() }
                    });
                    if clicked.is_some() {
                        PICKING.with_borrow_mut(|p| p.clicked = clicked);
                        window.refresh();
                        return true;
                    }
                    // a file named `hold` is the key held down, for a script
                    let held = window.modifiers().control || dir.join("hold").exists();
                    if held != on {
                        on = held;
                        PICKING.with_borrow_mut(|p| p.inspector = None);
                        window.set_rem_size(px(if on { 0. } else { REM }));
                        window.toggle_inspector(cx);
                    }
                    false
                });
                match step {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(_) => break,
                }
                // a click: the frame after it has measured the element, then up through what holds it
                cx.background_executor().timer(TICK).await;
                let told = cx.update(|window, cx| {
                    let (Some(id), Some(inspector)) = PICKING.with_borrow_mut(|p| (p.clicked.take(), p.inspector.clone())) else { return };
                    let bounds = window.with_inspector_state(Some(&id), cx, |s: &mut Option<DivInspectorState>, _| s.as_ref().map(|s| s.bounds)).flatten();
                    let n = std::fs::read_to_string(dir.join("picks.jsonl")).map_or(0, |t| t.lines().count()) + 1;
                    let b = bounds.unwrap_or_default();
                    let mouse = window.mouse_position();
                    PICKING.with_borrow_mut(|p| p.pin = Some((n, b, Instant::now())));
                    inspector.update(cx, |i, _| i.start_picking());
                    window.refresh();
                    // the next frame has the boxes to go through
                    let dir = dir.clone();
                    let shell = shell.clone();
                    window.on_next_frame(move |window, _| {
                        window.on_next_frame(move |window, cx| {
                            let mut within: Vec<String> = vec![];
                            for _ in 0..PARENTS {
                                let up = ScrollEvent { position: mouse, delta: ScrollDelta::Pixels(point(px(0.), px(36.))), modifiers: window.modifiers(), ..Default::default() };
                                window.dispatch_event(PlatformInput::Scroll(up), cx);
                                let Some(at) = inspector.read(cx).active_element_id().map(place) else { break };
                                if within.last() != Some(&at) {
                                    within.push(at);
                                }
                            }
                            inspector.update(cx, |i, _| i.start_picking());
                            let state = shell.upgrade().map(|s| state(s.read(cx)));
                            let pick = json!({
                                "n": n,
                                "at": place(&id),
                                "within": within,
                                "id": id.path.global_id.to_string(),
                                "instance": id.instance_id,
                                "box": [f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height)],
                                "mouse": [f32::from(mouse.x), f32::from(mouse.y)],
                                "zoom": crate::zoom::get(),
                                "state": state,
                            });
                            let file = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("picks.jsonl"));
                            if let Err(e) = file.and_then(|mut f| writeln!(f, "{pick}")) {
                                log::warn!("picks.jsonl: {e}");
                            }
                        });
                        window.refresh();
                    });
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
}
