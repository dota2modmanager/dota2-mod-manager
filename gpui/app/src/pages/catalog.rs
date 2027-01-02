//! The catalog (renderer/views/catalog/, catalog/screen/, catalog/rail/, styles/catalog.css): the
//! rail of categories down the left; the front page of what arrived lately and every category as
//! a picture; a category's toolbar and grid of cards; Heroes as a grid of heroes first.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{AnimationExt as _, div, linear_color_stop, linear_gradient, point, relative, prelude::*, px, rgba, AnyElement, Context, FontWeight, Image, ScrollHandle, SharedString, Window};

use serde_json::{json, Value};

use super::card::{mtag_styled, tag_label_with, TagStyle};
use super::lib_data::BuiltBy;
use super::person::{is_my_author, lookup_key, same_name};
use super::studio::StudioTool;
use super::studio_arcana::set_static;
use super::widgets::{btn, fchip, nothing_found, seg_button, seg_group, sep, toolbar, view_title, Btn, Choice, Part, Size};
use crate::feel::Lit;
use crate::data::{format_count, CatalogData, ModCard};
use crate::hands::{Mark, Named};
use crate::i18n::plural;
use crate::icons::{icon, icon_filled};
use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::words::{cat_icon, RAIL_SECTIONS, SLOT_TAGS};
use crate::kept::{self, Kept};
use crate::{Shell, Status, L};

/// catalog/author-mods.ts AUTHOR_PREFIX: an active category the rail does not list.
pub const AUTHOR_PREFIX: &str = "author:";

/// tool-search.ts WORDS.background: beginnings of words, lower case.
const BACKGROUND_WORDS: [&str; 4] = ["фон", "обои", "background", "wallpaper"];

