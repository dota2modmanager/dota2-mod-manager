//! `.card`: one mod in a grid (renderer/catalog/card/ModCard.tsx, ToolMeta.tsx, styles/catalog.css).
//! The picture on top with what the mod changes on it and its looks as dots, then the name, and
//! under it ToolMeta for tools or the category, author, likes and downloads for mods.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, rgba, Context, Div, FontWeight, SharedString, Stateful};

use super::mod_window_info::{fav_key, target_of};
use crate::data::{format_count, ModCard, Style};
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::words::{tag_label, SLOT_TAGS};
use crate::{Shell, L};

/// Media tag visual variant (catalog.css `.mtag`, `.mtag.custom`, `.mtag.soft`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TagStyle {
    Accent,
    Custom,
    Soft,
}

/// catalog/tags.ts tagLabel with optional catalog-provided label map (`TAG_CONFIGS[cat].map`).
pub fn tag_label_with(labels: Option<&HashMap<String, String>>, tag: &str) -> String {
    let canon = if tag == "arm" { "arms" } else { tag };
    let known = tag_label(canon);
    // words::tag_label capitalizes unknown tags; prefer the catalog's own label when present
    if let Some(raw) = labels.and_then(|m| m.get(tag).or_else(|| m.get(canon)))
        && known.eq_ignore_ascii_case(canon)
    {
        let mut c = raw.chars();
        return c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    }
    known
}

/// `.mtag`: a word on a picture (catalog.css:367-382).
pub fn mtag(word: impl Into<SharedString>) -> Div {
    mtag_styled(word, TagStyle::Accent)
}

/// `.mtag` in one of its visual variants (catalog.css:367-382, 680-689; library.css:393).
pub fn mtag_styled(word: impl Into<SharedString>, style: TagStyle) -> Div {
    let base = div()
        .min_w_0()
        .flex_shrink(1.)
        .truncate()
        .rounded_full()
        .text_size(px(10.))
        .line_height(px(12.));
    match style {
        TagStyle::Accent => base
            .px(px(10.))
            .py(px(4.))
            .bg(rgba(0x0e0c14db))
            .border_1()
            .border_color(alpha(primary(), 0.28))
            .font_weight(FontWeight::BOLD)
            .text_color(primary())
            .child(word.into()),
        TagStyle::Custom => base
            .px(px(10.))
            .py(px(4.))
            .bg(rgba(0x0e0c14db))
            .border_1()
            .border_color(rgba(0xfcd34d66))
            .font_weight(FontWeight::BOLD)
            .text_color(warning())
            .child(word.into()),
        TagStyle::Soft => base
            .px(px(8.))
            .py(px(3.))
            .bg(rgba(0x0e0c1499))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted())
            .child(word.into()),
    }
}

/// ModCard.tsx: media chips on the picture's bottom edge, two at most (one when >2 style dots).
pub fn card_media_tags(m: &ModCard, labels: Option<&HashMap<String, String>>) -> Vec<(String, TagStyle)> {
    let looks = m.styles.len().min(5);
    let is_pack = m.is_pack;
    let external = target_of(m.file.as_deref()).is_none() && m.styles.is_empty() && !is_pack && m.cat_id != "tools";
    let badges = usize::from(is_pack) + usize::from(m.custom) + usize::from(external);
    let room = (if looks > 2 { 1usize } else { 2 }).saturating_sub(badges);

    let mut out = vec![];
    if is_pack {
        out.push((L!("Пак").to_uppercase(), TagStyle::Accent));
    }
    if m.custom {
        out.push((L!("Свой").to_uppercase(), TagStyle::Custom));
    }
    if external {
        out.push((L!("Ссылка").to_uppercase(), TagStyle::Accent));
    }
    let mut tags: Vec<&str> = vec![];
    for t in &m.tags {
        let canon = if t.as_ref() == "arm" { "arms" } else { t.as_ref() };
        if !tags.contains(&canon) {
            tags.push(canon);
        }
    }
    tags.sort_by_key(|t| SLOT_TAGS.contains(t));
    for t in tags.into_iter().take(room) {
        out.push((tag_label_with(labels, t), TagStyle::Soft));
    }
    out
}

/// ToolMeta.tsx: what a tool's card says under its name — verb on the left, pills on the right.
/// Each pill is `(text, is_danger)`.
pub fn tool_meta(m: &ModCard, installed: bool) -> (Option<String>, Vec<(String, bool)>) {
    let is_unsafe = m.guide_id.as_deref() == Some("warning");
    let mut pills: Vec<(String, bool)> = vec![];
    if !is_unsafe && m.has_source_code {
        pills.push((L!("Исходники"), false));
    }
    if is_unsafe {
        pills.push((L!("Небезопасно"), true));
    } else if m.has_guide {
        pills.push((L!("Гайд"), false));
    }
    let verb = if installed || pills.len() > 1 || is_unsafe {
        None
    } else if target_of(m.file.as_deref()).is_some() {
        Some(L!("Скачать"))
    } else {
        Some(L!("Открыть"))
    };
    (verb, pills)
}

