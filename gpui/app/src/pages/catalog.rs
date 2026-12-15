//! The catalog: the category rail, the front page (recently added, category tiles) and a
//! category's grid of mod cards (renderer/views/catalog.ts, styles/catalog.css).

use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, rgba, uniform_list, AnyElement, Context, FontWeight,
    SharedString, Window,
};

use crate::data::ModCard;
use crate::words::RAIL_SECTIONS;
use crate::theme::*;
use crate::{Shell, Status};

const RAIL_W: f32 = 216.;
const CARD_W: f32 = 236.;
const GAP: f32 = 14.;
const ROW_H: f32 = 252.;

impl Shell {
    pub fn catalog_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = match self.category.clone() {
            _ if matches!(self.status, Status::Loading) && self.catalog.categories.is_empty() => {
                div().flex_1().flex().items_center().justify_center().text_color(faint()).child("Loading the catalog…").into_any_element()
            }
            _ if !self.query.is_empty() => self.search_grid(window, cx),
            None => self.front_page(cx).into_any_element(),
            Some(id) => self.category_grid(&id, window, cx),
        };
        div().flex_1().flex().min_w_0().child(self.rail(cx)).child(main)
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: Option<String>, label: SharedString, cx: &mut Context<Self>| {
            let active = self.category == id;
            let key: SharedString = format!("rail-{}", id.as_deref().unwrap_or("*")).into();
            div()
                .id(key)
                .h(px(32.))
                .px_3()
                .flex()
                .items_center()
                .rounded_lg()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .when(active, |d| d.bg(primary_dim()).text_color(text()).font_weight(FontWeight::SEMIBOLD))
                .when(!active, |d| d.text_color(muted()).hover(|s| s.bg(surface()).text_color(text())))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.category = id.clone();
                    // a category picked is the end of a search
                    this.search_input.update(cx, |input, cx| input.set_text("", cx));
                    cx.notify();
                }))
        };
        let mut rail = div()
            .id("rail")
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .p_2()
            .flex()
            .flex_col()
            .gap(px(2.))
            .border_r_1()
            .border_color(border())
            .child(item(None, "All categories".into(), cx));
        for (section, ids) in RAIL_SECTIONS {
            let present: Vec<_> = ids.iter().filter_map(|id| self.catalog.category(id)).collect();
            if present.is_empty() {
                continue;
            }
            rail = rail.child(
                div()
                    .pt_3()
                    .pb_1()
                    .px_3()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(faint())
                    .child(crate::i18n::tr(section).to_uppercase()),
            );
            for c in present {
                rail = rail.child(item(Some(c.id.clone()), c.label.clone(), cx));
            }
        }
        rail
    }

    /// `.mod-card`: the picture on top, the name, the category under it.
    fn grid_card(&mut self, ix: usize, m: &ModCard, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let picture = self.cover(m.preview.as_deref(), cx);
        div()
            .id(ix)
            .h(px(ROW_H - GAP))
            .flex_none()
            .flex()
            .flex_col()
            .rounded_xl()
            .overflow_hidden()
            .bg(surface())
            .border_1()
            .border_color(border())
            .cursor_pointer()
            .hover(|s| s.border_color(border_strong()).bg(surface_hover()))
            .on_click({
                let card = m.clone();
                cx.listener(move |this, _, _, cx| this.open_mod(card.clone(), cx))
            })
            .child(
                div()
                    .h(px(150.))
                    .w_full()
                    .flex_none()
                    .relative()
                    .overflow_hidden()
                    .child(picture)
                    .child(div().absolute().top_2().right_2().flex().gap_1().children(m.tags.iter().map(|t| {
                        div()
                            .px_2()
                            .rounded_full()
                            .bg(rgba(0x0f0e13cc))
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.clone())
                    }))),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .p_3()
                    .child(div().font_weight(FontWeight::BOLD).line_clamp(2).child(m.name.clone()))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(12.))
                            .text_color(faint())
                            .child(m.cat_label.clone())
                            .child(m.author.clone()),
                    ),
            )
    }

    fn front_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let recent = self.catalog.recent.clone();
        let cards: Vec<_> = recent.iter().enumerate().map(|(i, m)| self.grid_card(i, m, cx).w(px(CARD_W))).collect();

        let tiles: Vec<(String, SharedString, Option<String>)> =
            self.catalog.categories.iter().map(|c| (c.id.clone(), c.label.clone(), c.preview.clone())).collect();
        let tiles: Vec<AnyElement> = tiles
            .into_iter()
            .map(|(id, label, preview)| {
                let picture = self.cover(preview.as_deref(), cx);
                let key: SharedString = format!("tile-{id}").into();
                div()
                    .id(key)
                    .h(px(112.))
                    .relative()
                    .rounded_xl()
                    .overflow_hidden()
                    .border_1()
                    .border_color(border())
                    .cursor_pointer()
                    .hover(|s| s.border_color(border_strong()))
                    .child(div().absolute().size_full().child(picture))
                    .child(
                        div()
                            .absolute()
                            .size_full()
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(rgba(0x0f0e1300), 0.35),
                                linear_color_stop(rgba(0x0f0e13e6), 1.),
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_2()
                            .left_3()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.category = Some(id.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        div()
            .id("front")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                section_title("Recently added")
                    .child(div().text_size(px(13.)).text_color(muted()).child(format!("{} mods in the catalog", self.catalog.total))),
            )
            .child(div().id("recent").w_full().overflow_x_scroll().pb_2().child(div().flex().gap(px(GAP)).children(cards)))
            .child(div().pt_4().child(section_title("Categories")))
            .child(div().grid().grid_cols(5).gap(px(GAP)).children(tiles))
    }

    /// The mods a grid shows: a category's, or what the search found.
    fn grid_mods(&self, source: &Grid) -> &[ModCard] {
        match source {
            Grid::Category(id) => self.catalog.category(id).map_or(&[], |c| c.mods.as_slice()),
            Grid::Search => &self.search_results,
        }
    }

    fn category_grid(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(cat) = self.catalog.category(id) else { return div().into_any_element() };
        let (label, desc) = (cat.label.clone(), cat.desc.clone());
        let count = cat.mods.len();
        self.mod_grid(Grid::Category(id.to_string()), label, format!("{count} mods").into(), desc, window, cx)
    }

    pub fn search_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let n = self.search_results.len();
        let found: SharedString = match n {
            0 => "nothing found".into(),
            1 => "1 mod".into(),
            n => format!("{n} mods").into(),
        };
        let title: SharedString = format!("“{}”", self.query).into();
        self.mod_grid(Grid::Search, title, found, "Names in every category".into(), window, cx)
    }

    fn mod_grid(
        &mut self,
        source: Grid,
        title: SharedString,
        count: SharedString,
        desc: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let width = f32::from(window.viewport_size().width) - RAIL_W - 48.;
        let cols = (((width + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
        let rows = self.grid_mods(&source).len().div_ceil(cols);

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_6()
                    .pt_6()
                    .pb_4()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_3()
                            .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child(title))
                            .child(div().text_color(faint()).child(count)),
                    )
                    .child(div().text_size(px(14.)).text_color(muted()).child(desc)),
            )
            .child(
                uniform_list(
                    "mods",
                    rows,
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        // only the rows on screen, copied out of the borrow
                        let all = this.grid_mods(&source);
                        let total = all.len();
                        let first = (range.start * cols).min(total);
                        let shown: Vec<ModCard> = all[first..(range.end * cols).min(total)].to_vec();
                        range
                            .map(|row| {
                                let start = row * cols;
                                let end = (start + cols).min(total);
                                let mut cards: Vec<_> = (start..end)
                                    .map(|ix| this.grid_card(ix, &shown[ix - first], cx).flex_1().min_w_0().into_any_element())
                                    .collect();
                                // the last row keeps the others' widths
                                cards.extend((end..start + cols).map(|_| div().flex_1().into_any_element()));
                                div().w_full().h(px(ROW_H)).px_6().flex().gap(px(GAP)).children(cards)
                            })
                            .collect()
                    }),
                )
                .flex_1(),
            )
            .into_any_element()
    }
}

/// What a grid of mod cards lists.
#[derive(Clone)]
pub enum Grid {
    Category(String),
    Search,
}
