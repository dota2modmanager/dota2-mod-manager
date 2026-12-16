//! `.card`: one mod in a grid (renderer/catalog/card/ModCard.tsx, styles/catalog.css). The picture
//! on top with what the mod changes on it and its looks as dots, then the name, and under it the
//! category where the list mixes them, the author and how many have it.

use gpui::{div, prelude::*, px, Context, FontWeight, SharedString, Stateful, Div};

use crate::data::{format_count, ModCard};
use crate::icons::icon;
use crate::theme::*;
use crate::words::{tag_label, SLOT_TAGS};
use crate::{Shell, L};

/// `.mtag`: a word on a picture
pub fn mtag(word: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .flex_shrink(1.)
        .truncate()
        .px(px(10.))
        .py(px(4.))
        .rounded_full()
        .bg(gpui::rgba(0x0e0c14db))
        .border_1()
        .border_color(alpha(primary(), 0.28))
        .text_size(px(10.))
        .line_height(px(12.))
        .font_weight(FontWeight::BOLD)
        .text_color(primary())
        .child(word.into())
}

impl Shell {
    pub fn is_installed(&self, m: &ModCard) -> bool {
        self.installed.iter().any(|i| {
            (i.category_id == m.cat_id && i.catalog_name == m.name.as_ref())
                || (i.pack && i.members.iter().any(|x| x.category_id == m.cat_id && x.name == m.name.as_ref()))
        })
    }

    pub fn mod_card(&mut self, key: impl Into<gpui::ElementId>, m: &ModCard, with_cat: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_in = self.is_installed(m);
        let picture = self.cover_top(m.styles.first().and_then(|s| s.preview.as_deref()).or(m.preview.as_deref()), cx);
        let downloads = self.downloads.of(m);
        let (likes, liked) = self.likes.of(m);
        let looks = m.styles.len().min(5);
        // two chips at most, one when the dots need the room; what a mod does before its slot
        let room = if looks > 2 { 1 } else { 2 };
        let mut tags: Vec<&SharedString> = m.tags.iter().collect();
        tags.sort_by_key(|t| SLOT_TAGS.contains(&t.as_ref()));
        let mut tags: Vec<String> = tags.into_iter().take(room).map(|t| tag_label(t)).collect();
        // ModCard.tsx: the user's own pack says so
        if m.custom {
            tags.insert(0, L!("Свой"));
        }
        let hover_glow = alpha(primary(), 0.18);
        div()
            .id(key.into())
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(if is_in { installed() } else { border() })
            .cursor_pointer()
            .when(is_in, |d| {
                d.shadow(vec![shadow_of(alpha(installed(), 0.30), 0., 0., 20.)])
            })
            .hover(move |s| {
                s.bg(surface_hover())
                    .border_color(if is_in { installed() } else { alpha(primary(), 0.5) })
                    .shadow(vec![
                        shadow_of(shadow_ink(0.55), 0., 14., 40.),
                        shadow_of(hover_glow, 0., 0., 32.),
                    ])
            })
            .on_click({
                let card = m.clone();
                cx.listener(move |this, _, _, cx| this.open_mod(card.clone(), cx))
            })
            // where the card sits, for the mod window to grow out of
            .child({
                let card = m.clone();
                gpui::canvas(move |b, _, _| super::note_card_bounds(&card, b), |_, _, _, _| {}).absolute().size_full()
            })
            .child(
                div()
                    .w_full()
                    .aspect_ratio(16. / 10.)
                    .flex_none()
                    .relative()
                    .overflow_hidden()
                    .rounded_t(px(RADIUS_LG - 1.))
                    .bg(bg_elev())
                    .child(picture)
                    .child(
                        div()
                            .absolute()
                            .bottom(px(8.))
                            .left(px(8.))
                            .right(px(8. + looks as f32 * 23.))
                            .flex()
                            .gap_1()
                            .overflow_hidden()
                            .children(tags.into_iter().map(mtag)),
                    )
                    .when(looks > 0, |d| {
                        d.child(div().absolute().bottom(px(10.)).right(px(8.)).flex().gap(px(6.)).children(
                            m.styles.iter().take(5).enumerate().map(|(i, st)| {
                                div()
                                    .size(px(18.))
                                    .rounded_full()
                                    .bg(st.color.map(gpui::rgb).unwrap_or(gpui::rgb(0x9a9a9a)))
                                    .when(i != 0, |d| d.opacity(0.75))
                                    .when(i == 0, |d| d.border_2().border_color(text()))
                            }),
                        ))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .pt(px(11.))
                    .px(px(14.))
                    .pb(px(13.))
                    .when(is_in, |d| d.bg(alpha(installed(), 0.07)))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.5))
                            .line_height(px(19.))
                            .line_clamp(2)
                            .child(m.name.clone()),
                    )
                    .when(with_cat || !m.author.is_empty() || downloads > 0 || likes > 0, |d| {
                        d.child(
                            div()
                                .mt_auto()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(11.5))
                                .text_color(faint())
                                .when(with_cat, |d| d.child(m.cat_label.clone()))
                                .when(!m.author.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .px(px(10.))
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(surface())
                                            .border_1()
                                            .border_color(border())
                                            .text_size(px(11.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(muted())
                                            .child(icon("person", 12.))
                                            .child(m.author.clone()),
                                    )
                                })
                                // Social.tsx LikeCount: nothing until somebody liked it
                                .when(likes > 0, |d| {
                                    d.child(
                                        div()
                                            .ml_auto()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .when(liked, |d| d.text_color(primary()))
                                            .child(if liked { crate::icons::icon_filled("thumb_up", 13.) } else { icon("thumb_up", 13.) })
                                            .child(format_count(likes)),
                                    )
                                })
                                .when(downloads > 0, |d| {
                                    d.child(
                                        div()
                                            .when(likes == 0, |d| d.ml_auto())
                                            .when(likes > 0, |d| d.ml(px(8.)))
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .child(icon("download", 13.))
                                            .child(format_count(downloads)),
                                    )
                                }),
                        )
                    }),
            )
    }
}
