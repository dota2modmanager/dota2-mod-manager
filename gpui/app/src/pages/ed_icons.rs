//! The ability icons window of the Workshop (renderer/catalog/icons/IconModal.tsx,
//! views/catalog/ability-icons.ts): a hero, then each of his abilities as a row of pictures, the
//! game's own first and then every icon an item or set of his shows for it. A click puts it on at
//! once. Not ported: the hero portraits and the marks on heroes with icons picked, and the button
//! that downloads ValveResourceFormat (the app does not fetch tools from here), so the hint about
//! compressed pictures is only shown.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Image, SharedString};
use serde_json::{json, Value};

use super::studio::StudioTool;
use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Clone)]
struct Choice {
    icon: String,
    item: String,
    style: Option<u32>,
}

#[derive(Clone)]
struct Ability {
    ability: String,
    name: String,
    choices: Vec<Choice>,
}

#[derive(Default)]
pub struct IconsUi {
    read: bool,
    filter: Option<Entity<TextInput>>,
    query: String,
    heroes: Vec<(String, String)>,
    hero: Option<String>,
    /// bumped on every hero open or Back so a late icons:hero reply cannot land on the wrong view
    hero_req: u64,
    abilities: Vec<Ability>,
    /// ability -> the icon on it now
    picks: HashMap<String, String>,
    vrf: bool,
    getting_tool: bool,
    /// the ability being put on ("*" for all of them)
    busy: Option<String>,
    /// decoded pictures by icon name; None is a picture that would not read
    pictures: HashMap<String, Option<Arc<Image>>>,
}

/// IconModal.tsx choiceLabel: the item, and the style when the item has more than one.
fn choice_label(c: &Choice, all: &[Choice]) -> String {
    let styled = c.style.is_some() && all.iter().filter(|o| o.item == c.item).count() > 1;
    match (styled, c.style) {
        (true, Some(s)) => format!("{} · {} {}", c.item, L!("стиль"), s + 1),
        _ => c.item.clone(),
    }
}

/// The names the pictures of a hero are asked by, the ones not here yet, in screenfuls of 40.
fn wanted(abilities: &[Ability], have: &HashMap<String, Option<Arc<Image>>>) -> Vec<Vec<String>> {
    let mut names: Vec<String> = vec![];
    for a in abilities {
        for n in std::iter::once(&a.ability).chain(a.choices.iter().map(|c| &c.icon)) {
            if !have.contains_key(n) && !names.contains(n) {
                names.push(n.clone());
            }
        }
    }
    names.chunks(40).map(<[String]>::to_vec).collect()
}

impl Shell {
    /// views/catalog/ability-icons.ts openAbilityIcons.
    pub fn open_ability_icons(&mut self, cx: &mut Context<Self>) {
        self.studio_open(StudioTool::Icons, cx);
    }

