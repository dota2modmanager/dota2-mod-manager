//! The Mod Manager's window in GPUI (gpui/README.md). The pages call mm-core's Owner by channel
//! name, as the web renderer called window.api, on the real app's user data.

// no console window behind the app in a release build (system.rs takes the terminal's when asked)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod after_dota;
mod assets;
mod backend;
mod catalog_watch;
mod chrome;
mod command_line;
mod crash;
mod crash_context;
mod crash_hunt;
mod data;
mod dialog;
mod game_pictures;
mod hands;
mod hands_steps;
pub mod i18n;
mod hotkeys;
mod icon_names;
mod help_menu;
mod icons;
mod effect_pictures;
mod hero_paint;
mod item_choice;
mod item_drafts;
mod item_gems;
mod item_looks;
mod items_data;
mod kept;
mod links;
mod match_dialog;
mod match_note;
mod match_panel;
mod match_pill;
mod match_state;
mod motion;
mod pages;
mod paint_canvas;
mod patch_news;
mod place;
mod previews;
mod single;
mod rest;
mod section_keys;
mod shuffle;
mod shuffle_popup;
mod feel;
mod panels;
mod smooth_scroll;
mod sound;
mod scroll_test;
mod start_offers;
mod startup_failure;
mod switches;
mod system;
mod text_input;
mod video;
mod theme;
mod theme_fx;
mod toast_help;
mod toast_line;
mod toast_log;
mod toast_note;
mod toast_tray;
mod tray;
#[cfg(feature = "ui-live")]
mod ui_live;
mod uninstall_window;
mod update;
mod words;
mod zoom;
#[cfg(windows)]
mod win_frame;

use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    canvas, div, img, Entity, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, App, Bounds, Context,
    Decorations, HitboxBehavior, Image, MouseButton, ObjectFit, TitlebarOptions, Window, WindowBounds, WindowDecorations,
    WindowOptions,
};
use serde_json::{json, Value};

use backend::{Backend, Event};
use catalog_watch::How;
use data::{CatalogData, Installed, SettingsView};
use previews::{Previews, Slot};
use text_input::TextInput;
use theme::*;

gpui::actions!(mm_gpui, [Quit]);

/// The program's name, wherever the system shows one.
pub const NAME: &str = "Dota 2 Mod Manager";
/// The identity Windows files the program under, the one electron-builder gave 3.x and 5.x: the installer's
/// shortcut carries it, and the taskbar and notifications go by it.
pub const APP_ID: &str = "com.thefleece.dota2modmanager";
/// The .desktop file's name and its StartupWMClass (deep_links.rs).
pub const LINUX_APP_ID: &str = "dota2-mod-manager";

/// Said in a system box before the window, or instead of it.
pub const ELECTRON_OPEN: &str = "Открыта прежняя версия Dota 2 Mod Manager. Закрой её (если окна не видно, правой кнопкой по значку в трее, «Выйти») и запусти приложение снова.";
pub const NO_ANSWER: &str = "Dota 2 Mod Manager уже открыт, но не отвечает. Закрой его или перезагрузи компьютер и запусти приложение снова.";
pub const CLOSE_FIRST: &str = "Dota 2 Mod Manager ещё открыт. Закрой его и начни удаление снова. Сейчас ничего не удалено.";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Home,
    Catalog,
    Items,
    Workshop,
    MyMods,
    Presets,
    Settings,
    Profile,
    Event,
}

pub struct Toast {
    pub id: usize,
    pub text: gpui::SharedString,
    pub kind: chrome::ToastKind,
    pub since: std::time::Instant,
    /// what can be done about it from here (toast_help.rs)
    pub acts: Vec<toast_help::Act>,
    /// how long it stays once nothing points at it, and which of its waits is the running one
    pub ms: u64,
    pub wait: u32,
    /// when its words came, later than `since` for one that took another's place
    pub said: std::time::Instant,
    /// messages of its sort that came before it and nobody had the time to read
    pub more: usize,
    /// since when it is on its way out
    pub leaving: Option<std::time::Instant>,
}

/// The signed-in account, as settings.json keeps it.
pub struct Account {
    pub name: Option<String>,
    pub avatar: Option<Arc<Image>>,
}

pub enum Status {
    Loading,
    Ready { stale: Option<String> },
    /// no catalog at all, not even an older copy: the error, and whether the computer is offline
    Failed { error: String, offline: bool, at: std::time::Instant },
}

/// The bar over the status bar while the core works (renderer/shell/progress.ts).
pub struct Progress {
    pub label: String,
    /// 0..1 when the core counts, None for a named step
    pub fraction: Option<f32>,
    pub stage: Option<String>,
    /// "54 / 54", or the size downloaded
    pub count: Option<String>,
    /// the item table's build: Cancel puts back the change that started it (build_undo.rs)
    pub cancel: bool,
}

