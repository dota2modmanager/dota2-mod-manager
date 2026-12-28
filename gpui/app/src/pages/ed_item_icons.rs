//! The items half of the Workshop's icons window: every item of the game, and an item up close with
//! the game's icon beside the player's. An icon is a picture of theirs, cut to the size the game
//! draws it in (ed_portraits.rs `cut_png`), or the icon of another item. A pick is on at once.

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine;
use gpui::{AnyElement, Context, Entity, Image, ObjectFit, SharedString, div, img, prelude::*, px};
use serde_json::{Value, json};

use super::ed_portraits::cut_png;
use super::profile::grid_cols_fill;
use super::widgets::{Btn, Size, btn};
use crate::chrome::ToastKind;
use crate::feel::Lit;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Default)]
pub struct ItemIconsUi {
    read: bool,
    items: Vec<(String, String)>,
    /// what a picture is cut to; None when the game has nothing to put one after
    size: Option<(u32, u32)>,
    /// item -> where its icon is from, as the core writes it: `item:<name>` or `own:<sha1>`
    picks: HashMap<String, String>,
    own: HashMap<String, Arc<Image>>,
    /// the game's icons by item; None is one that would not read
    pictures: HashMap<String, Option<Arc<Image>>>,
    filter: Option<Entity<TextInput>>,
    query: String,
    open: Option<String>,
    busy: bool,
}

/// The items a search leaves, by their name or the game's own word for them.
fn found<'a>(items: &'a [(String, String)], query: &str) -> Vec<&'a (String, String)> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .filter(|(id, name)| q.is_empty() || name.to_lowercase().contains(&q) || id.replace('_', " ").contains(&q))
        .collect()
}

impl ItemIconsUi {
    /// The icon the item has now: the player's pick, or the game's.
    fn now(&self, item: &str) -> Option<Arc<Image>> {
        match self.picks.get(item).and_then(|p| p.split_once(':')) {
            Some(("own", sha)) => self.own.get(sha).cloned(),
            Some((_, other)) => self.pictures.get(other).cloned().flatten(),
            None => self.pictures.get(item).cloned().flatten(),
        }
    }
}

