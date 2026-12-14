//! A GPUI port of a few pages of the 4.x window (renderer/index.html and its views), over mm-core
//! as tag v4.15.2 left it. Catalog data comes from the signed catalog; My mods and Settings are
//! read from the real app's files and never written: every switch here is local to the window.

mod data;
mod pages;
mod previews;
mod theme;

use std::sync::Arc;

use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, size, AnyElement, App, Bounds, Context, FontWeight,
    Image, ObjectFit, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;

use data::{CatalogData, Installed, SettingsView};
use previews::{Previews, Slot};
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

pub struct Shell {
    page: Page,
    /// the catalog's category open, or None for the "All categories" front page
    category: Option<String>,
    status: Status,
    catalog: CatalogData,
    installed: Vec<Installed>,
    settings: SettingsView,
    dota_path: Option<String>,
    mods_on: bool,
    previews: Previews,
}

impl Shell {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            let path = cx.background_executor().spawn(async { mm_core::steam::find_dota_game_path() }).await;
            let _ = this.update(cx, |this, cx| {
                this.dota_path = path;
                cx.notify();
            });
        })
        .detach();

        let mut me = Shell {
            page: Page::Catalog,
            category: None,
            status: Status::Loading,
            catalog: CatalogData::default(),
            installed: vec![],
            settings: data::read_settings(),
            dota_path: None,
            mods_on: true,
            previews: Previews::new(),
        };
        // MM_GPUI_PAGE=mymods | settings | cat:<category id>: where the window opens
        match std::env::var("MM_GPUI_PAGE").as_deref() {
            Ok("mymods") => me.page = Page::MyMods,
            Ok("settings") => me.page = Page::Settings,
            Ok(p) if p.starts_with("cat:") => me.category = Some(p[4..].to_string()),
            _ => {}
        }
        me.load_catalog(false, cx);
        me
    }

    pub fn load_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        self.status = Status::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let c = mm_core::Catalog::new(
                        &data::cache_dir(),
                        None,
                        None,
                        Box::new(mm_core::net_fetch::now_ms),
                    );
                    c.load(&mm_core::net_fetch::Net::default(), force).map(|v| {
                        let catalog = data::parse_catalog(&v);
                        let installed = data::read_installed(&catalog);
                        (catalog, installed, v["stale"].as_str().map(str::to_string))
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((catalog, installed, stale)) => {
                        this.catalog = catalog;
                        this.installed = installed;
                        this.status = Status::Ready { stale };
                    }
                    Err(e) => this.status = Status::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The picture for a catalog path: there now, or asked for and drawn when it comes.
    pub fn picture(&mut self, rel: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        match self.previews.slots.get(rel) {
            Some(Slot::Ready(i)) => return Some(i.clone()),
            Some(_) => return None,
            None => {}
        }
        self.previews.slots.insert(rel.to_string(), Slot::Loading);
        let store = self.previews.store.clone();
        let rel = rel.to_string();
        cx.spawn(async move |this, cx| {
            let key = rel.clone();
            let got = cx.background_executor().spawn(async move { previews::fetch(&store, &rel) }).await;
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
        cx.notify();
    }

    fn titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |id: &'static str, label: SharedString, page: Page, badge: Option<usize>, cx: &mut Context<Self>| {
            let active = self.page == page;
            div()
                .id(id)
                .h_full()
                .px_3()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { text() } else { muted() })
                .border_b_2()
                .border_color(if active { primary() } else { gpui::transparent_black().into() })
                .hover(|s| s.text_color(text()))
                .child(label)
                .when_some(badge.filter(|n| *n > 0), |d, n| {
                    d.child(
                        div()
                            .px(px(6.))
                            .rounded_full()
                            .bg(surface_hover())
                            .text_size(px(11.))
                            .text_color(muted())
                            .child(n.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
        };
        let installed = self.installed.len();
        div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .border_b_1()
            .border_color(border())
            .child(
                div()
                    .id("home")
                    .flex()
                    .items_center()
                    .gap_2()
                    .mr_4()
                    .cursor_pointer()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child("Mod Manager"))
                    .child(
                        div()
                            .px_2()
                            .rounded_full()
                            .bg(primary_dim())
                            .border_1()
                            .border_color(border())
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(primary())
                            .child("DOTA 2"),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.category = None;
                        this.go(Page::Catalog, cx);
                    })),
            )
            .child(tab("t-catalog", "Catalog".into(), Page::Catalog, None, cx))
            .child(tab("t-items", "Items".into(), Page::Items, None, cx))
            .child(tab("t-workshop", "Workshop".into(), Page::Workshop, None, cx))
            .child(tab("t-mymods", "My mods".into(), Page::MyMods, Some(installed), cx))
            .child(tab("t-presets", "Presets".into(), Page::Presets, None, cx))
            .child(tab("t-settings", "Settings".into(), Page::Settings, None, cx))
            .child(div().flex_1())
            .child(
                div()
                    .w(px(210.))
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .text_size(px(14.))
                    .text_color(faint())
                    .child("Search mods…"),
            )
            .child(pill_button("Sign in").id("signin"))
    }

    fn statusbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (dot, label) = match &self.dota_path {
            Some(_) => (success(), "Dota 2 found".to_string()),
            None => (danger(), "Looking for Dota 2…".to_string()),
        };
        let note: SharedString = match &self.status {
            Status::Loading => "· loading the catalog…".into(),
            Status::Ready { stale: Some(e) } => format!("· catalog from cache ({e})").into(),
            Status::Failed(e) => format!("· catalog failed: {e}").into(),
            Status::Ready { stale: None } => "".into(),
        };
        let mods_on = self.mods_on;
        div()
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .border_t_1()
            .border_color(border())
            .text_size(px(13.))
            .child(div().size(px(8.)).rounded_full().bg(dot))
            .child(label)
            .child(div().text_color(faint()).child(note))
            .child(div().flex_1())
            .child(pill_button("Mods folder").id("modsfolder").on_click(cx.listener(|this, _, _, cx| {
                if let Some(p) = &this.dota_path {
                    cx.open_with_system(std::path::Path::new(p));
                }
            })))
            .child(
                div()
                    .id("modsmaster")
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .cursor_pointer()
                    .child("Mods:")
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(if mods_on { success() } else { danger() })
                            .child(if mods_on { "on" } else { "off" }),
                    )
                    .child(switch(mods_on))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mods_on = !this.mods_on;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("play")
                    .h(px(34.))
                    .px_5()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(primary())
                    .text_color(on_primary())
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child("▶  Play")
                    // what the real button does: Steam starts Dota with the user's launch options
                    .on_click(|_, _, cx| cx.open_url("steam://rungameid/570")),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.page {
            Page::Catalog => self.catalog_page(window, cx).into_any_element(),
            Page::MyMods => self.my_mods_page(cx).into_any_element(),
            Page::Settings => self.settings_page(cx).into_any_element(),
            Page::Items => pages::not_ported("Items").into_any_element(),
            Page::Workshop => pages::not_ported("Workshop").into_any_element(),
            Page::Presets => pages::not_ported("Presets").into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(linear_gradient(155., linear_color_stop(bg_base(), 0.), linear_color_stop(bg_deep(), 1.)))
            .font_family(FONT)
            .text_size(px(15.))
            .text_color(text())
            .child(self.titlebar(cx))
            .child(div().flex_1().min_h_0().flex().child(body))
            .child(self.statusbar(cx))
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    application().run(|cx: &mut App| {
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
