//! What the mod window shows under its picture (renderer/catalog/modal/ModModal.tsx, ModActions.tsx,
//! Creator.tsx, PackList.tsx, SoundList.tsx, MenuPanels.tsx, status.ts; styles/modal.css).

use gpui::{div, prelude::*, px, rgb, rgba, AnyElement, Context, FontWeight, SharedString, Window};

use super::mod_window_info::{
    category_note, clock, creator_of, extra_links, fav_key, fmt_date, is_pack, mod_credits, pack_names, sound_label, sounds_for, state_keys, target_of,
    CreditRole, SoundInfo, Sounds,
};
use super::person::{is_my_author, lookup_key, same_name};
use super::widgets::{btn, check_box, Btn, Size};
use crate::feel::Lit;
use crate::data::{self, ModCard};
use crate::hands::{Mark, Named};
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::{L, Shell};

/// A note line of the window (.modal-note): the box, the words go inside.
fn note_box(warn: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_3()
        .rounded(px(10.))
        .border_1()
        .border_color(if warn { warning() } else { border() })
        .bg(surface())
        .text_size(px(13.))
        .text_color(muted())
}

/// A note line with an icon in front of it.
fn note(ic: &str, warn: bool) -> gpui::Div {
    note_box(warn).child(icon(ic, 18.).flex_none().text_color(if warn { warning() } else { muted() }))
}

/// A section's small heading.
fn heading(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(faint()).child(t.into())
}

/// `.preview-toggle`: the pill over the picture's corner.
fn preview_pill(id: &'static str, ic: &str, words: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .left(px(14.))
        .bottom(px(14.))
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(16.))
        .py(px(8.))
        .rounded_full()
        .bg(rgba(0x0e0c14b8))
        .border_1()
        .border_color(alpha(primary(), 0.30))
        .text_color(primary())
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.bg(alpha(mix(primary(), 0.3, bg_deep()), 0.9)).shadow(vec![shadow_of(alpha(primary(), 0.30), 0., 0., 22.)]))
        .child(icon(ic, 17.))
        .child(words)
}

/// A chip of the window's head (.mod-chip): the category, the group, the pack, the styles.
fn chip(t: impl Into<SharedString>, ic: Option<&str>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px(px(10.))
        .py(px(2.))
        .rounded_full()
        .bg(surface())
        .border_1()
        .border_color(border())
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .children(ic.map(|i| icon(i, 14.)))
        .child(t.into())
}

/// One row of the facts card (.mod-fact): the label on the left, the figure on the right.
fn fact(ic: &str, label: impl Into<SharedString>, value: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .child(icon(ic, 18.).text_color(faint()))
        .child(label.into())
        .child(div().ml_auto().font_weight(FontWeight::SEMIBOLD).text_color(text()).child(value.into()))
}

/// A card of the window (.mod-styles, .mod-facts, .mod-about): a bordered surface.
fn card_box(pad: f32) -> gpui::Div {
    div().flex().flex_col().p(px(pad)).rounded(px(RADIUS_MD)).border_1().border_color(border()).bg(surface())
}

/// A column of the 1.7fr / 1fr grids: it takes its share of the row, whatever its content.
fn fr(d: gpui::Div, grow: f32) -> gpui::Div {
    let mut d = d.flex_1().min_w_0();
    d.style().flex_grow = Some(grow);
    d
}