/// tool-search.ts begins + WORDS.background: whether a search leads with the background tool card.
pub fn background_lead_search(query: &str) -> bool {
    let q = query.trim().to_lowercase().replace('ё', "е");
    if q.chars().count() < 3 {
        return false;
    }
    BACKGROUND_WORDS.iter().any(|word| {
        q.match_indices(word)
            .any(|(at, _)| q[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
    })
}

/// catalog/arcana/heroes.ts arcanaWords: card title among the tools.
pub fn arcana_card_title(set: &str, name: &str) -> String {
    match set {
        "terrorblade-arcana" => L!("Аркана Террорблейда"),
        "techies-arcana" => L!("Аркана Течиса"),
        "terrorblade-span" => L!("Крылья Террорблейда"),
        "terrorblade-scythes" => L!("Косы Террорблейда"),
        "razor-crest" => L!("Гребень Разора"),
        _ => name.to_string(),
    }
}

/// A Workshop lead card standing before the catalog mods in a category or search grid (Screen.tsx).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeadCard {
    Arcana { set: &'static str, title: String, picture: Option<String>, installed: bool },
    Background { source: Option<String>, installed: bool },
    Sound { count: usize },
    Hud { changed: Option<usize> },
    Cursor { installed: bool },
    Rank { installed: bool },
    /// towers or trees out of the game's own looks; the item whose picture stands for the towers
    MapLook { towers: bool, picture: Option<String>, installed: bool },
    Creator,
    /// a Workshop tile a search named (search_tools.rs)
    Studio { id: &'static str, ic: &'static str, title: String, text: String, installed: bool },
}

impl LeadCard {
    pub fn installed(&self) -> bool {
        match self {
            LeadCard::Arcana { installed, .. }
            | LeadCard::Background { installed, .. }
            | LeadCard::Cursor { installed }
            | LeadCard::Rank { installed }
            | LeadCard::Studio { installed, .. }
            | LeadCard::MapLook { installed, .. } => *installed,
            LeadCard::Sound { count } => *count > 0,
            LeadCard::Hud { changed } => changed.is_some(),
            LeadCard::Creator => false,
        }
    }
}

/// One cell of a catalog grid row: either a Workshop lead card or an index into `list_mods`.
#[derive(Clone)]
pub enum GridItem {
    Lead(LeadCard),
    Mod(usize),
}

/// One row of the virtualized catalog list (ModGrid.tsx + ui/windowing.ts gridRows).
#[derive(Clone)]
pub enum ListRow {
    GroupTitle(String),
    Cards(Vec<GridItem>),
}

/// Lay out leads and mods into grid rows, inserting `.group-title` headings before each group run
/// when `grouped` is true (ModGrid.tsx + Screen.tsx).
pub fn build_list_rows(leads: Vec<LeadCard>, mods: &[ModCard], grouped: bool, cols: usize) -> Vec<ListRow> {
    let cols = cols.max(1);
    let mut rows: Vec<ListRow> = vec![];
    if grouped {
        if !leads.is_empty() {
            let items: Vec<GridItem> = leads.into_iter().map(GridItem::Lead).collect();
            for chunk in items.chunks(cols) {
                rows.push(ListRow::Cards(chunk.to_vec()));
            }
        }
        let mut i = 0;
        while i < mods.len() {
            let g = mods[i].group.as_deref();
            let title = g.filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| L!("Прочее"));
            rows.push(ListRow::GroupTitle(title));
            let start = i;
            while i < mods.len() && mods[i].group.as_deref() == g {
                i += 1;
            }
            let group_items: Vec<GridItem> = (start..i).map(GridItem::Mod).collect();
            for chunk in group_items.chunks(cols) {
                rows.push(ListRow::Cards(chunk.to_vec()));
            }
        }
    } else {
        let mut items: Vec<GridItem> = leads.into_iter().map(GridItem::Lead).collect();
        items.extend((0..mods.len()).map(GridItem::Mod));
        for chunk in items.chunks(cols) {
            rows.push(ListRow::Cards(chunk.to_vec()));
        }
    }
    rows
}

/// catalog/author-mods.ts authorMods: every visible mod credited to `name`, deduplicated by name, newest first.
pub fn author_mods(catalog: &CatalogData, name: &str, show_adult: bool) -> Vec<ModCard> {
    let mut out: Vec<ModCard> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    for c in &catalog.categories {
        for m in &c.mods {
            if !show_adult && m.adult() {
                continue;
            }
            if !m.authors.iter().any(|a| same_name(a, name)) {
                continue;
            }
            let key = m.name.to_lowercase();
            if seen.insert(key) {
                out.push(m.clone());
            }
        }
    }
    out.sort_by(|a, b| b.date.total_cmp(&a.date));
    out
}

const GAP: f32 = 14.;
/// `.grid`: minmax(190px, 1fr)
const CARD_MIN: f32 = 190.;
/// views/catalog recent.ts RECENT_STRIP
const RECENT_STRIP: usize = 12;
/// constants.ts SORTS
const SORTS: [(&str, &str); 5] = [
    ("default", "По умолчанию"),
    ("date", "Сначала новые"),
    ("popular", "Сначала популярные"),
    ("name", "По имени А-Я"),
    ("name-desc", "По имени Я-А"),
];

/// The rail's padding on top, a row of it and a section's title, px.
const RAIL_TOP: f32 = 14.;
const RAIL_ROW: f32 = 31.;
const RAIL_HEAD: f32 = 35.;

/// What the toolbar narrows a category to, and how it orders it (catalog/filters.ts); a new
/// category starts afresh.
#[derive(Default, Clone)]
pub struct CatalogView {
    pub sort: String,
    pub author: String,
    pub group: String,
    pub slot: String,
    pub installed_only: bool,
    pub fav_only: bool,
    pub tags: HashSet<String>,
    /// Heroes: the hero picked, and the list chosen over the grid
    pub hero: String,
    pub hero_list: bool,
    /// the "recently added" list whole, from "Show all"
    pub all_recent: bool,
    pub folded: HashSet<String>,
    /// the list on screen, measured row by row, and what it was drawn for
    pub list: Option<(String, gpui::ListState)>,
    /// front page "Недавно добавленные" horizontal scroll state
    pub recent_scroll: ScrollHandle,
    /// catalog/looks.ts: chosen style index per mod card (`cat|name`), kept for the session
    pub picked_styles: HashMap<String, usize>,
    /// virtualized list rows (group titles and card rows) built for the active list screen
    pub rows: Vec<ListRow>,
    /// cached changed panel count from `hud:state` for HudCard lead status
    pub hud_changed: Option<usize>,
    pub hud_checked: bool,
    /// `map:state`: the towers and trees the game itself has, for their lead card
    pub looks: Arc<Value>,
    pub looks_asked: bool,
}

/// What a list's first row (its title and toolbar) is drawn from.
pub struct ListHead {
    key: &'static str,
    title: String,
    cat_id: Option<String>,
    all: Vec<ModCard>,
    back_heroes: bool,
    /// `renderAuthor`: (author name, stats summary like "12 модов · Скачиваний: 1.4K")
    author_page: Option<(String, String)>,
}

impl CatalogView {
    /// catalog/prefs.ts: the toolbar as it was left. The "Installed" and "Favorites" chips are not
    /// carried: kept on, they emptied every category after a restart.
    pub fn remembered(kept: &Kept) -> Self {
        let sort = kept.text(kept::SORT);
        CatalogView {
            // a sort the window no longer offers is the catalog's own order
            sort: SORTS.iter().find(|(v, _)| *v == sort).map_or(String::new(), |(v, _)| v.to_string()),
            author: kept.text(kept::AUTHOR).to_string(),
            hero_list: kept.flag(kept::HERO_LIST),
            ..Default::default()
        }
    }

    /// A category's toolbar to start from: empty but for what is remembered. An author picked in a
    /// mod's window narrows that one category and is not.
    fn reset(&mut self, kept: &Kept) {
        let folded = std::mem::take(&mut self.folded);
        let hero_list = self.hero_list;
        let list = self.list.take();
        let recent_scroll = self.recent_scroll.clone();
        let picked_styles = std::mem::take(&mut self.picked_styles);
        let hud_changed = self.hud_changed;
        let hud_checked = self.hud_checked;
        *self = CatalogView { folded, hero_list, list, recent_scroll, picked_styles, hud_changed, hud_checked, ..Self::remembered(kept) };
    }
}

impl Shell {
    fn clear_filters(&mut self) {
        self.pick_author(String::new());
        self.cat.group.clear();
        self.cat.slot.clear();
        self.cat.installed_only = false;
        self.cat.fav_only = false;
        self.cat.tags.clear();
    }
}

/// Width of the strip of `n` cards, px: 240 each and 13 between (catalog.css .recent-row).
/// The room round the strip's cards: it cuts what goes past its edges, and a lit card glows this far.
/// Sideways it is the page's own margin, past which the rail begins.
const GLOW: f32 = 26.;
const GLOW_Y: f32 = 44.;

pub fn recent_strip_w(n: usize) -> f32 {
    n as f32 * 240. + n.saturating_sub(1) as f32 * 13.
}

/// Horizontal scrollbar thumb `(left, width)` in px for a strip of `content_w` in `view_w`.
pub fn recent_bar_geometry(view_w: f32, content_w: f32, scroll_x: f32) -> Option<(f32, f32)> {
    let max_x = content_w - view_w;
    if view_w <= 1. || max_x <= 1. {
        return None;
    }
    let thumb_w = (view_w * (view_w / content_w)).clamp(36., view_w);
    let travel = (view_w - thumb_w).max(0.);
    let progress = (-scroll_x / max_x).clamp(0., 1.);
    Some((progress * travel, thumb_w))
}

/// Target positive scroll offset from a click/drag `part` in `[0, 1]` along the horizontal bar.
pub fn recent_scroll_from_part(part: f32, view_w: f32, content_w: f32) -> f32 {
    let max_x = (content_w - view_w).max(0.);
    if max_x <= 1. || view_w <= 1. {
        return 0.;
    }
    let thumb_w = (view_w * (view_w / content_w)).clamp(36., view_w);
    let half = (thumb_w / (2. * view_w)).min(0.49);
    let p = ((part - half) / (1. - 2. * half).max(0.01)).clamp(0., 1.);
    p * max_x
}

/// screens.ts GROUP_LABEL: the dropdown's first option for grouped categories.
fn group_dropdown_label(cat_id: &str) -> String {
    match cat_id {
        "hero-items" => L!("Все герои"),
        "item-effects" => L!("Все предметы"),
        "creeps" => L!("Все крипы"),
        "towers" => L!("Все башни"),
        "creep-deny" => L!("Все типы"),
        _ => L!("Все группы"),
    }
}

/// The page with no catalog to show (screen/Screen.tsx Offline). No network is one thing and a
/// server that did not answer another; the mods already installed work either way.
fn catalog_missing(error: &str, offline: bool, cx: &mut Context<Shell>) -> AnyElement {
    let (glyph, title, said) = if offline {
        (
            "wifi_off",
            L!("Нет соединения с интернетом"),
            L!("Моды, которые уже стоят, работают. Каталог появится, как только связь вернётся."),
        )
    } else {
        ("cloud_off", L!("Каталог сейчас недоступен"), L!("Моды, которые уже стоят, работают. Попробуй ещё раз через минуту."))
    };
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .px(px(26.))
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .child(icon(glyph, 40.).text_color(faint()))
        .child(div().text_size(px(TEXT_MD)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(title))
        .child(said)
        .child(
            btn("retryCat", Btn::Primary, Size::Md, Some("refresh"), L!("Повторить"))
                .on_click(cx.listener(|this, _, _, cx| this.load_catalog(true, cx))),
        )
        .child(div().max_w(px(560.)).text_size(px(TEXT_XS)).text_color(faint()).child(error.to_string()))
        .into_any_element()
}

// `.view-title`

impl Shell {
    pub fn catalog_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = if matches!(self.status, Status::Loading) && self.catalog.categories.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(muted())
                .child(L!("Загрузка каталога…"))
                .into_any_element()
        } else if let (Status::Failed { error, offline, .. }, true) = (&self.status, self.catalog.categories.is_empty()) {
            catalog_missing(error, *offline, cx)
        } else if !self.query.is_empty() {
            self.search_grid(window, cx)
        } else if self.cat.all_recent {
            let mods = self.shown(self.catalog.recent.clone());
            self.list_screen("recent", L!("Недавно добавленные"), None, mods, true, false, None, window, cx)
        } else {
            match self.category.clone() {
                None => self.front_page(window, cx).into_any_element(),
                Some(id) if id == "favorites" => {
                    let favs = self.settings.favorites.clone();
                    let mods: Vec<ModCard> = self.shown(
                        self.catalog
                            .categories
                            .iter()
                            .flat_map(|c| c.mods.iter())
                            .filter(|m| favs.contains(&format!("{}|{}", m.cat_id, m.name)))
                            .cloned()
                            .collect(),
                    );
                    self.list_screen("favorites", L!("Избранное"), None, mods, true, false, None, window, cx)
                }
                Some(id) if id.starts_with(AUTHOR_PREFIX) => {
                    let name = id[AUTHOR_PREFIX.len()..].to_string();
                    self.author_screen(&name, window, cx)
                }
                Some(id) => self.category_screen(&id, window, cx),
            }
        };
        let main = self.under_banners(screen, cx);
        div().flex_1().flex().min_w_0().child(self.rail(window.scale_factor(), cx)).child(self.panel_grip(crate::panels::Bar::Rail, cx)).child(main)
    }

    /// The toolbar's author, kept for the next category and the next start.
    fn pick_author(&mut self, name: String) {
        self.kept.set(kept::AUTHOR, json!(name));
        self.cat.author = name;
    }

    /// The mods browsing shows: without the adult ones until the user said yes (core/adult.ts).
    fn shown(&self, mods: Vec<ModCard>) -> Vec<ModCard> {
        if self.settings.show_adult { mods } else { mods.into_iter().filter(|m| !m.adult()).collect() }
    }

    pub fn open_category(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        // Rail.tsx: a category picked from elsewhere opens its section
        if let Some((section, _)) = RAIL_SECTIONS.iter().find(|(_, ids)| id.as_deref().is_some_and(|id| ids.contains(&id)))
            && self.cat.folded.remove(*section)
        {
            self.motion.folds.pressed(section);
        }
        self.category = id;
        self.items_ui.typing.clear();
        self.cat.reset(&self.kept);
        self.open_dropdown = None;
        // a category picked is the end of a search
        self.search_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// views/catalog.ts openAuthorPage: open an author's catalog page across all categories.
    pub fn open_author_page(&mut self, name: String, cx: &mut Context<Self>) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.modal.is_some() {
            self.close_mod(cx);
        }
        self.page = crate::Page::Catalog;
        self.open_category(Some(format!("{AUTHOR_PREFIX}{name}")), cx);
    }

    /// views/catalog/screens.ts renderAuthor: an author's mods across the catalog with counts,
    /// profile button and follow button.
    fn author_screen(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let all = author_mods(&self.catalog, name, self.settings.show_adult);
        let downloads: u64 = all.iter().map(|m| self.downloads.of(m)).sum();
        let mut stats = vec![format!("{} {}", all.len(), plural(all.len() as i64, "мод", "мода", "модов"))];
        if downloads > 0 {
            stats.push(L!("Скачиваний: {0}", format_count(downloads)));
        }
        let meta = stats.join(" · ");
        if all.is_empty() {
            let head = self.author_header(name, "", cx);
            return div()
                .id("authorEmpty")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .child(
                    div()
                        .pt(px(22.))
                        .px(px(26.))
                        .pb(px(90.))
                        .child(head)
                        .child(div().py(px(48.)).flex().justify_center().text_color(muted()).child(L!("В каталоге нет модов этого автора"))),
                )
                .into_any_element();
        }
        self.list_screen(
            "author",
            name.to_string(),
            None,
            all,
            true,
            false,
            Some((name.to_string(), meta)),
            window,
            cx,
        )
    }

    /// Screen.tsx `.view-header` for `renderAuthor`: Back, title, stats meta, PersonButton and FollowButton.
    fn author_header(&self, name: &str, meta: &str, cx: &mut Context<Self>) -> gpui::Div {
        let is_mine = is_my_author(&self.profile.settings_raw["account"], name);
        let closed = !is_mine
            && self
                .profile
                .lookup
                .get(&lookup_key(name))
                .and_then(|(_, p)| p.as_ref())
                .is_some_and(|p| p["private"].as_bool() == Some(true));
        let n_prof = name.to_string();
        let person_btn = btn(
            "authorPageProfile",
            Btn::Plain,
            Size::Sm,
            Some(if is_mine { "account_circle" } else if closed { "lock" } else { "account_circle" }),
            if is_mine { L!("Мой профиль") } else { L!("Профиль") },
        )
        .on_click(cx.listener(move |this, _, _, cx| this.open_person(n_prof.clone(), cx)));

        let social_on = self.likes.enabled;
        let following = social_on
            && self.profile.social["follows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .any(|f| same_name(f, name));
        let followers = if social_on {
            self.profile.social["counts"]["followers"]
                .as_object()
                .and_then(|m| m.iter().find(|(k, _)| same_name(k, name)).and_then(|(_, v)| v.as_f64()))
                .map(|n| n as u64)
                .unwrap_or(0)
        } else {
            0
        };
        let n_follow = name.to_string();
        let follow_btn = social_on.then(|| {
            div()
                .id("authorPageFollow")
                .ml_auto()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(7.))
                .py(px(6.))
                .px(px(13.))
                .rounded_full()
                .border_1()
                .border_color(if following { alpha(primary(), 0.45) } else { border() })
                .bg(if following { primary_dim() } else { surface() })
                .text_color(if following { primary() } else { text() })
                .text_size(px(12.5))
                .line_height(px(15.6))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .cursor_pointer()
                .lit(if following { primary_dim() } else { surface_hover() }, Some(if following { primary() } else { border_strong() }))
                .child(if following { icon_filled("notifications_active", 16.) } else { icon("notifications", 16.) })
                .child(if following { L!("Ты подписан") } else { L!("Подписаться") })
                .when(followers > 0, |d| {
                    d.child(
                        div()
                            .text_color(if following { primary() } else { faint() })
                            .when(following, |d| d.opacity(0.8))
                            .child(format_count(followers)),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_follow_author(n_follow.clone(), cx)))
        });

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(14.))
            .mb_4()
            .child(super::home::ghost_button("authorBack", Some(("arrow_back", None)), L!("Все категории")).on_click(cx.listener(
                |this, _, _, cx| this.open_category(None, cx),
            )))
            .child(view_title(name.to_string()))
            .when(!meta.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(meta.to_string())))
            .child(person_btn)
            .children(follow_btn)
    }

    /// `#catRail` (catalog/rail/Rail.tsx)
    fn rail(&mut self, scale: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let active = if self.cat.all_recent { None } else { self.category.clone() };
        // how far down the next row is drawn, and the active one: the highlight is one for the whole
        // rail and travels between them
        let [top, row, head] = [RAIL_TOP, RAIL_ROW, RAIL_HEAD].map(|v| crate::motion::on_screen(v, scale));
        let mut y = top;
        let mut pill = active.is_none().then_some(y);
        let item = |id: Option<&str>, ic: &str, label: String, count: Option<usize>, fav: bool, cx: &mut Context<Self>| {
            let on = active.as_deref() == id;
            let key: SharedString = format!("rail-{}", id.unwrap_or("all")).into();
            let target = id.map(str::to_string);
            div()
                .id(key)
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(12.))
                .h(px(RAIL_ROW))
                .flex_none()
                .rounded_full()
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(on, |d| d.text_color(primary()))
                .when(!on, |d| d.text_color(muted()).hover(|s| s.text_color(text())).lit(surface(), None))
                .child(icon(ic, 17.).text_color(if fav { rgba(0xff6b8aff) } else if on { primary() } else { faint() }))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when_some(count.filter(|n| *n > 0), |d, n| d.child(div().text_size(px(10.5)).text_color(faint()).child(n.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| this.open_category(target.clone(), cx)))
        };
        let mut rail = div()
            .id("catRail")
            .w(px(crate::panels::rail_w()))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .relative()
            .pt(px(RAIL_TOP))
            .px(px(10.))
            .pb(px(60.))
            .border_r_1()
            .border_color(border())
            .bg(alpha(bg_base(), 0.55));
        let mut rows: Vec<AnyElement> = vec![];
        rows.push(item(None, "apps", L!("Все категории"), None, false, cx).into_any_element());
        rows.push(item(Some("favorites"), "favorite", L!("Избранное"), Some(self.settings.favorites.len()), true, cx).into_any_element());
        if active.as_deref() == Some("favorites") {
            pill = Some(y + row);
        }
        y += 2. * row;
        // constants.ts RAIL_SECTIONS, and a category the catalog added since under the last one
        let known: HashSet<&str> = RAIL_SECTIONS.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
        let unknown: Vec<String> = self.catalog.categories.iter().filter(|c| !known.contains(c.id.as_str())).map(|c| c.id.clone()).collect();
        for (si, (section, ids)) in RAIL_SECTIONS.iter().enumerate() {
            let mut present: Vec<(String, SharedString)> = ids
                .iter()
                .filter_map(|id| self.catalog.category(id))
                .filter(|c| self.settings.show_adult || c.mods.iter().any(|m| !m.adult()))
                .map(|c| (c.id.clone(), c.label.clone()))
                .collect();
            if si == RAIL_SECTIONS.len() - 1 {
                present.extend(
                    unknown
                        .iter()
                        .filter_map(|id| self.catalog.category(id))
                        .filter(|c| self.settings.show_adult || c.mods.iter().any(|m| !m.adult()))
                        .map(|c| (c.id.clone(), c.label.clone())),
                );
            }
            if present.is_empty() {
                continue;
            }
            let folded = self.cat.folded.contains(*section);
            let key = section.to_string();
            rows.push(
                div()
                    .id(SharedString::from(format!("fold-{section}")))
                    .h(px(RAIL_HEAD))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pt(px(14.))
                    .pb(px(5.))
                    .px(px(10.))
                    .rounded(px(RADIUS_SM))
                    .text_size(px(10.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(faint())
                    .cursor_pointer()
                    .hover(|s| s.text_color(muted()))
                    .child(crate::i18n::tr(section).to_uppercase())
                    .when(folded, |d| d.child(div().text_size(px(10.5)).child(present.len().to_string())))
                    .child(div().ml_auto().child(super::widgets::chevron(!folded, -1., 0., 16., faint())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.motion.folds.pressed(&key);
                        if !this.cat.folded.remove(&key) {
                            this.cat.folded.insert(key.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            y += head;
            let open = self.motion.folds.open(section, folded);
            if open > 0. {
                let height = present.len() as f32 * row * open;
                if let Some(at) = present.iter().position(|(id, _)| active.as_deref() == Some(id)).filter(|_| open == 1.) {
                    pill = Some(y + at as f32 * row);
                }
                let items: Vec<AnyElement> = present
                    .into_iter()
                    .map(|(id, label)| item(Some(&id), cat_icon(&id), label.to_string(), None, false, cx).into_any_element())
                    .collect();
                rows.push(div().h(px(height)).flex_none().overflow_hidden().opacity(open).children(items).into_any_element());
                y += height;
            }
        }
        match pill {
            Some(y) => {
                let y = self.motion.pill.at(active.as_deref().unwrap_or("all"), y);
                rail = rail.child(
                    div()
                        .absolute()
                        .top(px(y))
                        .left(px(10.))
                        .right(px(10.))
                        .h(px(RAIL_ROW))
                        .rounded_full()
                        .bg(primary_dim())
                        .shadow(vec![shadow_of(alpha(primary(), 0.15), 0., 0., 12.)]),
                );
            }
            None => self.motion.pill.gone(),
        }
        rail.children(rows)
    }

    /// Columns of a grid in the space left of the rail, and a card's width there.
    fn grid_geometry(&self, window: &Window) -> (usize, f32) {
        let avail = f32::from(window.viewport_size().width) - crate::panels::rail_w() - 6. - 52. - 9.;
        let cols = (((avail + GAP) / (CARD_MIN + GAP)).floor() as usize).max(1);
        let w = (avail - GAP * (cols as f32 - 1.)) / cols as f32;
        (cols, w)
    }

    /// The front page (catalog/screen/Home.tsx): what arrived lately, then every category.
    fn front_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recent = self.shown(self.catalog.recent.clone());
        let total = if recent.len() > RECENT_STRIP { recent.len() } else { 0 };
        let cards: Vec<_> = recent.iter().take(RECENT_STRIP).enumerate().map(|(i, m)| self.mod_card(("recent", i), m, true, cx).enters(self.cards_in(), i).w(px(240.)).flex_none()).collect();
        let recent_count = cards.len();
        let (cols, _) = self.grid_geometry(window);
        // horizontal strip width and scrollbar geometry (base.css ::-webkit-scrollbar, catalog.css .recent-row)
        let est_view_w = (f32::from(window.viewport_size().width) - crate::panels::rail_w() - 6.).max(1.);
        let measured_view_w = f32::from(self.cat.recent_scroll.bounds().size.width);
        let view_w = if measured_view_w > 1. { measured_view_w } else { est_view_w };
        let est_content_w = if recent_count > 0 {
            recent_count as f32 * 240. + (recent_count - 1) as f32 * 13. + 2. * GLOW
        } else {
            0.
        };
        let measured_max_x = f32::from(self.cat.recent_scroll.max_offset().x);
        let content_w = if measured_max_x > 1. { view_w + measured_max_x } else { est_content_w };
        let strip_w = recent_strip_w(recent_count);
        let cur_x = f32::from(self.cat.recent_scroll.offset().x);
        let bar_geom = recent_bar_geometry(view_w - 2. * GLOW, content_w - 2. * GLOW, cur_x);
        let recent_scroll = self.cat.recent_scroll.clone();
        let recent_bar = bar_geom.map(|(thumb_left, thumb_w)| {
            div()
                .id("recentBar")
                .relative()
                .w_full()
                .h(px(9.))
                .mt(px(-10.))
                .mb(px(18.))
                .rounded(px(5.))
                .cursor_pointer()
                .child(
                    div()
                        .id("recentThumb")
                        .absolute()
                        .top_0()
                        .left(px(thumb_left))
                        .w(px(thumb_w))
                        .h_full()
                        .rounded(px(5.))
                        .bg(rgba(0xffffff1a))
                        .lit(rgba(0xffffff2e), None),
                )
                .child(self.pad("recent-scroll", cx, move |this, [x, _], _done, _| {
                    let measured_vw = f32::from(this.cat.recent_scroll.bounds().size.width);
                    let vw = if measured_vw > 1. { measured_vw } else { view_w };
                    let mx = f32::from(this.cat.recent_scroll.max_offset().x);
                    let cw = if mx > 1. { vw + mx } else { content_w };
                    let target = recent_scroll_from_part(x, vw - 2. * GLOW, cw - 2. * GLOW);
                    this.cat.recent_scroll.set_offset(point(px(-target), px(0.)));
                }))
        });
        let tiles: Vec<(String, SharedString, Option<String>)> = self
            .catalog
            .categories
            .iter()
            .filter(|c| self.settings.show_adult || c.mods.iter().any(|m| !m.adult()))
            .map(|c| (c.id.clone(), c.label.clone(), c.preview.clone()))
            .collect();
        let tiles: Vec<AnyElement> = tiles
            .into_iter()
            .enumerate()
            .map(|(i, (id, label, preview))| {
                let picture = self.cover_in(preview.as_deref(), RADIUS_LG - 1., cx);
                div()
                    .id(SharedString::from(format!("tile-{id}")))
                    .relative()
                    .enters(CardIn { step_ms: 24., most: 24, ..self.cards_in() }, i)
                    .w_full()
                    .aspect_ratio(16. / 9.)
                    .rounded(px(RADIUS_LG))
                    .overflow_hidden()
                    .border_1()
                    .border_color(border())
                    .bg(surface_solid())
                    .cursor_pointer()
                    .hover(|s| s.border_color(primary()).shadow(vec![shadow_of(gpui::rgba(0x00000080), 0., 10., 32.), shadow_of(alpha(primary(), 0.14), 0., 0., 24.)]))
                    .child(div().absolute().size_full().child(picture))
                    .child(div().absolute().size_full().rounded(px(RADIUS_LG - 1.)).bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(0x0404081a), 0.),
                        linear_color_stop(rgba(0x040408f5), 1.),
                    )))
                    .child(
                        div()
                            .absolute()
                            .left(px(14.))
                            .right(px(14.))
                            .bottom(px(10.))
                            .font_family(HEAD)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(TEXT_SM))
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open_category(Some(id.clone()), cx)))
                    .into_any_element()
            })
            .collect();

        div()
            .id("front")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(90.))
                    .flex()
                    .flex_col()
                    .when(!cards.is_empty(), |d| {
                        d.child(super::home::section_h("new_releases", L!("Недавно добавленные")).when(total > 0, |d| {
                            d.child(super::home::ghost_button("recentAll", None, L!("Показать все {0}", total)).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.cat.all_recent = true;
                                    cx.notify();
                                },
                            )))
                        }))
                        .child(
                            div()
                                .id("recentRow")
                                .overflow_x_scroll()
                                // sideways only, as the web strip: a vertical turn of the wheel goes on to the page,
                                // shift+wheel and a touchpad move the strip
                                .restrict_scroll_to_axis()
                                .track_scroll(&recent_scroll)
                                .px(px(GLOW))
                                .mx(px(-GLOW))
                                .py(px(GLOW_Y))
                                .mt(px(-GLOW_Y))
                                // the cards' foot to the bar, or to the next heading
                                .mb(px(if recent_bar.is_some() { 16. } else { 34. } - GLOW_Y))
                                // a width of its own, so the cards overflow it and the strip has somewhere to go
                                .child(div().flex().flex_none().w(px(strip_w)).gap(px(13.)).children(cards)),
                        )
                        .children(recent_bar)
                    })
                    .child(super::home::section_h("apps", L!("Категории")))
                    .child(div().grid().grid_cols(cols as u16).gap(px(GAP)).children(tiles)),
            )
    }

    /// The Heroes category stands as the grid of heroes, not as a list of mods.
    pub(super) fn catalog_shows_heroes(&self) -> bool {
        self.category.as_deref() == Some("heroes") && self.query.is_empty() && !self.cat.all_recent && self.cat.hero.is_empty() && !self.cat.hero_list
    }

    /// The mods of the hero beside the one on show, in the order of the heroes' grid.
    pub(crate) fn step_catalog_hero(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.category.as_deref() != Some("heroes") || self.cat.hero.is_empty() || !self.query.is_empty() || self.cat.all_recent {
            return;
        }
        let Some(mods) = self.catalog.category("heroes").map(|c| c.mods.clone()) else { return };
        let mut heroes: Vec<String> = self.shown(mods).into_iter().filter_map(|m| m.group.filter(|g| !g.is_empty())).collect();
        heroes.sort_by_key(|h| h.to_lowercase());
        heroes.dedup();
        if let Some(data) = self.items.as_ref() {
            let kind = |h: &String| {
                let attr = crate::items_data::hero_id_of(h, data).and_then(|id| data.attrs.get(&id));
                crate::items_data::ATTRIBUTES.iter().position(|a| attr.is_some_and(|x| x == a.0)).unwrap_or(usize::MAX)
            };
            heroes.sort_by_cached_key(kind);
        }
        if let Some(i) = crate::section_keys::beside(&heroes, &self.cat.hero, by) {
            self.cat.hero = heroes.swap_remove(i);
            cx.notify();
        }
    }

    fn category_screen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(cat) = self.catalog.category(id) else { return div().into_any_element() };
        let (label, mods) = (cat.label.to_string(), cat.mods.clone());
        let mods = self.shown(mods);
        // Heroes opens on the heroes themselves, until a hero or the list is picked
        if self.catalog_shows_heroes() {
            return self.catalog_heroes(label, mods, window, cx);
        }
        let back_heroes = id == "heroes" && !self.cat.hero.is_empty();
        let mods: Vec<ModCard> = if back_heroes { mods.into_iter().filter(|m| m.group.as_deref() == Some(&self.cat.hero)).collect() } else { mods };
        let title = if back_heroes { self.cat.hero.clone() } else { label };
        self.list_screen("cat", title, Some(id.to_string()), mods, false, back_heroes, None, window, cx)
    }

    /// Workshop lead cards shown before the mods in a category or search grid (screens.ts).
    fn grid_leads(&mut self, key: &'static str, cat_id: Option<&str>, cx: &mut Context<Self>) -> Vec<LeadCard> {
        if self.cat.fav_only {
            return vec![];
        }
        let mut out: Vec<LeadCard> = vec![];
        if key == "search" {
            if !self.cat.installed_only {
                if background_lead_search(&self.query) {
                    self.studio_ensure_loaded(cx);
                    out.push(self.background_lead());
                }
                if super::creator_extra::creator_lead(&self.query) {
                    out.push(LeadCard::Creator);
                }
                if !super::search_tools::tools_for(&self.query).is_empty() {
                    self.studio_ensure_loaded(cx);
                    out.extend(self.studio_leads(&self.query));
                }
            }
            return out;
        }
        match cat_id {
            Some("tools") => {
                self.studio_ensure_loaded(cx);
                for a in &self.studio.arcanas {
                    if let Some(set) = a["set"].as_str().and_then(set_static) {
                        let name = a["name"].as_str().unwrap_or("");
                        out.push(LeadCard::Arcana {
                            set,
                            title: arcana_card_title(set, name),
                            picture: a["picture"].as_str().map(str::to_string),
                            installed: !a["installed"]["color"].is_null(),
                        });
                    }
                }
            }
            Some("backgrounds") => {
                self.studio_ensure_loaded(cx);
                out.push(self.background_lead());
            }
            Some("hero-sounds") => {
                let count = self.lib.extras.values().filter(|e| matches!(e.built_by, Some(BuiltBy::Sounds(_)))).count();
                out.push(LeadCard::Sound { count });
            }
            Some("huds") => {
                let hud_on = self.lib.extras.values().any(|e| e.built_by == Some(BuiltBy::Tool(StudioTool::Hud)));
                if hud_on && !self.cat.hud_checked {
                    self.cat.hud_checked = true;
                    self.call("hud:state", vec![], cx, |this, r, _| {
                        if let Ok(v) = r && !v["installed"].is_null() {
                            let n = v["installed"]["parts"].as_array().map_or(2, Vec::len);
                            this.cat.hud_changed = Some(n);
                        }
                    });
                }
                let changed = if hud_on { Some(self.cat.hud_changed.unwrap_or(2)) } else { None };
                out.push(LeadCard::Hud { changed });
            }
            Some("cursors") => {
                let installed = self.lib.extras.values().any(|e| e.built_by == Some(BuiltBy::Tool(StudioTool::Cursor)));
                out.push(LeadCard::Cursor { installed });
            }
            Some("ranks") => {
                self.studio_ensure_loaded(cx);
                let installed = self.lib.extras.values().any(|e| e.built_by == Some(BuiltBy::Tool(StudioTool::Rank)))
                    || self.studio.rank_state.as_ref().is_some_and(|v| !v["installed"].is_null());
                out.push(LeadCard::Rank { installed });
            }
            Some(kind @ ("towers" | "trees")) => {
                if !self.cat.looks_asked {
                    self.cat.looks_asked = true;
                    self.call("map:state", vec![], cx, |this, r, _| this.cat.looks = Arc::new(r.unwrap_or(Value::Null)));
                }
                let looks = self.cat.looks.clone();
                if let Some(first) = looks[kind].get(0) {
                    let towers = kind == "towers";
                    let picture = first["name"].as_str().filter(|_| towers).map(str::to_string);
                    out.push(LeadCard::MapLook { towers, picture, installed: looks["installed"][kind].is_object() });
                }
            }
            _ => {}
        }
        if self.cat.installed_only {
            out.retain(LeadCard::installed);
        }
        out
    }

    fn background_lead(&self) -> LeadCard {
        let source = self
            .studio
            .bg_state
            .as_ref()
            .and_then(|v| v["installed"]["source"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let installed = source.is_some()
            || self.studio.bg_state.as_ref().is_some_and(|v| !v["installed"].is_null())
            || self.lib.extras.values().any(|e| e.built_by == Some(BuiltBy::Tool(StudioTool::Background)));
        LeadCard::Background { source, installed }
    }

    /// Render one Workshop lead card in the `.card` frame (ArcanaCard/BackgroundCard/SoundCard/HudCard/CursorCard/RankCard/CreatorCard).
    fn lead_card(&mut self, lead: &LeadCard, ix: usize, card_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if matches!(lead, LeadCard::Creator) {
            return div().flex_none().enters(self.cards_in(), ix).child(self.creator_lead_card(card_w, cx)).into_any_element();
        }
        let is_in = lead.installed();
        let (id, ic, picture, title, left_meta, pill): (SharedString, &'static str, Option<String>, String, Option<String>, Option<String>) = match lead {
            LeadCard::Arcana { set, title, picture, installed } => (
                format!("lead-arcana-{set}").into(),
                "palette",
                picture.clone(),
                title.clone(),
                (!installed).then(|| L!("Собрать")),
                Some(L!("Любой цвет")),
            ),
            LeadCard::Background { source, .. } => (
                "lead-background".into(),
                "wallpaper",
                None,
                L!("Свой фон меню"),
                Some(source.clone().unwrap_or_else(|| L!("Картинка, GIF или видео"))),
                None,
            ),
            LeadCard::Sound { count } => (
                "lead-sounds".into(),
                "graphic_eq",
                None,
                L!("Свои звуки"),
                Some(if *count > 0 { L!("Героев со своими звуками: {0}", count) } else { L!("MP3, WAV или OGG") }),
                None,
            ),
            LeadCard::Hud { changed } => (
                "lead-hud".into(),
                "dashboard_customize",
                None,
                L!("Редактор интерфейса"),
                Some(match changed {
                    Some(n) => L!("Панелей изменено: {0}", n),
                    None => L!("Панели на своих местах и своего размера"),
                }),
                None,
            ),
            LeadCard::Cursor { installed } => (
                "lead-cursor".into(),
                "arrow_selector_tool",
                None,
                L!("Свой курсор"),
                Some(if *installed { L!("Свой курсор стоит") } else { L!("Одна картинка — все курсоры игры") }),
                None,
            ),
            LeadCard::Rank { .. } => (
                "lead-rank".into(),
                "military_tech",
                None,
                L!("Свой ранг и уровни героев"),
                Some(L!("Медаль и уровни Dota Plus, которые видишь только ты")),
                None,
            ),
            LeadCard::MapLook { towers, installed, .. } => (
                "lead-map-look".into(),
                if *towers { "fort" } else { "forest" },
                None,
                if *towers { L!("Башни из игры") } else { L!("Деревья из игры") },
                (!installed).then(|| L!("Собрать")),
                Some(L!("Radiant и Dire")),
            ),
            LeadCard::Studio { id, ic, title, text, .. } => (
                format!("lead-studio-{id}").into(),
                ic,
                None,
                title.clone(),
                Some(text.clone()),
                None,
            ),
            LeadCard::Creator => (
                "creatorLeadCard".into(),
                "edit_note",
                None,
                L!("Кабинет автора"),
                Some(L!("Свой мод или фон в каталог: черновик и модерация")),
                None,
            ),
        };
        let game_icon = match lead {
            LeadCard::MapLook { picture: Some(name), .. } => self.item_icon(name, cx),
            _ => None,
        };
        let media: AnyElement = match picture.as_deref() {
            _ if game_icon.is_some() => {
                let r = px(RADIUS_LG - 1.);
                crate::cover_of(game_icon, gpui::Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) })
            }
            Some(p) if p.starts_with("data:") => match crate::previews::from_data_uri(p) {
                Some(img) => crate::cover_of(Some(img), gpui::Corners { top_left: px(RADIUS_LG - 1.), top_right: px(RADIUS_LG - 1.), bottom_left: px(0.), bottom_right: px(0.) }),
                None => div().size_full().flex().items_center().justify_center().child(icon(ic, 44.).text_color(faint())).into_any_element(),
            },
            Some(p) => self.cover_top(Some(p), cx),
            None => div().size_full().flex().items_center().justify_center().child(icon(ic, 44.).text_color(faint())).into_any_element(),
        };
        let action = lead.clone();
        let hover_glow = alpha(primary(), 0.18);
        div()
            .id(id)
            .enters(self.cards_in(), ix)
            .w(px(card_w))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(if is_in { installed_c() } else { border() })
            .cursor_pointer()
            .when(is_in, |d| d.shadow(vec![shadow_of(alpha(installed_c(), 0.30), 0., 0., 20.)]))
            .hover(move |s| {
                s.bg(surface_hover())
                    .border_color(if is_in { installed_c() } else { alpha(primary(), 0.5) })
                    .shadow(vec![
                        shadow_of(shadow_ink(0.55), 0., 14., 40.),
                        shadow_of(hover_glow, 0., 0., 32.),
                    ])
            })
            .on_click(cx.listener(move |this, _, _, cx| match &action {
                LeadCard::Arcana { set, .. } => this.studio_open(StudioTool::Arcana(set), cx),
                LeadCard::Background { .. } => this.studio_open(StudioTool::Background, cx),
                LeadCard::Sound { .. } => this.studio_open(StudioTool::Sounds, cx),
                LeadCard::Hud { .. } => this.studio_open(StudioTool::Hud, cx),
                LeadCard::Cursor { .. } => this.studio_open(StudioTool::Cursor, cx),
                LeadCard::Rank { .. } => this.studio_open(StudioTool::Rank, cx),
                // the towers and trees of both sides are picked in "Своя карта" here
                LeadCard::MapLook { .. } => this.studio_open(StudioTool::Map, cx),
                LeadCard::Creator => this.open_creator(None, cx),
                LeadCard::Studio { id, .. } => this.studio_press_lead(id, cx),
            }))
            .child(
                div()
                    .w_full()
                    .aspect_ratio(16. / 10.)
                    .flex_none()
                    .relative()
                    .overflow_hidden()
                    .rounded_t(px(RADIUS_LG - 1.))
                    .bg(bg_elev())
                    .child(media),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .pt(px(11.))
                    .px(px(14.))
                    .pb(px(13.))
                    .when(is_in, |d| d.bg(alpha(installed_c(), 0.07)))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.5))
                            .line_height(px(19.))
                            .line_clamp(2).text_ellipsis()
                            .child(title),
                    )
                    .child(
                        div()
                            .mt_auto()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .text_size(px(11.5))
                            .text_color(faint())
                            .children(left_meta.map(|t| div().min_w_0().flex_1().line_clamp(2).text_ellipsis().child(t)))
                            .children(pill.map(|p| mtag_styled(p, TagStyle::Soft))),
                    ),
            )
            .into_any_element()
    }

    /// A list of mods with its toolbar (catalog/screen/Screen.tsx List, Toolbar.tsx): the title and
    /// the toolbar are the list's first row, so they scroll away with it as the page does there,
    /// and each row of cards is as tall as its tallest card, as a CSS grid's row is.
    #[allow(clippy::too_many_arguments)]
    fn list_screen(
        &mut self,
        key: &'static str,
        title: String,
        cat_id: Option<String>,
        all: Vec<ModCard>,
        with_cat: bool,
        back_heroes: bool,
        author_page: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut f = self.cat.clone();
        // filters.ts: a remembered author is set aside where they have no mods
        if !all.iter().any(|m| m.authors.iter().any(|a| same_name(a, &f.author))) {
            f.author.clear();
        }
        let favs = self.settings.favorites.clone();
        let mut mods: Vec<ModCard> = all
            .iter()
            .filter(|m| f.group.is_empty() || m.group.as_deref() == Some(f.group.as_str()))
            .filter(|m| {
                f.slot.is_empty()
                    || m.tags.iter().any(|t| (if t.as_ref() == "arm" { "arms" } else { t.as_ref() }) == f.slot)
            })
            .filter(|m| f.author.is_empty() || m.authors.iter().any(|a| a.to_lowercase() == f.author.to_lowercase()))
            .filter(|m| !f.installed_only || self.is_installed(m))
            .filter(|m| !f.fav_only || favs.contains(&format!("{}|{}", m.cat_id, m.name)))
            .filter(|m| f.tags.iter().all(|t| m.tags.iter().any(|x| x.as_ref() == t)))
            .cloned()
            .collect();
        let by_hero = cat_id.as_deref() == Some("heroes");
        let cat_grouped = cat_id.as_deref().and_then(|id| self.catalog.category(id)).is_some_and(|c| c.grouped);
        let default_sort = f.sort.is_empty() || f.sort == "default";
        let grouped = (cat_grouped || by_hero) && f.group.is_empty() && !back_heroes && default_sort;
        match f.sort.as_str() {
            "date" => mods.sort_by(|a, b| b.date.total_cmp(&a.date)),
            "popular" => mods.sort_by_key(|m| std::cmp::Reverse(self.downloads.of(m))),
            "name" => mods.sort_by_key(|m| m.name.to_lowercase()),
            "name-desc" => mods.sort_by_key(|m| std::cmp::Reverse(m.name.to_lowercase())),
            // screens.ts:220: hero groups A-Z with ungrouped mods last
            _ if grouped && by_hero => mods.sort_by(|a, b| {
                a.group
                    .as_deref()
                    .unwrap_or("")
                    .is_empty()
                    .cmp(&b.group.as_deref().unwrap_or("").is_empty())
                    .then_with(|| a.group.as_deref().unwrap_or("").to_lowercase().cmp(&b.group.as_deref().unwrap_or("").to_lowercase()))
            }),
            _ => {}
        }
        let leads = self.grid_leads(key, cat_id.as_deref(), cx);
        let (cols, card_w) = self.grid_geometry(window);
        // a search counts the tools it found among its results
        self.list_leads = if key == "search" { leads.len() } else { 0 };
        let grid_rows = build_list_rows(leads, &mods, grouped, cols);
        let empty = grid_rows.is_empty();
        // a new list, or the same one in other columns, is measured afresh, from the top when it
        // is another list
        let sig = format!(
            "{key}|{}|{title}|{}|{cols}|{}|{}|{}",
            cat_id.as_deref().unwrap_or(""),
            mods.len(),
            grid_rows.len(),
            usize::from(grouped),
            mods.first().map_or("", |m| m.name.as_ref())
        );
        let items = 1 + if empty { 1 } else { grid_rows.len() };
        let state = match &self.cat.list {
            Some((was, st)) if *was == sig => st.clone(),
            Some((was, st)) => {
                let same_list = was.split('|').take(4).eq(sig.split('|').take(4));
                st.reset(items);
                if !same_list {
                    st.scroll_to(gpui::ListOffset { item_ix: 0, offset_in_item: px(0.) });
                }
                st.clone()
            }
            None => gpui::ListState::new(items, gpui::ListAlignment::Top, px(600.)),
        };
        self.cat.list = Some((sig, state.clone()));
        self.cat.rows = grid_rows;
        self.list_mods = mods;
        self.list_head = Some(ListHead { key, title, cat_id, all, back_heroes, author_page });

        let list = gpui::list(
            state,
            cx.processor(move |this, ix: usize, _window, cx| {
                if ix == 0 {
                    return div().pt(px(22.)).px(px(26.)).child(this.list_head(cx)).into_any_element();
                }
                if this.cat.rows.is_empty() {
                    let has_filters = !this.cat.author.is_empty()
                        || !this.cat.group.is_empty()
                        || !this.cat.slot.is_empty()
                        || this.cat.installed_only
                        || this.cat.fav_only
                        || !this.cat.tags.is_empty();
                    if this.category.as_deref() == Some("favorites") && !has_filters && this.query.is_empty() {
                        return div()
                            .w_full()
                            .py(px(48.))
                            .flex()
                            .justify_center()
                            .text_color(muted())
                            .child(L!("Здесь пусто — жми на сердечко у мода в каталоге"))
                            .into_any_element();
                    }
                    let clear = |this: &mut Self, cx: &mut Context<Self>| {
                        this.clear_filters();
                        this.search_input.update(cx, |i, cx| i.set_text("", cx));
                    };
                    return nothing_found("emptyReset", has_filters, clear, cx).into_any_element();
                }
                let row_ix = ix - 1;
                let Some(row) = this.cat.rows.get(row_ix).cloned() else { return div().into_any_element() };
                let last = row_ix + 1 >= this.cat.rows.len();
                match row {
                    // catalog.css `.group-title`: 15px Exo 2 bold primary with hairline rule to the right
                    ListRow::GroupTitle(label) => div()
                        .px(px(26.))
                        .pt(px(12.))
                        .pb(px(GAP))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .font_family(HEAD)
                        .text_size(px(15.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(primary())
                        .child(crate::words::catalog_label(&label))
                        .child(div().flex_1().h(px(1.)).bg(border()))
                        .into_any_element(),
                    ListRow::Cards(items_row) => {
                        let count = items_row.len();
                        let mut cards: Vec<AnyElement> = items_row
                            .into_iter()
                            .enumerate()
                            .map(|(ci, item)| match item {
                                GridItem::Lead(lead) => this.lead_card(&lead, row_ix * cols + ci, card_w, cx),
                                GridItem::Mod(mi) => match this.list_mods.get(mi).cloned() {
                                    Some(m) => this.mod_card(("m", mi), &m, with_cat, cx).enters(this.cards_in(), mi).w(px(card_w)).flex_none().into_any_element(),
                                    None => div().w(px(card_w)).flex_none().into_any_element(),
                                },
                            })
                            .collect();
                        cards.extend((count..cols).map(|_| div().w(px(card_w)).flex_none().into_any_element()));
                        div().px(px(26.)).pb(px(if last { 90. } else { GAP })).flex().gap(px(GAP)).children(cards).into_any_element()
                    }
                }
            }),
        )
        .flex_1();
        div().flex_1().min_w_0().flex().flex_col().child(list).into_any_element()
    }

    /// The list's title and toolbar, from what list_screen left for them.
    fn list_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(ListHead { key, title, cat_id, all, back_heroes, author_page }) = self.list_head.take() else { return div().into_any_element() };
        let mut f = self.cat.clone();
        if !all.iter().any(|m| m.authors.iter().any(|a| same_name(a, &f.author))) {
            f.author.clear();
        }
        let count = self.list_mods.len() + self.list_leads;
        let tag_map = cat_id.as_deref().and_then(|c| self.catalog.tag_labels.get(c));
        // the authors, groups, slots and tags this list has (screens.ts, tags.ts)
        let mut authors: Vec<(String, usize)> = vec![];
        for m in &all {
            for a in &m.authors {
                match authors.iter_mut().find(|(x, _)| x.to_lowercase() == a.to_lowercase()) {
                    Some((_, n)) => *n += 1,
                    None => authors.push((a.clone(), 1)),
                }
            }
        }
        authors.sort_by_key(|a| a.0.to_lowercase());
        let is_heroes = cat_id.as_deref() == Some("heroes");
        let mut groups: Vec<String> = vec![];
        if cat_id.is_some() && !back_heroes {
            for m in &all {
                if let Some(g) = m.group.as_deref().filter(|s| !s.is_empty())
                    && !groups.iter().any(|x| x == g)
                {
                    groups.push(g.to_string());
                }
            }
            if is_heroes || cat_id.as_deref() == Some("hero-items") {
                groups.sort_by_key(|g| g.to_lowercase());
            }
        }
        let mut slots: Vec<String> = vec![];
        for m in &all {
            for t in m.tags.iter().filter(|t| SLOT_TAGS.contains(&t.as_ref())) {
                let canon = if t.as_ref() == "arm" { "arms" } else { t.as_ref() };
                if !slots.iter().any(|x| x == canon) {
                    slots.push(canon.to_string());
                }
            }
        }
        slots.sort_by_key(|s| tag_label_with(tag_map, s).to_lowercase());
        let mut tags: Vec<(String, usize)> = vec![];
        for m in &all {
            for t in m.tags.iter().filter(|t| !SLOT_TAGS.contains(&t.as_ref())) {
                match tags.iter_mut().find(|(x, _)| x == t.as_ref()) {
                    Some((_, n)) => *n += 1,
                    None => tags.push((t.to_string(), 1)),
                }
            }
        }
        tags.sort_by_key(|a| std::cmp::Reverse(a.1));

        let sort = self.dropdown(
            "sortSelect",
            "sort",
            if f.sort.is_empty() { "default" } else { &f.sort },
            None,
            None,
            SORTS.iter().map(|(v, l)| Choice { value: v.to_string(), label: crate::i18n::tr(l) }).collect(),
            |this, v, _| {
                this.kept.set(kept::SORT, json!(v));
                this.cat.sort = v;
            },
            cx,
        );
        let group_drop = (!groups.is_empty()).then(|| {
            let cid = cat_id.as_deref().unwrap_or("");
            let first = if is_heroes { L!("Все герои") } else { group_dropdown_label(cid) };
            let ic = if is_heroes || cid == "hero-items" { "person" } else { cat_icon(cid) };
            let disp = if is_heroes && !f.group.is_empty() { Some(L!("Герой: {0}", crate::words::catalog_label(&f.group))) } else { None };
            self.dropdown(
                "groupSelect",
                ic,
                &f.group,
                Some(first),
                disp,
                groups.iter().map(|g| Choice { value: g.clone(), label: crate::words::catalog_label(g) }).collect(),
                |this, v, _| this.cat.group = v,
                cx,
            )
        });
        let author = (authors.len() > 1 || !f.author.is_empty()).then(|| {
            self.dropdown(
                "authorSelect",
                "brush",
                &f.author,
                Some(L!("Все авторы")),
                (!f.author.is_empty()).then(|| L!("Автор: {0}", f.author)),
                authors.iter().map(|(a, n)| Choice { value: a.clone(), label: format!("{a} ({n})") }).collect(),
                |this, v, _| this.pick_author(v),
                cx,
            )
        });
        let slot_label = |s: &str| tag_label_with(tag_map, s);
        let slot_drop = (!slots.is_empty()).then(|| {
            self.dropdown(
                "slotSelect",
                "checkroom",
                &f.slot,
                Some(L!("Все слоты")),
                (!f.slot.is_empty()).then(|| L!("Слот: {0}", slot_label(&f.slot))),
                slots.iter().map(|s| Choice { value: s.clone(), label: slot_label(s) }).collect(),
                |this, v, _| this.cat.slot = v,
                cx,
            )
        });
        let show_what = group_drop.is_some() || author.is_some() || slot_drop.is_some();
        let installable = all.iter().any(ModCard::can_be_installed);
        let show_fav = key != "favorites";
        let show_mine = installable || show_fav;
        let mut active: Vec<(String, u8)> = vec![];
        if !f.group.is_empty() {
            let lbl = if is_heroes { L!("Герой: {0}", crate::words::catalog_label(&f.group)) } else { crate::words::catalog_label(&f.group) };
            active.push((lbl, 3));
        }
        if !f.author.is_empty() {
            active.push((L!("Автор: {0}", f.author), 0));
        }
        if !f.slot.is_empty() {
            active.push((L!("Слот: {0}", slot_label(&f.slot)), 4));
        }
        if f.installed_only {
            active.push((L!("Установленные"), 1));
        }
        if f.fav_only {
            active.push((L!("Избранное"), 2));
        }
        let any_on = !active.is_empty() || !f.tags.is_empty();
        let narrowed = any_on || back_heroes || !self.query.trim().is_empty();

        let bar = toolbar()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(sort)
                    .when(show_what, |d| d.child(sep()).children(group_drop).children(author).children(slot_drop))
                    .when(show_mine, |d| {
                        d.child(sep())
                            .when(installable, |d| {
                                d.child(fchip("installedChip", Some("check_circle"), L!("Установленные"), f.installed_only).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.cat.installed_only = !this.cat.installed_only;
                                        cx.notify();
                                    },
                                )))
                            })
                            .when(show_fav, |d| {
                                d.child(fchip("favChip", Some("favorite"), L!("Избранное"), f.fav_only).on_click(cx.listener(|this, _, _, cx| {
                                    this.cat.fav_only = !this.cat.fav_only;
                                    cx.notify();
                                })))
                            })
                    })
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap_3()
                            .when(is_heroes, |d| d.child(self.hero_layout_toggle(cx)))
                            // filters.ts narrowed: a count only once something narrows the list
                            .when(narrowed, |d| d.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(faint())
                                    .child(format!("{count} {}", plural(count as i64, "результат", "результата", "результатов"))),
                            )),
                    ),
            )
            .when(any_on, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .mt(px(11.))
                        .pt(px(11.))
                        .border_t_1()
                        .border_color(border())
                        .children(active.into_iter().map(|(label, which)| {
                            fchip(("off", which as usize), None, label, true)
                                .child(icon("close", 14.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match which {
                                        0 => this.pick_author(String::new()),
                                        1 => this.cat.installed_only = false,
                                        2 => this.cat.fav_only = false,
                                        3 => this.cat.group.clear(),
                                        _ => this.cat.slot.clear(),
                                    }
                                    cx.notify();
                                }))
                        }))
                        .child(super::home::ghost_button("clearFilters", Some(("filter_alt_off", None)), L!("Сбросить всё")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.clear_filters();
                                cx.notify();
                            }),
                        )),
                )
            })
            .when(!tags.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .mt(px(11.))
                        .pt(px(11.))
                        .border_t_1()
                        .border_color(border())
                        .children(tags.into_iter().map(|(t, _)| {
                            let on = f.tags.contains(&t);
                            fchip(SharedString::from(format!("tag-{t}")), None, tag_label_with(tag_map, &t), on).on_click(cx.listener(move |this, _, _, cx| {
                                if !this.cat.tags.remove(&t) {
                                    this.cat.tags.insert(t.clone());
                                }
                                cx.notify();
                            }))
                        })),
                )
            });

        let header = if let Some((ref name, ref meta)) = author_page {
            self.author_header(name, meta, cx)
        } else {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.))
                .mb_4()
                .when(back_heroes, |d| {
                    d.child(super::home::ghost_button("heroBack", Some(("arrow_back", None)), L!("Все герои")).on_click(cx.listener(|this, _, _, cx| {
                        this.cat.hero.clear();
                        cx.notify();
                    })))
                })
                .when(self.cat.all_recent, |d| {
                    d.child(super::home::ghost_button("homeBack", Some(("arrow_back", None)), L!("Все категории")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.cat.all_recent = false;
                            cx.notify();
                        },
                    )))
                })
                .child(view_title(title.clone()))
        };

        self.list_head = Some(ListHead { key, title, cat_id, all, back_heroes, author_page });
        div().child(header).child(bar).mb(px(18.)).into_any_element()
    }

    fn hero_layout_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.cat.hero_list || !self.cat.hero.is_empty();
        seg_group()
            .child(seg_button("layoutGrid", "grid_view", L!("Сеткой героев"), !list, Part::First).on_click(cx.listener(|this, _, _, cx| {
                this.kept.set(kept::HERO_LIST, json!(false));
                this.cat.hero_list = false;
                this.cat.hero.clear();
                cx.notify();
            })))
            .child(div().w(px(1.)).bg(border()))
            .child(seg_button("layoutList", "view_agenda", L!("Все моды списком"), list, Part::Last).on_click(cx.listener(|this, _, _, cx| {
                this.kept.set(kept::HERO_LIST, json!(true));
                this.cat.hero_list = true;
                this.items_ui.typing.clear();
                this.cat.hero.clear();
                cx.notify();
            })))
    }

    /// catalog/screen/HeroGrid.tsx: one tile per hero, A-Z, its count and a tick when something
    /// of it is installed; the mods that name no hero stay in the list.
    /// catalog/screen/HeroGrid.tsx: every hero, the game's four columns of upright portraits when
    /// the game says who is which attribute, else one A-Z grid of wide tiles with a mod's picture
    /// standing in.
    fn catalog_heroes(&mut self, title: String, mods: Vec<ModCard>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // the attributes and portraits come out of the game's item table
        if self.items.is_none() && !self.items_loading && self.dota_path.is_some() {
            self.load_items(cx);
        }
        let mut heroes: Vec<(String, Vec<ModCard>)> = vec![];
        for m in mods {
            let h = m.group.clone().unwrap_or_default();
            match heroes.iter_mut().find(|(x, _)| *x == h) {
                Some((_, l)) => l.push(m),
                None => heroes.push((h, vec![m])),
            }
        }
        // A-Z, the mods that name no hero last
        heroes.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        let ids: Vec<(Option<String>, &'static str)> = heroes
            .iter()
            .map(|(h, _)| {
                let id = self.items.as_ref().filter(|_| !h.is_empty()).and_then(|d| crate::items_data::hero_id_of(h, d));
                let attr = id
                    .as_ref()
                    .and_then(|id| self.items.as_ref()?.attrs.get(id))
                    .and_then(|a| ["str", "agi", "int", "all"].into_iter().find(|x| x == a))
                    .unwrap_or("other");
                (id, attr)
            })
            .collect();
        // a set of his out of "Hero items" counts too: there the group is the hero
        let sets = self.catalog.category("hero-items").map(|c| &c.mods[..]).unwrap_or_default();
        let sets_on: HashSet<String> = sets.iter().filter(|m| self.is_worn(m)).filter_map(|m| m.group.clone()).collect();
        let flat = ids.iter().all(|(_, a)| *a == "other");
        let tiles: Vec<HeroTile> = heroes
            .into_iter()
            .zip(ids)
            .filter(|((h, _), _)| flat || !h.is_empty())
            .map(|((hero, list), (id, attr))| HeroTile {
                installed: list.iter().any(|m| self.is_worn(m)) || sets_on.contains(&hero),
                held: false,
                art: list[0].preview.clone().or_else(|| list[0].styles.first().and_then(|s| s.preview.clone())),
                count: list.len(),
                found: self.items_ui.typing.found(id.as_deref().unwrap_or_default(), &hero),
                hero,
                id,
                attr,
            })
            .collect();
        let count = self.items_ui.typing.count(&tiles);
        let body = if flat { self.hero_flat(tiles, window, cx) } else { self.hero_columns(tiles, window, cx) };
        let page = div()
            .id("heroes")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(90.))
                    .child(div().mb_4().child(view_title(title)))
                    .child(
                        toolbar().child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(self.hero_layout_toggle(cx))
                                .child(div().ml_1().text_size(px(12.)).text_color(faint()).child(count)),
                        ),
                    )
                    .child(body),
            );
        div().relative().flex_1().min_w_0().h_full().child(page).children(self.items_ui.typing.letters()).into_any_element()
    }

    /// `.hero-tile`'s entrance, quicker than a card's: there are over a hundred.
    fn hero_tiles_in(&self) -> CardIn {
        CardIn { step_ms: 12., dur_ms: 350., most: 40, ..self.motion.page.cards() }
    }

    /// `.hero-grid`: wide tiles, minmax(132px, 1fr), the count in the corner and the name under.
    fn hero_flat(&mut self, tiles: Vec<HeroTile>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let avail = f32::from(window.viewport_size().width) - crate::panels::rail_w() - 6. - 52. - 9.;
        let cols = (((avail + 8.) / (132. + 8.)).floor() as u16).max(1);
        let entrance = self.hero_tiles_in();
        let tiles: Vec<AnyElement> = tiles
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let picture = match self.hero_named(&t, cx) {
                    Some(p) => crate::cover_of(Some(p), gpui::Corners::all(px(RADIUS_SM - 1.))),
                    None => self.cover_in(t.art.as_deref(), RADIUS_SM - 1., cx),
                };
                let name = if t.hero.is_empty() { L!("Прочее") } else { t.hero.clone() };
                hero_tile_frame(&t, 16. / 9., RADIUS_SM, false)
                    .when(t.found == Some(false), |d| d.opacity(0.25))
                    .when(t.found == Some(true), |d| d.border_color(rgba(FOUND << 8 | 0xff)))
                    // row after row aslant: one by one, all past the fortieth came at once
                    .enters(entrance, i / cols as usize * 2 + i % cols as usize)
                    .child(div().absolute().size_full().child(picture))
                    .child(
                        div()
                            .absolute()
                            .top(px(4.))
                            .right(px(4.))
                            .min_w(px(20.))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded_full()
                            .bg(rgba(0x00000099))
                            .text_color(white())
                            .text_size(px(10.5))
                            .line_height(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .flex()
                            .justify_center()
                            .child(t.count.to_string()),
                    )
                    .when(t.installed, |d| d.child(div().absolute().top(px(4.)).left(px(4.)).child(icon_filled("check_circle", 16.).text_color(installed_c()))))
                    .child(hero_name(name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.items_ui.typing.clear();
                        this.cat.hero = t.hero.clone();
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        div().grid().grid_cols(cols).gap_2().children(tiles).into_any_element()
    }

    /// The portrait of a hero the item table does not name, once that table is in or is known not to be.
    fn hero_named(&mut self, t: &HeroTile, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if t.id.is_some() || t.hero.is_empty() || self.items_loading || self.dota_path.is_none() {
            return None;
        }
        self.portrait_by_name(&t.hero, cx)
    }

    /// `.hub-columns`: strength, agility, intelligence, universal side by side (two across under
    /// 1100 px), five upright portraits a row; the rest across the width.
    fn hero_columns(&mut self, tiles: Vec<HeroTile>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.hero_columns_with(tiles, window, cx, |this, t, cx| {
            this.items_ui.typing.clear();
            this.cat.hero = t.hero.clone();
            cx.notify();
        })
    }

    /// The same columns for any page: `pick` is a tile's click (the Items hub opens the hero).
    pub(super) fn hero_columns_with(
        &mut self,
        tiles: Vec<HeroTile>,
        window: &mut Window,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Self, &HeroTile, &mut Context<Self>) + Clone + 'static,
    ) -> AnyElement {
        let names = [("str", L!("Сила"), "strength"), ("agi", L!("Ловкость"), "agility"), ("int", L!("Интеллект"), "intelligence"), ("all", L!("Универсальные"), "all"), ("other", L!("Другие"), "")];
        let wide = f32::from(window.viewport_size().width) > 1100.;
        let entrance = self.hero_tiles_in();
        let choosing = self.match_ui.choosing;
        let mut groups: Vec<AnyElement> = vec![];
        let mut other: Option<AnyElement> = None;
        let size = window.viewport_size();
        let rows = |attr: &str, across: usize| tiles.iter().filter(|t| t.attr == attr).count().div_ceil(across);
        let most = rows("str", 6).max(rows("agi", 6)).max(rows("int", 6)).max(rows("all", 4));
        let page_w = f32::from(size.width) - crate::panels::rail_w() - 6. - 52. - 9.;
        let page_w = if wide { page_w.min(wall_width(f32::from(size.height), most)) } else { page_w };
        for (attr, title, sign) in names {
            let group: Vec<&HeroTile> = tiles.iter().filter(|t| t.attr == attr).collect();
            if group.is_empty() {
                continue;
            }
            // the game's own line: six heroes across and four of the last kind, in one row of kinds
            let across: usize = if wide && attr == "all" { 4 } else { 6 };
            let span = (across as f32) * HERO_W + (across as f32 - 1.) * HERO_GAP;
            let tile_w = page_w * if wide { HERO_W / LINE } else { 0.48 * HERO_W / span };
            let sign = (!sign.is_empty()).then(|| self.interface_picture(&format!("primary_attribute_icons/primary_attribute_icon_{sign}_psd.vtex"), cx)).flatten();
            let cells: Vec<AnyElement> = group
                .into_iter()
                .enumerate()
                // counted anew in every group, so that all of them come in side by side
                .map(|(i, t)| {
                    let face = t.id.clone().unwrap_or_default();
                    let pic = match t.id.as_deref() {
                        Some(id) => self.hero_faces.still(id).or_else(|| self.portrait(id, cx)),
                        None => self.hero_named(t, cx),
                    };
                    let edge = (i % across == across - 1 && (attr == "all" || !wide && attr == "agi")).then_some(35. + tile_w / 2.);
                    let card = self.hero_card(&face, &t.hero, pic.clone(), tile_w, edge);
                    let art = match pic {
                        Some(p) if t.found == Some(false) => crate::grey_cover_of(Some(p), gpui::Corners::all(px(HERO_ROUND))),
                        Some(p) => crate::cover_of(Some(p), gpui::Corners::all(px(HERO_ROUND))),
                        // no portrait in the game: the first of the hero's own mods stands in
                        None if t.id.is_none() && t.art.is_some() => self.cover_in(t.art.as_deref(), RADIUS_XS - 1., cx),
                        None => div().size_full().flex().items_center().justify_center().text_color(faint()).child(icon("person", 28.)).into_any_element(),
                    };
                    let picked = HeroTile { hero: t.hero.clone(), id: t.id.clone(), attr: t.attr, count: t.count, installed: t.installed, held: t.held, art: None, found: None };
                    let pick = pick.clone();
                    hero_tile_frame(t, HERO_W / HERO_H, HERO_ROUND, choosing)
                        .when(!t.installed && !choosing, |d| d.border_color(gpui::transparent_black()))
                        .enters(entrance, i)
                        .when(t.installed, |d| {
                            // builder.css `.hub-tile.held`: the same frame and tick gone grey
                            let held = mix(installed_c(), 0.28, alpha(faint(), 0.3));
                            d.border_2().border_color(if t.held { held } else { alpha(installed_c(), 0.7) })
                        })
                        .child(div().absolute().size_full().child(art))
                        .when(t.installed, |d| d.child(div().absolute().top(px(1.)).left(px(1.)).child(icon_filled("check_circle", 16.).text_color(if t.held { super::items::held_colour() } else { installed_c() }))))
                        .when(t.found == Some(false), |d| d.opacity(0.5))
                        .when(t.found == Some(true), |d| {
                            // HeroCardSelected: the light goes up and down again in 0.8 s
                            let pulse = gpui::Animation::new(std::time::Duration::from_millis(800)).repeat().with_max_fps(30.);
                            let light = div().absolute().top_0().left_0().size_full().bg(gpui::rgba(0xffffffff));
                            let light = light.with_animation(SharedString::from(format!("found-{}", t.hero)), pulse, |d, k| d.opacity(0.28 * (1. - (2. * k - 1.).abs())));
                            let ring = |alpha: u32, blur: f32| gpui::BoxShadow { spread_radius: px(4.), blur_radius: px(blur), ..shadow_of(gpui::rgba(FOUND << 8 | alpha), 0., 0., 0.) };
                            d.shadow(vec![ring(0x88, 8.), ring(0xff, 0.)]).child(light)
                        })
                        .child(card)
                        .on_hover(cx.listener(move |this, on: &bool, _, cx| this.hero_hovered(&face, *on, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| pick(this, &picked, cx)))
                        .into_any_element()
                })
                .collect();
            let mut rows: Vec<gpui::Div> = vec![];
            for (i, cell) in cells.into_iter().enumerate() {
                if i % across == 0 {
                    rows.push(div().flex().w_full().gap(relative(HERO_GAP / span)).pb(relative(HERO_GAP / span)));
                }
                let row = rows.pop().expect("a row was begun");
                rows.push(row.child(div().flex_none().w(relative(HERO_W / span)).child(cell)));
            }
            let section = div()
                .flex()
                .flex_col()
                .flex_none()
                .w(relative(if wide { span / LINE } else { 0.48 }))
                .child(
                    div()
                        .mb(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .font_family(HEAD)
                        .text_size(px(TEXT_BASE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().size(px(17.)).flex_none().children(sign.map(|p| gpui::img(p).size_full())))
                        .child(spaced(&title.to_uppercase())),
                )
                .children(rows)
                .into_any_element();
            if attr == "other" {
                other = Some(section);
            } else {
                groups.push(section);
            }
        }
        div()
            .w_full()
            .when(wide, |d| d.max_w(px(page_w)).mx_auto())
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(div().flex().flex_wrap().items_start().justify_between().gap_y(px(24.)).children(groups))
            .children(other)
            .into_any_element()
    }

    pub fn search_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let found = self.shown(self.search_results.clone());
        let title = L!("Поиск: «{0}»", self.query);
        self.list_screen("search", title, None, found, true, false, None, window, cx)
    }
}

/// What stands over and under the wall of heroes: the bars of the window, the search, the kinds' names.
const WALL_AROUND: f32 = 300.;
/// Up to this width the portraits fill the page whatever its height: smaller ones are hard to tell apart.
const WALL_LEAST: f32 = 1200.;

/// How wide the wall may be in a window this high: a wide screen gets every row at once, not
/// portraits so large that the last rows are under its edge (Discord, 2026-12-30).
fn wall_width(window_h: f32, rows: usize) -> f32 {
    let row = (HERO_H + HERO_GAP) / LINE;
    ((window_h - WALL_AROUND) / (rows.max(1) as f32 * row)).max(WALL_LEAST)
}

/// The game's grid of heroes (Dota's Heroes page at 1440 lines): a portrait, what is between two of
/// them, and what is between two kinds. Only their proportions count, the line takes the page's width.
const HERO_W: f32 = 66.;
const HERO_H: f32 = 115.;
const HERO_GAP: f32 = 12.;
const KIND_GAP: f32 = 36.;
const HERO_ROUND: f32 = 2.;
const LINE: f32 = 22. * HERO_W + 18. * HERO_GAP + 3. * KIND_GAP;
/// The ring round a hero found by typing.
const FOUND: u32 = 0x00f0ff;

/// Capitals set apart, as the game's headings are: GPUI has no letter spacing.
fn spaced(word: &str) -> gpui::Div {
    div().flex().gap(px(2.)).children(word.chars().map(|c| div().child(c.to_string())))
}

/// One hero of the heroes' grid (catalog/screen/model.ts HeroTileModel).
pub(super) struct HeroTile {
    pub hero: String,
    pub id: Option<String>,
    pub attr: &'static str,
    pub count: usize,
    pub installed: bool,
    /// what is on is kept out of the game by match mode
    pub held: bool,
    pub art: Option<String>,
    /// whether his name is the one being typed; None while nothing is
    pub found: Option<bool>,
}

/// `.hero-tile`: the frame both grids share, glowing under the pointer; brighter while the hero to
/// play is picked (`.hub-columns.choosing`), when every portrait is a button.
fn hero_tile_frame(t: &HeroTile, ratio: f32, radius: f32, choosing: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(format!("hero-{}", t.hero)))
        .named(|| Mark::new(format!("hero:{}", t.hero)))
        .relative()
        .w_full()
        .aspect_ratio(ratio)
        .rounded(px(radius))
        .overflow_hidden()
        .border_1()
        .border_color(match (t.installed, choosing) {
            (true, _) => mix(installed_c(), 0.55, border()),
            (_, true) => alpha(primary(), 0.55),
            _ => border(),
        })
        .bg(bg_elev())
        .cursor_pointer()
        .hover(move |s| {
            let glow = if choosing { 0.55 } else { 0.30 };
            s.border_color(primary()).shadow(vec![shadow_of(alpha(primary(), glow), 0., 8., 24.)])
        })
}

/// `.hero-name`: white on a dark fade at the tile's foot.
fn hero_name(name: String) -> gpui::Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .pt(px(14.))
        .px(px(7.))
        .pb(px(4.))
        .bg(linear_gradient(0., linear_color_stop(rgba(0x000000d9), 0.), linear_color_stop(rgba(0x00000000), 1.)))
        .text_size(px(11.5))
        .line_height(relative_h(1.2))
        .font_weight(FontWeight::BOLD)
        .text_color(white())
        .truncate()
        .child(crate::words::catalog_label(&name))
}

fn relative_h(r: f32) -> gpui::DefiniteLength {
    gpui::relative(r)
}

fn installed_c() -> gpui::Rgba {
    crate::theme::installed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_low_window_gets_every_row_of_heroes() {
        let fits = |w: f32, rows: usize| rows as f32 * (HERO_H + HERO_GAP) * w / LINE;
        let wall = wall_width(1392., 6);
        assert!(wall < 3300., "narrower than a 3440 window's page: {wall}");
        assert!(fits(wall, 6) <= 1392. - WALL_AROUND + 1.);
        assert!(wall_width(1032., 6) > 1613., "a Full HD window keeps its portraits");
    }

    #[test]
    fn recent_bar_hides_when_content_fits_and_tracks_scroll_offset() {
        assert_eq!(recent_bar_geometry(800., 700., 0.), None);
        let (left0, w) = recent_bar_geometry(800., 2000., 0.).unwrap();
        assert_eq!(left0, 0.);
        assert!((w - 320.).abs() < 0.1);
        // scrolled all the way to the right (max_x = 1200)
        let (left_end, _) = recent_bar_geometry(800., 2000., -1200.).unwrap();
        assert!((left_end - (800. - w)).abs() < 0.1);
        assert_eq!(recent_strip_w(0), 0.);
        assert_eq!(recent_strip_w(3), 3. * 240. + 2. * 13.);
        // dragging track edges maps to 0 and max_x
        assert_eq!(recent_scroll_from_part(0., 800., 2000.), 0.);
        assert!((recent_scroll_from_part(1., 800., 2000.) - 1200.).abs() < 0.1);
    }

    #[test]
    fn grouped_rows_insert_titles_and_ungrouped_share_first_row_with_leads() {
        let m = |name: &str, group: Option<&str>| ModCard { name: name.to_string().into(), group: group.map(str::to_string), ..Default::default() };
        let leads = vec![LeadCard::Cursor { installed: false }];
        let mods = vec![m("A", Some("Axe")), m("B", Some("Axe")), m("C", Some("Bane")), m("D", None)];

        let flat = build_list_rows(leads.clone(), &mods, false, 3);
        assert_eq!(flat.len(), 2);
        assert!(matches!(&flat[0], ListRow::Cards(c) if c.len() == 3 && matches!(c[0], GridItem::Lead(_))));
        assert!(matches!(&flat[1], ListRow::Cards(c) if c.len() == 2));

        let grouped = build_list_rows(leads, &mods, true, 2);
        // [lead row], Title("Axe"), [A, B], Title("Bane"), [C], Title("Прочее"), [D]
        assert_eq!(grouped.len(), 7);
        assert!(matches!(&grouped[0], ListRow::Cards(c) if c.len() == 1 && matches!(c[0], GridItem::Lead(_))));
        assert!(matches!(&grouped[1], ListRow::GroupTitle(t) if t == "Axe"));
        assert!(matches!(&grouped[3], ListRow::GroupTitle(t) if t == "Bane"));
        assert!(matches!(&grouped[5], ListRow::GroupTitle(t) if t == &L!("Прочее")));
    }

    #[test]
    fn author_mods_collects_across_categories_deduplicates_and_sorts_newest() {
        let mut cat = CatalogData::default();
        cat.categories.push(crate::data::Category {
            id: "heroes".into(),
            label: "Heroes".into(),
            preview: None,
            grouped: false,
            mods: vec![
                ModCard { name: "Old".into(), cat_id: "heroes".into(), authors: vec!["Dark".into()], date: 10., ..Default::default() },
                ModCard { name: "Adult".into(), cat_id: "heroes".into(), authors: vec!["Dark".into()], tags: vec!["adult".into()], date: 30., ..Default::default() },
            ],
        });
        cat.categories.push(crate::data::Category {
            id: "huds".into(),
            label: "HUD".into(),
            preview: None,
            grouped: false,
            mods: vec![
                ModCard { name: "New".into(), cat_id: "huds".into(), authors: vec!["dark".into()], date: 20., ..Default::default() },
                ModCard { name: "old".into(), cat_id: "huds".into(), authors: vec!["Dark".into()], date: 5., ..Default::default() },
            ],
        });
        let list = author_mods(&cat, "Dark", false);
        assert_eq!(list.iter().map(|m| m.name.as_ref()).collect::<Vec<_>>(), vec!["New", "Old"]);
        assert_eq!(author_mods(&cat, "Dark", true).len(), 3);
    }

    #[test]
    fn background_lead_search_matches_word_beginnings() {
        assert!(background_lead_search("свой фон"));
        assert!(background_lead_search("Wallpaper"));
        assert!(!background_lead_search("телефон"));
        assert!(!background_lead_search("фо"));
    }
}