impl Shell {
    fn item_icons_read(&mut self, cx: &mut Context<Self>) {
        self.studio.item_icons.read = true;
        self.call("itemicons:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let u = &mut this.studio.item_icons;
                let first = u.items.is_empty();
                let word = |v: &Value| v.as_str().unwrap_or("").to_string();
                u.items =
                    v["items"].as_array().into_iter().flatten().map(|i| (word(&i["item"]), word(&i["name"]))).collect();
                u.size = v["size"][0].as_u64().zip(v["size"][1].as_u64()).map(|(w, h)| (w as u32, h as u32));
                u.picks = v["picks"].as_object().into_iter().flatten().map(|(k, p)| (k.clone(), word(p))).collect();
                u.own = v["own"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, p)| Some((k.clone(), crate::previews::from_data_uri(p.as_str()?)?)))
                    .collect();
                if first {
                    this.item_icons_pictures(cx);
                }
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// The game's icons, a screenful at a time, drawn as they come.
    fn item_icons_pictures(&mut self, cx: &mut Context<Self>) {
        let u = &self.studio.item_icons;
        let want: Vec<String> = u.items.iter().map(|i| i.0.clone()).filter(|i| !u.pictures.contains_key(i)).collect();
        for chunk in want.chunks(40).map(<[String]>::to_vec) {
            let names: Vec<String> = chunk.iter().map(|i| format!("images/items/{i}")).collect();
            self.call("icons:pictures", vec![json!(names)], cx, move |this, r, cx| {
                let got = r.unwrap_or(Value::Null);
                for item in chunk {
                    let pic =
                        got[format!("images/items/{item}").as_str()].as_str().and_then(crate::previews::from_data_uri);
                    this.studio.item_icons.pictures.insert(item, pic);
                }
                cx.notify();
            });
        }
    }

    /// One of the item icon channels called, and the window read again after it.
    fn item_icons_send(&mut self, channel: &'static str, args: Vec<Value>, said: String, cx: &mut Context<Self>) {
        self.studio.item_icons.busy = true;
        self.call(channel, args, cx, move |this, r, cx| {
            this.studio.item_icons.busy = false;
            match r {
                Ok(_) => {
                    this.toast(said, ToastKind::Ok, cx);
                    this.load_library(cx);
                    this.item_icons_read(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// `from` on the item (`item:<name>`), or the game's own icon back when it is None.
    fn item_icons_set(&mut self, item: String, from: Option<String>, cx: &mut Context<Self>) {
        if self.studio.item_icons.busy {
            return;
        }
        let said = if from.is_some() { L!("Иконка стоит") } else { L!("Иконка из игры") };
        self.item_icons_send("itemicons:set", vec![json!(item), json!(from)], said, cx);
    }

    /// A picture picked in the dialog, cut off the window's thread and put on the item.
    fn item_icons_choose(&mut self, item: String, cx: &mut Context<Self>) {
        let Some((w, h)) = self.studio.item_icons.size.filter(|_| !self.studio.item_icons.busy) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_executor()
                .spawn(async move {
                    let path = rfd::FileDialog::new()
                        .set_title(L!("Своя картинка…"))
                        .add_filter("PNG, JPG, WebP, GIF", &["png", "jpg", "jpeg", "webp", "gif"])
                        .pick_file()?;
                    let src = std::fs::read(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|b| image::load_from_memory(&b).map_err(|_| L!("Нужна картинка")));
                    Some(src.map(|s| cut_png(&s.to_rgba8(), w, h)))
                })
                .await;
            let _ = this.update(cx, |this, cx| match got {
                None => {}
                Some(Err(e)) => this.toast(e, ToastKind::Error, cx),
                Some(Ok(png)) => {
                    let png = json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(png) });
                    this.item_icons_send("itemicons:set", vec![json!(item), json!("own"), png], L!("Иконка стоит"), cx);
                }
            });
        })
        .detach();
    }

    /// My mods' "Изменить иконки" on the items' record.
    pub(super) fn open_item_icons(&mut self, cx: &mut Context<Self>) {
        self.studio_open(super::studio::StudioTool::Icons, cx);
        self.studio.icons.of_items = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn item_icon_card(
        id: SharedString,
        pic: Option<Arc<Image>>,
        name: String,
        on: bool,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .relative()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .pb(px(8.))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(if on { primary() } else { border() })
            .bg(surface())
            .text_color(if on { text() } else { muted() })
            .overflow_hidden()
            .cursor_pointer()
            .hover(|s| s.text_color(text()))
            .lit(gpui::rgba(0), Some(if on { primary() } else { border_strong() }))
            .child(
                div().w_full().h(px(64.)).bg(bg_deep()).flex().items_center().justify_center().overflow_hidden().child(
                    match pic {
                        Some(i) => img(i).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                        None => icon("imagesmode", 24.).text_color(faint()).into_any_element(),
                    },
                ),
            )
            .child(div().w_full().px(px(4.)).text_center().truncate().text_size(px(TEXT_XS)).child(name))
            .when(on, |d| {
                d.child(
                    div().absolute().top(px(4.)).right(px(4.)).child(icon("check_circle", 18.).text_color(primary())),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
            .into_any_element()
    }

    pub(super) fn studio_item_icons_body(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.item_icons.read {
            self.item_icons_read(cx);
        }
        if self.studio.item_icons.filter.is_none() {
            let input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx).with_size(13.));
            cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                this.studio.item_icons.query = input.read(cx).text().to_string();
                cx.notify();
            })
            .detach();
            self.studio.item_icons.filter = Some(input);
        }
        let u = &self.studio.item_icons;
        let cols = grid_cols_fill((inner_w - 8.).max(160.), 92., 8.);
        let open = u.open.clone();
        let mut grid = div().grid().grid_cols(cols).gap(px(8.)).pr(px(4.));
        for (id, name) in found(&u.items, &u.query) {
            let key = SharedString::from(format!("itemIcon-{id}"));
            let target = id.clone();
            grid = grid.child(match &open {
                // up close, the grid is what to take an icon from
                Some(item) => {
                    let on = u.picks.get(item).is_some_and(|p| p.strip_prefix("item:") == Some(id));
                    let item = item.clone();
                    Self::item_icon_card(
                        key,
                        u.pictures.get(id).cloned().flatten(),
                        name.clone(),
                        on,
                        cx,
                        move |this, cx| {
                            let from = (item != target).then(|| format!("item:{target}"));
                            this.item_icons_set(item.clone(), from, cx);
                        },
                    )
                }
                None => {
                    Self::item_icon_card(key, u.now(id), name.clone(), u.picks.contains_key(id), cx, move |this, cx| {
                        this.studio.item_icons.open = Some(target.clone());
                        cx.notify();
                    })
                }
            });
        }
        let head = open.map(|item| {
            let name = u.items.iter().find(|i| i.0 == item).map_or(item.clone(), |i| i.1.clone());
            let picked = u.picks.contains_key(&item);
            let ready = !u.busy && u.size.is_some();
            let pic = |label: String, i: Option<Arc<Image>>| {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(label.to_uppercase()))
                    .child(
                        div()
                            .w(px(110.))
                            .h(px(80.))
                            .rounded(px(RADIUS_SM))
                            .overflow_hidden()
                            .border_1()
                            .border_color(border())
                            .bg(bg_deep())
                            .children(i.map(|i| img(i).size_full().object_fit(ObjectFit::Cover))),
                    )
            };
            let (own, back) = (item.clone(), item.clone());
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.))
                .child(pic(L!("Было"), u.pictures.get(&item).cloned().flatten()))
                .child(icon("arrow_forward", 18.).text_color(primary()))
                .child(pic(L!("Стало"), u.now(&item)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(div().font_family(HEAD).text_size(px(TEXT_LG)).truncate().child(name))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.))
                                .child(
                                    btn(
                                        "itemIconOwn",
                                        Btn::Primary,
                                        Size::Sm,
                                        Some("add_photo_alternate"),
                                        L!("Своя картинка…"),
                                    )
                                    .when(!ready, |b| b.opacity(0.45))
                                    .when(ready, |b| {
                                        b.on_click(
                                            cx.listener(move |this, _, _, cx| this.item_icons_choose(own.clone(), cx)),
                                        )
                                    }),
                                )
                                .when(picked, |d| {
                                    d.child(
                                        btn(
                                            "itemIconBack",
                                            Btn::Plain,
                                            Size::Sm,
                                            Some("restart_alt"),
                                            L!("Как в игре"),
                                        )
                                        .on_click(cx.listener(
                                            move |this, _, _, cx| this.item_icons_set(back.clone(), None, cx),
                                        )),
                                    )
                                })
                                .child(
                                    btn("itemIconAll", Btn::Ghost, Size::Sm, Some("arrow_back"), L!("Все предметы"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.studio.item_icons.open = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
        });
        let up_close = head.is_some();
        let any = !u.picks.is_empty();
        let filter = u.filter.clone().expect("made above");
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(head)
            .when(up_close, |d| d.child(Shell::studio_side_label(L!("Или иконка другого предмета"), None)))
            .child(Shell::studio_search_box(filter))
            .child(div().id("itemIconGrid").max_h(px(if up_close { 300. } else { 420. })).overflow_y_scroll().child(grid))
            .when(any && !up_close, |d| {
                d.child(Shell::studio_actions().child(btn("itemIconClear", Btn::Ghost, Size::Md, Some("restart_alt"), L!("Вернуть все из игры")).on_click(cx.listener(|this, _, _, cx| {
                    if !this.studio.item_icons.busy {
                        this.item_icons_send("itemicons:clear", vec![], L!("Убрано"), cx);
                    }
                }))))
            })
            .child(Shell::studio_note(L!("Иконку видишь только ты: в магазине, в инвентаре и в таблице счёта. Картинка обрезается по центру до размера иконки. Чтобы изменения появились, перезапусти Доту.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_found_by_its_name_and_by_the_games_word() {
        let items = vec![
            ("desolator".to_string(), "Дезолятор".to_string()),
            ("ultimate_scepter".into(), "Aghanim's Scepter".into()),
        ];
        let ids = |q: &str| found(&items, q).iter().map(|i| i.0.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("дезо"), ["desolator"]);
        assert_eq!(ids("Desol"), ["desolator"]);
        assert_eq!(ids("ultimate sc"), ["ultimate_scepter"]);
        assert_eq!(ids(" ").len(), 2);
    }
}
