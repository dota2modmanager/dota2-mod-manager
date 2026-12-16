//! The rank medal and hero levels window (renderer/catalog/rank/RankModal.tsx,
//! views/catalog/rank.ts): a medal (or the player's own), then a level from 1 to 30 for every hero
//! or for some, each with the badge tier it earns, then the build. The pictures are the game's own
//! (rank:pictures); the levels are stepped with - and +, the web's number field and range.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{div, img, prelude::*, px, AnyElement, Context, Entity, FontWeight, Image, ObjectFit, SharedString};
use serde_json::{json, Value};

use super::widgets::{btn, Btn, Size};
use crate::chrome::ToastKind;
use crate::i18n::{self, Lang};
use crate::icons::icon;
use crate::text_input::{self, TextInput};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Default)]
pub struct RankUi {
    /// rank:state: { installed, heroes, vrf }
    pub state: Option<Value>,
    read: bool,
    loading: bool,
    /// the look being picked: { medal, levels, every }
    pub look: Value,
    /// rank:pictures decoded: the medals by picture name, the six badge tiers
    pub medals: HashMap<String, Arc<Image>>,
    pub badges: Vec<Arc<Image>>,
    pics_loading: bool,
    pub filter_input: Option<Entity<TextInput>>,
    /// "tool" while ValveResourceFormat downloads, "build" while the pak builds
    pub busy: Option<&'static str>,
}

/// RankModal.tsx TIER_FROM: the first level of each badge tier.
const TIER_FROM: [i64; 6] = [1, 6, 12, 18, 25, 30];
const ROMAN: [&str; 5] = ["I", "II", "III", "IV", "V"];

/// RankModal.tsx tierOf: the badge tier a level earns.
pub fn tier_of(level: i64) -> usize {
    TIER_FROM.iter().filter(|from| level >= **from).count().saturating_sub(1)
}

/// RankModal.tsx picture: the medal's picture name; Immortal's tops have their own.
pub fn medal_picture(tier: i64, top: i64) -> String {
    if tier == 8 && top > 0 {
        let suffix = match top {
            5000 => "a",
            100 => "b",
            _ => "c",
        };
        format!("rank8{suffix}")
    } else {
        format!("rank{tier}")
    }
}

/// RankModal.tsx TIERS: the game's own names of the tiers, by language.
fn tier_names() -> &'static [&'static str] {
    match i18n::lang() {
        Lang::Ru => &["Без ранга", "Рекрут", "Страж", "Рыцарь", "Герой", "Легенда", "Властелин", "Божество", "Титан"],
        Lang::Zh => &["未校准", "先锋", "卫士", "中军", "统帅", "传奇", "万古流芳", "超凡入圣", "冠绝一世"],
        Lang::En => &["Uncalibrated", "Herald", "Guardian", "Crusader", "Archon", "Legend", "Ancient", "Divine", "Immortal"],
    }
}

/// RankModal.tsx level field: a level is 1 to 30, anything else is "not set".
pub fn clamp_level(n: i64) -> Option<i64> {
    (1..=30).contains(&n).then_some(n)
}

/// The look as the window starts it: the one installed, or nothing picked.
fn fresh_look(installed: &Value) -> Value {
    let look = &installed["look"];
    if look.is_object() {
        look.clone()
    } else {
        json!({ "medal": null, "levels": {}, "every": null })
    }
}

