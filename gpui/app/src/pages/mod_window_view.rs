//! What the mod window shows under its picture (renderer/catalog/modal/ModModal.tsx, ModActions.tsx,
//! Creator.tsx, PackList.tsx, SoundList.tsx, MenuPanels.tsx, status.ts; styles/modal.css).

use gpui::{div, prelude::*, px, rgb, AnyElement, Context, FontWeight, SharedString, Window};

use super::mod_window_info::{
    clock, creator_of, extra_links, is_pack, pack_names, sound_label, sounds_for, state_keys, target_of, SoundInfo, Sounds,
};
use super::widgets::{btn, Btn, Size};
use crate::data::{self, ModCard, TagKind};
use crate::icons::icon;
use crate::theme::*;
use crate::{L, Shell};

/// A note line of the window (.modal-note): an icon, the words, and what can be done about it.
fn note(ic: &str, warn: bool) -> gpui::Div {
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
        .child(icon(ic, 18.).flex_none().text_color(if warn { warning() } else { muted() }))
}

/// A section's small heading.
fn heading(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(faint()).child(t.into())
}

impl Shell {
    /// The window's body, top to bottom, for the open mod.
    pub fn mod_body(&mut self, card: &ModCard, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(m) = self.modal.as_ref() else { return vec![] };
        let (style_ix, installing) = (m.style, m.installing);
        let style = card.styles.get(style_ix);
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
        let mut out: Vec<AnyElement> = vec![];

        // the name, the star and the like
        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().text_size(px(22.)).font_weight(FontWeight::BOLD).child(card.name.clone()))
            .child(
                div()
                    .id("modal-fav")
                    .size(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .text_color(if fav { danger() } else { muted() })
                    .hover(|s| s.bg(surface_hover()))
                    .child(if fav { crate::icons::icon_filled("favorite", 20.) } else { icon("favorite", 20.) })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_fav_mod(cx))),
            );
        if self.likes.enabled {
            head = head.child(
                div()
                    .id("modal-like")
                    .h(px(34.))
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
        out.push(head.into_any_element());

        // chips: the category, the group, the pack, the styles
        let mut chips: Vec<SharedString> = vec![card.cat_label.clone()];
        if let Some(g) = &card.group {
            chips.push(g.clone().into());
        }
        if !card.styles.is_empty() {
            chips.push(L!("Стилей: {0}", card.styles.len()).into());
        }
        out.push(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(chips.into_iter().map(|c| {
                    div().px_2().rounded_full().border_1().border_color(border()).text_size(px(12.)).text_color(muted()).child(c)
                }))
                .into_any_element(),
        );

        // what is wrong with the installed copy (status.ts), the reason it would not show first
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
                        btn(("mod-lib", out.len()), Btn::Plain, Size::Sm, None, L!("Открыть «Мои моды»"))
                            .on_click(cx.listener(|this, _, _, cx| this.show_in_library_mod(cx))),
                    );
                }
                out.push(n.into_any_element());
            }
        }

        // styles with their thumbnails (ModModal.tsx Styles)
        if !card.styles.is_empty() {
            let mut list = div().flex().flex_col().gap_1();
            for (ix, st) in card.styles.iter().enumerate() {
                let on = ix == style_ix;
                let thumb = match st.preview.as_deref() {
                    Some(p) => div().size(px(40.)).flex_none().relative().rounded(px(6.)).overflow_hidden().child(self.cover_in(Some(p), 6., cx)),
                    None => div().size(px(40.)).flex_none().rounded(px(6.)).bg(st.color.map(rgb).unwrap_or_else(|| rgb(0x2a2a33))),
                };
                list = list.child(
                    div()
                        .id(("style", ix))
                        .flex()
                        .items_center()
                        .gap_3()
                        .p_2()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if on { primary() } else { border() })
                        .when(on, |d| d.bg(primary_dim()))
                        .cursor_pointer()
                        .child(thumb)
                        .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(st.label.clone()))
                        .when(ix == 0, |d| d.child(div().text_size(px(11.)).text_color(faint()).child(L!("Основной"))))
                        .child(icon(if on { "radio_button_checked" } else { "radio_button_unchecked" }, 18.).text_color(if on { primary() } else { faint() }))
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
            out.push(div().flex().flex_col().gap_2().child(heading(L!("Выберите стиль"))).child(list).into_any_element());
        }

        // facts (ModModal.tsx Facts)
        let mut facts = div().flex().flex_wrap().gap_4().text_size(px(13.)).text_color(muted());
        if downloads > 0 {
            facts = facts.child(div().flex().items_center().gap_1().child(icon("download", 16.)).child(L!("Загрузки")).child(div().font_weight(FontWeight::BOLD).text_color(text()).child(data::format_count(downloads))));
        }
        if let Some(d) = data::short_date(card.date) {
            facts = facts.child(div().flex().items_center().gap_1().child(icon("event", 16.)).child(L!("Обновлён")).child(div().font_weight(FontWeight::BOLD).text_color(text()).child(d)));
        }
        out.push(facts.into_any_element());

        // the creator (Creator.tsx)
        if let Some((name, mods, here)) = creator_of(card, &self.catalog) {
            let mut c = div()
                .flex()
                .items_center()
                .gap_3()
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(border())
                .child(
                    div()
                        .size(px(36.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(primary_dim())
                        .font_weight(FontWeight::BOLD)
                        .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(11.)).text_color(faint()).child(L!("Создатель")))
                        .child({
                            let n = name.clone();
                            div()
                                .id("modal-creator")
                                .cursor_pointer()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| this.open_person(n.clone(), cx)))
                        })
                        .child(div().text_size(px(12.)).text_color(muted()).child(L!("Модов в каталоге: {0}", mods))),
                );
            if here > 1 {
                let n = name.clone();
                c = c.child(
                    btn("modal-creator-all", Btn::Plain, Size::Sm, Some("brush"), L!("Ещё в этой категории: {0}", here - 1))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_author_mod(n.clone(), cx))),
                );
            }
            out.push(c.into_any_element());
        }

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
            out.push(list.into_any_element());
        }

        // the sounds (SoundList.tsx); the port has no player, so a row shows its length
        if sounds_for(&card.cat_id, target.as_deref()) {
            out.push(self.sound_list(cx));
        }

        // the main menu's own things (MenuPanels.tsx)
        if let Some(p) = self.mod_info.panels.as_ref() {
            let mut col = div().flex().flex_col().gap_1().child(heading(L!("Главное меню"))).child(div().text_size(px(12.)).text_color(faint()).child(L!("Настройка общая для всех фонов меню.")));
            for (ix, it) in p.items.iter().enumerate() {
                let on = !p.hidden.contains(&it.key);
                let k = it.key.clone();
                col = col.child(
                    div()
                        .id(("panel", ix))
                        .flex()
                        .items_center()
                        .justify_between()
                        .py_1()
                        .cursor_pointer()
                        .text_size(px(13.))
                        .child(it.title.clone())
                        .child(super::widgets::toggle_sw(on, true))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu_panel(k.clone(), cx))),
                );
            }
            col = col.child(div().flex().child(
                btn("panels-apply", Btn::Plain, Size::Sm, None, L!("Применить")).on_click(cx.listener(|this, _, _, cx| this.apply_menu_panels(cx))),
            ));
            out.push(col.into_any_element());
        }

        // links of the catalog (ModModal.tsx Links)
        let links = extra_links(raw.as_ref());
        if !links.is_empty() {
            out.push(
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

        // the buttons (ModActions.tsx)
        let mut acts = div().flex().flex_wrap().items_center().gap_2().pt_1();
        let open_link = |label: String, cx: &mut Context<Self>| {
            let url = card.file.clone().unwrap_or_default();
            btn("modal-link", Btn::Plain, Size::Md, Some("open_in_new"), label).on_click(cx.listener(move |this, _, _, cx| this.open_mod_url(url.clone(), cx)))
        };
        let remove = |cx: &mut Context<Self>| {
            btn("modal-remove", Btn::Danger, Size::Md, Some("delete"), L!("Удалить")).on_click(cx.listener(|this, _, window, cx| this.remove_open_mod_ask(window, cx)))
        };
        let install = |label: String, ic: &str, off: bool, cx: &mut Context<Self>| {
            let b = btn("modal-install", Btn::Primary, Size::Md, Some(ic), label);
            if off { b.opacity(0.5) } else { b.on_click(cx.listener(|this, _, _, cx| this.install_open_mod(cx))) }
        };
        if is_tool {
            if rec.is_some() {
                acts = acts
                    .child(btn("tool-run", Btn::Primary, Size::Md, Some("play_arrow"), L!("Запустить")).on_click(cx.listener(|this, _, _, cx| this.run_tool_mod(cx))))
                    .child(btn("tool-folder", Btn::Plain, Size::Md, Some("folder_open"), L!("Папка")).on_click(cx.listener(|this, _, _, cx| this.tool_folder_mod(cx))))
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
        let _ = window;
        out.push(acts.into_any_element());
        out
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
                            .child(icon(if r.loading { "hourglass_empty" } else { "play_arrow" }, 18.).text_color(muted()))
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