/// `.card-meta-split .mtag` for ToolMeta pills (catalog.css:454-469).
fn tool_pill(word: String, danger: bool) -> Div {
    let base = div()
        .min_w_0()
        .flex_shrink(1.)
        .truncate()
        .rounded_full()
        .text_size(px(10.))
        .line_height(px(12.));
    if danger {
        base.px(px(10.))
            .py(px(4.))
            .bg(rgba(0xfbbf241c))
            .border_1()
            .border_color(rgba(0xfbbf2459))
            .font_weight(FontWeight::BOLD)
            .text_color(warning())
            .child(word.to_uppercase())
    } else {
        base.px(px(8.))
            .py(px(3.))
            .bg(surface())
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted())
            .child(word)
    }
}

impl Shell {
    pub fn is_installed(&self, m: &ModCard) -> bool {
        self.installed.iter().any(|i| {
            (i.category_id == m.cat_id && i.catalog_name == m.name.as_ref())
                || (i.pack && i.members.iter().any(|x| x.category_id == m.cat_id && x.name == m.name.as_ref()))
        })
    }

    /// catalog/looks.ts styleIndex: the look currently shown on this mod's card.
    pub fn card_style_index(&self, m: &ModCard) -> usize {
        if m.styles.is_empty() {
            return 0;
        }
        let key = fav_key(&m.cat_id, &m.name);
        self.cat.picked_styles.get(&key).copied().filter(|&i| i < m.styles.len()).unwrap_or(0)
    }

    /// catalog/looks.ts lookInstalled: whether the look on show is installed.
    fn look_installed(&self, m: &ModCard, style: Option<&Style>) -> bool {
        match style {
            Some(s) => self.installed_as(m, Some(s.label.as_str())).is_some(),
            None => self.is_installed(m),
        }
    }