impl Shell {
    /// rank.ts load + loadPictures: the state, then the pictures out of the game.
    fn studio_rank_load(&mut self, cx: &mut Context<Self>) {
        self.studio.rank.read = true;
        self.studio.rank.loading = true;
        self.call("rank:state", vec![], cx, |this, r, cx| {
            this.studio.rank.loading = false;
            match r {
                Ok(v) => {
                    this.studio.rank.look = fresh_look(&v["installed"]);
                    this.studio.rank.state = Some(v.clone());
                    this.studio.rank_state = Some(v);
                    this.studio_rank_pictures(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    fn studio_rank_pictures(&mut self, cx: &mut Context<Self>) {
        if self.studio.rank.pics_loading {
            return;
        }
        self.studio.rank.pics_loading = true;
        self.call("rank:pictures", vec![], cx, |this, r, cx| {
            this.studio.rank.pics_loading = false;
            match r {
                Ok(v) => {
                    this.studio.rank.medals = v["medals"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter_map(|(k, uri)| uri.as_str().and_then(crate::previews::from_data_uri).map(|img| (k.clone(), img)))
                        .collect();
                    this.studio.rank.badges = v["badges"].as_array().into_iter().flatten().filter_map(|uri| uri.as_str().and_then(crate::previews::from_data_uri)).collect();
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
    }

    /// rank.ts install: the look goes to the core, the mod lands in My mods.
    fn studio_rank_install(&mut self, cx: &mut Context<Self>) {
        if self.studio.rank.busy.is_some() {
            return;
        }
        let look = self.studio.rank.look.clone();
        self.studio.rank.busy = Some("build");
        self.call("rank:install", vec![look], cx, |this, r, cx| {
            this.studio.rank.busy = None;
            match r {
                Ok(_) => {
                    this.toast(L!("Собрано и стоит в «Моих модах»"), ToastKind::Ok, cx);
                    this.load_library(cx);
                    this.studio_rank_load(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
        });
        cx.notify();
    }

    /// rank.ts getTool: ValveResourceFormat reads the medals' compressed pictures.
    fn studio_rank_tool(&mut self, cx: &mut Context<Self>) {
        if self.studio.rank.busy.is_some() {
            return;
        }
        self.studio.rank.busy = Some("tool");
        self.call("tools:install", vec![json!("vrf")], cx, |this, r, cx| {
            this.studio.rank.busy = None;
            if let Err(e) = r {
                this.toast(e, ToastKind::Error, cx);
            }
            this.studio_rank_load(cx);
        });
        cx.notify();
    }

    /// A - or + step of a level (the web's number field and range).
    fn rank_step(&mut self, id: SharedString, glyph: &'static str, enabled: bool, click: impl Fn(&mut Self, &mut Context<Self>) + 'static, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .size(px(24.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(border())
            .text_color(muted())
            .when(!enabled, |d| d.opacity(0.4))
            .when(enabled, |d| {
                d.cursor_pointer().hover(|s| s.bg(surface_hover()).text_color(text())).on_click(cx.listener(move |this, _, _, cx| click(this, cx)))
            })
            .child(icon(glyph, 15.))
    }

    /// The badge of a level: its tier's picture and the number (RankModal.tsx Badge).
    fn rank_badge(&self, level: Option<i64>) -> gpui::Div {
        let img = level.and_then(|l| self.studio.rank.badges.get(tier_of(l)).cloned());
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(match img {
                Some(img) => gpui::img(img).size(px(22.)).object_fit(ObjectFit::Contain).into_any_element(),
                None => div().size(px(22.)).into_any_element(),
            })
            .child(div().font_weight(FontWeight::BOLD).text_size(px(TEXT_SM)).child(level.map(|l| l.to_string()).unwrap_or_else(|| "-".to_string())))
    }

    /// RankModal: the medals, the levels, the build.
    pub fn studio_rank_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.studio.rank.read {
            self.studio_rank_load(cx);
        }
        let Some(state) = self.studio.rank.state.clone() else {
            return if self.studio.rank.loading {
                div().child(Shell::studio_busy_btn("rankLoading", L!("Собираю…"))).into_any_element()
            } else {
                Shell::studio_note(L!("Не удалось прочитать файлы игры")).into_any_element()
            };
        };
        let look = self.studio.rank.look.clone();
        let names = tier_names();
        let med = &look["medal"];
        let tier = med["tier"].as_i64().unwrap_or(-1);
        let stars = med["stars"].as_i64().unwrap_or(1);
        let top = med["top"].as_i64().unwrap_or(0);
        let every = look["every"].as_i64();
        let levels = look["levels"].clone();
        let busy = self.studio.rank.busy;
        let installed = !state["installed"].is_null();
        let vrf = state["vrf"].as_bool().unwrap_or(false);

        // the medal buttons: "Моя", then the nine tiers with their pictures
        let mut medals: Vec<AnyElement> = vec![];
        let mine_on = med.is_null();
        medals.push(
            div()
                .id("rankMine")
                .w(px(66.))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .p(px(6.))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(if mine_on { primary() } else { border() })
                .when(mine_on, |d| d.bg(primary_dim()))
                .cursor_pointer()
                .hover(|s| s.border_color(border_strong()))
                .child(icon("person", 30.).text_color(if mine_on { primary() } else { muted() }))
                .child(div().text_size(px(10.5)).text_color(muted()).child(L!("Моя")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.studio.rank.look["medal"] = Value::Null;
                    cx.notify();
                }))
                .into_any_element(),
        );
        for (t, name) in names.iter().enumerate() {
            let t = t as i64;
            let on = tier == t;
            let pic_name = if on { medal_picture(t, top) } else { format!("rank{t}") };
            let pic = self.studio.rank.medals.get(&pic_name).cloned();
            let keep_stars = stars;
            medals.push(
                div()
                    .id(SharedString::from(format!("rankMedal{t}")))
                    .w(px(66.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .p(px(6.))
                    .rounded(px(RADIUS_SM))
                    .border_1()
                    .border_color(if on { primary() } else { border() })
                    .when(on, |d| d.bg(primary_dim()))
                    .cursor_pointer()
                    .hover(|s| s.border_color(border_strong()))
                    .child(match pic {
                        Some(pic) => img(pic).size(px(34.)).object_fit(ObjectFit::Contain).into_any_element(),
                        None => icon("military_tech", 30.).text_color(if on { primary() } else { muted() }).into_any_element(),
                    })
                    .child(div().text_size(px(10.5)).text_color(muted()).text_center().child(name.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.studio.rank.look["medal"] = json!({ "tier": t, "stars": keep_stars, "top": 0 });
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let mut medal_side = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(L!("Медаль")))
            .child(div().flex().flex_wrap().gap(px(6.)).children(medals));
        if (1..=7).contains(&tier) {
            let mut row = div().flex().flex_wrap().gap(px(6.));
            for (i, r) in ROMAN.iter().enumerate() {
                let n = i as i64 + 1;
                let on = stars == n;
                row = row.child(
                    div()
                        .id(SharedString::from(format!("rankStar{n}")))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(if on { primary() } else { border() })
                        .when(on, |d| d.bg(primary_dim()).text_color(primary()))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|s| s.border_color(border_strong()))
                        .child(format!("{} {r}", names[tier as usize]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.studio.rank.look["medal"]["stars"] = json!(n);
                            cx.notify();
                        })),
                );
            }
            medal_side = medal_side.child(row);
        }
        if tier == 8 {
            let mut row = div().flex().flex_wrap().gap(px(6.));
            for t in [0i64, 5000, 100, 10] {
                let on = top == t;
                let label = if t > 0 { L!("Топ {0}", t) } else { names[8].to_string() };
                row = row.child(
                    div()
                        .id(SharedString::from(format!("rankTop{t}")))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_full()
                        .border_1()
                        .border_color(if on { primary() } else { border() })
                        .when(on, |d| d.bg(primary_dim()).text_color(primary()))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .hover(|s| s.border_color(border_strong()))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.studio.rank.look["medal"]["top"] = json!(t);
                            cx.notify();
                        })),
                );
            }
            medal_side = medal_side.child(row);
        }

        // every hero at one level, stepped 0 (as in the game) to 30
        let every_cur = every.unwrap_or(0);
        let every_down = self.rank_step("rankEveryDown".into(), "remove", every_cur > 0, |this, cx| {
            let n = this.studio.rank.look["every"].as_i64().unwrap_or(0) - 1;
            this.studio.rank.look["every"] = json!(clamp_level(n));
            cx.notify();
        }, cx);
        let every_up = self.rank_step("rankEveryUp".into(), "add", every_cur < 30, |this, cx| {
            let n = this.studio.rank.look["every"].as_i64().unwrap_or(0) + 1;
            this.studio.rank.look["every"] = json!(clamp_level(n));
            cx.notify();
        }, cx);
        let every_row = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().flex_1().min_w_0().child(L!("Всем героям")))
            .child(self.rank_badge(every))
            .when(every.is_none(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("как в игре"))))
            .child(every_down)
            .child(every_up);

        // the heroes, filtered by what is typed
        if self.studio.rank.filter_input.is_none() {
            let input = cx.new(|cx| TextInput::new(L!("Найти героя"), cx).with_size(13.));
            cx.subscribe(&input, |_, _, _: &text_input::Changed, cx| cx.notify()).detach();
            self.studio.rank.filter_input = Some(input);
        }
        let input = self.studio.rank.filter_input.clone().unwrap();
        let q = input.read(cx).text().trim().to_lowercase();
        let heroes: Vec<(String, String)> = state["heroes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|h| (h["id"].as_str().unwrap_or("").to_string(), h["name"].as_str().unwrap_or("").to_string()))
            .filter(|(id, name)| q.is_empty() || name.to_lowercase().contains(&q) || id.contains(&q))
            .collect();
        let mut list = div().id("rankHeroList").flex().flex_col().max_h(px(320.)).overflow_y_scroll();
        for (id, name) in &heroes {
            let own = levels[id.as_str()].as_i64();
            let shown = own.or(every);
            let cur = shown.unwrap_or(0);
            let hid = id.clone();
            let down = self.rank_step(SharedString::from(format!("rankDown-{id}")), "remove", cur > 0, move |this, cx| {
                let n = this.studio.rank.look["levels"][hid.as_str()].as_i64().or(this.studio.rank.look["every"].as_i64()).unwrap_or(0) - 1;
                match clamp_level(n) {
                    Some(n) => this.studio.rank.look["levels"][hid.as_str()] = json!(n),
                    None => {
                        if let Some(o) = this.studio.rank.look["levels"].as_object_mut() {
                            o.remove(hid.as_str());
                        }
                    }
                }
                cx.notify();
            }, cx);
            let hid = id.clone();
            let up = self.rank_step(SharedString::from(format!("rankUp-{id}")), "add", cur < 30, move |this, cx| {
                let n = this.studio.rank.look["levels"][hid.as_str()].as_i64().or(this.studio.rank.look["every"].as_i64()).unwrap_or(0) + 1;
                this.studio.rank.look["levels"][hid.as_str()] = json!(clamp_level(n));
                cx.notify();
            }, cx);
            let portrait = self.portrait(id, cx);
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .py(px(5.))
                    .px(px(6.))
                    .rounded(px(RADIUS_XS))
                    .when(own.is_some(), |d| d.bg(primary_dim()))
                    .child(match portrait {
                        Some(p) => img(p).w(px(26.)).h(px(34.)).rounded(px(3.)).object_fit(ObjectFit::Cover).into_any_element(),
                        None => div().w(px(26.)).h(px(34.)).rounded(px(3.)).bg(bg_elev()).into_any_element(),
                    })
                    .child(div().flex_1().min_w_0().truncate().text_size(px(TEXT_SM)).child(name.clone()))
                    .child(self.rank_badge(shown))
                    .child(down)
                    .child(up),
            );
        }
        if heroes.is_empty() {
            list = list.child(div().py(px(12.)).text_color(muted()).child(L!("Ничего не нашлось")));
        }
        let levels_side = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(L!("Уровни героев")))
            .child(every_row)
            .child(
                div()
                    .h(px(32.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(surface())
                    .border_1()
                    .border_color(border())
                    .child(input),
            )
            .child(list);

        let install = if busy == Some("build") {
            Shell::studio_busy_btn("rankInstallBtn", L!("Собираю…")).into_any_element()
        } else {
            btn("rankInstallBtn", Btn::Primary, Size::Md, Some("download"), if installed { L!("Обновить") } else { L!("Поставить") })
                .when(busy.is_some(), |d| d.opacity(0.45))
                .when(busy.is_none(), |d| d.on_click(cx.listener(|this, _, _, cx| this.studio_rank_install(cx))))
                .into_any_element()
        };
        let mut actions = Shell::studio_actions().child(install);
        if !vrf {
            let tool_busy = busy == Some("tool");
            actions = actions.child(
                btn("rankToolBtn", Btn::Ghost, Size::Md, Some(if tool_busy { "progress_activity" } else { "image" }), L!("Показать картинки медалей"))
                    .when(busy.is_some(), |d| d.opacity(0.45))
                    .when(busy.is_none(), |d| d.on_click(cx.listener(|this, _, _, cx| this.studio_rank_tool(cx)))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(medal_side)
            .child(levels_side)
            .child(actions)
            .child(Shell::studio_note(L!("Другие игроки видят твою настоящую медаль и уровни. Выбранная медаль у тебя на экране стоит у всех игроков. После обновления Доты приложение соберёт всё заново само.")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_start_where_rank_look_rs_has_them() {
        assert_eq!(tier_of(0), 0);
        assert_eq!(tier_of(1), 0);
        assert_eq!(tier_of(5), 0);
        assert_eq!(tier_of(6), 1);
        assert_eq!(tier_of(12), 2);
        assert_eq!(tier_of(18), 3);
        assert_eq!(tier_of(25), 4);
        assert_eq!(tier_of(30), 5);
    }

    #[test]
    fn immortal_tops_have_their_own_pictures() {
        assert_eq!(medal_picture(3, 0), "rank3");
        assert_eq!(medal_picture(8, 0), "rank8");
        assert_eq!(medal_picture(8, 5000), "rank8a");
        assert_eq!(medal_picture(8, 100), "rank8b");
        assert_eq!(medal_picture(8, 10), "rank8c");
    }

    #[test]
    fn a_level_is_one_to_thirty() {
        assert_eq!(clamp_level(0), None);
        assert_eq!(clamp_level(1), Some(1));
        assert_eq!(clamp_level(30), Some(30));
        assert_eq!(clamp_level(31), None);
    }

    #[test]
    fn a_fresh_look_starts_empty() {
        let look = fresh_look(&Value::Null);
        assert!(look["medal"].is_null());
        assert_eq!(look["levels"], json!({}));
        let installed = json!({ "look": { "medal": { "tier": 2, "stars": 3, "top": 0 } } });
        assert_eq!(fresh_look(&installed)["medal"]["tier"], json!(2));
    }
}
