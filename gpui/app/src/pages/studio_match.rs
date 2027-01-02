//! The three "Матч" windows of the Workshop (renderer/studio/MatchOptionsModal.tsx,
//! studio/match-options.ts, views/studio-options.ts): the toggle rows of settings/GameFilesBlock.tsx
//! over the page. A switch writes with settings:set and reads the settings back; an exclusion list
//! is compound, so it is read again before it is written (studio-options.ts save).

use std::collections::HashMap;

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString};
use serde_json::{json, Value};

use super::settings::{row, row_first, row_wide};
use super::widgets::{btn, toggle_sw, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Default)]
pub struct MatchUi {
    /// the settings are read again when the window opens (openMatchOptions)
    pub refresh: bool,
    pub busy: bool,
    /// one search input per exclusion list (MatchLooks shows both at once)
    pub hero_inputs: HashMap<&'static str, Entity<TextInput>>,
}

/// match-options.ts matchLooksOn: any toggle of the "Вид героев у всех" window is on.
pub fn looks_on(s: &Value) -> bool {
    s["everyoneWearsMine"] == true || s["stockLookOn"] == true || s["heroPortraitsStock"] == true
}

/// match-options.ts matchWardsOn.
pub fn wards_on(s: &Value) -> bool {
    s["stockWards"] == true || s["stockCouriers"] == true || s["wardRings"] == true
}

/// match-options.ts matchPlusOn.
pub fn plus_on(s: &Value) -> bool {
    s["forceDotaPlus"] == true || s["allEmoticons"] == true
}

/// match-options.ts toggleExcluded: add or remove a hero id, without mutating the input.
pub fn toggle_excluded(list: &[String], id: &str) -> Vec<String> {
    if list.iter().any(|h| h == id) {
        list.iter().filter(|h| *h != id).cloned().collect()
    } else {
        let mut out = list.to_vec();
        out.push(id.to_string());
        out
    }
}

/// The ids of a settings list.
fn ids(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The heroes of a list as (id, name).
fn heroes(v: &Value) -> Vec<(String, String)> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|h| (h["id"].as_str().unwrap_or("").to_string(), h["name"].as_str().unwrap_or("").to_string()))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

/// settings/hero-suggest.ts: a name that starts with what was typed first ("sk": Skywrath Mage
/// before Tusk), then one with a word that does, then any that holds it.
fn suggestion_rank(name: &str, q: &str) -> u8 {
    let name = name.to_lowercase();
    if name.starts_with(q) {
        0
    } else if name.split([' ', '\'', '-']).any(|w| w.starts_with(q)) {
        1
    } else {
        2
    }
}