pub struct Shell {
    backend: Backend,
    page: Page,
    /// the catalog's category open, or None for the "All categories" front page
    category: Option<String>,
    status: Status,
    catalog: CatalogData,
    installed: Vec<Installed>,
    /// game files that no mod in the library owns (mods:list's external)
    external: Vec<data::External>,
    slots: Option<(u64, u64)>,
    /// My mods: ticked rows, open packs, its list and the rewards shelf
    lib: pages::LibraryState,
    /// the rewards shelf's gift code field, and the name a dialog asks for
    gift_input: Entity<TextInput>,
    prompt_input: Entity<TextInput>,
    settings: SettingsView,
    /// the Settings screen's own state, in one place (pages/settings.rs SettingsUi)
    set_ui: pages::SettingsUi,
    dota_path: Option<String>,
    hero_faces: pages::hero_face::HeroFaces,
    settings_loaded: bool,
    dota_running: bool,
    /// presses the open game refused, done once it closes (after_dota.rs)
    after_dota: after_dota::AfterDota,
    /// all mods switched off at once (mods:setMaster)
    master_off: bool,
    progress: Option<Progress>,
    /// the library row whose Delete was pressed once and waits for the second press
    /// the mod window, over the page
    modal: Option<pages::ModWindow>,
    /// what the mod window keeps beyond its card (pages/mod_window_info.rs)
    mod_info: pages::ModWindowInfo,
    /// the title bar's search, across the catalog, and what it found
    search_input: Entity<TextInput>,
    query: String,
    search_results: Vec<data::ModCard>,
    /// My mods' own search
    library_input: Entity<TextInput>,
    library_query: String,
    /// the presets as `presets:list` has them, the name field of a new one, and the one working
    presets: Vec<Value>,
    preset_input: Entity<TextInput>,
    busy_preset: Option<String>,
    preset_ui: pages::PresetUi,
    /// MM_GPUI_PAGE=mod:<category>/<name>: the mod to open once the catalog is in
    open_on_load: Option<(String, String)>,
    /// a d2mm://mod link that came before the catalog did (links.rs)
    link_waiting: Option<Value>,
    previews: Previews,
    /// game pictures asked for this frame, sent together after it (game_pictures.rs)
    picture_queue: Vec<String>,
    /// The game's emoticons by name, frame by frame (game_pictures.rs).
    emoticons: std::collections::HashMap<String, Vec<Arc<Image>>>,
    /// Items: the builder's answer, the hero open and what its page shows, the page's search, and
    /// the item or set going on
    items: Option<items_data::ItemsData>,
    items_loading: bool,
    items_hero: Option<String>,
    items_view: pages::ItemView,
    items_input: Entity<TextInput>,
    items_query: String,
    busy_item: Option<String>,
    /// the Items section's rail pick, the hub's chip, and the hero window's choice and motion
    items_ui: pages::ItemsUi,
    hero3d: pages::Hero3d,
    mod3d: pages::ModStage,
    /// the 3D view's presses in the view itself (pages/pref3d.rs)
    once3d: pages::pref3d::Once3d,
    /// the hero window's own search
    ward_input: Entity<TextInput>,
    ward_query: String,
    /// the digits of a gem's own colour
    gem_input: Entity<TextInput>,
    /// the hero recolour window and its colour picker's hex field (pages/paint.rs)
    paint: pages::PaintUi,
    paint_input: Entity<TextInput>,
    /// the window's chrome: toasts, the help menu, the bar armed to move the window
    toasts: Vec<Toast>,
    toast_log: toast_log::Ui,
    /// where the status bar's words on Dota stand, for the line that comes out of them
    says_at: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    /// where the buttons of the status bar stand: a message ends before them
    tools_at: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    /// how tall the note that asks for something is: another one stands over it
    note_tall: std::rc::Rc<std::cell::Cell<f32>>,
    /// whether the messages keep to a window that covers the page (toast_tray.rs)
    toast_over: bool,
    /// how tall a plain message and an error are in there
    tray_tall: [std::rc::Rc<std::cell::Cell<f32>>; 2],
    /// where the bell stands, for the notes that come out of it
    bell_at: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    toast_id: usize,
    help_open: bool,
    help: help_menu::HelpWay,
    help_shut: Option<std::time::Instant>,
    drag_armed: Option<gpui::Point<gpui::Pixels>>,
    account: Option<Account>,
    match_now: match_state::MatchState,
    match_ui: match_dialog::MatchUi,
    /// the shuffle lists as the core last told them (shuffle.rs)
    shuffle: shuffle::Shuffle,
    shuffle_ui: shuffle_popup::ShuffleUi,
    studio: pages::studio::StudioState,
    motion: motion::Motion,
    event_on: bool,
    /// the Event tab (views/event.ts)
    event: pages::EventUi,
    studio_new: bool,
    /// Home: the version, its notes, the stars and the game's patch state
    home: pages::HomeData,
    /// how many have each catalog mod (catalog:downloadCounts)
    downloads: data::Downloads,
    /// likes on catalog mods (social:state)
    likes: data::Likes,
    /// the catalog's toolbar and rail, the dropdown open anywhere, Heroes' search, the list shown
    cat: pages::CatalogView,
    open_dropdown: Option<&'static str>,
    list_mods: Vec<data::ModCard>,
    /// the tool cards a search put above them
    list_leads: usize,
    list_head: Option<pages::ListHead>,
    /// the confirm, prompt or check box open over the window
    dialog: Option<dialog::Dialog>,
    /// the bar about a new version (update.rs)
    update: update::Ui,
    /// the bar about a game that closed right after Play (crash_hunt.rs)
    hunt: crash_hunt::Ui,
    /// the sections visited (section_keys.rs)
    sections: section_keys::Sections,
    /// what the window remembers of itself between runs (kept.rs)
    kept: kept::Kept,
    /// the search field of a long dropdown, one for them all as one is open at a time
    drop_input: Entity<TextInput>,
    /// the preview player (pages/clip_player.rs)
    clip: Option<pages::Clip>,
    /// the sets' toolbar, the same for every hero (pages/set_filters.rs)
    set_filters: pages::SetFilters,
    /// the news the signed config brought, and which were put away (pages/notice.rs)
    news: pages::notice::News,
    /// the signed config's switches and `minSupported` lock (switches.rs)
    switches: switches::Switches,
    /// whether this start already told of followed authors' mods
    follow_told: bool,
    /// the 18+ question, the statistics word or the support request, opened by the start
    offer: Option<start_offers::Offer>,
    /// whether this start already looked for them
    offers_started: bool,
    /// how many of MM_GPUI_OFFER_ANSWERS were used (start_offers.rs)
    offers_answered: usize,
    /// "Report a problem" (pages/report.rs)
    report: pages::ReportUi,
    /// files hanging over the window, waiting to drop (shell/drop.ts)
    file_drag: bool,
    /// the profile page and the person page over it (views/profile.ts, views/person.ts)
    profile: pages::ProfileState,
    /// the author's desk (pages/creator.rs)
    creator: pages::CreatorUi,
    /// the Dota-update notes of the mod window (pages/mod_patch.rs)
    patch_marks: pages::mod_patch::PatchMarks,
    /// monotonic guard for `mods:list` so an older read cannot overwrite newer library state
    lib_gen: u64,
    /// cached user custom packs (pages/custom_packs.rs), loaded and saved off the UI thread
    custom_packs: Vec<pages::custom_packs::CustomPack>,
    /// the in-memory install queue and its overlay (pages/queue.rs)
    queue: pages::QueueUi,
    /// the mascot's right-button menu, at the click (pages/theme_menu.rs)
    mascot_menu: Option<(f32, f32)>,
    /// the card under the pointer, while the theme has a backlight to light it with (theme_fx.rs)
    /// the mascot's picture, taken apart
    face: Option<pages::theme_menu::Face>,
    /// the favourites are being written, and changed again meanwhile
    favs_writing: bool,
    favs_again: bool,
    /// the bar's edge held by the mouse (panels.rs)
    grip: Option<panels::Held>,
    tab_strip: gpui::ScrollHandle,
    /// the dropdown the press that is now a click has just shut, and where that press was
    drop_shut: Option<(&'static str, gpui::Point<gpui::Pixels>)>,
}

impl Shell {
    fn new(cx: &mut Context<Self>) -> Self {
        let (backend, mut events) = Backend::start();
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this.update(cx, |this, cx| this.on_event(event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        // the core's start sends no word when its warm-ups end: hand memory back after it, twice
        cx.spawn(async move |_, cx| {
            for secs in [10, 30] {
                cx.background_executor().timer(std::time::Duration::from_secs(secs)).await;
                cx.background_executor().spawn(async { give_back_freed_memory() }).await;
            }
        })
        .detach();

        let search_input = cx.new(|cx| TextInput::new(L!("Поиск модов…"), cx));
        cx.subscribe(&search_input, |this, input, _: &text_input::Changed, cx| {
            this.query = input.read(cx).text().trim().to_string();
            this.search_results = data::search(&this.catalog, &this.query);
            // a search is a catalog's page, wherever it was typed
            if !this.query.is_empty() {
                this.page = Page::Catalog;
            }
            cx.notify();
        })
        .detach();
        let library_input = cx.new(|cx| TextInput::new(L!("Поиск среди своих модов…"), cx));
        cx.subscribe(&library_input, |this, input, _: &text_input::Changed, cx| {
            this.library_query = input.read(cx).text().trim().to_string();
            cx.notify();
        })
        .detach();

        let preset_input = cx.new(|cx| TextInput::new(L!("Название пресета (напр. «Анимешный», «Минимал»)"), cx));
        let gift_input = cx.new(|cx| TextInput::new("XXXX-XXXX-XXXX-XXXX", cx).with_size(13.));
        cx.subscribe(&gift_input, |_, _, _: &text_input::Changed, cx| cx.notify()).detach();
        let prompt_input = cx.new(|cx| TextInput::new("", cx));
        let items_input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx));
        let ward_input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx));
        cx.subscribe(&ward_input, |this, input, _: &text_input::Changed, cx| {
            this.ward_query = input.read(cx).text().trim().to_string();
            cx.notify();
        })
        .detach();
        let gem_input = cx.new(|cx| TextInput::new("#FFAF00", cx));
        cx.subscribe(&gem_input, |this, input, _: &text_input::Changed, cx| {
            let text = input.read(cx).text().to_string();
            this.gem_typed(&text, cx);
        })
        .detach();
        let paint_input = cx.new(|cx| TextInput::new("#7F5AF0", cx));
        cx.subscribe(&paint_input, |this, input, _: &text_input::Changed, cx| {
            let text = input.read(cx).text().to_string();
            this.paint_hex_typed(&text, cx);
        })
        .detach();
        cx.subscribe(&items_input, |this, input, _: &text_input::Changed, cx| {
            this.items_query = input.read(cx).text().trim().to_string();
            cx.notify();
        })
        .detach();

