//! The catalog (renderer/views/catalog/, catalog/screen/, catalog/rail/, styles/catalog.css): the
//! rail of categories down the left; the front page of what arrived lately and every category as
//! a picture; a category's toolbar and grid of cards; Heroes as a grid of heroes first.

use std::collections::{HashMap, HashSet};

use gpui::{div, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, AnyElement, Context, FontWeight, ScrollDelta, ScrollHandle, SharedString, Window};

use super::card::tag_label_with;
use super::widgets::{view_title, fchip, seg_button, seg_group, sep, toolbar, Choice};
use super::RAIL_W;
use crate::motion::{CardIn, Enters};
use crate::data::ModCard;
use crate::i18n::plural;
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::words::{cat_icon, RAIL_SECTIONS, SLOT_TAGS};
use crate::{Shell, Status, L};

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
}

/// What a list's first row (its title and toolbar) is drawn from.
pub struct ListHead {
    key: &'static str,
    title: String,
    cat_id: Option<String>,
    all: Vec<ModCard>,
    back_heroes: bool,
}

impl CatalogView {
    fn reset(&mut self) {
        let folded = std::mem::take(&mut self.folded);
        let hero_list = self.hero_list;
        let list = self.list.take();
        let recent_scroll = self.recent_scroll.clone();
        let picked_styles = std::mem::take(&mut self.picked_styles);
        *self = CatalogView { folded, hero_list, list, recent_scroll, picked_styles, ..Default::default() };
    }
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

// `.view-title`

impl Shell {
    pub fn catalog_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = if matches!(self.status, Status::Loading) && self.catalog.categories.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(muted())
                .child(L!("Загрузка каталога…"))
                .into_any_element()
        } else if !self.query.is_empty() {
            self.search_grid(window, cx)
        } else if self.cat.all_recent {
            let mods = self.shown(self.catalog.recent.clone());
            self.list_screen("recent", L!("Недавно добавленные"), None, mods, true, false, window, cx)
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
                    self.list_screen("favorites", L!("Избранное"), None, mods, true, false, window, cx)
                }
                Some(id) => self.category_screen(&id, window, cx),
            }
        };
        div().flex_1().flex().min_w_0().child(self.rail(cx)).child(div().id("gripRail").w(px(6.)).h_full().flex_none().hover(|s| s.bg(primary_dim()))).child(main)
    }

    /// The mods browsing shows: without the adult ones until the user said yes (core/adult.ts).
    fn shown(&self, mods: Vec<ModCard>) -> Vec<ModCard> {
        if self.settings.show_adult { mods } else { mods.into_iter().filter(|m| !m.adult()).collect() }
    }

    fn open_category(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        // Rail.tsx: a category picked from elsewhere opens its section
        if let Some((section, _)) = RAIL_SECTIONS.iter().find(|(_, ids)| id.as_deref().is_some_and(|id| ids.contains(&id)))
            && self.cat.folded.remove(*section)
        {
            self.motion.folds.pressed(section);
        }
        self.category = id;
        self.cat.reset();
        self.open_dropdown = None;
        // a category picked is the end of a search
        self.search_input.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// `#catRail` (catalog/rail/Rail.tsx)
    fn rail(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = if self.cat.all_recent { None } else { self.category.clone() };
        // how far down the next row is drawn, and the active one: the highlight is one for the whole
        // rail and travels between them
        let mut y = RAIL_TOP;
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
                .py(px(7.))
                .rounded_full()
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .when(on, |d| d.text_color(primary()))
                .when(!on, |d| d.text_color(muted()).hover(|s| s.bg(surface()).text_color(text())))
                .child(icon(ic, 17.).text_color(if fav { rgba(0xff6b8aff) } else if on { primary() } else { faint() }))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when_some(count.filter(|n| *n > 0), |d, n| d.child(div().text_size(px(10.5)).text_color(faint()).child(n.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| this.open_category(target.clone(), cx)))
        };
        let mut rail = div()
            .id("catRail")
            .w(px(RAIL_W))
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
            pill = Some(y + RAIL_ROW);
        }
        y += 2. * RAIL_ROW;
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
                    .child(div().ml_auto().child(icon(if folded { "chevron_right" } else { "expand_more" }, 16.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.motion.folds.pressed(&key);
                        if !this.cat.folded.remove(&key) {
                            this.cat.folded.insert(key.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            y += RAIL_HEAD;
            let open = self.motion.folds.open(section, folded);
            if open > 0. {
                let height = present.len() as f32 * RAIL_ROW * open;
                if let Some(at) = present.iter().position(|(id, _)| active.as_deref() == Some(id)).filter(|_| open == 1.) {
                    pill = Some(y + at as f32 * RAIL_ROW);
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
                        .shadow(vec![shadow_of(alpha(primary(), 0.15), 0., 0., 16.)]),
                );
            }
            None => self.motion.pill.gone(),
        }
        rail.children(rows)
    }

    /// Columns of a grid in the space left of the rail, and a card's width there.
    fn grid_geometry(&self, window: &Window) -> (usize, f32) {
        let avail = f32::from(window.viewport_size().width) - RAIL_W - 6. - 52. - 9.;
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
        let est_view_w = (f32::from(window.viewport_size().width) - RAIL_W - 6. - 52.).max(1.);
        let measured_view_w = f32::from(self.cat.recent_scroll.bounds().size.width);
        let view_w = if measured_view_w > 1. { measured_view_w } else { est_view_w };
        let est_content_w = if recent_count > 0 {
            recent_count as f32 * 240. + (recent_count - 1) as f32 * 13. + 16.
        } else {
            0.
        };
        let measured_max_x = f32::from(self.cat.recent_scroll.max_offset().x);
        let content_w = if measured_max_x > 1. { view_w + measured_max_x } else { est_content_w };
        let cur_x = f32::from(self.cat.recent_scroll.offset().x);
        let bar_geom = recent_bar_geometry(view_w, content_w, cur_x);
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
                        .absolute()
                        .top_0()
                        .left(px(thumb_left))
                        .w(px(thumb_w))
                        .h_full()
                        .rounded(px(5.))
                        .bg(rgba(0xffffff1a))
                        .hover(|s| s.bg(rgba(0xffffff2e))),
                )
                .child(self.pad("recent-scroll", cx, move |this, [x, _], _done, _| {
                    let measured_vw = f32::from(this.cat.recent_scroll.bounds().size.width);
                    let vw = if measured_vw > 1. { measured_vw } else { view_w };
                    let mx = f32::from(this.cat.recent_scroll.max_offset().x);
                    let cw = if mx > 1. { vw + mx } else { content_w };
                    let target = recent_scroll_from_part(x, vw, cw);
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
                                .w_full()
                                .overflow_x_scroll()
                                .track_scroll(&recent_scroll)
                                .on_scroll(cx.listener(move |this, ev: &gpui::ScrollEvent, _, cx| {
                                    let (dx, dy) = match ev.delta {
                                        ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
                                        ScrollDelta::Lines(l) => (l.x * (100. / 3.), l.y * (100. / 3.)),
                                    };
                                    let max_x = f32::from(this.cat.recent_scroll.max_offset().x).max((content_w - view_w).max(0.));
                                    if max_x <= 0.5 {
                                        return;
                                    }
                                    let horiz = dx.abs() >= dy.abs() && dx != 0.;
                                    let delta = if horiz { dx } else { dy };
                                    if delta == 0. {
                                        return;
                                    }
                                    let cur = f32::from(this.cat.recent_scroll.offset().x);
                                    let next = (cur + delta).clamp(-max_x, 0.);
                                    if (next - cur).abs() > 0.01 {
                                        this.cat.recent_scroll.set_offset(point(px(next), px(0.)));
                                        cx.stop_propagation();
                                        cx.notify();
                                    } else if horiz {
                                        cx.stop_propagation();
                                    }
                                }))
                                .pt(px(10.))
                                .pb(px(16.))
                                .px(px(8.))
                                .mx(px(-8.))
                                .mt(px(-10.))
                                .when(recent_bar.is_none(), |d| d.mb(px(18.)))
                                .child(div().flex().gap(px(13.)).children(cards)),
                        )
                        .children(recent_bar)
                    })
                    .child(super::home::section_h("apps", L!("Категории")))
                    .child(div().grid().grid_cols(cols as u16).gap(px(GAP)).children(tiles)),
            )
    }

    fn category_screen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(cat) = self.catalog.category(id) else { return div().into_any_element() };
        let (label, mods) = (cat.label.to_string(), cat.mods.clone());
        let mods = self.shown(mods);
        // Heroes opens on the heroes themselves, until a hero or the list is picked
        if id == "heroes" && self.cat.hero.is_empty() && !self.cat.hero_list {
            return self.catalog_heroes(label, mods, window, cx);
        }
        let back_heroes = id == "heroes" && !self.cat.hero.is_empty();
        let mods: Vec<ModCard> = if back_heroes { mods.into_iter().filter(|m| m.group.as_deref() == Some(&self.cat.hero)).collect() } else { mods };
        let title = if back_heroes { self.cat.hero.clone() } else { label };
        self.list_screen("cat", title, Some(id.to_string()), mods, false, back_heroes, window, cx)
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let f = self.cat.clone();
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
        match f.sort.as_str() {
            "date" => mods.sort_by(|a, b| b.date.total_cmp(&a.date)),
            "popular" => mods.sort_by_key(|m| std::cmp::Reverse(self.downloads.of(m))),
            "name" => mods.sort_by_key(|m| m.name.to_lowercase()),
            "name-desc" => mods.sort_by_key(|m| std::cmp::Reverse(m.name.to_lowercase())),
            _ => {}
        }
        let (cols, card_w) = self.grid_geometry(window);
        let rows = mods.len().div_ceil(cols);
        let empty = mods.is_empty();
        // a new list, or the same one in other columns, is measured afresh, from the top when it
        // is another list
        let sig = format!("{key}|{}|{title}|{}|{cols}|{}", cat_id.as_deref().unwrap_or(""), mods.len(), mods.first().map_or("", |m| m.name.as_ref()));
        let items = 1 + if empty { 1 } else { rows };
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
        self.list_mods = mods;
        self.list_head = Some(ListHead { key, title, cat_id, all, back_heroes });

        let list = gpui::list(
            state,
            cx.processor(move |this, ix: usize, _window, cx| {
                if ix == 0 {
                    let lead = (key == "search" && super::creator_extra::creator_lead(&this.query)).then(|| this.creator_lead_card(card_w, cx));
                    return div().pt(px(22.)).px(px(26.)).child(this.list_head(cx)).children(lead.map(|c| div().mt(px(14.)).child(c))).into_any_element();
                }
                if this.list_mods.is_empty() {
                    let has_filters = !this.cat.author.is_empty()
                        || !this.cat.group.is_empty()
                        || !this.cat.slot.is_empty()
                        || this.cat.installed_only
                        || this.cat.fav_only
                        || !this.cat.tags.is_empty();
                    return div()
                        .py(px(48.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .text_color(muted())
                        .child(L!("Ничего не найдено — сбрось фильтры"))
                        .when(has_filters, |d| {
                            d.child(
                                super::home::ghost_button("emptyReset", Some(("filter_alt_off", None)), L!("Сбросить фильтры")).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.cat.author.clear();
                                        this.cat.group.clear();
                                        this.cat.slot.clear();
                                        this.cat.installed_only = false;
                                        this.cat.fav_only = false;
                                        this.cat.tags.clear();
                                        cx.notify();
                                    }),
                                ),
                            )
                        })
                        .into_any_element();
                }
                let row = ix - 1;
                let start = row * cols;
                let end = (start + cols).min(this.list_mods.len());
                let shown: Vec<ModCard> = this.list_mods[start..end].to_vec();
                let mut cards: Vec<AnyElement> = shown
                    .iter()
                    .enumerate()
                    .map(|(i, m)| this.mod_card(("m", start + i), m, with_cat, cx).enters(this.cards_in(), start + i).w(px(card_w)).flex_none().into_any_element())
                    .collect();
                cards.extend((end..start + cols).map(|_| div().w(px(card_w)).flex_none().into_any_element()));
                let last = end >= this.list_mods.len();
                div().px(px(26.)).pb(px(if last { 90. } else { GAP })).flex().gap(px(GAP)).children(cards).into_any_element()
            }),
        )
        .flex_1();
        div().flex_1().min_w_0().flex().flex_col().child(list).into_any_element()
    }

    /// The list's title and toolbar, from what list_screen left for them.
    fn list_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(ListHead { key, title, cat_id, all, back_heroes }) = self.list_head.take() else { return div().into_any_element() };
        let f = self.cat.clone();
        let count = self.list_mods.len();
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
            |this, v, _| this.cat.sort = v,
            cx,
        );
        let group_drop = (!groups.is_empty()).then(|| {
            let cid = cat_id.as_deref().unwrap_or("");
            let first = if is_heroes { L!("Все герои") } else { group_dropdown_label(cid) };
            let ic = if is_heroes || cid == "hero-items" { "person" } else { cat_icon(cid) };
            let disp = if is_heroes && !f.group.is_empty() { Some(L!("Герой: {0}", f.group)) } else { None };
            self.dropdown(
                "groupSelect",
                ic,
                &f.group,
                Some(first),
                disp,
                groups.iter().map(|g| Choice { value: g.clone(), label: g.clone() }).collect(),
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
                |this, v, _| this.cat.author = v,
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
            let lbl = if is_heroes { L!("Герой: {0}", f.group) } else { f.group.clone() };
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
                                        0 => this.cat.author.clear(),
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
                                this.cat.author.clear();
                                this.cat.group.clear();
                                this.cat.slot.clear();
                                this.cat.installed_only = false;
                                this.cat.fav_only = false;
                                this.cat.tags.clear();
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

        let header = div()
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
            .child(view_title(title.clone()));

        self.list_head = Some(ListHead { key, title, cat_id, all, back_heroes });
        div().child(header).child(bar).mb(px(18.)).into_any_element()
    }

    fn hero_layout_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.cat.hero_list || !self.cat.hero.is_empty();
        seg_group()
            .child(seg_button("layoutGrid", "grid_view", L!("Сеткой героев"), !list).on_click(cx.listener(|this, _, _, cx| {
                this.cat.hero_list = false;
                this.cat.hero.clear();
                cx.notify();
            })))
            .child(div().w(px(1.)).bg(border()))
            .child(seg_button("layoutList", "view_agenda", L!("Все моды списком"), list).on_click(cx.listener(|this, _, _, cx| {
                this.cat.hero_list = true;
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
        let fold = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let q = fold(&self.hero_query);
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
        let flat = ids.iter().all(|(_, a)| *a == "other");
        let tiles: Vec<HeroTile> = heroes
            .into_iter()
            .zip(ids)
            .filter(|((h, _), _)| flat || !h.is_empty())
            .filter(|((h, _), _)| q.is_empty() || fold(h).contains(&q))
            .map(|((hero, list), (id, attr))| HeroTile {
                installed: list.iter().any(|m| self.is_installed(m)),
                held: false,
                art: list[0].preview.clone().or_else(|| list[0].styles.first().and_then(|s| s.preview.clone())),
                count: list.len(),
                hero,
                id,
                attr,
            })
            .collect();
        let empty = tiles.is_empty();
        let body = if flat { self.hero_flat(tiles, window, cx) } else { self.hero_columns(tiles, window, cx) };
        div()
            .id("heroes")
            .flex_1()
            .min_w_0()
            .h_full()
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
                                .child(
                                    div()
                                        .w(px(240.))
                                        .h(px(32.))
                                        .px(px(12.))
                                        .flex()
                                        .items_center()
                                        .gap(px(7.))
                                        .rounded_full()
                                        .bg(surface())
                                        .border_1()
                                        .border_color(border())
                                        .child(icon("search", 16.).text_color(faint()))
                                        .child(div().flex_1().min_w_0().text_size(px(13.)).child(self.hero_input.clone())),
                                )
                                .child(self.hero_layout_toggle(cx)),
                        ),
                    )
                    .when(empty, |d| d.child(div().py(px(48.)).flex().justify_center().text_color(muted()).child(L!("Ничего не найдено"))))
                    .when(!empty, |d| d.child(body)),
            )
            .into_any_element()
    }

    /// `.hero-tile`'s entrance, quicker than a card's: there are over a hundred.
    fn hero_tiles_in(&self) -> CardIn {
        CardIn { step_ms: 12., dur_ms: 350., most: 40, ..self.motion.page.cards() }
    }

    /// `.hero-grid`: wide tiles, minmax(132px, 1fr), the count in the corner and the name under.
    fn hero_flat(&mut self, tiles: Vec<HeroTile>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let avail = f32::from(window.viewport_size().width) - RAIL_W - 6. - 52. - 9.;
        let cols = (((avail + 8.) / (132. + 8.)).floor() as u16).max(1);
        let entrance = self.hero_tiles_in();
        let tiles: Vec<AnyElement> = tiles
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let picture = self.cover_in(t.art.as_deref(), RADIUS_SM - 1., cx);
                let name = if t.hero.is_empty() { L!("Прочее") } else { t.hero.clone() };
                hero_tile_frame(&t, 16. / 9., RADIUS_SM, false)
                    .enters(entrance, i)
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
                    .child(hero_name(name, false))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cat.hero = t.hero.clone();
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        div().grid().grid_cols(cols).gap_2().children(tiles).into_any_element()
    }

    /// `.hub-columns`: strength, agility, intelligence, universal side by side (two across under
    /// 1100 px), five upright portraits a row, the name on hover; the rest across the width.
    fn hero_columns(&mut self, tiles: Vec<HeroTile>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.hero_columns_with(tiles, window, cx, |this, t, cx| {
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
        let names = [("str", L!("Сила"), 0xe5533d), ("agi", L!("Ловкость"), 0x3fcf54), ("int", L!("Интеллект"), 0x34b4e6), ("all", L!("Универсальные"), 0xb98cf3), ("other", L!("Другие"), 0)];
        let wide = f32::from(window.viewport_size().width) > 1100.;
        let entrance = self.hero_tiles_in();
        let mut drawn = 0;
        let choosing = self.match_ui.choosing;
        let mut groups: Vec<AnyElement> = vec![];
        let mut other: Option<AnyElement> = None;
        for (attr, title, colour) in names {
            let group: Vec<&HeroTile> = tiles.iter().filter(|t| t.attr == attr).collect();
            if group.is_empty() {
                continue;
            }
            let dot = if colour == 0 { faint() } else { rgba((colour << 8) | 0xff) };
            let count = group.len();
            let cells: Vec<AnyElement> = group
                .into_iter()
                .map(|t| {
                    let pic = t.id.as_deref().and_then(|id| self.portrait(id, cx));
                    let art = match pic {
                        Some(p) => crate::cover_of(Some(p), gpui::Corners::all(px(RADIUS_XS - 1.))),
                        None => div().size_full().flex().items_center().justify_center().text_color(faint()).child(icon("person", 28.)).into_any_element(),
                    };
                    let picked = HeroTile { hero: t.hero.clone(), id: t.id.clone(), attr: t.attr, count: t.count, installed: t.installed, held: t.held, art: None };
                    let pick = pick.clone();
                    let group = SharedString::from(format!("hub-{}", t.hero));
                    let i = drawn;
                    drawn += 1;
                    hero_tile_frame(t, 2. / 3., RADIUS_XS, choosing)
                        .enters(entrance, i)
                        .group(group.clone())
                        .when(t.installed, |d| {
                            // builder.css `.hub-tile.held`: the same frame and tick gone grey
                            let held = mix(installed_c(), 0.28, alpha(faint(), 0.3));
                            d.border_2().border_color(if t.held { held } else { alpha(installed_c(), 0.7) })
                        })
                        .child(div().absolute().size_full().child(art))
                        .when(t.installed, |d| d.child(div().absolute().top(px(1.)).left(px(1.)).child(icon_filled("check_circle", 16.).text_color(if t.held { super::items::held_colour() } else { installed_c() }))))
                        .child(hero_name(t.hero.clone(), true).invisible().group_hover(group, |s| s.visible()))
                        .on_click(cx.listener(move |this, _, _, cx| pick(this, &picked, cx)))
                        .into_any_element()
                })
                .collect();
            let section = div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .mb_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(HEAD)
                        .text_size(px(TEXT_BASE))
                        .font_weight(FontWeight::BOLD)
                        .child(div().size(px(12.)).flex_none().rounded_full().bg(dot).shadow(vec![shadow_of(alpha(dot, 0.6), 0., 0., 8.)]))
                        .child(title)
                        .child(div().font_family(FONT).text_size(px(TEXT_XS)).font_weight(FontWeight::MEDIUM).text_color(faint()).child(count.to_string())),
                )
                .child(div().grid().grid_cols(5).gap_1().children(cells))
                .into_any_element();
            if attr == "other" {
                other = Some(section);
            } else {
                groups.push(section);
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(div().grid().grid_cols(if wide { 4 } else { 2 }).gap(px(24.)).children(groups))
            .children(other)
            .into_any_element()
    }

    pub fn search_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let found = self.shown(self.search_results.clone());
        let title = L!("Поиск: «{0}»", self.query);
        self.list_screen("search", title, None, found, true, false, window, cx)
    }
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
}

/// `.hero-tile`: the frame both grids share, glowing under the pointer; brighter while the hero to
/// play is picked (`.hub-columns.choosing`), when every portrait is a button.
fn hero_tile_frame(t: &HeroTile, ratio: f32, radius: f32, choosing: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(format!("hero-{}", t.hero)))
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

/// `.hero-name`: white on a dark fade at the tile's foot; centred and wrapping in the columns.
fn hero_name(name: String, hub: bool) -> gpui::Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .pt(px(if hub { 12. } else { 14. }))
        .px(px(if hub { 4. } else { 7. }))
        .pb(px(4.))
        .bg(linear_gradient(0., linear_color_stop(rgba(0x000000d9), 0.), linear_color_stop(rgba(0x00000000), 1.)))
        .text_size(px(if hub { TEXT_XS } else { 11.5 }))
        .line_height(relative_h(1.2))
        .font_weight(FontWeight::BOLD)
        .text_color(white())
        .when(hub, |d| d.text_center())
        .when(!hub, |d| d.truncate())
        .child(name)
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
    fn recent_bar_hides_when_content_fits_and_tracks_scroll_offset() {
        assert_eq!(recent_bar_geometry(800., 700., 0.), None);
        let (left0, w) = recent_bar_geometry(800., 2000., 0.).unwrap();
        assert_eq!(left0, 0.);
        assert!((w - 320.).abs() < 0.1);
        // scrolled all the way to the right (max_x = 1200)
        let (left_end, _) = recent_bar_geometry(800., 2000., -1200.).unwrap();
        assert!((left_end - (800. - w)).abs() < 0.1);
        // dragging track edges maps to 0 and max_x
        assert_eq!(recent_scroll_from_part(0., 800., 2000.), 0.);
        assert!((recent_scroll_from_part(1., 800., 2000.) - 1200.).abs() < 0.1);
    }
}
