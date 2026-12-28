//! The ability texts window of the Workshop: a hero, then each of his abilities with a field for
//! every text the game shows of it (core looks/ability_texts.rs). Saved together by one button,
//! for the pak is built again for every change. Heroes with texts of their own carry a mark.

use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, Context, Entity, FontWeight, ObjectFit, SharedString, div, img, prelude::*, px};
use serde_json::{Value, json};

use super::studio::StudioTool;
use super::widgets::{Btn, Size, btn};
use crate::chrome::ToastKind;
use crate::feel::Lit;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Clone)]
struct Text {
    token: String,
    part: String,
    game: String,
    own: Option<String>,
    /// the %names% the game puts its numbers in place of
    numbers: Vec<String>,
}

impl Text {
    fn shown(&self) -> &str {
        self.own.as_deref().unwrap_or(&self.game)
    }
}

#[derive(Clone)]
struct Ability {
    ability: String,
    name: String,
    texts: Vec<Text>,
}

#[derive(Default)]
pub struct AbilityTextsUi {
    read: bool,
    filter: Option<Entity<TextInput>>,
    query: String,
    /// id, name, has texts of the player's
    heroes: Vec<(String, String, bool)>,
    hero: Option<String>,
    /// bumped on every hero open or Back so a late reply cannot land on the wrong view
    hero_req: u64,
    abilities: Vec<Ability>,
    picked: usize,
    /// token -> its field, made when first shown and kept while the hero is: switching abilities
    /// loses nothing typed
    fields: HashMap<String, Entity<TextInput>>,
    busy: bool,
}

/// What saving would send for a field holding `typed`: None for nothing, Some(None) to give the
/// game's words back.
fn change(typed: &str, t: &Text) -> Option<Option<String>> {
    let typed = typed.replace("\r\n", "\n");
    // untouched comes first: an own text a patch has since made the game's is not an edit
    if typed == t.shown() {
        return None;
    }
    let new = (!typed.trim().is_empty() && typed != t.game).then_some(typed);
    (new != t.own).then_some(new)
}

/// The numbers the typed text no longer names. An empty field has lost none: it means the game's text.
fn lost<'a>(typed: &str, numbers: &'a [String]) -> Vec<&'a str> {
    if typed.trim().is_empty() {
        return vec![];
    }
    numbers.iter().filter(|n| !typed.contains(n.as_str())).map(String::as_str).collect()
}