    fn icons_read(&mut self, cx: &mut Context<Self>) {
        self.studio.icons.read = true;
        self.call("icons:heroes", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.studio.icons.heroes = v["heroes"].as_array().into_iter().flatten().map(|h| (h["hero"].as_str().unwrap_or("").to_string(), h["name"].as_str().unwrap_or("").to_string())).collect();
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    pub(super) fn icons_hero(&mut self, hero: String, cx: &mut Context<Self>) {
        self.studio.icons.hero_req = self.studio.icons.hero_req.wrapping_add(1);
        let req = self.studio.icons.hero_req;
        self.call("icons:hero", vec![json!(hero)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let i = &mut this.studio.icons;
                if i.hero_req != req {
                    return;
                }
                i.abilities = v["abilities"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| Ability {
                        ability: a["ability"].as_str().unwrap_or("").into(),
                        name: a["name"].as_str().unwrap_or("").into(),
                        choices: a["choices"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|c| Choice { icon: c["icon"].as_str().unwrap_or("").into(), item: c["item"].as_str().unwrap_or("").into(), style: c["style"].as_u64().map(|s| s as u32) })
                            .collect(),
                    })
                    .collect();
                i.picks = v["picks"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
                i.vrf = v["vrf"] != false;
                let first = i.hero.as_deref() != Some(&hero);
                i.hero = Some(hero);
                if first {
                    this.icons_pictures(cx);
                }
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// ability-icons.ts getTool: download ValveResourceFormat once, then reload the hero's icons.
    fn icons_tool(&mut self, cx: &mut Context<Self>) {
        if self.studio.icons.getting_tool {
            return;
        }
        self.studio.icons.getting_tool = true;
        self.call("tools:install", vec![json!("vrf")], cx, |this, r, cx| {
            this.studio.icons.getting_tool = false;
            match r {
                Ok(_) => {
                    this.studio.icons.vrf = true;
                    // drop icons that failed to decode before VRF was installed so they are fetched again
                    this.studio.icons.pictures.retain(|_, v| v.is_some());
                    if this.studio.icons.hero.is_some() {
                        this.icons_pictures(cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// ability-icons.ts loadPictures: a screenful at a time, drawn as they come.
    fn icons_pictures(&mut self, cx: &mut Context<Self>) {
        let hero = self.studio.icons.hero.clone();
        for chunk in wanted(&self.studio.icons.abilities, &self.studio.icons.pictures) {
            let (asked, hero) = (chunk.clone(), hero.clone());
            self.call("icons:pictures", vec![json!(chunk)], cx, move |this, r, cx| {
                let i = &mut this.studio.icons;
                if i.hero != hero {
                    return;
                }
                // a picture the core could not read is left out of the answer: it keeps its glyph
                let got = r.unwrap_or(Value::Null);
                for n in asked {
                    let img = got[&n].as_str().and_then(crate::previews::from_data_uri);
                    i.pictures.insert(n, img);
                }
                cx.notify();
            });
        }
    }

    /// ability-icons.ts pick: null puts the game's own icon back.
    fn icons_pick(&mut self, ability: String, icon: Option<String>, cx: &mut Context<Self>) {
        let i = &mut self.studio.icons;
        let Some(hero) = i.hero.clone() else { return };
        if i.busy.is_some() {
            return;
        }
        i.busy = Some(ability.clone());
        let on = icon.is_some();
        self.call("icons:set", vec![json!(hero), json!(ability), json!(icon)], cx, move |this, r, cx| {
            this.studio.icons.busy = None;
            match r {
                Ok(_) => {
                    this.toast(if on { L!("Иконка стоит") } else { L!("Иконка из игры") }, ToastKind::Ok, cx);
                    this.load_library(cx);
                    if this.studio.icons.hero.as_deref() == Some(hero.as_str()) {
                        this.icons_hero(hero, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn icons_clear(&mut self, cx: &mut Context<Self>) {
        let i = &mut self.studio.icons;
        let Some(hero) = i.hero.clone() else { return };
        if i.busy.is_some() {
            return;
        }
        i.busy = Some("*".into());
        self.call("icons:clear", vec![json!(hero)], cx, move |this, r, cx| {
            this.studio.icons.busy = None;
            match r {
                Ok(_) => {
                    this.toast(L!("Убрано"), ToastKind::Ok, cx);
                    this.load_library(cx);
                    if this.studio.icons.hero.as_deref() == Some(hero.as_str()) {
                        this.icons_hero(hero, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// `.icon-card`: the picture, the name, the tick when it is on.
    #[allow(clippy::too_many_arguments)]
    fn icons_card(&self, id: SharedString, picture: Option<Option<Arc<Image>>>, name: String, on: bool, busy: bool, cx: &mut Context<Self>, f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> AnyElement {
        let pic: AnyElement = match picture.flatten() {
            Some(img) => crate::cover_of(Some(img), gpui::Corners::all(px(RADIUS_XS))),
            None => icon(if busy { "progress_activity" } else { "bolt" }, 22.).text_color(muted()).into_any_element(),
        };
        div()
            .id(id)
            .w(px(96.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .p(px(6.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(if on { primary() } else { border() })
            .when(on, |d| d.bg(primary_dim()))
            .when(busy, |d| d.opacity(0.6))
            .cursor_pointer()
            .hover(|s| s.bg(surface_hover()))
            .child(div().size(px(56.)).flex().items_center().justify_center().overflow_hidden().child(pic))
            .child(div().w_full().text_center().truncate().text_size(px(TEXT_XS)).child(name))
            .when(on, |d| d.child(icon("check_circle", 14.).text_color(primary())))
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
            .into_any_element()
    }

    fn icons_ability(&self, n: usize, a: &Ability, cx: &mut Context<Self>) -> AnyElement {
        let i = &self.studio.icons;
        let now = i.picks.get(&a.ability).cloned();
        let busy = i.busy.as_deref() == Some(a.ability.as_str());
        let mut cards = div().flex().flex_wrap().gap(px(8.));
        let ab = a.ability.clone();
        cards = cards.child(self.icons_card(SharedString::from(format!("iconOwn{n}")), i.pictures.get(&a.ability).cloned(), L!("Из игры"), now.is_none(), busy, cx, {
            let (ab, has) = (ab.clone(), now.is_some());
            move |this, cx| if has { this.icons_pick(ab.clone(), None, cx) }
        }));
        for (k, c) in a.choices.iter().enumerate() {
            let (ab, ic, on) = (ab.clone(), c.icon.clone(), now.as_deref() == Some(c.icon.as_str()));
            cards = cards.child(self.icons_card(SharedString::from(format!("iconChoice{n}-{k}")), i.pictures.get(&c.icon).cloned(), choice_label(c, &a.choices), on, busy, cx, move |this, cx| if !on { this.icons_pick(ab.clone(), Some(ic.clone()), cx) }));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(format!("{} {}", a.name, a.choices.len() + 1)))
            .child(cards)
            .into_any_element()
    }

    /// IconModal: the heroes, or one hero's abilities.
    pub fn studio_icons_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.icons.read {
            self.icons_read(cx);
        }
        let note = Shell::studio_note(L!("Иконку видишь только ты. Она стоит и поверх надетых предметов: их иконки этой способности тоже заменяются на выбранную."));
        let Some(hero) = self.studio.icons.hero.clone() else {
            if self.studio.icons.filter.is_none() {
                let input = cx.new(|cx| TextInput::new(L!("Герой, способность или файл"), cx).with_size(13.));
                cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                    this.studio.icons.query = input.read(cx).text().to_string();
                    cx.notify();
                })
                .detach();
                self.studio.icons.filter = Some(input);
            }
            let q = self.studio.icons.query.trim().to_lowercase();
            let mut wrap = div().flex().flex_wrap().gap(px(6.));
            for (id, name) in self.studio.icons.heroes.iter().filter(|h| q.is_empty() || h.1.to_lowercase().contains(&q) || h.0.contains(&q)) {
                let h = id.clone();
                wrap = wrap.child(
                    div()
                        .id(SharedString::from(format!("iconHero-{id}")))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(border())
                        .text_size(px(TEXT_SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(surface_hover()))
                        .child(name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| this.icons_hero(h.clone(), cx))),
                );
            }
            let filter = self.studio.icons.filter.clone().unwrap();
            return div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().px(px(10.)).py(px(6.)).rounded(px(RADIUS_SM)).border_1().border_color(border()).child(filter))
                .child(wrap)
                .child(note)
                .into_any_element();
        };
        let name = self.studio.icons.heroes.iter().find(|h| h.0 == hero).map_or(hero.clone(), |h| h.1.clone());
        let mut rows = div().flex().flex_col().gap(px(14.));
        for (n, a) in self.studio.icons.abilities.iter().enumerate() {
            rows = rows.child(self.icons_ability(n, a, cx));
        }
        let i = &self.studio.icons;
        let (empty, vrf, getting_tool, any, busy) = (i.abilities.is_empty(), i.vrf, i.getting_tool, !i.picks.is_empty(), i.busy.is_some());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(btn("iconBack", Btn::Ghost, Size::Sm, Some("arrow_back"), name).on_click(cx.listener(|this, _, _, cx| {
                        let i = &mut this.studio.icons;
                        i.hero_req = i.hero_req.wrapping_add(1);
                        i.hero = None;
                        i.abilities.clear();
                        i.picks.clear();
                        cx.notify();
                    }))),
            )
            .child(rows)
            .when(empty, |d| d.child(Shell::studio_note(L!("У этого героя нет других иконок"))))
            .when(!vrf, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().min_w_0().child(Shell::studio_note(L!("Почти все иконки сжаты: чтобы их показать, нужен ValveResourceFormat, его нужно один раз скачать. Ставятся они и без него."))))
                        .child(
                            btn("iconToolBtn", Btn::Plain, Size::Sm, Some(if getting_tool { "progress_activity" } else { "download" }), L!("Скачать ValveResourceFormat"))
                                .when(getting_tool, |b| b.opacity(0.45))
                                .when(!getting_tool, |b| b.on_click(cx.listener(|this, _, _, cx| this.icons_tool(cx)))),
                        ),
                )
            })
            .when(any, |d| {
                d.child(Shell::studio_actions().child(btn("iconClearBtn", Btn::Ghost, Size::Md, Some("restart_alt"), L!("Вернуть все из игры")).when(busy, |b| b.opacity(0.45)).on_click(cx.listener(|this, _, _, cx| this.icons_clear(cx)))))
            })
            .child(note)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(icon: &str, item: &str, style: Option<u32>) -> Choice {
        Choice { icon: icon.into(), item: item.into(), style }
    }

    #[test]
    fn the_style_is_named_only_when_the_item_has_more_than_one() {
        let all = vec![choice("a", "Set", Some(0)), choice("b", "Set", Some(1)), choice("c", "Other", Some(0))];
        assert!(choice_label(&all[1], &all).ends_with(" 2"));
        assert_eq!(choice_label(&all[2], &all), "Other");
    }

    #[test]
    fn pictures_are_asked_once_and_forty_at_a_time() {
        let a = Ability { ability: "x".into(), name: "X".into(), choices: (0..50).map(|n| choice(&format!("i{n}"), "S", None)).collect() };
        let mut have = HashMap::new();
        let got = wanted(std::slice::from_ref(&a), &have);
        assert_eq!(got.iter().map(Vec::len).collect::<Vec<_>>(), vec![40, 11]);
        have.insert("x".to_string(), None);
        assert_eq!(wanted(&[a], &have).iter().map(Vec::len).sum::<usize>(), 50);
    }
}
