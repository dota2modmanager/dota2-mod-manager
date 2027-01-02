//! `.card`: one mod in a grid (renderer/catalog/card/ModCard.tsx, ToolMeta.tsx, styles/catalog.css).
//! The picture on top with what the mod changes on it and its looks as dots, then the name, and
//! under it ToolMeta for tools or the category, author, likes and downloads for mods.

use std::collections::HashMap;

use gpui::{div, prelude::*, px, rgba, Context, Div, FontWeight, SharedString, Stateful};

use super::mod_window_info::{fav_key, target_of};
use super::person::{is_my_author, lookup_key, same_name};
use super::queue::{can_queue, queue_entry};
use crate::feel::Lit;
use crate::data::{format_count, ModCard, Style};
use crate::hands::{Mark, Named};
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::words::{tag_label, SLOT_TAGS};
use crate::{Shell, L};

/// Whether `.card-meta` should allow wrapping: wrap whenever both category and author are shown
/// (preventing category + author + counts from crushing both labels on 190px cards), or when no
/// likes count is present (social.css:42 `.card-meta:has(.like-count) { flex-wrap: nowrap }`).
pub fn meta_wraps(with_cat: bool, has_author: bool, likes: u64) -> bool {
    (with_cat && has_author) || likes == 0
}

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

    /// It is in the library and switched on.
    pub fn is_worn(&self, m: &ModCard) -> bool {
        let named = |cat: &str, name: &str| cat == m.cat_id && name == m.name.as_ref();
        self.installed.iter().filter(|i| i.enabled).any(|i| named(&i.category_id, &i.catalog_name) || i.pack && i.members.iter().any(|x| x.enabled && named(&x.category_id, &x.name)))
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
        let q_entry = (!is_in && can_queue(&self.catalog, m)).then(|| queue_entry(m, look));
        let queued = q_entry.as_ref().is_some_and(|e| self.queue.is_queued(&e.key));
        let picture = self.cover_top(style.and_then(|s| s.preview.as_deref()).or(m.preview.as_deref()), cx);
        let downloads = self.downloads.of(m);
        let (likes, liked) = self.likes.of(m);
        let looks = m.styles.len().min(5);
        let tags = card_media_tags(m, self.catalog.tag_labels.get(&m.cat_id));
        let hover_glow = alpha(primary(), 0.18);
        let el_id: gpui::ElementId = key.into();
        let fav_click = fk.clone();
        // how lit it is by the pointer, by where it stands: the same mod may be on the page twice
        let hot_key = format!("{el_id:?}");
        let hot = crate::feel::hot(&hot_key);
        let hot_glow = palette().glow.filter(|_| hot > 0.);
        let fav_pop = crate::feel::popped(&format!("fav:{fk}"));
        let add_pop = q_entry.as_ref().map_or(1., |e| crate::feel::popped(&format!("queue:{}", e.key)));
        let filled = if queued { add_pop } else { 1. - add_pop };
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
                let has_author = !m.author.is_empty();
                let clickable_author = has_author && m.authors.iter().any(|a| same_name(a, &m.author));
                let author_name = m.author.to_string();
                let mut row = div()
                    .mt_auto()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap_x(px(8.))
                    .gap_y(px(4.))
                    .text_size(px(11.5))
                    .text_color(faint());
                if meta_wraps(with_cat, has_author, likes) {
                    row = row.flex_wrap();
                }
                let counts = (likes > 0 || downloads > 0).then(|| {
                    div()
                        .ml_auto()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        // Social.tsx LikeCount: nothing until somebody liked it
                        .when(likes > 0, |d| {
                            d.child(
                                div()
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
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .child(icon("download", 13.))
                                    .child(format_count(downloads)),
                            )
                        })
                });
                row.when(with_cat, |d| d.child(div().min_w_0().flex_shrink(1.).truncate().child(m.cat_label.clone())))
                    .when(has_author, |d| {
                        let mut chip = div()
                            .id(SharedString::from(format!("auth-{fk}")))
                            .min_w_0()
                            .max_w_full()
                            .flex_shrink(1.)
                            .overflow_hidden()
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
                            .child(div().min_w_0().truncate().child(m.author.clone()));
                        if clickable_author {
                            chip = chip
                                .cursor_pointer()
                                .hover(|s| s.text_color(primary())).lit(gpui::rgba(0), Some(primary()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let has_profile = is_my_author(&this.profile.settings_raw["account"], &author_name)
                                        || this
                                            .profile
                                            .lookup
                                            .get(&lookup_key(&author_name))
                                            .and_then(|(_, p)| p.as_ref())
                                            .is_some();
                                    if has_profile {
                                        this.open_person(author_name.clone(), cx);
                                    } else {
                                        this.open_author_page(author_name.clone(), cx);
                                    }
                                }));
                        }
                        d.child(chip)
                    })
                    .children(counts)
            })
        };

        div()
            .id(el_id)
            .named(|| Mark::new(format!("card:{fk}")).on(is_in))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(if is_in { installed() } else { mix(alpha(primary(), 0.5), hot, border()) })
            .cursor_pointer()
            .on_hover(cx.listener(move |_, on: &bool, _, cx| {
                crate::feel::over(&hot_key, *on);
                cx.notify();
            }))
            // a shadow lies under the whole box, so the lit card has no holes for it to show through
            .bg(if hot > 0. { laid(mix(surface_hover(), hot, surface()), bg_base()) } else { surface() })
            .shadow({
                let mut under = vec![];
                if is_in {
                    under.push(shadow_of(alpha(installed(), 0.30), 0., 0., 20.));
                }
                if hot > 0. {
                    under.push(shadow_of(shadow_ink(0.55 * hot), 0., 14., 40.));
                    match hot_glow {
                        // themes.css: RGB, Plasma and Toxic light the card under the pointer in turns
                        Some(g) => under.extend(crate::theme_fx::turns(g).map(|c| shadow_of(alpha(c, 0.55 * hot), 0., 0., 26.))),
                        None => under.push(shadow_of(alpha(hover_glow, hot), 0., 0., 32.)),
                    }
                }
                under
            })
            .on_click({
                let card = m.clone();
                cx.listener(move |this, _, _, cx| this.open_mod(card.clone(), cx))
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
                    // ModCard.tsx .card-actions: .fav-btn and .card-add share the top-right corner;
                    // without hover only active ones stay, on hover .fav-btn takes right:8 and .card-add shifts to right:44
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
                            .border_color(alpha(primary(), 0.28))
                            .text_color(if fav { heart() } else { muted() })
                            .cursor_pointer()
                            .opacity(if fav { 1. } else { hot })
                            .when(!fav, |d| d.hover(|s| s.text_color(text())))
                            .child(crate::feel::veil(alpha(white(), 0.10), Some(alpha(primary(), 0.5)), None))
                            .when(fav && fav_pop < 1., |d| d.shadow(vec![shadow_of(alpha(heart(), 0.6 * (1. - fav_pop)), 0., 0., 14.)]))
                            .child(if fav { icon_filled("favorite", 17.) } else { icon("favorite", 17.) }.opacity(fav_pop))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_fav_key(fav_click.clone(), cx);
                            })),
                    )
                    .when_some(q_entry, |d, entry| {
                        let add_id = SharedString::from(format!("add-{fk}"));
                        d.child(
                            div()
                                .id(add_id)
                                .absolute()
                                .top(px(8.))
                                .right(px(8. + 36. * if fav { 1. } else { hot }))
                                .size(px(30.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .cursor_pointer()
                                .bg(rgba(0x0e0c14db))
                                .border_color(alpha(primary(), 0.28))
                                .text_color(if queued { on_primary() } else { primary() })
                                .when(!queued, |b| b.opacity(hot).child(crate::feel::veil(primary_dim(), Some(primary()), None)))
                                // the white of a mod in the list comes and goes
                                .when(filled > 0., |b| b.child(div().absolute().top(px(-1.)).left(px(-1.)).size(px(30.)).rounded_full().bg(alpha(primary(), filled))))
                                .child(icon(if queued { "check" } else { "add" }, 18.).opacity(add_pop))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.queue_toggle(entry.clone(), cx);
                                })),
                        )
                    })
                    // catalog.css `.mtag-play`
                    .when_some(m.playable.clone(), |d, url| {
                        let name = m.name.to_string();
                        d.child(
                            div()
                                .id(SharedString::from(format!("play-{fk}")))
                                .named(|| Mark::new(format!("play:{fk}")))
                                .absolute()
                                .top(px(8.))
                                .left(px(8.))
                                .flex()
                                .items_center()
                                .gap_1()
                                .pt(px(5.))
                                .pb(px(5.))
                                .pl(px(8.))
                                .pr(px(11.))
                                .rounded_full()
                                .bg(rgba(0x0e0c14db))
                                .border_1()
                                .border_color(alpha(primary(), 0.35))
                                .text_color(primary())
                                .text_size(px(10.5))
                                .line_height(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .hover(|s| s.text_color(rgba(0xffffffff))).lit(alpha(primary(), 0.35), None)
                                .child(icon("play_arrow", 14.))
                                .child(L!("Превью").to_uppercase())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_clip(url.clone(), name.clone(), window, cx);
                                })),
                        )
                    })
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
                    .min_w_0()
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
                            .line_clamp(2).text_ellipsis()
                            .child(crate::words::catalog_name(&m.name)),
                    )
                    .children(meta_row),
            )
            .children(hot_glow.map(|g| crate::theme_fx::card_light(g, RADIUS_LG - 1., hot)))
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

    #[test]
    fn meta_wraps_when_cat_and_author_combine_or_without_likes() {
        assert!(meta_wraps(true, true, 5));
        assert!(meta_wraps(false, true, 0));
        assert!(!meta_wraps(false, true, 5));
        assert!(!meta_wraps(true, false, 5));
    }
}