fn abilities_of(v: &Value) -> Vec<Ability> {
    let word = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let text = |t: &Value| Text {
        token: word(t, "token"),
        part: word(t, "part"),
        game: word(t, "game"),
        own: t["own"].as_str().map(str::to_string),
        numbers: t["numbers"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect(),
    };
    v["abilities"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| Ability {
            ability: word(a, "ability"),
            name: word(a, "name"),
            texts: a["texts"].as_array().into_iter().flatten().map(text).collect(),
        })
        .collect()
}

fn part_label(part: &str) -> String {
    match part {
        "name" => L!("Название"),
        "description" => L!("Описание"),
        "scepter" => L!("С Aghanim's Scepter"),
        "shard" => L!("С Aghanim's Shard"),
        "note" => L!("Заметка"),
        _ => L!("История"),
    }
}

fn part_rows(part: &str) -> usize {
    match part {
        "name" => 1,
        "description" => 5,
        "note" => 2,
        _ => 3,
    }
}

impl Shell {
    fn ability_texts_read(&mut self, cx: &mut Context<Self>) {
        self.studio.ability_texts.read = true;
        self.call("abilitytexts:heroes", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.studio.ability_texts.heroes = v["heroes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|h| {
                        (
                            h["hero"].as_str().unwrap_or("").to_string(),
                            h["name"].as_str().unwrap_or("").to_string(),
                            h["changed"] == true,
                        )
                    })
                    .collect();
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// `sent` is what was just saved, token and typed words: those fields take the new reading.
    fn ability_texts_hero(&mut self, hero: String, sent: Vec<(String, String)>, cx: &mut Context<Self>) {
        self.studio.ability_texts.hero_req = self.studio.ability_texts.hero_req.wrapping_add(1);
        let req = self.studio.ability_texts.hero_req;
        self.call("abilitytexts:hero", vec![json!(hero)], cx, move |this, r, cx| match r {
            Ok(v) => {
                let i = &mut this.studio.ability_texts;
                if i.hero_req != req {
                    return;
                }
                if i.hero.as_deref() == Some(hero.as_str()) {
                    // only what is typed and not saved stays; the rest is made again from the reading
                    let abilities = &i.abilities;
                    i.fields.retain(|token, field| {
                        let typed = field.read(cx).text();
                        let unsaved = abilities
                            .iter()
                            .flat_map(|a| &a.texts)
                            .any(|t| t.token == *token && change(typed, t).is_some());
                        unsaved && !sent.iter().any(|(t, s)| t == token && s == typed)
                    });
                } else {
                    i.fields.clear();
                    i.picked = 0;
                }
                i.abilities = abilities_of(&v);
                i.hero = Some(hero);
                cx.notify();
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    fn ability_texts_typed(&self, t: &Text, cx: &Context<Self>) -> String {
        self.studio
            .ability_texts
            .fields
            .get(&t.token)
            .map_or_else(|| t.shown().to_string(), |f| f.read(cx).text().to_string())
    }

    /// The fields that differ from what is saved: token, the words in the field, what to send.
    fn ability_texts_pending(&self, cx: &Context<Self>) -> Vec<(String, String, Option<String>)> {
        let i = &self.studio.ability_texts;
        i.abilities
            .iter()
            .flat_map(|a| &a.texts)
            .filter_map(|t| {
                let typed = i.fields.get(&t.token)?.read(cx).text();
                Some((t.token.clone(), typed.to_string(), change(typed, t)?))
            })
            .collect()
    }

    fn ability_texts_send(
        &mut self,
        rows: Vec<(String, String, Option<String>)>,
        done: String,
        cx: &mut Context<Self>,
    ) {
        let i = &mut self.studio.ability_texts;
        let Some(hero) = i.hero.clone() else { return };
        if i.busy || rows.is_empty() {
            return;
        }
        i.busy = true;
        let texts: Vec<Value> = rows.iter().map(|(token, _, text)| json!({ "token": token, "text": text })).collect();
        let sent: Vec<(String, String)> = rows.into_iter().map(|(token, typed, _)| (token, typed)).collect();
        self.call("abilitytexts:set", vec![json!(hero), json!(texts)], cx, move |this, r, cx| {
            this.studio.ability_texts.busy = false;
            match r {
                Ok(_) => {
                    this.toast(done, ToastKind::Ok, cx);
                    this.load_library(cx);
                    // the marks in the list of heroes
                    this.ability_texts_read(cx);
                    if this.studio.ability_texts.hero.as_deref() == Some(hero.as_str()) {
                        this.ability_texts_hero(hero, sent, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn ability_texts_field(&mut self, t: &Text, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = self.studio.ability_texts.fields.get(&t.token) {
            return field.clone();
        }
        let rows = part_rows(&t.part);
        let field = cx.new(|cx| {
            let mut input = TextInput::new("", cx).with_size(13.).with_rows(rows);
            input.set_text(t.shown(), cx);
            input.at_start();
            input
        });
        cx.subscribe(&field, |_, _, _: &text_input::Changed, cx| cx.notify()).detach();
        self.studio.ability_texts.fields.insert(t.token.clone(), field.clone());
        field
    }

    /// One text: its name, the button back to the game's words, the field and its numbers.
    fn ability_texts_row(&mut self, t: &Text, cx: &mut Context<Self>) -> AnyElement {
        let field = self.ability_texts_field(t, cx);
        let typed = field.read(cx).text().to_string();
        let gone = lost(&typed, &t.numbers);
        let back = (typed != t.game).then(|| {
            let (field, game) = (field.clone(), t.game.clone());
            btn(
                SharedString::from(format!("textBack-{}", t.token)),
                Btn::Ghost,
                Size::Xs,
                Some("restart_alt"),
                L!("Как в игре"),
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                field.update(cx, |f, cx| {
                    f.set_text(&game, cx);
                    f.at_start();
                })
            }))
        });
        let numbers = (!t.numbers.is_empty()).then(|| {
            let (said, colour) = if gone.is_empty() {
                (L!("Числа игра подставит сама: {0}", t.numbers.join(", ")), muted())
            } else {
                (L!("В тексте не осталось: {0}", gone.join(", ")), warning())
            };
            div().text_size(px(TEXT_XS)).text_color(colour).child(said)
        });
        div()
            .flex()
            // the list scrolls: it must not squeeze its rows to its own height
            .flex_none()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Shell::studio_side_label(part_label(&t.part), None))
                    .children(back),
            )
            .child(
                div()
                    .flex()
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(RADIUS_SM))
                    .bg(bg_elev())
                    .border_1()
                    .border_color(border())
                    .child(field),
            )
            .children(numbers)
            .into_any_element()
    }

    fn ability_texts_tab(&mut self, n: usize, a: &Ability, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let pic = self.spell_icon(&a.ability, cx);
        div()
            .id(SharedString::from(format!("textAbility-{}", a.ability)))
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(4.))
            .pl(px(4.))
            .pr(px(12.))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(if on { primary() } else { border() })
            .bg(if on { primary_dim() } else { surface() })
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if on { text() } else { muted() })
            .cursor_pointer()
            .hover(|s| s.text_color(text()))
            .lit(gpui::rgba(0), Some(if on { primary() } else { border_strong() }))
            .child(
                div()
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(RADIUS_XS))
                    .overflow_hidden()
                    .bg(bg_deep())
                    .child(match pic {
                        Some(p) => img(p).size_full().object_fit(ObjectFit::Cover).into_any_element(),
                        None => icon("bolt", 16.).text_color(faint()).into_any_element(),
                    }),
            )
            .child(a.name.clone())
            // a dot for texts of the player's own, saved
            .when(a.texts.iter().any(|t| t.own.is_some()), |d| {
                d.child(div().size(px(6.)).flex_none().rounded_full().bg(installed()))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.studio.ability_texts.picked = n;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The heroes, or one hero's abilities and the fields of the picked one.
    pub fn studio_ability_texts_body(&mut self, inner_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.ability_texts.read {
            self.ability_texts_read(cx);
        }
        let note = Shell::studio_note(L!(
            "Свои тексты видишь только ты. Чтобы изменения появились в игре, перезапусти Доту. После обновления Доты мод пересобирается сам."
        ));
        let Some(hero) = self.studio.ability_texts.hero.clone() else {
            if self.studio.ability_texts.filter.is_none() {
                let input = cx.new(|cx| TextInput::new(L!("Поиск…"), cx).with_size(13.));
                cx.subscribe(&input, |this, input, _: &text_input::Changed, cx| {
                    this.studio.ability_texts.query = input.read(cx).text().to_string();
                    cx.notify();
                })
                .detach();
                self.studio.ability_texts.filter = Some(input);
            }
            let i = &self.studio.ability_texts;
            let q = i.query.trim().to_lowercase();
            let items: Vec<(String, String, String, bool)> = i
                .heroes
                .iter()
                .filter(|h| q.is_empty() || h.1.to_lowercase().contains(&q) || h.0.contains(&q))
                .map(|(id, name, _)| (id.clone(), id.clone(), name.clone(), false))
                .collect();
            let marked: HashSet<String> = i.heroes.iter().filter(|h| h.2).map(|h| h.0.clone()).collect();
            let filter = i.filter.clone().expect("made above");
            let grid = self.studio_hero_grid(
                "textHero",
                inner_w,
                filter,
                &items,
                &marked,
                StudioTool::AbilityTexts.icon(),
                cx,
                |this, h, cx| this.ability_texts_hero(h, vec![], cx),
            );
            return div().flex().flex_col().gap(px(12.)).child(grid).child(note).into_any_element();
        };
        let i = &self.studio.ability_texts;
        let name = i.heroes.iter().find(|h| h.0 == hero).map_or(hero.clone(), |h| h.1.clone());
        let abilities = i.abilities.clone();
        let picked = i.picked.min(abilities.len().saturating_sub(1));
        let busy = i.busy;
        let portrait = self.portrait(&hero, cx);
        let head = self.studio_hero_head(portrait, false, name, "textsBack", cx, |this, cx| {
            let i = &mut this.studio.ability_texts;
            i.hero_req = i.hero_req.wrapping_add(1);
            i.hero = None;
            i.abilities.clear();
            i.fields.clear();
            i.picked = 0;
            cx.notify();
        });
        let mut body = div().flex().flex_col().gap(px(12.)).child(head);
        if let Some(a) = abilities.get(picked) {
            let mut tabs = div().flex().flex_wrap().gap(px(8.));
            for (n, a) in abilities.iter().enumerate() {
                tabs = tabs.child(self.ability_texts_tab(n, a, n == picked, cx));
            }
            // one id per ability, so each starts at its top
            let mut rows = div()
                .id(SharedString::from(format!("textsOf-{}", a.ability)))
                .flex()
                .flex_col()
                .gap(px(12.))
                .max_h(px(360.))
                .overflow_y_scroll()
                .pr(px(4.));
            for t in &a.texts {
                rows = rows.child(self.ability_texts_row(t, cx));
            }
            body = body.child(tabs).child(rows);
        } else {
            body = body.child(
                div()
                    .py(px(8.))
                    .text_size(px(TEXT_SM))
                    .text_color(muted())
                    .child(L!("У этого героя нет текстов способностей")),
            );
        }
        let pending = !self.ability_texts_pending(cx).is_empty();
        let save: AnyElement = if busy {
            Shell::studio_busy_btn("textsSaveBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("textsSaveBtn", Btn::Primary, Size::Md, Some("download"), L!("Сохранить"))
                .when(!pending, |b| b.opacity(0.45))
                .when(pending, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| {
                        let rows = this.ability_texts_pending(cx);
                        this.ability_texts_send(rows, L!("Тексты сохранены"), cx);
                    }))
                })
                .into_any_element()
        };
        let own = abilities.iter().flat_map(|a| &a.texts).any(|t| t.own.is_some());
        body.child(Shell::studio_actions().child(save).when(own, |d| {
            d.child(
                btn("textsClearBtn", Btn::Ghost, Size::Md, Some("restart_alt"), L!("Вернуть все из игры"))
                    .when(busy, |b| b.opacity(0.45))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let rows = this
                            .studio
                            .ability_texts
                            .abilities
                            .iter()
                            .flat_map(|a| &a.texts)
                            .filter(|t| t.own.is_some())
                            .map(|t| (t.token.clone(), this.ability_texts_typed(t, cx), None))
                            .collect();
                        this.ability_texts_send(rows, L!("Убрано"), cx);
                    })),
            )
        }))
        .child(note)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(game: &str, own: Option<&str>) -> Text {
        Text {
            token: "t".into(),
            part: "description".into(),
            game: game.into(),
            own: own.map(str::to_string),
            numbers: vec![],
        }
    }

    #[test]
    fn only_a_field_that_differs_from_what_is_saved_is_sent() {
        let fresh = said("game", None);
        assert_eq!(change("game", &fresh), None);
        assert_eq!(change("", &fresh), None, "nothing of the player's to take away");
        assert_eq!(change("mine", &fresh), Some(Some("mine".into())));
        assert_eq!(change("a\r\nb", &said("a\nb", None)), None);
        let edited = said("game", Some("mine"));
        assert_eq!(change("mine", &edited), None);
        assert_eq!(change("other", &edited), Some(Some("other".into())));
        assert_eq!(change("game", &edited), Some(None));
        assert_eq!(change("  ", &edited), Some(None));
        assert_eq!(change("same", &said("same", Some("same"))), None);
    }

    #[test]
    fn the_numbers_a_text_no_longer_names_are_listed() {
        let numbers = vec!["%duration%".to_string(), "%armor%".to_string()];
        assert!(lost("%armor% for %duration%", &numbers).is_empty());
        assert_eq!(lost("for %duration%", &numbers), ["%armor%"]);
        assert!(lost(" ", &numbers).is_empty());
    }

    #[test]
    fn a_hero_reads_with_his_texts() {
        let v = json!({ "abilities": [{ "ability": "axe_call", "name": "Call", "texts": [{ "token": "t", "part": "name", "game": "Call", "own": null, "numbers": ["%a%"] }] }] });
        let a = abilities_of(&v);
        assert_eq!(
            (a[0].ability.as_str(), a[0].texts[0].shown(), a[0].texts[0].numbers.len()),
            ("axe_call", "Call", 1)
        );
    }
}
