//! What the mod window shows under its picture (renderer/catalog/modal/ModModal.tsx, ModActions.tsx,
//! Creator.tsx, PackList.tsx, SoundList.tsx, MenuPanels.tsx, status.ts; styles/modal.css).

use gpui::{div, prelude::*, px, rgb, AnyElement, Context, FontWeight, SharedString, Window};

use super::mod_window_info::{
    category_note, clock, creator_of, extra_links, fmt_date, is_pack, pack_names, sound_label, sounds_for, state_keys, target_of, SoundInfo, Sounds,
};
use super::widgets::{btn, Btn, Size};
use crate::data::{self, ModCard, TagKind};
use crate::icons::icon;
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
        // the record's own facts, taken out to keep the borrow short
        let rec = self.open_mod_rec().map(|r| {
            let covered = r.tags.iter().find(|t| t.kind == TagKind::Covered).map(|t| t.title.clone());
            let schema_off = r.tags.iter().any(|t| t.kind == TagKind::Warn && t.icon == Some("error"));
            (r.id.clone(), r.enabled, covered, schema_off, r.pre_patch)
        });
        let key = super::mod_window_info::fav_key(&card.cat_id, &card.name);
        let fav = self.settings.favorites.contains(&key);
        let (likes, liked) = self.likes.of(card);
        let downloads = self.downloads.of(card);

        // the head (Head): the category's glyph, the name and where it sits, the star, the like
        let mut chips = div().flex().flex_wrap().items_center().gap_2().child(chip(card.cat_label.clone(), None));
        if let Some(g) = &card.group {
            chips = chips.child(chip(g.clone(), None));
        }
        if card.custom {
            chips = chips.child(chip(L!("свой пак"), None));
        }
        if !card.styles.is_empty() {
            chips = chips.child(chip(L!("Стилей: {0}", card.styles.len()), Some("palette")));
        }
        if !card.authors.is_empty() {
            chips = chips.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(card.authors.join(", ")));
        }
        let head_text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(px(27.6))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(card.name.clone()),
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
        let mut like_row = div().flex().items_center().gap_2().child(
            div()
                .id("modal-fav")
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(if fav { alpha(danger(), 0.45) } else { border() })
                .cursor_pointer()
                .text_color(if fav { danger() } else { muted() })
                .hover(|s| s.bg(surface_hover()))
                .child(if fav { crate::icons::icon_filled("favorite", 20.) } else { icon("favorite", 20.) })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_fav_mod(cx))),
        );
        if self.likes.enabled {
            like_row = like_row.child(
                div()
                    .id("modal-like")
                    .h(px(36.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(if liked { primary() } else { muted() })
                    .hover(|s| s.bg(surface_hover()))
                    .child(if liked { crate::icons::icon_filled("thumb_up", 18.) } else { icon("thumb_up", 18.) })
                    .child(data::format_count(likes))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_like_mod(cx))),
            );
        }

        // the buttons (ModActions.tsx), each 40 high in the head
        let mut acts = div().flex().items_center().gap_2().when(narrow, |d| d.flex_wrap());
        let tall = |b: gpui::Stateful<gpui::Div>| b.h(px(40.)).px(px(24.));
        let open_link = |label: String, cx: &mut Context<Self>| {
            let url = card.file.clone().unwrap_or_default();
            tall(btn("modal-link", Btn::Plain, Size::Md, Some("open_in_new"), label)).on_click(cx.listener(move |this, _, _, cx| this.open_mod_url(url.clone(), cx)))
        };
        let remove = |cx: &mut Context<Self>| {
            tall(btn("modal-remove", Btn::Danger, Size::Md, Some("delete"), L!("Удалить"))).on_click(cx.listener(|this, _, window, cx| this.remove_open_mod_ask(window, cx)))
        };
        let install = |label: String, ic: &str, off: bool, cx: &mut Context<Self>| {
            let b = tall(btn("modal-install", Btn::Primary, Size::Md, Some(ic), label));
            if off { b.opacity(0.5) } else { b.on_click(cx.listener(|this, _, _, cx| this.install_open_mod(cx))) }
        };
        if is_tool {
            if rec.is_some() {
                acts = acts
                    .child(tall(btn("tool-run", Btn::Primary, Size::Md, Some("play_arrow"), L!("Запустить"))).on_click(cx.listener(|this, _, _, cx| this.run_tool_mod(cx))))
                    .child(tall(btn("tool-folder", Btn::Plain, Size::Md, Some("folder_open"), L!("Папка"))).on_click(cx.listener(|this, _, _, cx| this.tool_folder_mod(cx))))
                    .child(remove(cx));
            } else if target.is_some() {
                acts = acts.child(install(if installing { L!("Скачивание…") } else { L!("Скачать") }, "download", installing, cx));
            } else if card.file.is_some() {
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
        } else if card.file.is_some() {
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
            let mut col = div().flex().flex_col().gap_1().child(heading(L!("Главное меню"))).child(div().text_size(px(12.)).text_color(faint()).child(L!("Настройка общая для всех фонов меню.")));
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
                        .justify_between()
                        .py_1()
                        .cursor_pointer()
                        .text_size(px(13.))
                        .child(label)
                        .child(super::widgets::toggle_sw(on, true))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu_panel(k.clone(), cx))),
                );
            }
            col.child(div().flex().child(
                btn("panels-apply", Btn::Plain, Size::Sm, None, L!("Применить")).on_click(cx.listener(|this, _, _, cx| this.apply_menu_panels(cx))),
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
                        .child(div().font_weight(FontWeight::BOLD).child(L!("Выберите стиль")))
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
                    let label = if st.label.is_empty() { crate::i18n::tr("Обычный") } else { st.label.clone() };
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
                                }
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

        // the picture, cut to fill its place (.mod-view)
        let picture_rel = style.and_then(|s| s.preview.clone()).or_else(|| card.preview.clone());
        let r = px(RADIUS_MD - 1.);
        let picture = crate::cover_of(
            picture_rel.as_deref().and_then(|rel| self.picture_full(rel, cx)),
            gpui::Corners { top_left: r, top_right: r, bottom_left: r, bottom_right: r },
        );
        let pic_h = 460f32.min(vh * 0.56);
        // a hero's or a world model's mod stands there itself (stage3d.rs), once the window has
        // grown out of its card; until the record is read it may yet be a pack
        let settled = raw.is_some() && self.modal.as_ref().is_some_and(|m| m.closing.is_none());
        let stage = if settled { self.mod3d_stage(card, (file, pack), picture.into_any_element(), window, cx) } else { Err(picture.into_any_element()) };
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
        view = if !has_side {
            view.h(px(pic_h)).w_full()
        } else {
            view.min_h(px(300.))
        };
        let main = if narrow {
            div().flex().flex_col().gap_4().child(view.h(px(300.)).w_full()).children(side.map(|s| s.w_full()))
        } else if let Some(s) = side {
            div().flex().gap_4().child(fr(view, 1.7)).child(fr(s, 1.).min_w(px(280.)))
        } else {
            div().flex().child(view.w_full())
        };

        // what is wrong with the installed copy (status.ts), the reason it would not show first
        let mut about: Vec<AnyElement> = vec![];
        // a catalog pack's members, each kept or dropped for this install (PackList.tsx)
        if let (true, Some(raw)) = (pack, raw.as_ref()) {
            let mut list = div().flex().flex_col().gap_1();
            for (ix, name) in pack_names(raw).into_iter().enumerate() {
                let hit = self.catalog.categories.iter().flat_map(|c| &c.mods).find(|c| c.name.to_lowercase() == name.to_lowercase()).cloned();
                let dropped = self.mod_info.pack_excluded.contains(&name);
                let there = hit.as_ref().is_some_and(|h| self.installed_as(h, None).is_some() || h.styles.iter().any(|s| self.installed_as(h, Some(&s.label)).is_some()));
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
                                .hover(|s| s.bg(surface_hover()))
                                .child(icon(if dropped { "add" } else { "close" }, 16.))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_pack_member(n.clone(), cx))),
                        ),
                );
            }
            about.push(list.into_any_element());
            about.push(self.pack_save_row(card.custom, cx));
        }

        // the sounds (SoundList.tsx); the port has no player, so a row shows its length
        if sounds_for(&card.cat_id, target.as_deref()) {
            about.push(self.sound_list(cx));
        }
        // a background's clip opens in the system's player (hero3d.rs open_mod_movie)
        if card.cat_id == "backgrounds" {
            if let Some(t) = target.clone() {
                about.push(
                    btn("movie-open", Btn::Plain, Size::Sm, Some("videocam"), L!("Видео"))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_mod_movie(t.clone(), cx)))
                        .into_any_element(),
                );
            }
        }

        if !pack && !rec.as_ref().is_some_and(|r| r.4) {
            let look = style.map(|s| s.label.to_string());
            if let Some(n) = self.patch_note(&card.cat_id, &card.name, look, cx) {
                about.push(n);
            }
        }
        if let Some((id, enabled, covered, schema_off, pre_patch)) = rec.as_ref() {
            let packed = self.pack_of(id);
            for k in state_keys(*enabled, packed.is_some(), covered.is_some(), *schema_off, *pre_patch) {
                let (ic, text, act) = match k {
                    "off" => ("toggle_off", L!("Мод установлен, но выключен в «Моих модах»: в игре его нет."), 1),
                    "packed" => (
                        "inventory_2",
                        L!("Мод лежит в паке «{0}»: так несколько модов занимают один слот pakNN. Включается и выключается он там же, в «Моих модах».", packed.as_ref().map(|p| p.1.clone()).unwrap_or_default()),
                        2,
                    ),
                    "covered" => ("layers", covered.clone().unwrap_or_default(), 2),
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
                let mut n = note(ic, true).child(div().flex_1().child(text));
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
                    .child(div().flex_1().child(t))
                    .into_any_element(),
            );
        }
        if let Some(t) = category_note(&card.cat_id) {
            about.push(note_box(false).child(div().flex_1().child(t)).into_any_element());
        }

        // the creator (Creator.tsx)
        let creator = creator_of(card, &self.catalog).map(|(name, mods, here)| {
            let mut c = card_box(12.).flex_row().items_center().gap_3().child(
                div()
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
                    .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(TEXT_XS)).text_color(faint()).child(L!("Создатель").to_uppercase()))
                    .child({
                        let n = name.clone();
                        div()
                            .id("modal-creator")
                            .cursor_pointer()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .hover(|s| s.underline())
                            .child(name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| this.open_person(n.clone(), cx)))
                    })
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Модов в каталоге: {0}", mods))),
            );
            if here > 1 {
                let n = name.clone();
                c = c.child(
                    btn("modal-creator-all", Btn::Plain, Size::Sm, Some("brush"), L!("Ещё в этой категории: {0}", here - 1))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_author_mod(n.clone(), cx))),
                );
            }
            c.into_any_element()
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
            facts = facts.child(fact("folder", L!("Группа"), g.clone()));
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
                        Some(SoundInfo::Silent(_)) => L!("тишина: мод убирает этот звук"),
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
                            .cursor_pointer()
                            .hover(|s| s.bg(surface_hover()))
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