impl Shell {
    /// studio-options.ts save: read the whole settings back after a write.
    fn studio_match_reread(&mut self, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.studio.settings = v;
                this.load_settings(cx);
                this.load_library(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// studio-options.ts flip + save: show the new position at once, write it, read back.
    fn studio_match_flip(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if self.studio.match_ui.busy {
            return;
        }
        let on = self.studio.settings[key] != true;
        self.studio.settings[key] = json!(on);
        self.studio.match_ui.busy = true;
        self.call("settings:set", vec![json!(key), json!(on)], cx, |this, r, cx| {
            this.studio.match_ui.busy = false;
            match r {
                Ok(_) => this.studio_match_reread(cx),
                Err(e) => {
                    this.toast(e, ToastKind::Error, cx);
                    this.studio_match_reread(cx);
                }
            }
        });
        cx.notify();
    }

    /// studio-options.ts everyoneHero / stockLookHero: the list is compound, so it is read again
    /// before the id is toggled in it, and the write must not carry a stale copy.
    fn studio_match_hero(&mut self, key: &'static str, id: String, cx: &mut Context<Self>) {
        if self.studio.match_ui.busy {
            return;
        }
        let next = toggle_excluded(&ids(&self.studio.settings[key]), &id);
        self.studio.settings[key] = json!(next);
        self.studio.match_ui.busy = true;
        self.call("settings:get", vec![], cx, move |this, r, cx| {
            match r {
                Ok(s) => {
                    let next = toggle_excluded(&ids(&s[key]), &id);
                    this.studio.settings = s;
                    this.call("settings:set", vec![json!(key), json!(next)], cx, |this, r, cx| {
                        this.studio.match_ui.busy = false;
                        match r {
                            Ok(_) => this.studio_match_reread(cx),
                            Err(e) => {
                                this.toast(e, ToastKind::Error, cx);
                                this.studio_match_reread(cx);
                            }
                        }
                    });
                }
                Err(e) => {
                    this.studio.match_ui.busy = false;
                    this.toast(e, ToastKind::Error, cx);
                }
            }
        });
        cx.notify();
    }

    /// One toggle row (GameFilesBlock.tsx Row + Toggle).
    #[allow(clippy::too_many_arguments)]
    fn match_row(&mut self, first: bool, id: &'static str, label: String, hint: String, on: bool, enabled: bool, key: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let can = enabled && !self.studio.match_ui.busy;
        let r = if first { row_first(label, hint) } else { row(label, hint) };
        r.child(
            div()
                .id(id)
                .cursor_pointer()
                .child(toggle_sw(on, false))
                .when(!can, |d| d.opacity(0.45))
                .when(can, |d| d.on_click(cx.listener(move |this, _, _, cx| this.studio_match_flip(key, cx)))),
        )
        .into_any_element()
    }

    /// GameFilesBlock.tsx ExcludedHeroes: the picker, the chips of the excluded, and who the last
    /// build left out.
    #[allow(clippy::too_many_arguments)]
    fn excluded_heroes(&mut self, key: &'static str, list: &Value, excluded: &[String], left_out: &[String], label: String, hint: String, cx: &mut Context<Self>) -> AnyElement {
        let all = heroes(list);
        let name_of = |id: &str| all.iter().find(|(i, _)| i == id).map(|(_, n)| n.clone()).unwrap_or_else(|| id.to_string());
        let input = match self.studio.match_ui.hero_inputs.get(key) {
            Some(i) => i.clone(),
            None => {
                let i = cx.new(|cx| TextInput::new(L!("Имя героя…"), cx).with_size(13.));
                cx.subscribe(&i, |_, _, _: &text_input::Changed, cx| cx.notify()).detach();
                self.studio.match_ui.hero_inputs.insert(key, i.clone());
                i
            }
        };
        let q = input.read(cx).text().trim().to_lowercase();
        // a hundred heroes is a hundred chips: only the excluded are drawn, the rest are typed
        let matches: Vec<(String, String)> = if q.is_empty() {
            vec![]
        } else {
            let mut found: Vec<(String, String)> =
                all.iter().filter(|(id, name)| !excluded.contains(id) && (name.to_lowercase().contains(&q) || id.contains(&q))).cloned().collect();
            found.sort_by_cached_key(|(_, name)| (suggestion_rank(name, &q), name.clone()));
            found.truncate(8);
            found
        };
        let mut picker = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .h(px(32.))
                    .w(px(240.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(RADIUS_SM))
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .child(input),
            );
        for (id, name) in matches {
            let pick_id = id.clone();
            picker = picker.child(
                div()
                    .id(SharedString::from(format!("heropick-{key}-{id}")))
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(RADIUS_XS))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(TEXT_SM))
                    .cursor_pointer()
                    .lit(state_hover(), None)
                    .child(icon("add", 15.).text_color(faint()))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.studio_match_hero(key, pick_id.clone(), cx))),
            );
        }
        let chips: Vec<AnyElement> = excluded
            .iter()
            .map(|id| {
                let back = id.clone();
                div()
                    .id(SharedString::from(format!("heroout-{key}-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(12.))
                    .py(px(5.))
                    .rounded_full()
                    .border_1()
                    .border_color(border())
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(muted())
                    .cursor_pointer()
                    .hover(|s| s.border_color(border_strong()).text_color(text()).bg(surface()))
                    .child(name_of(id))
                    .child(icon("close", 13.))
                    .on_click(cx.listener(move |this, _, _, cx| this.studio_match_hero(key, back.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        // the first few left out, and how many more (ExcludedHeroes)
        let left_names: Vec<String> = left_out.iter().map(|id| name_of(id)).collect();
        let left = if left_names.len() > 10 {
            format!("{} {}", left_names[..10].join(", "), L!("и ещё {0}", left_names.len() - 10))
        } else {
            left_names.join(", ")
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(row_wide(label, hint).pl(px(16.)).child(picker))
            .when(!chips.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(4.)).pl(px(16.)).pt(px(4.)).pb(px(8.)).children(chips)))
            .when(!left_names.is_empty(), |d| {
                d.child(
                    div()
                        .px(px(16.))
                        .text_size(px(TEXT_SM))
                        .text_color(warning())
                        .line_height(gpui::relative(1.45))
                        .child(L!("Не поместились, иначе игра начала бы показывать чужие модели: {0}. Исключи тех, кто не нужен, чтобы освободить место.", left)),
                )
            })
            .into_any_element()
    }

    /// MatchOptionsModal: the rows of one of the three windows.
    pub fn studio_match_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.studio.match_ui.refresh {
            self.studio.match_ui.refresh = false;
            self.studio_match_reread(cx);
        }
        let s = self.studio.settings.clone();
        let table_on = s["schemaPatch"] == true;
        let mut body = div().flex().flex_col();
        if !table_on {
            let note = L!("Чтобы менять вид героев, варды и курьера, нужна таблица предметов");
            body = body.child(
                div()
                    .mb(px(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .py(px(12.))
                    .px(px(16.))
                    .rounded(px(RADIUS_SM))
                    .bg(alpha(warning(), 0.10))
                    .border_1()
                    .border_color(alpha(warning(), 0.40))
                    .text_size(px(TEXT_SM))
                    .child(div().flex_1().min_w_0().child(note))
                    .child(
                        btn("openItemTableSettingsBtn", Btn::Primary, Size::Sm, None, L!("Включить"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.allow_item_table(cx, |this, _, cx| {
                                    this.studio.match_ui.refresh = true;
                                    cx.notify();
                                });
                            })),
                    ),
            );
        }
        let head = |t: String, first: bool| div().when(!first, |d| d.mt(px(20.))).font_family(HEAD).text_size(px(TEXT_MD)).font_weight(gpui::FontWeight::BOLD).child(t);
        body = body.child(head(L!("Герои"), table_on));
            let everyone_on = s["everyoneWearsMine"] == true;
            let built = &s["everyoneBuilt"];
            body = body.child(self.match_row(true, "everyoneToggle", L!("Мой вид на всех, кто играет этим героем"), L!("Кто бы ни играл героем, которого ты собрал в конструкторе, союзник или враг, у тебя на экране он будет в твоих предметах. Видишь это только ты."), everyone_on, table_on, "everyoneWearsMine", cx));
            if table_on && everyone_on && built.as_array().is_some_and(|b| !b.is_empty()) {
                body = body.child(self.excluded_heroes("everyoneExcluded", built, &ids(&s["everyoneExcluded"]), &ids(&s["everyoneLeftOut"]), L!("Кроме героев"), L!("Все собранные герои, начиная с тех, что ты собирал последними, сколько выдержит игра. Исключи тех, кто не нужен."), cx));
            }
            body = body.child(self.match_row(false, "replaceWornToggle", L!("Мой вид поверх надетого в Доте"), L!("Если на герое надета купленная вещь, на твоём экране вместо неё будет то, что ты выбрал здесь. Где ничего не выбрано, останется купленная. Другие игроки видят твои вещи из Доты."), s["replaceWorn"] == true, true, "replaceWorn", cx));
            let stock_on = s["stockLookOn"] == true;
            body = body.child(self.match_row(false, "stockLookToggle", L!("Стандартная косметика у всех"), L!("Только у тебя: все герои в стандартных предметах. Персоны и арканы, меняющие героя, не трогаются."), stock_on, true, "stockLookOn", cx));
            if stock_on && s["stockLookHeroes"].as_array().is_some_and(|h| !h.is_empty()) {
                body = body.child(self.excluded_heroes("stockLookExcluded", &s["stockLookHeroes"], &ids(&s["stockLookExcluded"]), &ids(&s["stockLookLeftOut"]), L!("Оставить косметику у героев"), String::new(), cx));
            }
            body = body.child(self.match_row(false, "stockPortraitsToggle", L!("Обычные портреты героев"), L!("Аркана в конструкторе меняет портрет героя на верхней панели и в таблице счёта, а личность ещё и в сетке выбора. Включи, и портреты останутся как у Valve, а сам образ в матче не изменится."), s["heroPortraitsStock"] == true, true, "heroPortraitsStock", cx));
        body = body.child(head(L!("Варды и курьеры"), false));
            body = body
                .child(self.match_row(true, "stockWardsToggle", L!("Стандартные варды у всех"), L!("Только у тебя: каждый вард как обычный, той же модели и размера, без эффектов."), s["stockWards"] == true, table_on, "stockWards", cx))
                .child(self.match_row(false, "stockCouriersToggle", L!("Стандартный курьер у всех"), L!("Только у тебя: каждый курьер как ослик по умолчанию, без эффектов."), s["stockCouriers"] == true, table_on, "stockCouriers", cx))
                .child(self.match_row(false, "wardRingsToggle", L!("Кольца обзора у вардов"), L!("Жёлтое кольцо - обзор Observer (1600), синее - где Sentry видит невидимых (1050). Видно у всех вардов, которые ты видишь."), s["wardRings"] == true, true, "wardRings", cx));
        body = body.child(head(L!("Dota Plus и чат"), false));
            body = body
                .child(self.match_row(true, "forceDotaPlusToggle", L!("Dota Plus принудительно"), L!("Игра показывает всё, что открывает Dota Plus, как при подписке. Но после матча экран итогов может остаться пустым, а Dota - закрыться: тогда выключи. Приложение прописывает это в gameinfo.gi игры при каждом запуске. Заработает после перезапуска Dota."), s["forceDotaPlus"] == true, true, "forceDotaPlus", cx))
                .child(self.match_row(false, "allEmoticonsToggle", L!("Все смайлики в чате"), L!("Любой смайлик в чате, а не только твои. Приложение прописывает это в gameinfo.gi игры при каждом запуске. Заработает после перезапуска Dota."), s["allEmoticons"] == true, true, "allEmoticons", cx));
        body.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_starts_with_it_comes_before_one_that_holds_it() {
        assert_eq!((suggestion_rank("Skywrath Mage", "sk"), suggestion_rank("Tusk", "sk")), (0, 2));
        assert_eq!(suggestion_rank("Nature's Prophet", "pro"), 1);
    }

    #[test]
    fn excluded_toggles_both_ways() {
        let list = vec!["antimage".to_string(), "juggernaut".to_string()];
        assert_eq!(toggle_excluded(&list, "antimage"), vec!["juggernaut".to_string()]);
        let out = toggle_excluded(&list, "axe");
        assert_eq!(out.len(), 3);
        assert_eq!(list.len(), 2, "the input is not mutated");
    }

    #[test]
    fn statuses_read_any_toggle() {
        let s = json!({ "heroPortraitsStock": true });
        assert!(looks_on(&s));
        let s = json!({ "wardRings": true });
        assert!(wards_on(&s));
        let s = json!({ "allEmoticons": true });
        assert!(plus_on(&s));
        assert!(!looks_on(&json!({})));
    }
}