    pub fn mod_card(&mut self, key: impl Into<gpui::ElementId>, m: &ModCard, with_cat: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let look = self.card_style_index(m);
        let style = m.styles.get(look);
        let is_in = self.look_installed(m, style);
        let fk = fav_key(&m.cat_id, &m.name);
        let fav = self.settings.favorites.contains(&fk);
        let picture = self.cover_top(style.and_then(|s| s.preview.as_deref()).or(m.preview.as_deref()), cx);
        let downloads = self.downloads.of(m);
        let (likes, liked) = self.likes.of(m);
        let looks = m.styles.len().min(5);
        let tags = card_media_tags(m, self.catalog.tag_labels.get(&m.cat_id));
        let hover_glow = alpha(primary(), 0.18);
        let el_id: gpui::ElementId = key.into();
        let group: SharedString = format!("card-{fk}").into();
        let fav_click = fk.clone();
        let dots: Vec<_> = m
            .styles
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, st)| {
                let active = i == look;
                let dot_key = fk.clone();
                div()
                    .id(SharedString::from(format!("dot-{fk}-{i}")))
                    .size(px(18.))
                    .rounded_full()
                    .bg(st.color.map(gpui::rgb).unwrap_or(gpui::rgb(0x9a9a9a)))
                    .cursor_pointer()
                    .when(!active, |d| d.opacity(0.75).hover(|s| s.opacity(1.)))
                    .when(active, |d| d.border_2().border_color(text()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.cat.picked_styles.insert(dot_key.clone(), i);
                        cx.notify();
                    }))
            })
            .collect();

        let meta_row = if m.cat_id == "tools" {
            let (verb, pills) = tool_meta(m, is_in);
            (verb.is_some() || !pills.is_empty()).then(|| {
                div()
                    .mt_auto()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_size(px(11.5))
                    .text_color(faint())
                    .children(verb)
                    .when(!pills.is_empty(), |d| {
                        d.child(div().flex().gap(px(5.)).min_w_0().children(pills.into_iter().map(|(t, danger)| tool_pill(t, danger))))
                    })
            })
        } else {
            (with_cat || !m.author.is_empty() || downloads > 0 || likes > 0).then(|| {
                let mut row = div().mt_auto().flex().items_center().gap_2().text_size(px(11.5)).text_color(faint());
                if likes == 0 {
                    row = row.flex_wrap();
                }
                row.when(with_cat, |d| d.child(div().min_w_0().truncate().child(m.cat_label.clone())))
                    .when(!m.author.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w_0()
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
                                .child(icon("person", 12.).flex_none())
                                .child(div().min_w_0().truncate().child(m.author.clone())),
                        )
                    })
                    // Social.tsx LikeCount: nothing until somebody liked it
                    .when(likes > 0, |d| {
                        d.child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(3.))
                                .when(liked, |d| d.text_color(primary()))
                                .child(if liked { icon_filled("thumb_up", 13.) } else { icon("thumb_up", 13.) })
                                .child(format_count(likes)),
                        )
                    })
                    .when(downloads > 0, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .when(likes == 0, |d| d.ml_auto())
                                .when(likes > 0, |d| d.ml(px(8.)))
                                .flex()
                                .items_center()
                                .gap(px(3.))
                                .child(icon("download", 13.))
                                .child(format_count(downloads)),
                        )
                    })
            })
        };

        div()
            .id(el_id)
            .group(group.clone())
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(if is_in { installed() } else { border() })
            .cursor_pointer()
            .when(is_in, |d| d.shadow(vec![shadow_of(alpha(installed(), 0.30), 0., 0., 20.)]))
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
                    // ModCard.tsx .fav-btn: always visible when starred, otherwise on card hover
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-{fk}")))
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(rgba(0x0e0c14db))
                            .border_1()
                            .border_color(if fav { rgba(0xfb718573) } else { alpha(primary(), 0.28) })
                            .text_color(if fav { accent() } else { muted() })
                            .cursor_pointer()
                            .when(!fav, |d| d.invisible().group_hover(group, |s| s.visible()))
                            .hover(|s| s.text_color(accent()).bg(rgba(0xfb718538)).border_color(rgba(0xfb718573)))
                            .child(if fav { icon_filled("favorite", 17.) } else { icon("favorite", 17.) })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_fav_key(fav_click.clone(), cx);
                            })),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(px(8.))
                            .left(px(8.))
                            .right(px(8. + looks as f32 * 23.))
                            .flex()
                            .gap_1()
                            .overflow_hidden()
                            .children(tags.into_iter().map(|(w, st)| mtag_styled(w, st))),
                    )
                    .when(looks > 0, |d| {
                        d.child(div().absolute().bottom(px(10.)).right(px(8.)).flex().gap(px(6.)).children(dots))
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
                    .children(meta_row),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_meta_shows_source_and_guide_pills_and_drops_verb_when_crowded() {
        let base = ModCard { cat_id: "tools".into(), file: Some("a.zip".into()), ..Default::default() };
        let (verb, pills) = tool_meta(&base, false);
        assert_eq!(verb, Some(L!("Скачать")));
        assert!(pills.is_empty());

        let one = ModCard { has_source_code: true, ..base.clone() };
        let (verb, pills) = tool_meta(&one, false);
        assert_eq!(verb, Some(L!("Скачать")));
        assert_eq!(pills, vec![(L!("Исходники"), false)]);

        // two pills drop the verb (ToolMeta.tsx)
        let two = ModCard { has_source_code: true, has_guide: true, ..base.clone() };
        let (verb, pills) = tool_meta(&two, false);
        assert_eq!(verb, None);
        assert_eq!(pills, vec![(L!("Исходники"), false), (L!("Гайд"), false)]);

        // warning paints red and drops the verb and other pills
        let warn = ModCard { guide_id: Some("warning".into()), has_source_code: true, has_guide: true, ..base.clone() };
        let (verb, pills) = tool_meta(&warn, false);
        assert_eq!(verb, None);
        assert_eq!(pills, vec![(L!("Небезопасно"), true)]);

        // installed drops the verb
        let (verb, _) = tool_meta(&one, true);
        assert_eq!(verb, None);
    }

    #[test]
    fn card_media_tags_put_badges_first_and_non_slot_tags_before_slots() {
        let m = ModCard {
            cat_id: "hero-items".into(),
            file: Some("x.vpk".into()),
            tags: vec!["weapon".into(), "effects".into(), "sounds".into()],
            ..Default::default()
        };
        let tags = card_media_tags(&m, None);
        assert_eq!(tags, vec![(tag_label("effects"), TagStyle::Soft), (tag_label("sounds"), TagStyle::Soft)]);

        let pack = ModCard { cat_id: "packs".into(), is_pack: true, custom: true, tags: vec!["effects".into()], ..Default::default() };
        let tags = card_media_tags(&pack, None);
        assert_eq!(tags, vec![(L!("Пак").to_uppercase(), TagStyle::Accent), (L!("Свой").to_uppercase(), TagStyle::Custom)]);
    }
}