        let drop_input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx).with_size(13.));
        cx.subscribe(&drop_input, |_, _, _: &text_input::Changed, cx| cx.notify()).detach();
        let kept = kept::Kept::load();

        let mut me = Shell {
            backend,
            presets: vec![],
            preset_input,
            busy_preset: None,
            preset_ui: Default::default(),
            search_input,
            query: String::new(),
            search_results: vec![],
            library_input,
            library_query: String::new(),
            page: Page::Home,
            category: None,
            status: Status::Loading,
            catalog: CatalogData::default(),
            installed: vec![],
            external: vec![],
            slots: None,
            lib: pages::LibraryState::default(),
            gift_input,
            prompt_input,
            settings: SettingsView::unread(),
            set_ui: pages::SettingsUi::default(),
            dota_path: None,
            hero_faces: Default::default(),
            settings_loaded: false,
            dota_running: false,
            after_dota: Default::default(),
            master_off: false,
            progress: None,
            modal: None,
            mod_info: Default::default(),
            open_on_load: None,
            link_waiting: None,
            previews: Previews::new(),
            picture_queue: vec![],
            emoticons: Default::default(),
            items: None,
            items_loading: false,
            items_hero: None,
            items_view: pages::ItemView::Sets,
            items_input,
            items_query: String::new(),
            busy_item: None,
            items_ui: pages::ItemsUi::default(),
            hero3d: pages::Hero3d::default(),
            mod3d: pages::ModStage::default(),
            once3d: Default::default(),
            ward_input,
            gem_input,
            paint: pages::PaintUi::default(),
            paint_input,
            ward_query: String::new(),
            toasts: vec![],
            toast_log: toast_log::Ui::load(),
            says_at: Default::default(),
            tools_at: Default::default(),
            note_tall: Default::default(),
            bell_at: Default::default(),
            toast_over: false,
            tray_tall: Default::default(),
            toast_id: 0,
            update: update::Ui::default(),
            hunt: Default::default(),
            sections: Default::default(),
            drop_input,
            news: Default::default(),
            switches: Default::default(),
            clip: None,
            set_filters: pages::SetFilters::load(&kept),
            follow_told: false,
            help_open: false,
            help: Default::default(),
            help_shut: None,
            drag_armed: None,
            account: None,
            match_now: Default::default(),
            match_ui: Default::default(),
            shuffle: Default::default(),
            shuffle_ui: Default::default(),
            studio: Default::default(),
            motion: Default::default(),
            event_on: pages::event_season_on(),
            event: Default::default(),
            studio_new: kept.studio_dot(),
            home: pages::HomeData::default(),
            downloads: data::Downloads::default(),
            likes: data::Likes::default(),
            cat: pages::CatalogView::remembered(&kept),
            open_dropdown: None,
            list_mods: vec![],
            list_leads: 0,
            list_head: None,
            dialog: None,
            offer: None,
            offers_started: false,
            offers_answered: 0,
            report: Default::default(),
            file_drag: false,
            profile: pages::ProfileState::default(),
            creator: Default::default(),
            patch_marks: Default::default(),
            lib_gen: 0,
            custom_packs: vec![],
            queue: Default::default(),
            mascot_menu: None,
            favs_writing: false,
            face: None,
            favs_again: false,
            grip: None,
            tab_strip: gpui::ScrollHandle::new(),
            drop_shut: None,
            kept,
        };
        // MM_GPUI_PAGE=mymods | settings | map | creator | cat:<category id> | mod:<category id>/<name> | fx:<particle path>: where the window opens
        match std::env::var("MM_GPUI_PAGE").as_deref() {
            Ok("catalog") => me.page = Page::Catalog,
            Ok("mymods") => me.page = Page::MyMods,
            Ok("settings") => me.page = Page::Settings,
            Ok("presets") => me.page = Page::Presets,
            Ok("profile") => me.page = Page::Profile,
            Ok("items") => me.page = Page::Items,
            Ok("event") => me.page = Page::Event,
            Ok("map") => me.studio_open(pages::studio::StudioTool::Map, cx),
            Ok("creator") => me.open_creator(None, cx),
            Ok(p) if p.starts_with("hero:") => {
                me.page = Page::Items;
                me.items_hero = Some(p[5..].to_string());
            }
            Ok(p) if p.starts_with("paint:") => {
                me.page = Page::Items;
                me.paint.open_on_load = Some(p[6..].to_string());
            }
            Ok(p) if p.starts_with("cat:") => {
                me.page = Page::Catalog;
                me.category = Some(p[4..].to_string());
            }
            Ok(p) if p.starts_with("fx:") => {
                let path = p[3..].to_string();
                me.open_effects(cx);
                me.fx_load(path, cx);
            }
            Ok(p) if p.starts_with("mod:") => {
                me.page = Page::Catalog;
                if let Some((cat, name)) = p[4..].split_once('/') {
                    me.category = Some(cat.to_string());
                    me.open_on_load = Some((cat.to_string(), name.to_string()));
                }
            }
            _ => {}
        }
        links::attach(&me.backend, std::env::args().collect());
        // MM_GPUI_SEARCH=<words>: the title bar's search filled in at start
        if let Ok(q) = std::env::var("MM_GPUI_SEARCH") {
            me.search_input.update(cx, |input, cx| input.set_text(&q, cx));
        }
        me.load_catalog(false, cx);
        me.watch_catalog(cx);
        me.watch_claims(cx);
        me.ask_news(cx);
        me.load_settings(cx);
        me.start_themes(cx);
        me.offer_crash_report(cx);
        me.hunt_resume(cx);
        me.switch_off_stale_terrains(cx);
        me.scroll_test(cx);
        me.pick_test(cx);
        if me.page == Page::Settings {
            me.load_settings_screen(cx);
        }
        me.call("mods:masterState", vec![], cx, |this, r, _| {
            this.master_off = r.ok().and_then(|v| v["off"].as_bool()).unwrap_or(false);
        });
        me.refresh_match(true, cx);
        me.refresh_shuffle(cx);
        me.call("event:state", vec![], cx, |this, r, _| {
            // the tab is there while an event runs (views/event.ts, ui/season.ts)
            let live = r.ok().is_some_and(|v| v["on"].as_bool() == Some(true) || v["active"].as_bool() == Some(true));
            this.event_on = pages::event_season_on() || live;
        });
        me.event_start(cx);
        me.load_home(cx);
        if me.page == Page::Profile {
            me.profile_visit(cx);
        }
        me
    }

    /// Same as `call`, keeping `{ error, code, state }` payloads as `Ok(Value)` for handlers that
    /// read extra fields alongside an error.
    pub fn call_raw(
        &mut self,
        channel: &'static str,
        args: Vec<Value>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { backend.call_raw(channel, args) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = &answer {
                    log::warn!("{channel}: {e}");
                }
                then(this, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// `window.api` in the web renderer: the channel answered off the window's thread, `then`
    /// run on it with the answer, and the window drawn again. A failure is kept for the status bar.
    pub fn call(
        &mut self,
        channel: &'static str,
        args: Vec<Value>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let backend = self.backend.clone();
        // an open game refuses what writes its files: such a call is kept for when it closes
        let again = after_dota::AfterDota::waits(channel).then(|| args.clone());
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { backend.call_raw(channel, args) }).await;
            let _ = this.update(cx, |this, cx| {
                let answer = match (answer, again) {
                    (Ok(v), Some(args)) if v["gameOpen"] == true => Err(this.wait_for_dota(channel, args, cx)),
                    (answer, _) => answer.and_then(backend::error_out),
                };
                match &answer {
                    Err(e) => log::warn!("{channel}: {e}"),
                    // whichever screen asked first: the core gives this out once
                    Ok(v) if channel == "settings:get" => this.tell_what_moved(v, cx),
                    Ok(v) if channel == "config:state" => this.apply_switches(v, cx),
                    Ok(_) => {}
                }
                then(this, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The core laid the installed mods out anew by itself (game_upkeep.rs): into the folder the
    /// game's voice language mounts, which Dota reads after a restart, or in another load order.
    fn tell_what_moved(&mut self, settings: &Value, cx: &mut Context<Self>) {
        // a folder the user picked just now is no news
        let picked = settings["langFolderLock"].as_str();
        if let Some(to) = settings["langMigration"]["to"].as_str().filter(|to| picked != Some(to)) {
            let text = L!("Моды перенесены в dota_{0} — папку, которую монтирует твоя озвучка. Перезапусти игру.", to);
            self.toast_for(text, chrome::ToastKind::Info, 9000, cx);
        }
        if settings["slotMigration"].is_object() {
            let text = L!("Порядок загрузки обновлён: шейдеры, деревья, река, эффекты героев и ещё несколько категорий теперь грузятся раньше остальных модов.");
            self.toast_for(text, chrome::ToastKind::Info, 9000, cx);
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        #[cfg(not(windows))]
        if event.channel.starts_with("app.notify") {
            match_note::on_event(&event.channel, event.args, cx);
            return;
        }
        let first = event.args.into_iter().next().unwrap_or(Value::Null);
        // the encode of the own background and music: a part of one window, not the bottom bar
        if event.channel == "progress" && first["type"] == "media" {
            self.studio_media_progress(&first);
            cx.notify();
            return;
        }
        match event.channel.as_str() {
            "progress" => {
                log::debug!("progress {first}");
                let label = first["label"].as_str().unwrap_or("").to_string();
                self.progress = match first["type"].as_str() {
                    Some("done") => {
                        // a build or an install just let go of what it parsed
                        cx.background_executor().spawn(async { give_back_freed_memory() }).detach();
                        None
                    }
                    Some("error") => {
                        if let Some(m) = first["message"].as_str() {
                            self.toast(m.to_string(), chrome::ToastKind::Error, cx);
                        }
                        None
                    }
                    Some("download") => Some(Progress {
                        label,
                        fraction: first["total"].as_f64().filter(|t| *t > 0.).map(|t| {
                            (first["loaded"].as_f64().unwrap_or(0.) / t) as f32
                        }),
                        stage: None,
                        count: first["total"].as_f64().filter(|t| *t > 0.).map(|t| {
                            let mb = |b: f64| b / 1024. / 1024.;
                            format!("{:.1} / {:.1} MB", mb(first["loaded"].as_f64().unwrap_or(0.)), mb(t))
                        }),
                        cancel: false,
                    }),
                    Some("count") => Some(Progress {
                        label,
                        fraction: first["total"].as_f64().filter(|t| *t > 0.).map(|t| {
                            (first["done"].as_f64().unwrap_or(0.) / t) as f32
                        }),
                        stage: None,
                        count: first["total"].as_u64().map(|t| format!("{} / {t}", first["done"].as_u64().unwrap_or(0))),
                        cancel: first["cancel"] == "schema",
                    }),
                    _ => Some(Progress { label, fraction: None, stage: first["stage"].as_str().map(str::to_string), count: None, cancel: false }),
                };
            }
            // another copy was started, or a link came (links.rs)
            "win.show" => self.come_forward(cx),
            "app.quit" => cx.defer(tray::quit),
            "update" => self.update_said(&first, cx),
            update::FAILED => self.update_failed(&first, cx),
            "config:changed" => self.apply_switches(&first, cx),
            "preset-link" => self.preset_arrived(&first, cx),
            "mod-link" => self.open_mod_link(first, cx),
            "match:focus-restart" => self.restart_called(first.as_bool().unwrap_or(false), cx),
            "match:changed" => {
                self.match_said(&first, cx);
                self.follow_shuffle(cx);
            }
            "shuffle:changed" => self.shuffle_told(&first, cx),
            "match:built" => {
                if let Some(words) = match_pill::built_words(&first) {
                    self.toast(words, chrome::ToastKind::Ok, cx);
                }
            }
            "game:running" => {
                self.dota_running = first.as_bool().unwrap_or(false);
                crash_context::dota(self.dota_running);
                if !self.dota_running {
                    self.dota_closed(cx);
                    self.read_worn(cx);
                }
                self.follow_shuffle(cx);
            }
            "patch-repair" => self.repair_said(first, cx),
            "game:quickExit" => self.dota_closed_early(&first, cx),
            "game:notStarted" => self.toast_with(
                L!("Dota так и не запустилась. Открой Steam и запусти её оттуда: моды сработают так же"),
                chrome::ToastKind::Info,
                20000,
                vec![],
                cx,
            ),
            "game:bisect" => self.hunt_said(&first, cx),
            // the sign-in got as far as the browser (it may be refused before)
            "account:browser" => self.toast(L!("Открыл Discord в браузере — подтверди вход там"), chrome::ToastKind::Ok, cx),
            // the web window dispatches mm:account after a sign-in or out (shell/titlebar.ts)
            "account:changed" => {
                self.load_settings(cx);
                self.profile_visit(cx);
                self.event_ask(cx);
                self.refresh_community_account(cx);
            }
            other => log::debug!("event {other}: {first}"),
        }
        cx.notify();
    }

    pub fn load_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        self.status = Status::Loading;
        self.fetch_catalog(force, How::Shown, cx);
    }

    pub fn fetch_catalog(&mut self, force: bool, how: How, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let (r, packs) = cx
                .background_executor()
                .spawn(async move { 
                    // whole: a failure says beside its words whether the computer is offline
                    (backend.call_raw("catalog:load", vec![json!(force)]), pages::custom_packs::load())
                 })
                .await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(v) if how != How::Shown && !catalog_watch::came(&v) => log::info!("catalog:load: kept the old one, {}", v["stale"]),
                    Ok(v) if v["error"].is_string() => {
                        let error = v["error"].as_str().unwrap_or("").to_string();
                        log::warn!("catalog:load: {error}");
                        if how != How::Shown {
                            return;
                        }
                        this.catalog_failed(error, v["offline"] == true, cx);
                    }
                    Ok(v) => {
                        if force && how == How::Shown && v["stale"].is_string() {
                            this.toast(L!("Каталог не обновился, показан последний загруженный"), chrome::ToastKind::Info, cx);
                        }
                        if how == How::Told {
                            this.toast(L!("Каталог обновлён"), chrome::ToastKind::Info, cx);
                        }
                        let old = !force && catalog_watch::is_old(&v, catalog_watch::now_ms());
                        this.catalog = data::parse_catalog(&v);
                        this.custom_packs = packs;
                        pages::custom_packs::apply(&mut this.catalog, &this.custom_packs);
                        this.search_results = data::search(&this.catalog, &this.query);
                        this.status = Status::Ready { stale: v["stale"].as_str().map(str::to_string) };
                        this.load_library(cx);
                        this.start_offers(cx);
                        // a refresh by hand is for the likes as well
                        if this.off("likes").is_none() {
                            this.call("social:state", vec![json!(force)], cx, |this, r, cx| {
                                if let Ok(v) = r {
                                    this.likes = data::Likes::from(&v);
                                    this.profile.social = v;
                                    this.tell_follow_news(cx);
                                }
                            });
                        }
                        this.call("catalog:downloadCounts", vec![], cx, |this, r, _| {
                            if let Ok(v) = r {
                                this.downloads = data::Downloads::from(&v);
                            }
                        });
                        if let Some((cat, name)) = this.open_on_load.take() {
                            let card = this.catalog.category(&cat).and_then(|c| c.mods.iter().find(|m| m.name.as_ref() == name)).cloned();
                            if let Some(card) = card {
                                this.open_mod(card, cx);
                            }
                        }
                        if let Some(link) = this.link_waiting.take() {
                            this.open_mod_link(link, cx);
                        }
                        if old {
                            this.fetch_catalog(true, How::Behind, cx);
                        }
                    }
                    Err(e) => {
                        log::warn!("catalog:load: {e}");
                        if how != How::Shown {
                            return;
                        }
                        this.catalog_failed(e, false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// No catalog came and none is kept: the page says so, what is installed still loads, and the
    /// catalog is asked for again until it comes.
    fn catalog_failed(&mut self, error: String, offline: bool, cx: &mut Context<Self>) {
        let failed = std::time::Instant::now();
        self.status = Status::Failed { error, offline, at: failed };
        self.load_library(cx);
        self.start_offers(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(30)).await;
            let _ = this.update(cx, |this, cx| {
                if matches!(this.status, Status::Failed { at, .. } if at == failed) {
                    this.fetch_catalog(true, How::Shown, cx);
                }
            });
        })
        .detach();
    }

    pub fn load_library(&mut self, cx: &mut Context<Self>) {
        self.lib_gen = self.lib_gen.wrapping_add(1);
        let seq = self.lib_gen;
        self.call("mods:list", vec![], cx, move |this, r, cx| {
            if this.lib_gen != seq {
                return;
            }
            if let Ok(v) = r {
                let (mods, external, slots) = data::installed_from(&v, &this.catalog);
                this.lib.note_list(&v);
                // selection.ts pruneSelection: a member key is "pack/member", pruned by its pack
                this.lib.sel.retain(|id| match id.split_once('/') {
                    Some((p, x)) => mods.iter().any(|m| m.id == p && m.members.iter().any(|mm| mm.id == x)),
                    None => mods.iter().any(|m| &m.id == id),
                });
                this.external = external;
                this.installed = mods;
                this.note_picks(&v, cx);
                this.load_hero_faces(cx);
                if this.shuffle.looks_moved(&v) {
                    this.refresh_shuffle(cx);
                }
                this.slots = slots;
                // a preset is told apart by what is on, so it is read again with the library
                this.load_presets(cx);
            }
        });
    }

    pub fn load_settings(&mut self, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.settings = data::settings_from(&v);
                this.event_read_winter(&v["winter"]);
                this.lib.labels = pages::labels_from(&v["modLabels"]);
                this.set_looks(v["itemLooks"].as_array().cloned().unwrap_or_default());
                this.dota_path = this.settings.game_path.clone();
                tray::settings_read(&v);
                theme::set_theme(&this.settings.theme);
                panels::read(&v["panels"]);
                i18n::set_lang(&this.settings.ui_lang);
                // titlebar.ts: no chip at all in a build without a Discord app, "Войти" signed out
                let acc = v["account"].as_object();
                this.account = v["discordConfigured"].as_bool().unwrap_or(false).then(|| Account {
                    name: acc.and_then(|a| a.get("username")).and_then(Value::as_str).map(str::to_string),
                    avatar: acc.and_then(|a| a.get("avatar")).and_then(Value::as_str).and_then(previews::from_data_uri),
                });
                this.profile.settings_raw = v.clone();
                this.lib.banners.settings = v;
                this.lib.banners.rev = this.lib.banners.rev.wrapping_add(1);
            }
            this.settings_loaded = true;
            this.drain_posters(cx);
        });
    }

    /// The catalog's rail stands left of the page: the progress card starts after it.
    pub fn page_has_rail(&self) -> bool {
        matches!(self.page, Page::Catalog | Page::Items)
    }

    /// The picture for a catalog path at card size: there now, or asked for and drawn when it comes.
    pub fn picture(&mut self, rel: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if let Some(url) = data::clip_poster_url(rel) {
            return self.picture_poster(rel, url, cx);
        }
        self.picture_as(rel, rel.to_string(), previews::fetch, cx)
    }

    /// The same picture whole, for the mod window.
    pub fn picture_full(&mut self, rel: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if let Some(url) = data::clip_poster_url(rel) {
            return self.picture_poster(rel, url, cx);
        }
        self.picture_as(rel, format!("full:{rel}"), previews::fetch_full, cx)
    }

    /// A still frame extracted once from a clip preview, cached in `PreviewStore`.
    fn picture_poster(&mut self, key: &str, url: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        match previews::want(&mut self.previews.slots, key, std::time::Instant::now()) {
            previews::Want::Draw(i) => return Some(i),
            previews::Want::Wait => return None,
            previews::Want::Fetch => {}
        }
        let store = self.previews.store.clone();
        let key_owned = key.to_string();
        let url_owned = url.to_string();
        cx.spawn(async move |this, cx| {
            let cached_key = key_owned.clone();
            let cached = cx.background_executor().spawn(async move { previews::read_poster(&store, &cached_key) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(img) = cached {
                    this.previews.slots.insert(key_owned, Slot::arrived(Some(img)));
                    cx.notify();
                } else {
                    this.previews.posters.push(key_owned, url_owned);
                    this.drain_posters(cx);
                }
            });
        })
        .detach();
        None
    }

    fn drain_posters(&mut self, cx: &mut Context<Self>) {
        if !self.settings_loaded {
            return;
        }
        while let Some((key, url)) = self.previews.posters.take() {
            let store = self.previews.store.clone();
            let net = self.previews.net.clone();
            let dota = self.dota_path.clone();
            cx.spawn(async move |this, cx| {
                let (tx, rx) = futures::channel::oneshot::channel();
                let job_key = key.clone();
                let spawn = std::thread::Builder::new().name("poster".into()).spawn(move || {
                    let got = previews::make_poster(&store, &net, dota.as_deref(), &job_key, &url);
                    let _ = tx.send(got);
                });
                let got = match spawn {
                    Ok(_) => rx.await.ok().flatten(),
                    Err(_) => None,
                };
                let _ = this.update(cx, |this, cx| {
                    this.previews.posters.finish();
                    this.previews.slots.insert(key, Slot::arrived_once(got));
                    this.drain_posters(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// A picture by full HTTPS URL (event reward previews), cached in `previews.slots`.
    pub fn picture_url(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let key = format!("url:{url}");
        match previews::want(&mut self.previews.slots, &key, std::time::Instant::now()) {
            previews::Want::Draw(i) => return Some(i),
            previews::Want::Wait => return None,
            previews::Want::Fetch => {}
        }
        let store = self.previews.store.clone();
        let net = self.previews.net.clone();
        let url = url.to_string();
        cx.spawn(async move |this, cx| {
            let got = cx.background_executor().spawn(async move { previews::fetch_url(&store, &net, &url) }).await;
            let _ = this.update(cx, |this, cx| {
                this.previews.slots.insert(key, Slot::arrived(got));
                cx.notify();
            });
        })
        .detach();
        None
    }

    fn picture_as(
        &mut self,
        rel: &str,
        key: String,
        fetch: fn(&Arc<mm_core::preview_cache::PreviewStore>, &str) -> Option<Arc<Image>>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        match previews::want(&mut self.previews.slots, &key, std::time::Instant::now()) {
            previews::Want::Draw(i) => return Some(i),
            previews::Want::Wait => return None,
            previews::Want::Fetch => {}
        }
        let store = self.previews.store.clone();
        let rel = rel.to_string();
        cx.spawn(async move |this, cx| {
            let got = cx.background_executor().spawn(async move { fetch(&store, &rel) }).await;
            let _ = this.update(cx, |this, cx| {
                this.previews.slots.insert(key, Slot::arrived(got));
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// A picture filling its box, or the box's own colour until it arrives.
    pub fn cover(&mut self, rel: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        self.cover_in(rel, 0., cx)
    }

    /// A picture across the top of a rounded card: its top corners rounded, less the border.
    pub fn cover_top(&mut self, rel: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let r = px(RADIUS_LG - 1.);
        let image = rel.and_then(|rel| self.picture(rel, cx));
        if image.is_none() && let Some(none) = self.no_picture(rel) {
            return none;
        }
        cover_of(image, gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) })
    }

    /// The same inside a rounded box. GPUI clips a box's children to its rectangle, not to its
    /// rounded corners, so the picture is rounded itself: `radius` is the box's, less its border.
    pub fn cover_in(&mut self, rel: Option<&str>, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        let image = rel.and_then(|r| self.picture(r, cx));
        if image.is_none() && let Some(none) = self.no_picture(rel) {
            return none;
        }
        cover_of(image, gpui::Corners::all(px(radius)))
    }

    /// Media.tsx `.noimg`: the glyph of a picture that could not be had, or that there never was.
    fn no_picture(&self, rel: Option<&str>) -> Option<AnyElement> {
        match rel {
            None => Some(pages::noimg("image")),
            Some(rel) => match self.previews.slots.get(rel) {
                Some(Slot::Missing(_)) => Some(pages::noimg("image_not_supported")),
                Some(Slot::Failed) => Some(pages::noimg("image")),
                _ => None,
            },
        }
    }

    /// What is on show, for its cards to come in when it changes (motion.rs).
    fn motion_for_frame(&mut self, window: &mut Window) {
        let (page, hero_window) = (self.page, self.items_hero.is_some());
        let what = match page {
            Page::Catalog => format!(
                "{:?} {:?} {} {} {}",
                self.category,
                self.cat.hero,
                self.cat.all_recent,
                self.cat.hero_list,
                self.catalog.categories.is_empty()
            ),
            Page::Items => format!("{:?} {}", self.items_ui.world, self.items.is_none()),
            Page::MyMods => self.installed.is_empty().to_string(),
            Page::Presets => self.presets.is_empty().to_string(),
            _ => self.catalog.recent.is_empty().to_string(),
        };
        self.motion.page.show(format!("{page:?} {what}"));
        if hero_window {
            let key = format!("{:?} {:?} {:?}", self.items_hero, self.items_view, self.items_ui.slot_tab);
            self.motion.ward.show(key);
        } else {
            self.motion.ward.close();
        }
        self.motion.progress = self.progress.as_ref().map(|_| self.motion.progress.unwrap_or_else(std::time::Instant::now));
        if self.motion.under_way() || feel::coming() || theme::turning() {
            window.request_animation_frame();
        }
    }

    /// The entrance of the cards in front: the hero's window's, or the page's.
    fn cards_in(&self) -> motion::CardIn {
        if self.items_hero.is_some() { self.motion.ward.cards() } else { self.motion.page.cards() }
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.items_ui.typing.clear();
        self.help_open = false;
        self.profile.menu_open = false;
        if page != Page::Items {
            self.set_choosing(false, cx);
        }
        if page == Page::Home {
            self.load_home(cx);
        }
        if page == Page::Catalog {
            self.ask_news(cx);
        }
        if page == Page::Settings {
            self.load_settings_screen(cx);
        }
        if page == Page::Profile {
            self.profile.person = None;
            self.profile.tab_asked = None;
            self.profile_visit(cx);
        }
        if page == Page::Event {
            self.event_visit(cx);
        }
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "ui-live")]
        let began = std::time::Instant::now();
        previews::let_go_unseen(window, cx);
        hands::frame();
        feel::frame();
        theme::frame();
        self.section_shown(cx);
        pages::drop_let_go(window);
        self.motion_for_frame(window);
        self.sky_frame(window, cx);
        let body = match self.page {
            Page::Home => self.home_page(window, cx).into_any_element(),
            Page::Catalog => match self.off("catalog") {
                Some(note) => switches::off_page(L!("Каталог"), note),
                None => self.catalog_page(window, cx).into_any_element(),
            },
            Page::MyMods => self.my_mods_page(cx).into_any_element(),
            Page::Settings => self.settings_page(window, cx).into_any_element(),
            Page::Items => match self.off("cosmetics") {
                Some(note) => switches::off_page(L!("Предметы"), note),
                None => self.items_page(window, cx),
            },
            Page::Workshop => match self.off("workshop") {
                Some(note) => switches::off_page(L!("Мастерская"), note),
                None => self.studio_page(window, cx).into_any_element(),
            },
            Page::Presets => match self.off("presets") {
                Some(note) => switches::off_page(L!("Пресеты"), note),
                None => self.presets_page(window, cx).into_any_element(),
            },
            Page::Profile => match self.off("profiles") {
                Some(note) => switches::off_page(L!("Профиль"), note),
                None => self.profile_page(window, cx),
            },
            Page::Event => match self.off("events") {
                Some(note) => switches::off_page(L!("Ивент"), note),
                None => {
                    // what the bars, the page's padding and a game's own line of buttons leave of the window
                    let room = f32::from(window.viewport_size().height) - panels::top_h() - panels::bottom_h() - 146.;
                    self.event.field_k = (room / pages::GAME_H as f32).clamp(1., 2.);
                    self.event_page(cx)
                }
            },
        };
        let p = theme::palette();
        let client = !cfg!(target_os = "macos") && matches!(window.window_decorations(), Decorations::Client { .. });
        let titlebar = self.titlebar(window, cx).into_any_element();
        let root = div()
            .id("app")
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(linear_gradient(155., linear_color_stop(bg_base(), 0.), linear_color_stop(bg_deep(), 1.)))
            .font_family(FONT)
            .line_height(gpui::relative(1.5))
            .text_size(px(TEXT_BASE))
            .text_color(text())
            // shell/drop.ts: files dropped anywhere on the window, routed by what they are
            .on_drag_move(cx.listener(|this, _: &gpui::DragMoveEvent<gpui::ExternalPaths>, _, cx| {
                if !this.file_drag {
                    this.file_drag = true;
                    cx.notify();
                }
            }))
            .on_file_drop_exit(cx.listener(|this, _, _, cx| {
                this.file_drag = false;
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                this.file_drag = false;
                if this.studio.tool == Some(pages::studio::StudioTool::Cursor) {
                    this.cursor_drop_selected(paths.paths(), cx);
                } else {
                    this.files_dropped(paths.paths(), cx);
                }
            }))
            // base.css .ambient: two soft blobs of the theme's colours in the corners, still
            // the wheel's glide listens first, before any pane takes the notch
            .child(canvas(|_, _, _| {}, |_, _, window, _| smooth_scroll::listen(window)).absolute().size_0())
            .child({
                let shell = cx.entity();
                canvas(|_, _, _| {}, move |_, _, window, _| section_keys::listen(shell, window)).absolute().size_0()
            })
            .children(self.grip.is_some().then(|| {
                let shell = cx.entity();
                canvas(|_, _, _| {}, move |_, _, window, _| panels::listen(shell, window)).absolute().size_0()
            }))
            .children(self.theme_backdrop())
            .children(theme_fx::backlight_patches(p))
            .child(blob(p.accent).top(px(140. - BLOB / 2.)).right(px(200. - BLOB / 2.)))
            .child(blob(p.primary_container).bottom(px(100. - BLOB / 2.)).left(px(160. - BLOB / 2.)))
            .children(self.winter_snow(false, cx))
            .child(titlebar)
            // index.html #gripTop and #gripBottom: the bars' resize strips, 6 px each
            .child(self.panel_grip(panels::Bar::Top, cx))
            .child(div().relative().flex_1().min_h_0().flex().opacity(self.motion.page.shown()).child(body))
            .child(self.panel_grip(panels::Bar::Bottom, cx))
            .child(self.statusbar(window, cx))
            // styles/winter.css .wsn: over the bars' edge (z-bar + 5) and under modals and dialogs
            .children(self.winter_snow(true, cx))
            .children(self.winter_layer(window, cx))
            .children(self.progress_bar(cx))
            // over the page and the bars, under every window with its shade
            .children(self.help_menu(window, cx))
            .children(self.mod_window(window, cx))
            .children(self.queue_layer(window, cx))
            .children(self.hero_window_layer(window, cx))
            .children(self.paint_window_layer(window, cx))
            .children(self.preset_menu_layer(cx))
            .children(self.mascot_menu_layer(cx))
            .children(self.preset_share_layer(cx))
            // over the windows: a look is named in a prompt over the hero's
            .children(self.lib_overlay_layer(cx))
            .children(self.studio_layer(window, cx))
            .children(self.creator_layer(cx))
            .children(self.clip_layer(window, cx))
            .children(self.preset_table_layer(cx))
            .children(self.weather_ask_layer(cx))
            // feedback.css z-index 250: over the windows, under the questions
            .children(self.update_layer(cx))
            .children(self.hunt_layer(window, cx))
            .children(self.report_layer(cx))
            .children(self.toast_log_layer(cx))
            .children(self.offer_layer(cx))
            .children(self.dialog_layer(cx))
            .children(self.required_layer(cx))
            .children(self.toasts(window, cx))
            // feedback.css body.dropping: the hint over everything while files hang over the window
            .children(self.drop_hint(cx))
            .children(smooth_scroll::mark())
            // a frameless window resizes from its edges
            .when(client, |d| {
                d.child(
                    canvas(
                        |_, window, _| {
                            window.insert_hitbox(
                                Bounds::new(gpui::point(px(0.), px(0.)), window.window_bounds().get_bounds().size),
                                HitboxBehavior::Normal,
                            )
                        },
                        |_, hitbox, window, _| {
                            let size = window.window_bounds().get_bounds().size;
                            if let Some(edge) = chrome::resize_edge(window.mouse_position(), size) {
                                window.set_cursor_style(chrome::edge_cursor(edge), &hitbox);
                            }
                        },
                    )
                    .size_full()
                    .absolute(),
                )
                .on_mouse_move(|_, window, _| window.refresh())
                .on_mouse_down(MouseButton::Left, |e, window, cx| {
                    let size = window.window_bounds().get_bounds().size;
                    if !window.is_maximized()
                        && let Some(edge) = chrome::resize_edge(e.position, size)
                    {
                        cx.stop_propagation();
                        window.start_window_resize(edge);
                    }
                })
            });
        theme_fx::beat(window, cx);
        #[cfg(feature = "ui-live")]
        let root = ui_live::root(root);
        #[cfg(feature = "ui-live")]
        ui_live::built(began);
        root
    }
}

/// A picture filling its box with the corners given, or the box's colour without one.
pub fn cover_of(image: Option<Arc<Image>>, corners: gpui::Corners<gpui::Pixels>) -> AnyElement {
    drawn_in(image, corners, false, None)
}

/// The shape of the catalog's pictures, and of the place a mod's window has for one.
pub const PICTURE: f32 = 16. / 9.;

/// A picture whole, in the middle of a box of the shape `PICTURE`.
pub fn whole_in(image: Option<Arc<Image>>, corners: gpui::Corners<gpui::Pixels>) -> AnyElement {
    drawn_in(image, corners, true, Some(PICTURE))
}

/// The same as `cover_of` for a box of another shape than its picture's, `shape` its width over its
/// height: without it the picture hangs out of the box at the foot and loses its round corners.
pub fn cover_shaped(image: Arc<Image>, corners: gpui::Corners<gpui::Pixels>, shape: f32) -> AnyElement {
    drawn_in(Some(image), corners, false, Some(shape))
}

/// The same as `cover_of` with the colours gone.
pub fn grey_cover_of(image: Option<Arc<Image>>, corners: gpui::Corners<gpui::Pixels>) -> AnyElement {
    match image {
        Some(image) => img(image).size_full().grayscale(true).object_fit(ObjectFit::Cover).corners(corners).into_any_element(),
        None => cover_of(None, corners),
    }
}

fn drawn_in(image: Option<Arc<Image>>, corners: gpui::Corners<gpui::Pixels>, whole: bool, shape: Option<f32>) -> AnyElement {
    match image {
        Some(image) => {
            let shown = motion::picture_shown(image.id());
            previews::drawn(&image);
            img(image)
                .size_full()
                // GPUI lays a picture out by its own shape unless told another, and then the box cuts it
                .when_some(shape, |i, s| i.aspect_ratio(s))
                .object_fit(if whole { ObjectFit::Contain } else { ObjectFit::Cover })
                .corners(corners)
                .opacity(shown).into_any_element()
        }
        None => {
            div().size_full().bg(bg_deep()).corners(corners).into_any_element()
        }
    }
}

/// Each corner of a box rounded as given.
pub trait CornersExt: gpui::Styled + Sized {
    fn corners(self, c: gpui::Corners<gpui::Pixels>) -> Self {
        self.rounded_tl(c.top_left).rounded_tr(c.top_right).rounded_bl(c.bottom_left).rounded_br(c.bottom_right)
    }
}
impl<T: gpui::Styled> CornersExt for T {}

/// base.css `.blob`: a soft patch of a colour, at its fullest in the middle and gone 540 px out.
/// GPUI has no round gradient, so it is the blur of a smaller circle.
const BLOB: f32 = 400.;
fn blob(colour: gpui::Rgba) -> gpui::Div {
    div().absolute().size(px(BLOB)).rounded_full().shadow(vec![theme::light_of(theme::alpha(colour, 0.17), 0., 0., 230.)])
}

/// glibc keeps what a thread freed in that thread's arena: the core's start parses the game's
/// tables on many threads, about 2 GB allocated for 330 MB kept, and the freed rest stayed
/// resident (950 MB). Two arenas, and the free memory handed back once the start is over.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn limit_malloc_arenas() {
    // M_ARENA_MAX
    unsafe { libc::mallopt(-8, 2) };
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn give_back_freed_memory() {
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn give_back_freed_memory() {
    mm_core::owner_rest::give_back();
}

/// The app's own fonts (theme.rs FONT, HEAD and the icons), cut by gpui/tools/fonts.py.
fn load_fonts(cx: &mut App) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-Medium.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Exo2-SemiBold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Exo2-Bold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Exo2-ExtraBold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/MaterialSymbolsRounded-Outlined.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/MaterialSymbolsRounded-Filled.ttf").as_slice().into(),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        log::warn!("fonts: {e}");
    }
    theme::find_mono(&cx.text_system().all_font_names());
}

/// The theme and the language before the first frame, straight from settings.json, so the window
/// does not open in the default and change a moment later.
fn wear_settings() -> Value {
    let file = data::real_user_data().join("settings.json");
    let v: Value = std::fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    if v["theme"].as_str() == Some("custom")
        && let Some(t) = pages::load_stored_theme()
    {
        theme::set_custom_palette(Some(t.palette));
    }
    theme::set_theme(v["theme"].as_str().unwrap_or("ursa"));
    panels::read(&v["panels"]);
    i18n::set_lang(v["uiLang"].as_str().unwrap_or("en"));
    v
}

/// This copy as the only one on its data folder, or the end of it: a second copy's command line
/// goes to the first, and nobody opens the library the Electron app has open.
fn one_copy(user_data: &std::path::Path, argv: &[String], removal: bool) -> single::Held {
    // the uninstaller's run has the other copy quit, which may be in the middle of something
    let patience = std::time::Duration::from_secs(if removal { 15 } else { 5 });
    let holder = match single::start(user_data, argv, removal, patience) {
        single::Start::First(held) => return held,
        single::Start::HandedOver => std::process::exit(0),
        single::Start::Open(holder) => holder,
    };
    let words = match holder {
        _ if removal => CLOSE_FIRST,
        single::Holder::Electron => ELECTRON_OPEN,
        single::Holder::Copy => NO_ANSWER,
    };
    // Windows starting it at sign-in has nobody to tell
    if !tray::started_hidden() {
        system::message_box(&L!(words), false);
    }
    std::process::exit(if removal { mm_core::uninstall::UNINSTALL_CANCELLED } else { 1 });
}

/// The AppImage's place in the menu and as what opens d2mm:// links: it is one file somebody put in
/// a folder, so nothing else tells the desktop. A package brings its own entry, and a checkout's
/// build or a jailed run writes none.
#[cfg(target_os = "linux")]
fn tell_desktop() {
    let (Some(image), Some(home)) = (std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()), std::env::var_os("HOME")) else { return };
    if place::dev() || !mm_core::write_jail::roots().is_empty() {
        return;
    }
    let icon = data::cache_dir().join("icon.png");
    let written = std::fs::create_dir_all(data::cache_dir()).and_then(|()| std::fs::write(&icon, include_bytes!("../../../build/icon.png")));
    mm_core::deep_links::install_desktop_entry(
        "linux",
        &image.to_string_lossy(),
        std::path::Path::new(&home),
        written.is_ok().then_some(icon.as_path()),
        &|line| log::info!("{line}"),
        &mm_core::deep_links::refresh_desktop_database,
    );
}

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    limit_malloc_arenas();
    if std::env::args().any(|a| a == pages::PROBE) {
        std::process::exit(i32::from(mm_render::Gpu::open().is_err()));
    }
    // --write-jail=<folders>, as the Tauri shell had it: a test run writes nowhere else, and its
    // settings and library have to be inside too (MM_GPUI_USER_DATA), or they are the real app's
    let argv: Vec<String> = std::env::args().collect();
    // an installer replacing a version runs the old copy with the uninstaller's flag too: nothing is
    // being removed then and nothing is asked (mm-core's uninstall.rs)
    if argv.iter().any(|a| a == "--uninstall") && !mm_core::uninstall::is_uninstall_run(&argv) {
        return;
    }
    mm_core::write_jail::install(&mm_core::write_jail::from_argv(&argv));
    hands::take_up();
    place::settle();
    let user_data = data::real_user_data();
    if let Err(e) = mm_core::write_jail::refuse_outside("user data", &user_data) {
        system::attach_console();
        eprintln!("{e}");
        std::process::exit(2);
    }
    // kept for the next start, which reports it (crash.rs); a checkout's own panics are for its terminal
    if !place::dev() {
        mm_core::crash_log::install(user_data.clone(), place::version());
        crash_context::install();
    }
    startup_failure::install(tray::started_hidden() || command_line::asked(&argv).is_some() || hands::on());
    if let Some(code) = command_line::run(&argv) {
        std::process::exit(code);
    }
    let saved = wear_settings();
    let removal = mm_core::uninstall::is_uninstall_run(&argv);
    let held = one_copy(&user_data, &argv, removal);
    // somebody at a terminal who asked for the log reads it there
    if std::env::var_os("RUST_LOG").is_some() {
        system::attach_console();
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,mm_gpui=info")).init();
    single::listen(&user_data, links::arrived);
    #[cfg(target_os = "linux")]
    if !removal {
        std::thread::spawn(tell_desktop);
    }
    // Windows started it at sign-in: only the tray, the window comes on its click
    let hidden = tray::started_hidden() && tray::wanted_in(&saved);
    let app = zoom::application().with_assets(assets::Assets);
    // macOS hands over links and opened files as events, the one that starts the app too
    app.on_open_urls(links::opened);
    app.run(move |cx: &mut App| {
        load_fonts(cx);
        cx.set_app_identity(APP_ID, NAME);
        if removal {
            uninstall_window::open(cx);
            return;
        }
        text_input::bind_keys(cx);
        cx.on_action(|_: &Quit, cx| tray::quit(cx));
        // on macOS the program ends inside `run`, so what is after it never comes there
        cx.on_app_quit(|_| {
            update::close();
            async {}
        })
        .detach();
        // macOS: Cmd+Q and the app menu must always quit completely, even with runInBackground on
        // (matching Electron's before-quit -> app.quit() in src/main.ts and src/tray.ts).
        if cfg!(target_os = "macos") {
            cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
            cx.set_menus(vec![gpui::Menu {
                name: NAME.into(),
                items: vec![gpui::MenuItem::action(L!("Выйти"), Quit)],
                disabled: false,
            }]);
        }
        // Closing the only window quits cleanly; on macOS GPUI otherwise keeps a windowless app
        // alive in the Dock with no tray or reopen handler.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let (size, smallest, chosen) = zoom::at_start(&saved, cx);
        let bounds = Bounds::centered(None, size, cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(NAME.into()),
                    appears_transparent: true,
                    traffic_light_position: cfg!(target_os = "macos").then(zoom::mac_lights),
                }),
                // the window draws its own bar and buttons, as the Electron one does
                window_decorations: Some(WindowDecorations::Client),
                app_owns_titlebar_drag: true,
                window_min_size: Some(smallest),
                app_id: Some(LINUX_APP_ID.into()),
                show: !hidden,
                // the end-to-end run needs no keyboard, and somebody may be typing
                focus: !hands::on(),
                ..Default::default()
            },
            move |window, cx| {
                crash_context::graphics(window);
                let shell = cx.new(Shell::new);
                if let Some(zoom) = chosen {
                    shell.update(cx, |shell, cx| shell.save_zoom(zoom, cx));
                }
                shell.update(cx, |shell, cx| shell.follow_window(window, cx));
                shell.update(cx, |shell, cx| shell.lib_follow_window(window, cx));
                shell.update(cx, |shell, cx| shell.keys_follow_window(cx));
                shell.update(cx, |shell, cx| shell.typing_follow_window(cx));
                shell.update(cx, |shell, cx| shell.paint_follow_window(window, cx));
                shell.update(cx, |shell, cx| shell.preset_ui.init(cx));
                shell.update(cx, |shell, cx| shell.creator.init(cx));
                shell.update(cx, |shell, cx| shell.creator_follow_blur(window, cx));
                tray::attach(&shell, window, cx);
                #[cfg(feature = "ui-live")]
                ui_live::start(&shell, window, cx);
                hands::start(shell.read(cx).backend.clone(), window, cx);
                shell
            },
        );
        cx.spawn(async move |_| match opened.await {
            Ok(_) => startup_failure::started(),
            Err(e) => startup_failure::fail(&format!("{e:#}")),
        })
        .detach();
        if !hidden && !hands::on() {
            cx.activate(true);
        }
    });
    // the window is gone; the data folder is still held, so no copy starts while a file is replaced
    update::at_quit();
    drop(held);
    // now nothing here stops it: with the lock still held it would hand over to this copy and go
    update::start_again();
}
