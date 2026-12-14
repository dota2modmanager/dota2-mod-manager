//! The Mod Manager's window in GPUI (gpui/README.md). The pages call mm-core's Owner by channel
//! name, as the web renderer called window.api, on the real app's user data.

mod backend;
mod chrome;
mod data;
mod game_pictures;
mod items_data;
mod pages;
mod previews;
mod text_input;
mod theme;

use std::sync::Arc;

use futures::StreamExt;
use gpui::{
    div, img, Entity, linear_color_stop, linear_gradient, prelude::*, px, size, AnyElement, App, Bounds, Context, Image,
    ObjectFit, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use serde_json::{json, Value};

use backend::{Backend, Event};
use data::{CatalogData, Installed, SettingsView};
use previews::{Previews, Slot};
use text_input::TextInput;
use theme::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Catalog,
    Items,
    Workshop,
    MyMods,
    Presets,
    Settings,
}

pub enum Status {
    Loading,
    Ready { stale: Option<String> },
    Failed(String),
}

/// The bar over the status bar while the core works (renderer/shell/progress.ts).
pub struct Progress {
    pub label: String,
    /// 0..1 when the core counts, None for a named step
    pub fraction: Option<f32>,
    pub stage: Option<String>,
}

pub struct Shell {
    backend: Backend,
    page: Page,
    /// the catalog's category open, or None for the "All categories" front page
    category: Option<String>,
    status: Status,
    catalog: CatalogData,
    installed: Vec<Installed>,
    slots: Option<(u64, u64)>,
    settings: SettingsView,
    dota_path: Option<String>,
    dota_running: bool,
    /// all mods switched off at once (mods:setMaster)
    master_off: bool,
    progress: Option<Progress>,
    /// the last thing that went wrong, until the next call succeeds
    notice: Option<String>,
    /// the library row whose Delete was pressed once and waits for the second press
    confirm_delete: Option<String>,
    /// the mod window, over the page
    modal: Option<pages::ModWindow>,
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
    /// MM_GPUI_PAGE=mod:<category>/<name>: the mod to open once the catalog is in
    open_on_load: Option<(String, String)>,
    previews: Previews,
    /// game pictures asked for this frame, sent together after it (game_pictures.rs)
    picture_queue: Vec<String>,
    /// Items: the builder's answer, the hero open and what its page shows, the page's search, and
    /// the item or set going on
    items: Option<items_data::ItemsData>,
    items_loading: bool,
    items_hero: Option<String>,
    items_view: pages::ItemView,
    items_input: Entity<TextInput>,
    items_query: String,
    busy_item: Option<String>,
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

        let search_input = cx.new(|cx| TextInput::new("Search mods…", cx));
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
        let library_input = cx.new(|cx| TextInput::new("Search your mods…", cx));
        cx.subscribe(&library_input, |this, input, _: &text_input::Changed, cx| {
            this.library_query = input.read(cx).text().trim().to_string();
            cx.notify();
        })
        .detach();

        let preset_input = cx.new(|cx| TextInput::new("Name of the new preset", cx));
        let items_input = cx.new(|cx| TextInput::new("Find a hero or an item…", cx));
        cx.subscribe(&items_input, |this, input, _: &text_input::Changed, cx| {
            this.items_query = input.read(cx).text().trim().to_string();
            cx.notify();
        })
        .detach();