impl Shell {
    /// The window's page: the head, the picture with its styles, and the lower cards (ModModal.tsx
    /// ModModal). `narrow` is the media query at 860 px, one column.
    pub fn mod_body(&mut self, card: &ModCard, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = self.modal.as_ref() else { return div().into_any_element() };
        let (style_ix, installing) = (m.style, m.installing);
        let style = card.styles.get(style_ix);
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));
        let narrow = vw <= 860.;
        let is_tool = card.cat_id == "tools";
        let raw = self.mod_info.raw.clone();
        let pack = is_pack(raw.as_ref());
        let file = style.and_then(|s| s.file.as_deref()).or(card.file.as_deref());
        let target = target_of(file).map(str::to_string);
        // MM_GPUI_PLAY: a background's clip starts by itself, for checking it without a mouse
        if card.cat_id == "backgrounds"
            && self.off("movies").is_none()
            && !self.mod_info.movie.on
            && matches!(self.mod_info.movie.clip, super::mod_movie::Clip::Idle)
            && std::env::var_os("MM_GPUI_PLAY").is_some()
            && let Some(t) = target.clone()
        {
            self.toggle_movie(t, window, cx);
        }
        // the record's own facts, taken out to keep the borrow short
        let rec = self.open_mod_rec();
        let key = super::mod_window_info::fav_key(&card.cat_id, &card.name);
        let fav = self.settings.favorites.contains(&key);
        let (likes, liked) = self.likes.of(card);
        let downloads = self.downloads.of(card);

        // the head (Head): the category's glyph, the name and where it sits, credits with curator links
        let mut chips = div().flex().flex_wrap().items_center().gap_2().child(chip(card.cat_label.clone(), None));
        if let Some(g) = &card.group {
            chips = chips.child(chip(crate::words::catalog_label(g), None));
        }
        if card.custom {
            chips = chips.child(chip(L!("свой пак"), None));
        }
        if !card.styles.is_empty() {
            chips = chips.child(chip(L!("Стилей: {0}", card.styles.len()), Some("palette")));
        }
        // ui/credit-chips.ts: each credited person as a chip, with the curator's page link beside it
        let credits = mod_credits(raw.as_ref(), card, &self.catalog);
        for (ci, c) in credits.into_iter().enumerate() {
            let role_word = match c.role {
                CreditRole::Modded => Some(L!("моддер")),
                CreditRole::Sender => Some(L!("отправитель")),
                CreditRole::Author => None,
            };
            let here = c.role.opens_in_app();
            let clickable = here || c.href.is_some();
            let mut chip_el = div()
                .id(("modal-credit", ci))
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
                .child(icon(c.role.icon(), 12.))
                .children(role_word.map(|w| div().text_color(faint()).font_weight(FontWeight::MEDIUM).child(w)))
                .child(c.name.clone())
                .when(!here && c.href.is_some(), |d| d.child(icon("open_in_new", 12.)));
            if clickable {
                let name = c.name.clone();
                let href = c.href.clone();
                chip_el = chip_el
                    .cursor_pointer()
                    .hover(|s| s.text_color(primary())).lit(gpui::rgba(0), Some(primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if here {
                            this.close_mod(cx);
                            this.open_person(name.clone(), cx);
                        } else if let Some(u) = href.clone() {
                            this.open_mod_url(u, cx);
                        }
                    }));
            }
            if let Some(href) = c.href.filter(|_| here) {
                let link_btn = div()
                    .id(("modal-credit-link", ci))
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(border())
                    .bg(surface())
                    .text_color(faint())
                    .cursor_pointer()
                    .hover(|s| s.text_color(primary())).lit(gpui::rgba(0), Some(primary()))
                    .child(icon("open_in_new", 12.))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_mod_url(href.clone(), cx)));
                chips = chips.child(div().flex().items_center().gap(px(2.)).child(chip_el).child(link_btn));
            } else {
                chips = chips.child(chip_el);
            }
        }
        let head_text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_family(HEAD)
                    .text_size(px(24.))
                    .line_height(px(27.6))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(crate::words::catalog_name(&card.name)),
            )
            .child(chips);
        let head_icon = div()
            .size(px(52.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS_MD))
            .text_color(primary())
            .bg(primary_dim())
            .border_1()
            .border_color(alpha(primary(), 0.35))
            .child(icon(crate::words::cat_icon(&card.cat_id), 28.));
        // catalog.css .modal-title-row .fav-btn, social.css .like-btn
        let fav_pop = crate::feel::popped(&format!("fav:{}", fav_key(&card.cat_id, &card.name)));
        let mut like_row = div().flex().items_center().gap_2().child(
            div()
                .id("modal-fav")
                .size(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(surface())
                .border_1()
                .border_color(border())
                .cursor_pointer()
                .text_color(if fav { heart() } else { muted() })
                .when(!fav, |d| d.hover(|s| s.text_color(text())))
                .child(crate::feel::veil(surface_hover(), Some(border_strong()), None))
                .when(fav && fav_pop < 1., |d| d.shadow(vec![shadow_of(alpha(heart(), 0.6 * (1. - fav_pop)), 0., 0., 14.)]))
                            .child(if fav { icon_filled("favorite", 19.) } else { icon("favorite", 19.) }.opacity(fav_pop))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_fav_mod(cx))),
        );
        // ModModal.tsx: LikeButton only for non-pack, non-custom mods; count only when > 0
        if self.likes.enabled && !pack && !card.custom {
            like_row = like_row.child(
                div()
                    .id("modal-like")
                    .h(px(34.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded_full()
                    .border_1()
                    .border_color(if liked { alpha(primary(), 0.45) } else { border() })
                    .bg(if liked { primary_dim() } else { surface() })
                    .cursor_pointer()
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if liked { primary() } else { muted() })
                    .hover(|s| s.text_color(primary())).lit(gpui::rgba(0), Some(alpha(primary(), 0.45)))
                    .child(if liked { icon_filled("thumb_up", 18.) } else { icon("thumb_up", 18.) })
                    .when(likes > 0, |d| d.child(data::format_count(likes)))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_like_mod(cx))),
            );
        }

        // the buttons (ModActions.tsx), each 40 high in the head
        let mut acts = div().flex().items_center().gap_2().when(narrow, |d| d.flex_wrap());
        let tall = |b: gpui::Stateful<gpui::Div>| b.h(px(40.)).px(px(24.));
        let open_link = |label: String, cx: &mut Context<Self>| {
            let url = file.map(str::to_string).unwrap_or_default();
            tall(btn("modal-link", Btn::Plain, Size::Md, Some("open_in_new"), label)).on_click(cx.listener(move |this, _, _, cx| this.open_mod_url(url.clone(), cx)))
        };
        let remove = |cx: &mut Context<Self>| {
            tall(btn("modal-remove", Btn::Danger, Size::Md, Some("delete"), L!("Удалить"))).named(|| Mark::new("mod-remove")).on_click(cx.listener(|this, _, window, cx| this.remove_open_mod_ask(window, cx)))
        };
        let install = |label: String, ic: &str, off: bool, cx: &mut Context<Self>| {
            let b = tall(btn("modal-install", Btn::Primary, Size::Md, Some(ic), label)).named(|| Mark::new("mod-install").off(off));
            if off { b.opacity(0.5) } else { b.on_click(cx.listener(|this, _, window, cx| this.install_open_mod(window, cx))) }
        };
        if is_tool {
            if rec.is_some() {
                acts = acts
                    .child(tall(btn("tool-run", Btn::Primary, Size::Md, Some("play_arrow"), L!("Запустить"))).on_click(cx.listener(|this, _, _, cx| this.run_tool_mod(cx))))
                    .child(tall(btn("tool-folder", Btn::Plain, Size::Md, Some("folder_open"), L!("Папка"))).on_click(cx.listener(|this, _, _, cx| this.tool_folder_mod(cx))))
                    .child(remove(cx));
            } else if target.is_some() {
                acts = acts.child(install(if installing { L!("Скачивание…") } else { L!("Скачать") }, "download", installing, cx));
            } else if file.is_some() {
                acts = acts.child(open_link(L!("Открыть сайт"), cx));
            }
        } else if pack {
            let n = raw.as_ref().map(|r| pack_names(r).into_iter().filter(|x| !self.mod_info.pack_excluded.contains(x)).count()).unwrap_or(0);
            acts = acts.child(install(L!("Установить пак ({0})", n), "download", n == 0 || installing, cx));
        } else if target.is_some() {
            if rec.is_some() {
                acts = acts.child(remove(cx));
            } else {
                acts = acts.child(install(if installing { L!("Установка…") } else { L!("Установить") }, "download", installing, cx));
            }
        } else if file.is_some() {
            acts = acts.child(open_link(L!("Открыть ссылку"), cx));
        }
        let head = div()
            .flex()
            .items_center()
            .gap_3()
            .pr(px(48.))
            .when(narrow, |d| d.flex_wrap())
            .child(head_icon)
            .child(head_text)
            .child(div().flex_none().flex().items_center().gap_2().child(like_row).child(acts));

        // the main's side: the looks as a list to pick from (Styles), and the menu's own things
        let has_styles = !card.styles.is_empty();
        let panels = self.mod_info.panels.as_ref().map(|p| {
            // MenuPanels.tsx MenuSwitches: the head, a checkbox row per thing, the note, Apply
            let mut col = div().flex().flex_col().gap_2().p_2().child(
                div().px_1().font_weight(FontWeight::BOLD).child(L!("Главное меню")),
            );
            for (ix, it) in p.items.iter().enumerate() {
                let on = !p.hidden.contains(&it.key);
                let k = it.key.clone();
                // MenuPanels.tsx labelOf: only the tiles are named by the game
                let label = match it.kind.as_str() {
                    "art" => L!("Арт и герои ивента"),
                    "block" => L!("Кнопки ивента внизу"),
                    _ => it.title.clone(),
                };
                col = col.child(
                    div()
                        .id(("panel", ix))
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .rounded(px(RADIUS_SM))
                        .border_1()
                        .border_color(border())
                        .when(on, |d| d.bg(surface()))
                        .cursor_pointer()
                        .text_size(px(TEXT_SM))
                        .text_color(if on { text() } else { muted() })
                        .child(check_box(on, false))
                        .child(div().flex_1().min_w_0().child(label))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu_panel(k.clone(), cx))),
                );
            }
            col.child(div().text_size(px(TEXT_XS)).text_color(faint()).child(L!("Настройка общая для всех фонов меню.")))
                .child(div().flex().child(
                    btn("panels-apply", Btn::Primary, Size::Md, Some(if p.busy { "progress_activity" } else { "check" }), L!("Применить"))
                        .on_click(cx.listener(|this, _, _, cx| this.apply_menu_panels(cx))),
                ))
        });
        let has_side = has_styles || panels.is_some();
        let side = has_side.then(|| {
            let mut side = card_box(12.).gap_2();
            if has_styles {
                side = side.child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .gap_2()
                        .px_1()
                        .child(div().font_weight(FontWeight::BOLD).child(L!("Выбери стиль")))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Стилей: {0}", card.styles.len()))),
                );
                let mut list = div().id("style-list").flex().flex_col().gap_2().p(px(2.)).max_h(px(420f32.min(vh * 0.52))).overflow_y_scroll();
                for (ix, st) in card.styles.iter().enumerate() {
                    let on = ix == style_ix;
                    let tone = st.color.map(rgb).unwrap_or_else(primary);
                    let thumb = match st.preview.as_deref() {
                        Some(p) => div().w(px(72.)).h(px(44.)).flex_none().relative().rounded(px(RADIUS_SM)).overflow_hidden().child(self.cover_in(Some(p), RADIUS_SM, cx)),
                        None => div().w(px(72.)).h(px(44.)).flex_none().rounded(px(RADIUS_SM)).bg(tone),
                    };
                    let label = if st.label.is_empty() { crate::i18n::tr("Обычный") } else { crate::words::catalog_label(&st.label) };
                    list = list.child(
                        div()
                            .id(("style", ix))
                            .flex_none()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_3()
                            .py(px(6.))
                            .pr_3()
                            .pl(px(6.))
                            .rounded(px(RADIUS_MD))
                            .border_1()
                            .border_color(if on { primary() } else { border() })
                            .when(on, |d| d.bg(primary_dim()))
                            .cursor_pointer()
                            .child(thumb)
                            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(label))
                            .when(ix == 0, |d| {
                                d.child(div().flex_none().px_2().rounded_full().text_size(px(TEXT_XS)).text_color(primary()).bg(primary_dim()).child(L!("Основной")))
                            })
                            .child(icon(if on { "radio_button_checked" } else { "radio_button_unchecked" }, 20.).flex_none().text_color(if on { primary() } else { faint() }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(m) = this.modal.as_mut() {
                                    m.style = ix;
                                    // mod-window.ts pickStyle: keep the card behind in step
                                    let k = fav_key(&m.card.cat_id, &m.card.name);
                                    this.cat.picked_styles.insert(k, ix);
                                }
                                crate::sound::stop();
                                // the sounds of another look are another list
                                if !matches!(this.mod_info.sounds, Sounds::Idle) {
                                    this.mod_info.sounds = Sounds::Idle;
                                }
                                cx.notify();
                            })),
                    );
                }
                side = side.child(list);
            }
            side.children(panels)
        });

        // the picture, whole: a HUD's mod is its edges. Its place has its shape
        let picture_rel = style.and_then(|s| s.preview.clone()).or_else(|| card.preview.clone());
        let r = px(RADIUS_MD - 1.);
        let corners = gpui::Corners::all(r);
        // the card's own small one until the large one is read
        let whole = picture_rel.as_deref().and_then(|rel| self.picture_full(rel, cx).or_else(|| self.picture(rel, cx)));
        // a background's clip plays in the picture's place once it has a frame
        let picture = match self.movie_picture(window, r) {
            Some(clip) => clip,
            None => crate::whole_in(whole, corners),
        };
        // a hero's or a world model's mod stands there itself (stage3d.rs), once the window has
        // grown out of its card; until the record is read it may yet be a pack
        let settled = raw.is_some();
        let stage = if settled { self.mod3d_stage(card, (file, pack), picture, window, cx) } else { Err(picture) };
        // the menu's front page over the picture (MenuPanels.tsx MenuStage, menu-panels.css): shapes
        // at the game's places, a tile the pick hides keeps its place and is not drawn
        let menu_stage = self.mod_info.panels.as_ref().map(|p| {
            let shown = |k: &str| !p.hidden.iter().any(|h| h == k);
            let art = p.items.iter().any(|i| i.kind == "art" && shown(&i.key));
            let block = p.items.iter().any(|i| i.kind == "block" && shown(&i.key));
            let shape = |w: f32, h: f32| div().h(px(h)).w(px(w)).rounded(px(2.)).bg(alpha(text(), 0.16));
            let plate = || div().rounded(px(3.)).bg(alpha(bg_deep(), 0.88));
            let mut tiles = div().absolute().right(gpui::relative(0.02)).top(gpui::relative(0.09)).bottom(gpui::relative(0.2)).w(gpui::relative(0.18)).flex().flex_col().gap(px(5.));
            for t in p.items.iter().filter(|i| i.kind == "tile") {
                let on = shown(&t.key);
                tiles = tiles.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .p(px(4.))
                        .rounded(px(3.))
                        .border_1()
                        .when(on, |d| d.border_color(border()).bg(surface_hover()).text_color(text()))
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .text_center()
                        .child(if on { t.title.to_uppercase() } else { String::new() }),
                );
            }
            let mut chrome = div()
                .absolute()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(gpui::relative(0.07))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(26.))
                        .bg(alpha(bg_deep(), 0.92))
                        .children((0..5).map(|_| shape(44., 6.))),
                )
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(0.01))
                        .top(gpui::relative(0.1))
                        .bottom(gpui::relative(0.02))
                        .w(gpui::relative(0.19))
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(plate().h(gpui::relative(0.34)))
                        .child(plate().flex_1().flex().flex_col().gap(px(7.)).p(px(7.)).overflow_hidden().children((0..6).map(|_| shape(9999., 16.).w_full().flex_none()))),
                )
                .child(tiles);
            if block {
                chrome = chrome.child(
                    div()
                        .absolute()
                        .left(gpui::relative(0.27))
                        .right(gpui::relative(0.27))
                        .bottom(gpui::relative(0.1))
                        .h(gpui::relative(0.19))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.))
                        .child(plate().flex_1().w_full().border_1().border_color(border()).flex().gap(px(5.)).p(px(5.)).children((0..3).map(|_| shape(9999., 9999.).flex_1().h_full())))
                        .child(plate().w(gpui::relative(0.44)).h(px(20.)).border_1().border_color(border())),
                );
            }
            chrome = chrome.child(
                div()
                    .absolute()
                    .right(gpui::relative(0.02))
                    .bottom(gpui::relative(0.03))
                    .w(gpui::relative(0.18))
                    .h(gpui::relative(0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.))
                    .bg(mix(primary(), 0.55, bg_deep()))
                    .child(icon("play_arrow", 18.)),
            );
            (art, chrome)
        });
        let mut view = div()
            .relative()
            .min_w_0()
            .rounded(px(RADIUS_MD))
            .overflow_hidden()
            .border_1()
            .border_color(border())
            .bg(bg_elev())
            .child(div().absolute().top_0().left_0().size_full().child(match stage {
                Ok(live) | Err(live) => live,
            }));
        // the clip is watched without the menu over it
        let playing = self.mod_info.movie.on && self.mod_info.movie.failed().is_none();
        if let Some((art, chrome)) = menu_stage.filter(|_| !playing) {
            // the event's art covers the mod's picture in the game, and says so; here it shows through
            if art {
                view = view.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .justify_center()
                        .pt(gpui::relative(0.26))
                        .bg(alpha(bg_deep(), 0.5))
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(text())
                        .child(L!("Фон ивента закрывает мод")),
                );
            }
            view = view.child(chrome);
        }
        // a background's clip: the frame with Play over it (ModModal.tsx preview-toggle), which
        // switches the picture to the clip played in place (mod_movie.rs) and back
        let movies_off = self.off("movies");
        if card.cat_id == "backgrounds"
            && let Some(t) = target.clone()
        {
            if let Some(note) = movies_off {
                view = view.child(div().absolute().left(px(14.)).bottom(px(14.)).child(crate::switches::off_badge(note)));
            } else {
                let on = self.mod_info.movie.on && self.mod_info.movie.failed().is_none();
                if let Some(note) = self.movie_note() {
                    view = view.child(
                        div()
                            .absolute()
                            .right(px(14.))
                            .bottom(px(14.))
                            .px(px(12.))
                            .py(px(6.))
                            .rounded_full()
                            .bg(rgba(0x0e0c14b8))
                            .text_size(px(12.))
                            .text_color(muted())
                            .child(note),
                    );
                }
                view = view.child(
                    preview_pill("movie-open", if on { "image" } else { "play_circle" }, if on { L!("Показать картинку") } else { L!("Смотреть превью") })
                        .on_click(cx.listener(move |this, _, window, cx| this.toggle_movie(t.clone(), window, cx))),
                );
            }
        } else if let Some(url) = card.playable.clone() {
            if let Some(note) = movies_off {
                view = view.child(div().absolute().left(px(14.)).top(px(14.)).child(crate::switches::off_badge(note)));
            } else {
                let name = card.name.to_string();
                view = view.child(// at the top: the foot of a HUD's picture is the HUD
                    preview_pill("previewPlayBtn", "play_circle", L!("Смотреть превью")).bottom_auto().top(px(14.)).on_click(cx.listener(move |this, _, window, cx| {
                    this.open_clip(url.clone(), name.clone(), window, cx);
                })));
            }
        }
        let view = view.w_full().aspect_ratio(crate::PICTURE);
        let main = if narrow {
            div().flex().flex_col().gap_4().child(view).children(side.map(|s| s.w_full()))
        } else if let Some(s) = side {
            // a side longer than the picture does not stretch it
            div().flex().gap_4().child(fr(div().child(view), 1.7)).child(fr(s, 1.).min_w(px(280.)))
        } else {
            div().child(view)
        };

        // what is wrong with the installed copy (status.ts), the reason it would not show first
        let mut about: Vec<AnyElement> = vec![];
        // a catalog pack's members, each kept or dropped for this install (PackList.tsx)
        if let (true, Some(raw)) = (pack, raw.as_ref()) {
            let mut list = div().flex().flex_col().gap_1();
            for (ix, name) in pack_names(raw).into_iter().enumerate() {
                let hit = self.catalog.categories.iter().flat_map(|c| &c.mods).find(|c| c.name.to_lowercase() == name.to_lowercase()).cloned();
                let dropped = self.mod_info.pack_excluded.contains(&name);
                let there = hit.as_ref().is_some_and(|h| self.is_installed(h));
                let sub = match &hit {
                    Some(h) => format!("{}{}", h.cat_label, if there { L!(" · установлен") } else { String::new() }),
                    None => L!("не найден в каталоге"),
                };
                let thumb = match hit.as_ref().and_then(|h| h.preview.clone()) {
                    Some(p) => div().size(px(40.)).flex_none().relative().rounded(px(6.)).overflow_hidden().child(self.cover_in(Some(&p), 6., cx)),
                    None => div().size(px(40.)).flex_none().rounded(px(6.)).bg(surface_hover()),
                };
                let n = name.clone();
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .p_2()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(border())
                        .when(dropped || hit.is_none(), |d| d.opacity(0.5))
                        .child(thumb)
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                                .child(div().text_size(px(12.)).text_color(muted()).child(sub)),
                        )
                        .child(
                            div()
                                .id(("pack-x", ix))
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .cursor_pointer()
                                .lit(surface_hover(), None)
                                .child(icon(if dropped { "add" } else { "close" }, 16.))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_pack_member(n.clone(), cx))),
                        ),
                );
            }
            about.push(list.into_any_element());
            about.push(self.pack_save_row(card.custom, cx));
        }

        // the sounds (SoundList.tsx)
        if sounds_for(&card.cat_id, target.as_deref()) {
            about.push(self.sound_list(cx));
        }
        if !pack && !rec.as_ref().is_some_and(|r| r.pre_patch) {
            let look = style.map(|s| s.label.to_string());
            if let Some(n) = self.patch_note(&card.cat_id, &card.name, look, cx) {
                about.push(n);
            }
        }
        if let Some(r) = rec.as_ref() {
            let packed = &r.pack;
            for k in state_keys(r.enabled, packed.is_some(), r.covered.is_some(), r.schema_off, r.pre_patch) {
                let (ic, text, act) = match k {
                    "off" => ("toggle_off", L!("Мод установлен, но выключен в «Моих модах»: в игре его нет."), 1),
                    "packed" => (
                        "inventory_2",
                        L!("Мод лежит в паке «{0}»: так несколько модов занимают один слот pakNN. Включается и выключается он там же, в «Моих модах».", packed.as_ref().map(|p| p.1.clone()).unwrap_or_default()),
                        2,
                    ),
                    "covered" => ("layers", r.covered.clone().unwrap_or_default(), 2),
                    "schema" => (
                        "auto_awesome",
                        L!("Эффекты и иконки этого мода появятся, когда включена таблица предметов: в игре сейчас стоит только модель."),
                        2,
                    ),
                    _ => (
                        "history",
                        L!("Dota обновилась и поменяла файлы, которые подменяет этот мод. Если в игре он выглядит не так, автору пора его пересобрать."),
                        0,
                    ),
                };
                let mut n = note(ic, true).child(div().flex_1().min_w_0().child(text));
                if act == 1 {
                    n = n.child(btn("mod-enable", Btn::Plain, Size::Sm, None, L!("Включить")).on_click(cx.listener(|this, _, _, cx| this.enable_open_mod(cx))));
                } else if act == 2 {
                    n = n.child(
                        btn(("mod-lib", about.len()), Btn::Plain, Size::Sm, None, L!("Открыть «Мои моды»"))
                            .on_click(cx.listener(|this, _, _, cx| this.show_in_library_mod(cx))),
                    );
                }
                about.push(n.into_any_element());
            }
        }

        // inline mod guides (ui/guide.ts, ModModal.tsx)
        about.extend(self.mod_guides_view(card, cx));

        // links of the catalog (ModModal.tsx Links)
        let links = extra_links(raw.as_ref());
        if !links.is_empty() {
            about.push(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(links.into_iter().enumerate().map(|(ix, (url, label))| {
                        btn(("link", ix), Btn::Plain, Size::Sm, Some("open_in_new"), label)
                            .on_click(cx.listener(move |this, _, _, cx| this.open_mod_url(url.clone(), cx)))
                    }))
                    .into_any_element(),
            );
        }
        // what the signed config says is wrong with the mod, and what the category's mods share
        if let Some(t) = self.mod_info.issue.clone() {
            about.push(
                note_box(true)
                    .gap_1()
                    .child(div().flex_none().font_weight(FontWeight::BOLD).child(format!("{}:", L!("Известная проблема"))))
                    .child(div().flex_1().min_w_0().child(t))
                    .into_any_element(),
            );
        }
        if let Some(t) = category_note(&card.cat_id) {
            about.push(note_box(false).child(div().flex_1().min_w_0().child(t)).into_any_element());
        }

        // the creator (Creator.tsx, PersonButton.tsx, Social.tsx FollowButton)
        // mod-window.ts: tools and packs have no creator block
        let creator = (!is_tool && !pack).then(|| creator_of(card, &self.catalog)).flatten().map(|(name, mods, here)| {
            let n_badge = name.clone();
            let n_name = name.clone();
            let n_prof = name.clone();
            let is_mine = is_my_author(&self.profile.settings_raw["account"], &name);
            let closed = !is_mine
                && self
                    .profile
                    .lookup
                    .get(&lookup_key(&name))
                    .and_then(|(_, p)| p.as_ref())
                    .is_some_and(|p| p["private"].as_bool() == Some(true));
            let social_on = self.likes.enabled;
            let following = social_on
                && self.profile.social["follows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str())
                    .any(|f| same_name(f, &name));
            let followers = if social_on {
                self.profile.social["counts"]["followers"]
                    .as_object()
                    .and_then(|m| m.iter().find(|(k, _)| same_name(k, &name)).and_then(|(_, v)| v.as_f64()))
                    .map(|n| n as u64)
                    .unwrap_or(0)
            } else {
                0
            };
            let follow_btn = social_on.then(|| {
                let n_follow = name.clone();
                div()
                    .id("modal-creator-follow")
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
                                .child(data::format_count(followers)),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_follow_author(n_follow.clone(), cx)))
            });
            let profile_btn = btn(
                "authorProfile",
                Btn::Plain,
                Size::Sm,
                Some(if is_mine { "account_circle" } else if closed { "lock" } else { "account_circle" }),
                if is_mine { L!("Мой профиль") } else { L!("Профиль") },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.close_mod(cx);
                this.open_person(n_prof.clone(), cx);
            }));
            let more_btn = (here > 1).then(|| {
                let n = name.clone();
                btn("modal-creator-all", Btn::Plain, Size::Sm, Some("brush"), L!("Ещё в этой категории: {0}", here - 1))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_author_mod(n.clone(), cx)))
            });
            let top_row = div()
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .id("modal-creator-badge")
                        .size(px(40.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(mix(primary(), 0.7, bg_deep()))
                        .text_color(on_primary())
                        .text_size(px(18.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .cursor_pointer()
                        .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_mod(cx);
                            this.open_person(n_badge.clone(), cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(TEXT_XS)).text_color(faint()).child(L!("Создатель").to_uppercase()))
                        .child(
                            div()
                                .id("modal-creator")
                                .cursor_pointer()
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .hover(|s| s.underline())
                                .child(name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.close_mod(cx);
                                    this.open_person(n_name.clone(), cx);
                                })),
                        )
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Модов в каталоге: {0}", mods))),
                )
                .children(follow_btn);
            // social.css:54-56: with FollowButton, actions sit on a second indented line; without it, inline
            if social_on {
                card_box(12.)
                    .gap_2()
                    .child(top_row)
                    .child(div().pl(px(52.)).flex().flex_wrap().gap_2().child(profile_btn).children(more_btn))
                    .into_any_element()
            } else {
                card_box(12.)
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(top_row))
                    .child(profile_btn)
                    .children(more_btn)
                    .into_any_element()
            }
        });

        // the numbers the catalog knows (Facts)
        let mut facts = card_box(0.).gap(px(6.)).py_2().px_3();
        if downloads > 0 {
            facts = facts.child(fact("download", L!("Загрузки"), data::format_count(downloads)));
        }
        let date = fmt_date(card.date);
        if !date.is_empty() {
            facts = facts.child(fact("event", L!("Обновлён"), date));
        }
        facts = facts.child(fact("category", L!("Категория"), card.cat_label.clone()));
        if let Some(g) = &card.group {
            facts = facts.child(fact("folder", L!("Группа"), crate::words::catalog_label(g)));
        }
        if has_styles {
            facts = facts.child(fact("palette", L!("Стили"), card.styles.len().to_string()));
        }

        let mut left = div().flex().flex_col().gap_3().min_w_0();
        let has_left = !about.is_empty() || creator.is_some();
        if !about.is_empty() {
            left = left.child(card_box(16.).gap_3().children(about));
        }
        left = left.children(creator);
        let lower = if narrow {
            div().flex().flex_col().gap_4().when(has_left, |d| d.child(left)).child(facts)
        } else {
            div().flex().items_start().gap_4().child(fr(if has_left { left } else { div() }, 1.7)).child(fr(facts, 1.).min_w(px(280.)))
        };

        div().flex().flex_col().gap_4().p(px(24.)).child(head).child(main).child(lower).into_any_element()
    }

    /// SoundList.tsx: asked for on a press, then one row per sound.
    fn sound_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div().flex().flex_col().gap_1();
        match &self.mod_info.sounds {
            Sounds::Idle => {
                col = col.child(
                    btn("sounds-load", Btn::Plain, Size::Sm, Some("headphones"), L!("Послушать звуки мода"))
                        .on_click(cx.listener(|this, _, _, cx| this.load_mod_sounds(cx))),
                );
            }
            Sounds::Wait => {
                col = col.child(div().text_size(px(13.)).text_color(muted()).child(L!("Скачиваю мод, чтобы достать из него звуки…")));
            }
            Sounds::Failed(e) => {
                col = col
                    .child(div().text_size(px(13.)).text_color(danger()).child(L!("Не удалось достать звуки: {0}", e.clone())))
                    .child(btn("sounds-retry", Btn::Plain, Size::Sm, None, L!("Ещё раз")).on_click(cx.listener(|this, _, _, cx| this.load_mod_sounds(cx))));
            }
            Sounds::Shown(rows) if rows.is_empty() => {
                col = col.child(div().text_size(px(13.)).text_color(muted()).child(L!("Своих звуков в моде нет, а звуков игры, на которые он ссылается, нет в папке игры.")));
            }
            Sounds::Shown(rows) => {
                let own = rows.iter().any(|r| !r.game);
                col = col.child(heading(if own { L!("Звуки мода") } else { L!("Звуки игры, которые включает мод") }));
                for (ix, r) in rows.iter().enumerate() {
                    let (name, dir) = sound_label(&r.path);
                    let path = r.path.clone();
                    let status = match &r.info {
                        Some(SoundInfo::Ready(s)) => clock(Some(*s)),
                        Some(SoundInfo::Silent) => L!("тишина: мод убирает этот звук"),
                        Some(SoundInfo::Failed(e)) => e.clone(),
                        None => String::new(),
                    };
                    col = col.child(
                        div()
                            .id(("sound", ix))
                            .flex()
                            .items_center()
                            .gap_2()
                            .py_1()
                            .px_2()
                            .rounded(px(RADIUS_SM))
                            .cursor_pointer()
                            .lit(surface_hover(), None)
                            .child(icon(if r.loading { "hourglass_empty" } else if crate::sound::playing_tag().as_deref() == Some(r.path.as_str()) { "stop" } else { "play_arrow" }, 18.).text_color(muted()))
                            .child(div().flex_1().text_size(px(13.)).child(name))
                            .child(div().text_size(px(12.)).text_color(faint()).child(dir))
                            .child(div().text_size(px(12.)).text_color(muted()).child(status))
                            .on_click(cx.listener(move |this, _, _, cx| this.probe_mod_sound(path.clone(), cx))),
                    );
                }
            }
        }
        col.into_any_element()
    }
}