        let mut me = Shell {
            backend,
            presets: vec![],
            preset_input,
            busy_preset: None,
            search_input,
            query: String::new(),
            search_results: vec![],
            library_input,
            library_query: String::new(),
            page: Page::Catalog,
            category: None,
            status: Status::Loading,
            catalog: CatalogData::default(),
            installed: vec![],
            slots: None,
            settings: SettingsView::default(),
            dota_path: None,
            dota_running: false,
            master_off: false,
            progress: None,
            notice: None,
            confirm_delete: None,
            modal: None,
            open_on_load: None,
            previews: Previews::new(),
            picture_queue: vec![],
            items: None,
            items_loading: false,
            items_hero: None,
            items_view: pages::ItemView::Sets,
            items_input,
            items_query: String::new(),
            busy_item: None,
        };
        // MM_GPUI_PAGE=mymods | settings | cat:<category id> | mod:<category id>/<name>: where the window opens
        match std::env::var("MM_GPUI_PAGE").as_deref() {
            Ok("mymods") => me.page = Page::MyMods,
            Ok("settings") => me.page = Page::Settings,
            Ok("presets") => me.page = Page::Presets,
            Ok("items") => me.page = Page::Items,
            Ok(p) if p.starts_with("hero:") => {
                me.page = Page::Items;
                me.items_hero = Some(p[5..].to_string());
            }
            Ok(p) if p.starts_with("cat:") => me.category = Some(p[4..].to_string()),
            Ok(p) if p.starts_with("mod:") => {
                if let Some((cat, name)) = p[4..].split_once('/') {
                    me.category = Some(cat.to_string());
                    me.open_on_load = Some((cat.to_string(), name.to_string()));
                }
            }
            _ => {}
        }
        // Chromium's mark of a running Electron app (a symlink, dangling when it died): both
        // writing the same library and game at once is the one way to break them
        if data::real_user_data().join("SingletonLock").symlink_metadata().is_ok() {
            me.notice = Some("The Electron app seems to be open: close it before changing mods here".into());
        }
        // MM_GPUI_SEARCH=<words>: the title bar's search filled in at start
        if let Ok(q) = std::env::var("MM_GPUI_SEARCH") {
            me.search_input.update(cx, |input, cx| input.set_text(&q, cx));
        }
        me.load_catalog(false, cx);
        me.load_settings(cx);
        me.call("mods:masterState", vec![], cx, |this, r, _| {
            this.master_off = r.ok().and_then(|v| v["off"].as_bool()).unwrap_or(false);
        });
        me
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
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { backend.call(channel, args) }).await;
            let _ = this.update(cx, |this, cx| {
                match &answer {
                    Err(e) => {
                        log::warn!("{channel}: {e}");
                        this.notice = Some(e.clone());
                    }
                    Ok(_) => this.notice = None,
                }
                then(this, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        let first = event.args.into_iter().next().unwrap_or(Value::Null);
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
                        self.notice = first["message"].as_str().map(str::to_string);
                        None
                    }
                    Some("download") => Some(Progress {
                        label,
                        fraction: first["total"].as_f64().filter(|t| *t > 0.).map(|t| {
                            (first["loaded"].as_f64().unwrap_or(0.) / t) as f32
                        }),
                        stage: None,
                    }),
                    Some("count") => Some(Progress {
                        label,
                        fraction: first["total"].as_f64().filter(|t| *t > 0.).map(|t| {
                            (first["done"].as_f64().unwrap_or(0.) / t) as f32
                        }),
                        stage: None,
                    }),
                    _ => Some(Progress { label, fraction: None, stage: first["stage"].as_str().map(str::to_string) }),
                };
            }
            "game:running" => self.dota_running = first.as_bool().unwrap_or(false),
            other => log::debug!("event {other}: {first}"),
        }
        cx.notify();
    }

    pub fn load_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        self.status = Status::Loading;
        self.call("catalog:load", vec![json!(force)], cx, |this, r, cx| match r {
            Ok(v) => {
                this.catalog = data::parse_catalog(&v);
                this.search_results = data::search(&this.catalog, &this.query);
                this.status = Status::Ready { stale: v["stale"].as_str().map(str::to_string) };
                this.load_library(cx);
                if let Some((cat, name)) = this.open_on_load.take() {
                    let card = this.catalog.category(&cat).and_then(|c| c.mods.iter().find(|m| m.name.as_ref() == name)).cloned();
                    if let Some(card) = card {
                        this.open_mod(card, cx);
                    }
                }
            }
            Err(e) => this.status = Status::Failed(e),
        });
    }

    pub fn load_library(&mut self, cx: &mut Context<Self>) {
        self.call("mods:list", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                let picked: Vec<String> = this.installed.iter().filter(|m| m.picked).map(|m| m.id.clone()).collect();
                let (mut mods, slots) = data::installed_from(&v, &this.catalog);
                mods.iter_mut().for_each(|m| m.picked = picked.contains(&m.id));
                this.installed = mods;
                this.slots = slots;
                // a preset is told apart by what is on, so it is read again with the library
                this.load_presets(cx);
            }
        });
    }

    pub fn load_settings(&mut self, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.settings = data::settings_from(&v);
                this.dota_path = this.settings.game_path.clone();
            }
        });
    }

    /// The picture for a catalog path at card size: there now, or asked for and drawn when it comes.
    pub fn picture(&mut self, rel: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.picture_as(rel, rel.to_string(), previews::fetch, cx)
    }

    /// The same picture whole, for the mod window.
    pub fn picture_full(&mut self, rel: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.picture_as(rel, format!("full:{rel}"), previews::fetch_full, cx)
    }

    fn picture_as(
        &mut self,
        rel: &str,
        key: String,
        fetch: fn(&Arc<mm_core::preview_cache::PreviewStore>, &str) -> Option<Arc<Image>>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        match self.previews.slots.get(&key) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        self.previews.slots.insert(key.clone(), Slot::Loading);
        let store = self.previews.store.clone();
        let rel = rel.to_string();
        cx.spawn(async move |this, cx| {
            let got = cx.background_executor().spawn(async move { fetch(&store, &rel) }).await;
            let _ = this.update(cx, |this, cx| {
                this.previews.slots.insert(key, got.map_or(Slot::Missing, Slot::Ready));
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// A picture filling its box, or the box's own colour until it arrives.
    pub fn cover(&mut self, rel: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        match rel.and_then(|r| self.picture(r, cx)) {
            Some(image) => img(image).size_full().object_fit(ObjectFit::Cover).into_any_element(),
            None => div().size_full().bg(bg_deep()).into_any_element(),
        }
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.confirm_delete = None;
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.page {
            Page::Catalog => self.catalog_page(window, cx).into_any_element(),
            Page::MyMods => self.my_mods_page(cx).into_any_element(),
            Page::Settings => self.settings_page(cx).into_any_element(),
            Page::Items => self.items_page(window, cx),
            Page::Workshop => pages::not_ported("Workshop").into_any_element(),
            Page::Presets => self.presets_page(cx).into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(linear_gradient(155., linear_color_stop(bg_base(), 0.), linear_color_stop(bg_deep(), 1.)))
            .font_family(FONT)
            .text_size(px(15.))
            .text_color(text())
            .child(self.titlebar(cx))
            .child(div().flex_1().min_h_0().flex().child(body))
            .children(self.progress_bar())
            .child(self.statusbar(cx))
            .children(self.mod_window(cx))
    }
}

/// glibc keeps what a thread freed in that thread's arena: the core's start parses the game's
/// tables on many threads, about 2 GB allocated for 330 MB kept, and the freed rest stayed
/// resident (950 MB). Two arenas, and the free memory handed back once the start is over.
#[cfg(target_os = "linux")]
fn limit_malloc_arenas() {
    // M_ARENA_MAX
    unsafe { libc::mallopt(-8, 2) };
}

#[cfg(target_os = "linux")]
pub fn give_back_freed_memory() {
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(target_os = "linux"))]
pub fn give_back_freed_memory() {}

fn main() {
    #[cfg(target_os = "linux")]
    limit_malloc_arenas();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,mm_gpui=info")).init();
    application().run(|cx: &mut App| {
        text_input::bind_keys(cx);
        let bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("Dota 2 Mod Manager (GPUI)".into()), ..Default::default() }),
                ..Default::default()
            },
            |_, cx| cx.new(Shell::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
