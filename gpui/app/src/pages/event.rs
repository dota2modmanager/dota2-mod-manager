//! The Event tab (renderer/views/event.ts, event/EventScreen.tsx, styles/event.css): the banner, the
//! road of rewards, the two sides, and under them the hide-and-seek, the mini-games and the feed.
//! The numbers are the event Worker's, through `event:state` (the game), `event:road` (the count)
//! and `event:act` (one move); this window keeps the last answer and asks again. All of the state
//! sits in EventUi, one field of the Shell. What is drawn is worked out in event_model.rs.
//! Not here: the snowfall itself and the canvas games (event_games.rs says which), and the gift's
//! handing-over (event_reveal.rs).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, AnyElement, Context, Div, FontWeight,
    Rgba, SharedString, Window,
};
use serde_json::{json, Value};

use super::event_games::{game_rules, game_title, games_for};
use super::event_model::*;
use super::event_play::{info, Arena, H};
use super::event_snow::DEFAULT_SNOW;
use super::widgets::{btn, Btn, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::i18n::number;
use crate::icons::icon;
use crate::motion::{CardIn, Enters};
use crate::theme::*;
use crate::{L, Shell};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum EventTab {
    #[default]
    Hide,
    Games,
    Feed,
}

/// One play of a mini-game: the run, whether it is going, and how it ended.
pub struct Play {
    pub id: &'static str,
    pub arena: Arena,
    pub live: bool,
    /// the score and whether it is a record, once it has ended
    pub result: Option<(i64, bool)>,
    pub run: u64,
}

pub struct EventUi {
    pub view: View,
    /// the Worker has answered the game at least once
    pub live: bool,
    /// the road's count, once the Worker has told it
    pub downloads: Option<i64>,
    pub road_dates: (i64, i64),
    pub tab: EventTab,
    pub snow: i64,
    pub bests: HashMap<String, i64>,
    pub rules_open: bool,
    pub help_open: bool,
    pub play: Option<Play>,
    pub play_gen: u64,
    /// the Worker's last answer as it came, drawn again with the builder's titles every frame
    pub raw: Option<Value>,
    /// the lines of the feed this window saw open a mark of the road (source.ts local)
    pub local_feed: Vec<FeedRow>,
    pub sky: super::event_snow::Sky,
    pub winter: super::event_winter::WinterDressing,
    /// where the games field is in the window: x, y and width, told by its canvas
    /// pixels to a unit of the field: the window's height decides
    pub field_k: f32,
    pub field: Rc<Cell<[f32; 4]>>,
    pub reveal: Option<super::event_reveal::Reveal>,
    /// stash id -> the builder slot it was found in (source.ts placed)
    pub placed: HashMap<String, String>,
    ticking: bool,
    told: bool,
    asked: Option<Instant>,
    road_asked: Option<Instant>,
}

impl Default for EventUi {
    fn default() -> Self {
        Self {
            view: View::default(),
            live: false,
            downloads: None,
            road_dates: (0, 0),
            tab: EventTab::default(),
            snow: DEFAULT_SNOW,
            bests: HashMap::new(),
            rules_open: false,
            help_open: false,
            play: None,
            play_gen: 0,
            raw: None,
            local_feed: Vec::new(),
            sky: super::event_snow::Sky::default(),
            winter: super::event_winter::WinterDressing::default(),
            field_k: 1.,
            field: Rc::new(Cell::new([0.; 4])),
            reveal: None,
            placed: HashMap::new(),
            ticking: false,
            told: false,
            asked: None,
            road_asked: None,
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn side_colour(s: Side) -> Rgba {
    match s {
        Side::Keepers => rgb(0xd8283c),
        Side::Pranksters => rgb(0x8e5bd8),
    }
}

/// `.ev-card`
fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(20.))
        .py(px(16.))
        .rounded(px(RADIUS_LG))
        .bg(surface())
        .border_1()
        .border_color(border())
        .min_w_0()
}

/// `.ev-chip`
fn chip(t: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px(px(12.))
        .py(px(3.))
        .rounded_full()
        .bg(primary_dim())
        .text_color(primary())
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .child(t.into())
}

fn empty_note(ic: &str, t: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .p_6()
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(border())
        .text_color(muted())
        .child(icon(ic, 18.))
        .child(t)
}

impl Shell {
    /// views/event.ts: the tab is drawn again every time it is shown; the state is asked then, and
    /// every minute while it is open.
    pub fn event_visit(&mut self, cx: &mut Context<Self>) {
        self.event.told = false;
        self.event_ask(cx);
        self.event_road(cx);
        self.call("settings:get", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.event_read_winter(&v["winter"]);
            }
        });
        self.event_clock(cx);
    }

    /// views/event.ts initEventTab: the event's own clock, started once while the event runs, on the
    /// screen or not. It asks the Worker on its schedule (`poll_due`) and redraws the screen.
    pub fn event_clock(&mut self, cx: &mut Context<Self>) {
        if self.event.ticking {
            return;
        }
        self.event.ticking = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |this, cx| this.event_tick(cx)).is_err() {
                break;
            }
        })
        .detach();
    }

    /// The first asks of a started window: the game and the road, quietly (a silent server is told
    /// only on the screen).
    pub fn event_start(&mut self, cx: &mut Context<Self>) {
        if !event_season_on() {
            return;
        }
        self.event_ask(cx);
        self.event_road(cx);
        self.event_clock(cx);
    }

    /// ui/winter.ts winterPrefs: the snowfall (DEFAULT_SNOW when unset) and the best of each game.
    pub fn event_read_winter(&mut self, w: &Value) {
        self.event.snow = w["snow"].as_i64().unwrap_or(DEFAULT_SNOW).clamp(0, 3);
        self.event.sky.set_level(self.event.snow);
        self.event.bests = w["bests"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| v.as_i64().filter(|n| *n > 0).map(|n| (k.clone(), n)))
            .collect();
    }

    /// The clock: a second at a time, the Worker asked on its schedule, never while the window is
    /// not the one in use. The screen is drawn again only while it is shown.
    fn event_tick(&mut self, cx: &mut Context<Self>) {
        if !self.event.sky.active {
            return;
        }
        let on_screen = self.page == crate::Page::Event;
        if poll_due(on_screen, Poll::Game, self.event.asked.map(|t| t.elapsed())) {
            self.event_ask(cx);
        }
        if poll_due(on_screen, Poll::Road, self.event.road_asked.map(|t| t.elapsed())) {
            self.event_road(cx);
        }
        if on_screen {
            cx.notify();
        }
    }

    /// source.ts ask: the game as the Worker keeps it. A failed ask keeps the last answer; the
    /// screen says the server is silent, and the first failure of a visit is told once.
    pub fn event_ask(&mut self, cx: &mut Context<Self>) {
        self.event.asked = Some(Instant::now());
        self.call("event:state", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                this.event.raw = Some(v);
                this.event_place();
                this.event.live = true;
            }
            Err(e) => {
                if !this.event.told && !this.event.live && this.page == crate::Page::Event {
                    this.event.told = true;
                    this.toast(gift_or_plain(&e), ToastKind::Error, cx);
                }
            }
        });
    }

    /// source.ts take: the road's count; a mark crossed while this window watched is news, in the
    /// name of the download that crossed it.
    fn event_take(&mut self, n: Option<i64>, last: Option<(String, String)>) {
        if let (Some(was), Some(now), Some((who, title))) = (self.event.downloads, n, last)
            && let Some(at) = crossed_mark(was, now)
        {
            let title = format!("«{title}»");
            self.event.local_feed.insert(0, FeedRow { who, side: None, text: L!("скачивает {0}, и это {1}-е скачивание: открыт новый этап дороги", title, number(at)), points: None, at: now_ms() });
            self.event.local_feed.truncate(10);
        }
        self.event.downloads = n;
        if let Some(d) = n {
            self.lib.rewards.road = Some(d.max(0) as u64);
        }
    }

    /// views/event.ts eventDownload: a catalog mod came down through the app, so it goes up to the
    /// road while the event runs. Nothing waits on it and a failure is dropped: the install happened.
    pub fn event_download(&mut self, category: &str, group: Option<&str>, name: &str, cx: &mut Context<Self>) {
        let Some(key) = download_key(category, group, name).filter(|_| event_season_on()) else { return };
        let who = self.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_else(|| L!("Ты"));
        let title = name.to_string();
        // the Worker counts a mod once per account; its answer is the road's count right after it
        self.call_raw("event:download", vec![json!(key)], cx, move |this, r, _| {
            let Ok(v) = r else { return };
            if !v["error"].is_null() || !v["counted"].as_bool().unwrap_or(false) {
                return;
            }
            if let Some(n) = v["downloads"].as_f64() {
                this.event_take(Some(n as i64), Some((who, title)));
            }
        });
    }

    /// source.ts refreshRoad: the count of downloads.
    fn event_road(&mut self, cx: &mut Context<Self>) {
        self.event.road_asked = Some(Instant::now());
        self.call("event:road", vec![], cx, |this, r, cx| match r {
            Ok(v) => {
                let last = v["feed"].get(0).filter(|l| l["who"].is_string()).map(|l| (l["who"].as_str().unwrap_or("").to_string(), l["title"].as_str().unwrap_or("").to_string()));
                this.event_take(v["downloads"].as_f64().map(|n| n as i64), last);
                let at = |k: &str| v[k].as_str().and_then(parse_iso).unwrap_or(0);
                this.event.road_dates = (at("startsAt"), at("endsAt"));
            }
            Err(e) => {
                if !this.event.told && this.event.downloads.is_none() && this.page == crate::Page::Event {
                    this.event.told = true;
                    this.toast(gift_or_plain(&e), ToastKind::Error, cx);
                }
            }
        });
    }

    /// One move of the game, then the game asked again so everybody's part of it is drawn.
    fn event_act(&mut self, action: &'static str, body: Value, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static) {
        self.call("event:act", vec![json!(action), body], cx, move |this, r, cx| {
            then(this, r, cx);
            this.event_ask(cx);
        });
    }

    /// source.ts place: where the open stashes went, found among the builder's slots. Asked again
    /// when the Worker answers and when the slots arrive.
    pub fn event_place(&mut self) {
        let (Some(raw), Some(items)) = (self.event.raw.as_ref(), self.items.as_ref()) else { return };
        let slots: Vec<&str> = items.slots.iter().map(|s| s.slot.as_str()).filter(|s| s.starts_with("item:")).collect();
        place_hidden(&hidden_of(raw), &slots, &mut self.event.placed);
    }

    /// hide.ts withStashes for one slot of the builder: its items while things are hidden.
    pub fn event_slot_items(&self, slot_ix: usize) -> Vec<crate::items_data::ItemOption> {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return vec![] };
        let Some(raw) = self.event.raw.as_ref().filter(|_| event_season_on()) else { return slot.options.clone() };
        let from = |s: &str, id: &str| self.items.as_ref().and_then(|d| d.slots.iter().find(|x| x.slot == s)).and_then(|x| x.options.iter().find(|o| o.id == id).cloned());
        with_stashes(&slot.slot, slot.options.clone(), &hidden_of(raw), &self.event.placed, slot.picked.as_deref(), &from)
    }

    /// The side the Worker knows this account on.
    fn event_side(&self) -> Option<Side> {
        self.event.raw.as_ref().and_then(|g| g["me"]["side"].as_str()).and_then(Side::parse)
    }

    /// hide.ts hideVote for the item chosen on a slot.
    pub fn event_hide_vote(&self, slot_ix: usize, item_id: &str) -> Option<HideVote> {
        let raw = self.event.raw.as_ref().filter(|_| event_season_on())?;
        let slot = self.items.as_ref().and_then(|d| d.slots.get(slot_ix))?;
        let votes: Vec<String> = raw["me"]["myVotes"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
        hide_vote(self.event_side(), item_id, slot.empty_id(), slot.persona.is_none() && !slot.ability_fx, &hidden_of(raw), &votes)
    }

    /// hide.ts castHide: the vote for an item of a slot, or its taking back; the game is asked again after.
    pub fn event_cast_hide(&mut self, slot_ix: usize, item_id: String, cx: &mut Context<Self>) {
        let Some(slot) = self.items.as_ref().and_then(|d| d.slots.get(slot_ix)) else { return };
        let name = slot.options.iter().find(|o| o.id == item_id).map(|o| o.name.to_string()).unwrap_or_default();
        let body = json!({ "itemId": item_id, "name": name, "from": slot.slot });
        if self.event_side() != Some(Side::Pranksters) {
            return;
        }
        self.event_act("vote", body, cx, |this, r, cx| {
            if let Err(e) = r {
                match e.as_str() {
                    "votes_spent" => this.toast(L!("Голоса потрачены: сними один из них"), ToastKind::Info, cx),
                    "wrong_side" => {}
                    _ => this.toast(L!("Голос не принят: сервер ивента не отвечает"), ToastKind::Info, cx),
                }
            }
        });
    }

    /// hide.ts seizeItem: a keeper's press on a hidden card. Found, it is back in its own place for everybody.
    pub fn event_seize(&mut self, card_id: &str, cx: &mut Context<Self>) {
        let Some(id) = stash_of_card(card_id).map(str::to_string) else { return };
        let Some(raw) = self.event.raw.as_ref() else { return };
        let Some(t) = hidden_of(raw).into_iter().find(|t| t.id == id && !t.found) else { return };
        let Some(slot) = self.event.placed.get(&id).cloned().filter(|_| self.event_side() == Some(Side::Keepers)) else { return };
        self.event_act("seize", json!({ "stashId": id, "slot": slot }), cx, move |this, r, cx| match r {
            Ok(v) => {
                let points = v["points"].as_i64().unwrap_or(0);
                this.toast(L!("Нашёл! «{0}» вернулся на место у всех · +{1}", t.name, points), ToastKind::Ok, cx);
            }
            Err(e) => match e.as_str() {
                "signin" => this.toast(L!("Войди через Discord, чтобы искать"), ToastKind::Info, cx),
                "offline" | "slow" => this.toast(L!("Сервер ивента не отвечает, попробуй позже"), ToastKind::Info, cx),
                _ => {}
            },
        });
    }

    /// views/event.ts actions.join: asked once, in a dialog; the side is one for the whole event.
    fn event_join(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let d = Dialog::confirm(
            L!("Встать на сторону «{0}»? Сторона выбирается один раз за весь ивент.", side.name()),
            L!("Встать"),
            false,
            move |this, cx| {
                this.event_act("side", json!({ "side": side.key() }), cx, |this, r, cx| match r {
                    Ok(v) => {
                        let bonus = v["bonus"].as_i64().unwrap_or(0);
                        if bonus > 0 {
                            this.toast(L!("Подкрепление: +{0} очков", bonus), ToastKind::Ok, cx);
                        }
                    }
                    Err(e) => {
                        let words = match e.as_str() {
                            "side_chosen" => L!("Сторона уже выбрана"),
                            "offline" => L!("Сервер ивента не отвечает, попробуй позже"),
                            _ => L!("Сторону сейчас выбрать нельзя"),
                        };
                        this.toast(words, ToastKind::Info, cx);
                    }
                });
            },
        );
        self.open_dialog(d, window, cx);
    }

    /// views/event.ts actions.watch: a keeper's vote for a section; a second one takes it back.
    fn event_watch(&mut self, equip: String, cx: &mut Context<Self>) {
        self.event_act("watch", json!({ "equip": equip }), cx, |this, r, cx| {
            if let Err(e) = r {
                let words = match e.as_str() {
                    "votes_spent" => L!("Голоса дозора потрачены: сними один из них"),
                    "wrong_side" => return,
                    _ => L!("Голос не принят: сервер ивента не отвечает"),
                };
                this.toast(words, ToastKind::Info, cx);
            }
        });
    }

    /// views/event.ts actions.giftCode: the key the site's gift game gave, spent on the account.
    fn event_gift_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_field("XXXX-XXXX-XXXX-XXXX".into(), cx);
        input.update(cx, |i, cx| i.set_text("", cx));
        let d = Dialog::prompt(L!("Введи код, который выдала игра на сайте"), input, L!("Открыть подарок"), |this, code, cx| {
            if code.trim().is_empty() {
                return;
            }
            this.call("event:giftRedeem", vec![json!(code)], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_null() => {
                    this.lib.rewards.gift_open = true;
                    this.load_library(cx);
                    this.event_ask(cx);
                    this.event_open_reveal(cx);
                }
                Ok(v) => this.toast(gift_refusal(v["error"].as_str().unwrap_or("")), ToastKind::Info, cx),
                Err(e) => this.toast(gift_refusal(&e), ToastKind::Info, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// ui/winter.ts: the one `winter` setting is read again before it is written, as it is a whole object.
    fn event_save_winter(&mut self, cx: &mut Context<Self>) {
        let (snow, bests) = (self.event.snow, self.event.bests.clone());
        self.call("settings:get", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                let mut w = if v["winter"].is_object() { v["winter"].clone() } else { json!({}) };
                w["snow"] = json!(snow);
                w["bests"] = json!(bests);
                this.call("settings:set", vec![json!("winter"), w], cx, |_, _, _| {});
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    pub fn event_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        // source.ts catOf: the section is called what the builder calls it, once its slots are here
        let items = self.items.as_ref();
        let title = |equip: &str| {
            items
                .and_then(|d| d.slots.iter().find(|s| s.slot.starts_with("item:") && s.slot.split(':').nth(2) == Some(equip)))
                .map(|s| s.label.to_string())
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| equip.to_string())
        };
        if let Some(raw) = self.event.raw.as_ref() {
            self.event.view = view_with(raw, &title);
        }
        let v = &self.event.view;
        let (starts, ends) = if v.ends_at > 0 {
            (v.starts_at, v.ends_at)
        } else if self.event.road_dates.1 > 0 {
            self.event.road_dates
        } else {
            WINTER_WINDOW
        };
        // a game has the page to itself: under the banner and the road half of it was out of sight
        let playing = self.event.tab == EventTab::Games && self.event.play.is_some();
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .max_w(px(1180.))
            .w_full()
            .mx_auto()
            .p_6()
            .when(!playing, |d| {
                d.child(self.event_banner(starts, ends, cx)).child(self.event_road_card(cx)).child(self.event_sides(starts, ends, cx)).child(self.event_tabs(cx))
            })
            .child(match self.event.tab {
                EventTab::Hide => self.event_hide(cx),
                EventTab::Games => self.event_games(cx),
                EventTab::Feed => self.event_feed(),
            });
        let layer = self.event_reveal_layer(cx);
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .child(div().id("event").flex_1().min_w_0().overflow_y_scroll().child(body))
            .children(layer)
            .into_any_element()
    }

    /// EventScreen.tsx Banner + styles/event.css .ev-banner
    fn event_banner(&mut self, starts: i64, ends: i64, cx: &mut Context<Self>) -> Div {
        let dates = if starts > 0 && ends > 0 {
            format!("{} — {}", day_month_long(starts), day_month_long(ends - 1)).to_uppercase()
        } else {
            String::new()
        };
        let left = (ends > 0 && now_ms() < ends).then(|| time_left(ends - now_ms()));
        let levels = [L!("Нет"), L!("Немного"), L!("Снегопад"), L!("Метель")];
        let snow = self.event.snow;
        let wearing = self.settings.theme == "winter";
        // styles/event.css .ev-seg: one ac_unit icon on the left, four compact text-only buttons
        let seg = levels.into_iter().enumerate().fold(
            div()
                .flex()
                .items_center()
                .p(px(2.))
                .rounded_full()
                .bg(alpha(bg_deep(), 0.70))
                .border_1()
                .border_color(border())
                .child(div().px_2().text_color(muted()).child(icon("ac_unit", 16.))),
            |g, (i, name)| {
                let on = snow == i as i64;
                g.child(
                    div()
                        .id(SharedString::from(format!("snow-{i}")))
                        .px(px(10.))
                        .py(px(5.))
                        .rounded_full()
                        .text_size(px(TEXT_XS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .when(on, |d| d.bg(primary_dim()).text_color(primary()))
                        .when(!on, |d| d.text_color(muted()).hover(|s| s.text_color(text())))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.event.snow = i as i64;
                            this.event.sky.set_level(i as i64);
                            this.event_save_winter(cx);
                            cx.notify();
                        })),
                )
            },
        );
        // styles/event.css .ev-flakes: eight decorative snowflakes scattered across the right side
        const BANNER_FLAKES: [(f32, f32, f32); 8] = [
            (0.52, 0.12, 22.),
            (0.61, 0.58, 14.),
            (0.70, 0.18, 30.),
            (0.78, 0.66, 18.),
            (0.86, 0.10, 16.),
            (0.93, 0.48, 26.),
            (0.36, 0.70, 12.),
            (0.44, 0.28, 12.),
        ];
        let flakes = div().absolute().top_0().left_0().size_full().opacity(0.16).children(
            BANNER_FLAKES.into_iter().map(|(lx, ty, sz)| {
                div().absolute().left(relative(lx)).top(relative(ty)).text_color(text()).child(icon("ac_unit", sz))
            }),
        );
        // tokens.css: --accent is --md-error (danger()), --primary is --md-primary
        // as gradients, not as blurred circles: only a background keeps to the card's round corners
        let lit = |angle: f32, col: gpui::Rgba, a: f32| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(RADIUS_LG - 1.))
                .bg(linear_gradient(angle, linear_color_stop(alpha(col, a), 0.), linear_color_stop(alpha(col, 0.), 0.45)))
        };
        let glow_top_right = lit(250., danger(), 0.32);
        let glow_bottom_left = lit(70., primary(), 0.26);
        let wear_btn = btn(
            "ev-wear",
            Btn::Plain,
            Size::Md,
            Some("palette"),
            if wearing { L!("Зимняя тема надета") } else { L!("Надеть зимнюю тему") },
        );
        let wear_btn = if wearing {
            wear_btn.opacity(0.45).cursor_default()
        } else {
            wear_btn.on_click(cx.listener(|this, _, _, cx| {
                crate::theme::set_theme("winter");
                this.settings.theme = "winter".to_string();
                this.call("settings:set", vec![json!("theme"), json!("winter")], cx, |_, _, _| {});
                cx.notify();
            }))
        };
        card()
            .relative()
            .overflow_hidden()
            .flex_row()
            .items_end()
            .justify_between()
            .flex_wrap()
            .gap_4()
            .px(px(32.))
            .pt(px(32.))
            .pb(px(24.))
            .border_color(border_strong())
            .child(glow_top_right)
            .child(glow_bottom_left)
            .child(flakes)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).text_color(muted()).child(dates))
                    .child(
                        div()
                            .font_family(HEAD)
                            .text_size(px(34.))
                            .line_height(relative(1.1))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(L!("Зимний ивент")),
                    )
                    .children(left.map(|t| {
                        div()
                            .mt_1()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(primary())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(icon("hourglass_top", 16.))
                            .child(t)
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(seg)
                    .child(wear_btn)
                    .child(
                        btn("ev-gift", Btn::Plain, Size::Md, Some("redeem"), L!("Код с сайта"))
                            .on_click(cx.listener(|this, _, window, cx| this.event_gift_code(window, cx))),
                    ),
            )
    }

    /// EventScreen.tsx Road: the count and the marks, the bar between them.
    fn event_road_card(&mut self, cx: &mut Context<Self>) -> Div {
        let _ = cx;
        let count = self.event.downloads.unwrap_or(0);
        let next = MARKS.iter().position(|(at, _, _)| count < *at);
        let fill = road_fill(count) / 100.;
        // styles/event.css .ev-stop: 140 px wide, centred on its mark at (i + 1) / 5 of the lane
        let stops = MARKS.iter().enumerate().map(|(i, (at, ic, label))| {
            let done = count >= *at;
            let lit = i == next.unwrap_or(usize::MAX);
            let circle = div()
                .size(px(52.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(if done || lit { primary() } else { border_strong() })
                .text_color(if done { on_primary() } else if lit { primary() } else { muted() })
                .child(icon(ic, 26.));
            let circle = if done {
                circle
                    .bg(linear_gradient(135., linear_color_stop(primary(), 0.), linear_color_stop(danger(), 1.)))
                    .shadow(vec![shadow_of(primary_glow(), 0., 0., 18.)])
            } else if lit {
                circle.bg(surface_solid()).shadow(vec![shadow_of(primary_glow(), 0., 0., 12.)])
            } else {
                circle.bg(surface_solid())
            };
            div()
                .absolute()
                .top_0()
                .left(relative((i + 1) as f32 / MARKS.len() as f32))
                .ml(px(-70.))
                .w(px(140.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .text_color(muted())
                .child(circle)
                // the road never shows what a reward is, reached or not: the category's own word
                .child(div().mt_2().text_center().text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(L!(label)))
                .child(div().text_size(px(TEXT_XS)).text_color(if done { primary() } else { muted() }).child(number(*at)))
        });
        card()
            .pb(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(icon("download", 36.).text_color(primary()))
                    .child(div().font_family(HEAD).text_size(px(44.)).font_weight(FontWeight::EXTRA_BOLD).line_height(px(48.)).child(number(count)))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("скачано всеми. Награда откроется для каждого"))),
            )
            .child(
                div()
                    .relative()
                    .h(px(104.))
                    .w(relative(0.92))
                    .ml(relative(0.01))
                    .mt_2()
                    .child(
                        div()
                            .absolute()
                            .top(px(25.))
                            .left_0()
                            .h(px(8.))
                            .w_full()
                            .rounded_full()
                            .bg(bg_deep())
                            .border_1()
                            .border_color(border())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fill as f32))
                                    .rounded_full()
                                    .bg(linear_gradient(90., linear_color_stop(primary(), 0.), linear_color_stop(danger(), 1.)))
                                    .shadow(vec![shadow_of(primary_glow(), 0., 0., 12.)]),
                            ),
                    )
                    .children(stops),
            )
    }

    /// EventScreen.tsx Sides: the two cards to pick from, or the plate with the score of the player's own.
    fn event_sides(&mut self, starts: i64, ends: i64, cx: &mut Context<Self>) -> AnyElement {
        let v = &self.event.view;
        if let Some(side) = v.side {
            let col = side_colour(side);
            let total = (v.days[0] + v.days[1]) as f64;
            let lead = if total > 0. { v.days[0] as f64 / total } else { 0.5 };
            let help = self.event.help_open;
            let (mine, today, days, avg, ends_in) = (v.mine, v.today, v.days, v.day_avg, v.day_ends_at - now_ms());
            // EventScreen.tsx .ev-v-score: keepers = [icon name num], pranksters = [num name icon]
            let score = |s: Side, n: i64, left: bool| {
                let c = side_colour(s);
                let base = div().flex().items_center().gap_1().whitespace_nowrap().font_weight(FontWeight::BOLD).text_color(c);
                if left {
                    base.child(icon(s.icon(), 18.)).child(s.name()).child(div().child(n.to_string()))
                } else {
                    base.child(div().child(n.to_string())).child(s.name()).child(icon(s.icon(), 18.))
                }
            };
            return card()
                .flex_row()
                .items_center()
                .gap_5()
                .flex_wrap()
                .border_color(alpha(col, 0.55))
                .bg(linear_gradient(90., linear_color_stop(alpha(col, 0.24), 0.), linear_color_stop(surface(), 0.55)))
                .child(div().flex().items_center().gap_2().text_size(px(TEXT_LG)).child(icon(side.icon(), 30.).text_color(col)).child(div().font_weight(FontWeight::BOLD).child(L!("Ты — {0}", side.role()))))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(260.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Выиграно дней")))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(score(Side::Keepers, days[0], true))
                                .child(
                                    div().flex_1().h(px(10.)).rounded_full().bg(side_colour(Side::Pranksters)).overflow_hidden().child(div().h_full().w(relative(lead as f32)).bg(side_colour(Side::Keepers))),
                                )
                                .child(score(Side::Pranksters, days[1], false)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap_1()
                                .text_size(px(TEXT_XS))
                                .text_color(muted())
                                .child(L!("Сегодня, очков на игрока:"))
                                .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(side_colour(Side::Keepers)).child(number(avg[0])))
                                .child(":")
                                .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(side_colour(Side::Pranksters)).child(number(avg[1])))
                                .child(div().ml_1().child(format!("· {}", L!("итог дня через"))))
                                .child(div().text_color(text()).font_weight(FontWeight::BOLD).child(clock(ends_in))),
                        ),
                )
                .child(
                    div()
                        .ml_auto()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::BOLD).child(L!("Твои очки: {0}", number(mine))))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Сегодня из игр: {0} / {1}", today, DAILY_GAME_CAP))),
                )
                .child(
                    div()
                        .id("ev-score-q")
                        .flex_none()
                        .size(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .border_1()
                        .border_color(alpha(col, 0.45))
                        .bg(alpha(col, if help { 0.32 } else { 0.18 }))
                        .lit(alpha(col, 0.32), None)
                        .text_color(col)
                        .child(icon(if help { "close" } else { "help" }, 20.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.event.help_open = !this.event.help_open;
                            cx.notify();
                        })),
                )
                .when(help, |d| d.child(score_help(col, event_days(starts, ends))))
                .into_any_element();
        }
        let blocked = why_blocked(&v.join);
        if !blocked.is_empty() {
            return div()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_3()
                .rounded(px(RADIUS_LG))
                .bg(surface())
                .border_1()
                .border_color(border())
                .text_color(warning())
                .text_size(px(TEXT_SM))
                .child(icon("lock", 18.))
                .child(div().flex_1().min_w_0().child(blocked))
                .when(v.join == Join::No(JoinWhy::SignIn, 0), |d| {
                    d.child(btn("ev-signin", Btn::Primary, Size::Sm, Some("login"), L!("Войти через Discord")).on_click(cx.listener(|this, _, _, cx| this.profile_sign_in(cx))))
                })
                .into_any_element();
        }
        let may = v.join == Join::Ok;
        let reinforce = v.reinforce;
        let cards = [Side::Keepers, Side::Pranksters].into_iter().map(|s| {
            let col = side_colour(s);
            let what = match s {
                Side::Keepers => L!("Находи спрятанные предметы в конструкторе"),
                Side::Pranksters => L!("Голосуй, что спрятать, и копи очки"),
            };
            div()
                .flex_1()
                .min_w(px(260.))
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .px(px(24.))
                .py(px(20.))
                .rounded(px(RADIUS_LG))
                .bg(linear_gradient(135., linear_color_stop(alpha(col, 0.30), 0.), linear_color_stop(surface(), 0.75)))
                .border_1()
                .border_color(alpha(col, 0.55))
                .child(icon(s.icon(), 56.).text_color(col))
                .child(div().font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::EXTRA_BOLD).child(s.name()))
                .child(div().mb_2().text_color(muted()).child(what))
                .when(reinforce == Some(s), |d| {
                    d.child(div().flex().items_center().gap_1().text_color(col).text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(icon("add_moderator", 16.)).child(L!("Нужно подкрепление · +{0}", REINFORCE_BONUS)))
                })
                .child(
                    div()
                        .id(SharedString::from(format!("join-{}", s.key())))
                        .px(px(18.))
                        .py(px(9.))
                        .rounded_full()
                        .bg(col)
                        .text_color(white())
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(!may, |d| d.opacity(0.5))
                        .when(may, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| this.event_join(s, window, cx))))
                        .child(L!("Встать на сторону")),
                )
        });
        div().flex().flex_wrap().gap_4().children(cards).into_any_element()
    }

    /// styles/event.css .ev-tabbar: pill tabs inside a dark pill bar
    fn event_tabs(&mut self, cx: &mut Context<Self>) -> Div {
        let tabs = [(EventTab::Hide, "visibility", L!("Прятки")), (EventTab::Games, "sports_esports", L!("Мини-игры")), (EventTab::Feed, "forum", L!("Лента"))];
        let on = self.event.tab;
        let mut bar = div()
            .self_start()
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(3.))
            .rounded_full()
            .bg(bg_deep())
            .border_1()
            .border_color(border());
        for (t, ic, label) in tabs {
            let active = on == t;
            bar = bar.child(
                div()
                    .id(SharedString::from(format!("evtab-{ic}")))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(20.))
                    .py(px(8.))
                    .rounded_full()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .when(active, |d| d.bg(primary_dim()).text_color(primary()))
                    .when(!active, |d| d.text_color(muted()).hover(|s| s.text_color(text())))
                    .child(icon(ic, 18.))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.event.tab = t;
                        cx.notify();
                    })),
            );
        }
        bar
    }

    /// EventScreen.tsx Hide: the round's clock, the hidden items and the panel of the player's own side.
    fn event_hide(&mut self, cx: &mut Context<Self>) -> Div {
        let v = &self.event.view;
        let keeper = v.side == Some(Side::Keepers);
        let found = v.stashes.iter().filter(|t| t.found.is_some()).count();
        let hidden = v.stashes.len();
        let round = (v.round_ends_at > 0 && v.side.is_some()).then(|| clock(v.round_ends_at - now_ms()));
        let cards: Vec<Div> = v
            .stashes
            .iter()
            .map(|t| {
                let note = match (&t.found, keeper) {
                    (Some(by), _) => Some(div().text_size(px(TEXT_XS)).font_weight(FontWeight::SEMIBOLD).text_color(installed()).child(L!("нашёл {0}", by))),
                    (None, true) if t.watched => Some(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .text_size(px(TEXT_XS))
                            .child(div().flex().items_center().gap_1().text_color(primary()).child(icon("visibility", 14.)).child(L!("под дозором")))
                            .when(!t.attr.is_empty(), |d| {
                                d.child(div().flex().items_center().gap_1().font_weight(FontWeight::SEMIBOLD).child(icon(attr_icon(&t.attr), 14.)).child(L!("у героя {0}", attr_name(&t.attr))))
                            }),
                    ),
                    _ => None,
                };
                div()
                    .w(px(260.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded(px(RADIUS_MD))
                    .bg(surface())
                    .border_1()
                    .border_color(if t.found.is_some() { border() } else { alpha(side_colour(Side::Pranksters), 0.5) })
                    .when(t.found.is_some(), |d| d.opacity(0.55))
                    .child(icon(if t.found.is_some() { "check_circle" } else { "inventory_2" }, 30.).text_color(if t.found.is_some() { installed() } else { side_colour(Side::Pranksters) }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(format!("{} · {}", t.cat, t.hero)))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .when(t.found.is_some(), |d| d.line_through())
                                    .child(t.name.clone()),
                            )
                            .children(note),
                    )
            })
            .collect();
        let panel = match &v.panel {
            Some(p) => Self::event_panel(p, cx).into_any_element(),
            // the line over the tabs already says what stands in the way
            None if !why_blocked(&v.join).is_empty() => div().into_any_element(),
            None => div().text_color(muted()).child(L!("Выбери сторону, чтобы участвовать")).into_any_element(),
        };
        let top = div()
            .flex()
            .items_center()
            .gap_4()
            .flex_wrap()
            .children(round.map(|t| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon("timer", 32.).text_color(primary()))
                    .child(div().font_family(HEAD).text_size(px(40.)).font_weight(FontWeight::EXTRA_BOLD).line_height(px(44.)).child(t))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("до конца раунда")))
            }))
            .when(hidden > 0, |d| d.child(chip(L!("Найдено {0} из {1}", found, hidden))))
            .child(div().flex_1())
            .when(keeper, |d| {
                d.child(btn("ev-search", Btn::Primary, Size::Md, Some("search"), L!("Искать в конструкторе")).on_click(cx.listener(|this, _, _, cx| this.go(crate::Page::Items, cx))))
            })
            .child(btn("ev-rules", Btn::Plain, Size::Md, Some("help"), L!("Как играть?")).on_click(cx.listener(|this, _, _, cx| {
                this.event.rules_open = !this.event.rules_open;
                cx.notify();
            })));
        let rules = self.event.rules_open.then(rules_card);
        div()
            .flex()
            .flex_col()
            .gap_4()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .child(top)
            .children(rules)
            .child(if cards.is_empty() {
                empty_note("inventory_2", L!("Тайники появятся, когда кончится раунд")).into_any_element()
            } else {
                div().flex().flex_wrap().gap_3().children(cards).into_any_element()
            })
            .child(panel)
    }

    /// EventScreen.tsx SidePanel
    fn event_panel(panel: &Panel, cx: &mut Context<Self>) -> Div {
        match panel {
            Panel::Pranksters { cands, used } => {
                let col = side_colour(Side::Pranksters);
                let rows = cands.iter().map(|c| {
                    div()
                        .w(px(260.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .rounded(px(RADIUS_SM))
                        .bg(bg_deep())
                        .when(c.top, |d| d.border_1().border_color(col).bg(alpha(col, 0.14)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(c.cat.clone()))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .min_w_0()
                                        .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(c.name.clone()))
                                        .when(c.mine, |d| d.child(div().flex_none().font_weight(FontWeight::BOLD).text_color(col).child("\u{2713}"))),
                                ),
                        )
                        .child(div().child(c.votes.to_string()))
                });
                card()
                    .items_start()
                    .child(Self::panel_head(Side::Pranksters, L!("Голосование проказников"), votes_chip(*used, VOTES)))
                    .when(!cands.is_empty(), |d| d.child(div().w_full().flex().flex_wrap().gap_2().children(rows)))
                    .child(div().text_color(muted()).child(L!("Открой предмет в конструкторе и нажми «Голос: спрятать»")))
                    .child(btn("ev-vote", Btn::Primary, Size::Md, Some("how_to_vote"), L!("В конструктор")).on_click(cx.listener(|this, _, _, cx| this.go(crate::Page::Items, cx))))
            }
            Panel::Keepers { cats, used } => {
                let col = side_colour(Side::Keepers);
                let buttons = cats.iter().map(|c| {
                    let equip = c.equip.clone();
                    div()
                        .id(SharedString::from(format!("watch-{}", c.equip)))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(12.))
                        .py(px(6.))
                        .rounded_full()
                        .cursor_pointer()
                        .text_size(px(TEXT_SM))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(if c.top { alpha(col, 0.22) } else { bg_deep() })
                        .border_color(if c.mine { col } else { border() })
                        .border_1()
                        .when(c.mine, |d| d.border_2())
                        .lit(surface_hover(), None)
                        .child(c.cat.clone())
                        .when(c.votes > 0, |d| d.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(c.votes.to_string())))
                        .on_click(cx.listener(move |this, _, _, cx| this.event_watch(equip.clone(), cx)))
                });
                card()
                    .items_start()
                    .child(Self::panel_head(Side::Keepers, L!("Дозор"), votes_chip(*used, WATCH_VOTES)))
                    .when(!cats.is_empty(), |d| d.child(div().flex().flex_wrap().gap_2().children(buttons)))
                    .child(div().text_color(muted()).child(L!("Выбери разделы под дозор: по ним будет подсказка")))
            }
        }
    }

    fn panel_head(side: Side, title: String, votes: String) -> Div {
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().flex().items_center().gap_2().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(icon(side.icon(), 20.).text_color(side_colour(side))).child(title))
            .child(chip(votes))
    }

    /// EventScreen.tsx Feed
    fn event_feed(&mut self) -> Div {
        let mut rows: Vec<&FeedRow> = self.event.local_feed.iter().chain(self.event.view.feed.iter()).collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.at));
        rows.truncate(80);
        if rows.is_empty() {
            return empty_note("forum", L!("В ленте пока пусто"));
        }
        let now = now_ms();
        let list = rows.iter().enumerate().map(|(i, r)| {
            let col = r.side.map(side_colour);
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .text_size(px(TEXT_SM))
                .when(i > 0, |d| d.border_t_1().border_color(border()))
                .child(
                    div()
                        .flex_none()
                        .size(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(col.map_or_else(primary_dim, |c| alpha(c, 0.35)))
                        .text_color(col.map_or_else(primary, |_| white()))
                        .text_size(px(TEXT_XS))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(r.who.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_else(|| "?".into())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap_1()
                        .overflow_hidden()
                        .child(div().flex_none().font_weight(FontWeight::BOLD).child(r.who.clone()))
                        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(r.text.clone())),
                )
                .child(div().flex_none().text_size(px(TEXT_XS)).text_color(muted()).whitespace_nowrap().child(ago(r.at, now)))
                .children(r.points.filter(|p| *p != 0).map(|p| div().flex_none().text_color(rgb(0x9fe870)).font_weight(FontWeight::BOLD).child(format!("+{p}"))))
        });
        div().flex().flex_col().rounded(px(RADIUS_LG)).bg(surface()).border_1().border_color(border()).overflow_hidden().children(list)
    }

    /// EventScreen.tsx Games: the tiles of the side's games, or the one in play.
    fn event_games(&mut self, cx: &mut Context<Self>) -> Div {
        if let Some(note) = self.off("minigames") {
            self.event.play = None;
            return div().child(crate::switches::off_inline(note));
        }
        if self.event.play.is_some() {
            return self.event_play(cx);
        }
        let side = self.event.view.side;
        let tiles = games_for(side).into_iter().map(|g| {
            let col = g.side.map_or_else(primary, side_colour);
            let best = self.event.bests.get(g.id).copied().unwrap_or(0);
            let id = g.id;
            const PIC: (f32, f32) = (300., 150.);
            let k = PIC.1 / H as f32;
            let art = Arena::sample(id, (PIC.0 / k) as f64).map(|a| a.art(primary()));
            div()
                .id(SharedString::from(format!("game-{id}")))
                .w(px(PIC.0 + 2.))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(RADIUS_LG))
                .cursor_pointer()
                .bg(linear_gradient(145., linear_color_stop(alpha(col, 0.16), 0.), linear_color_stop(surface(), 0.80)))
                .border_1()
                .border_color(alpha(col, 0.32))
                .shadow(vec![shadow_of(shadow_ink(0.40), 0., 1., 2.)])
                .hover(move |s| s.border_color(alpha(col, 0.55)).shadow(vec![shadow_of(shadow_ink(0.45), 0., 4., 14.)]))
                .children(art.map(|art| div().w_full().h(px(PIC.1)).rounded_t(px(RADIUS_LG)).overflow_hidden().child(canvas(|_, _, _| {}, move |b, _, window, _| art.paint(b, k, RADIUS_LG - 1., false, bg_base(), window)).size_full())))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_4()
                        .py_3()
                        .child(icon(g.icon, 24.).text_color(col))
                        .child(div().flex_1().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(game_title(id)))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Рекорд: {0}", best))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.event_open_play(id, cx);
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .enters(CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .child(div().flex().flex_wrap().gap_3().children(tiles))
            .when(side.is_none(), |d| d.child(div().text_color(muted()).child(L!("Выбери сторону, и откроются её игры"))))
    }

    /// The width the field has now, in the game's units (frame.tsx fit).
    fn event_field_width(&self) -> f64 {
        let [_, _, w, k] = self.event.field.get();
        if w > 1. { (w / k) as f64 } else { 1000. }.max(120.)
    }

    /// games/frame.tsx: the game's tile opened, waiting for its start.
    fn event_open_play(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let _ = cx;
        self.event.play_gen += 1;
        let w = self.event_field_width();
        self.event.play = Arena::sample(id, w).map(|arena| Play { id, arena, live: false, result: None, run: self.event.play_gen });
    }

    /// frame.tsx start: a new run, stepped until it ends or the screen is left.
    fn event_start_play(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.off("minigames").is_some() {
            return;
        }
        self.event_open_play(id, cx);
        let run = self.event.play_gen;
        let w = self.event_field_width();
        if let (Some(p), Some(arena)) = (self.event.play.as_mut(), Arena::new(id, w, now_ms() as u64)) {
            p.arena = arena;
            p.live = true;
        }
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(crate::rest::tick(8)).await;
                let now = Instant::now();
                let dt = (now - last).as_secs_f64();
                last = now;
                // the run waits for the player to come back
                if crate::rest::resting() {
                    continue;
                }
                match this.update(cx, |this, cx| this.event_frame(run, dt, cx)) {
                    Ok(true) => {}
                    _ => break,
                }
            }
        })
        .detach();
    }

    /// One frame of the run; false once it is over or no longer on show.
    fn event_frame(&mut self, run: u64, dt: f64, cx: &mut Context<Self>) -> bool {
        // leaving the screen ends the run without counting it
        if self.page != crate::Page::Event || self.event.tab != EventTab::Games {
            if self.event.play.as_ref().is_some_and(|p| p.run == run) {
                self.event.play = None;
            }
            return false;
        }
        let w = self.event_field_width();
        let Some(p) = self.event.play.as_mut().filter(|p| p.run == run && p.live) else { return false };
        p.arena.step(dt, w);
        if p.arena.core.over {
            self.event_end_play(cx);
        }
        cx.notify();
        self.event.play.as_ref().is_some_and(|p| p.run == run && p.live)
    }

    /// views/event.ts actions.finish: the record is this window's, the points are the Worker's.
    fn event_end_play(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.event.play.as_mut() else { return };
        if p.result.is_some() {
            return;
        }
        p.live = false;
        let (id, score) = (p.id, p.arena.core.score);
        let best = self.event.bests.get(id).copied().unwrap_or(0);
        let fresh = score > best;
        p.result = Some((score, fresh));
        if score > best {
            self.event.bests.insert(id.to_string(), score);
            self.event_save_winter(cx);
        }
        if score > 0 && self.event.view.side.is_some() {
            self.event_act("score", json!({ "game": id, "score": score }), cx, move |this, r, cx| match r {
                Ok(v) => {
                    let counted = v["counted"].as_i64().unwrap_or(0);
                    if counted < score {
                        let cap = DAILY_GAME_CAP;
                        let words = if counted > 0 {
                            L!("Засчитано {0} из {1}: дневной лимит игр {2}", counted, score, cap)
                        } else {
                            L!("Дневной лимит игр ({0}) исчерпан: очки не засчитаны", cap)
                        };
                        this.toast(words, ToastKind::Info, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        }
    }

    /// games/frame.tsx GameFrame: the bar, the field with the game's sprites, and the cover over it.
    fn event_play(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.event.play.as_ref() else { return div() };
        let id = p.id;
        let inf = info(id);
        let lives = inf.map_or(0, |i| i.lives);
        let best = self.event.bests.get(id).copied().unwrap_or(0);
        let art = p.arena.art(primary());
        let (k, tall) = (self.event.field_k, self.event.field_k * H as f32);
        let left = 1. - (p.arena.core.elapsed / p.arena.seconds).clamp(0., 1.) as f32;
        let pops = p.arena.core.pops.iter().map(|o| {
            div()
                .absolute()
                .left(px(o.x as f32 * k - 40.))
                .top(px((o.y - o.age * 40. - 22.) as f32 * k))
                .w(px(80.))
                .text_center()
                .font_family(HEAD)
                // it lands a size too big and settles
                .text_size(px((22. + 12. * (1. - o.age as f32 / 0.12).max(0.)) * k))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(alpha(if o.good { rgb(0x8fe36a) } else { rgb(0xff6b7a) }, (1. - o.age / 0.9).max(0.) as f32))
                .child(o.text.clone())
        });
        let cover = (!p.live).then(|| {
            let result = p.result;
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(rgb(0x070a1c), 0.45))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .max_w(px(440.))
                        .px(px(28.))
                        .py(px(24.))
                        .rounded(px(RADIUS_LG))
                        .bg(surface_solid())
                        .border_1()
                        .border_color(win_edge())
                        .shadow(vec![shadow_of(shadow_ink(0.5), 0., 12., 40.)])
                        .child(icon(inf.map_or("redeem", |i| i.icon), 36.).text_color(primary()))
                        .child(div().font_family(HEAD).text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(game_title(id)))
                        .child(match result {
                            Some((score, fresh)) => div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_1()
                                .text_size(px(TEXT_LG))
                                .child(div().font_weight(FontWeight::BOLD).child(L!("Счёт: {0}", score)))
                                .when(fresh, |d| d.child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(warning()).child(L!("Новый рекорд!")))),
                            None => div().text_size(px(TEXT_SM)).text_color(muted()).text_center().child(game_rules(id)),
                        })
                        .child(
                            btn("ev-start", Btn::Primary, Size::Md, None, if result.is_some() { L!("Ещё раз") } else { L!("Начать игру") }).on_click(cx.listener(move |this, _, _, cx| {
                                this.event_start_play(id, cx);
                                cx.notify();
                            })),
                        ),
                )
        });
        let hud = |ic: &str, t: String| div().flex().items_center().gap_1().px(px(12.)).py(px(3.)).rounded_full().bg(surface_hover()).text_size(px(TEXT_SM)).font_weight(FontWeight::SEMIBOLD).child(icon(ic, 14.).text_color(primary())).child(t);
        let hearts = (lives > 0).then(|| {
            let now = p.arena.core.lives;
            // tokens.css: --accent is --md-error (danger()), so hearts stay coral-red in winter too
            div().flex().gap_1().px(px(12.)).py(px(3.)).rounded_full().bg(surface_hover()).children((0..lives).map(move |i| div().text_color(if i < now { danger() } else { faint() }).child("\u{2665}")))
        });
        let field = self.event.field.clone();
        card()
            .p(px(12.))
            .max_w(px(1124.))
            .w_full()
            .self_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(btn("ev-back", Btn::Plain, Size::Md, Some("arrow_back"), L!("Все игры")).on_click(cx.listener(|this, _, _, cx| {
                        // leaving a run in play does not count it
                        this.event.play_gen += 1;
                        this.event.play = None;
                        cx.notify();
                    })))
                    .child(div().flex_1().flex().items_center().gap_2().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(icon(inf.map_or("redeem", |i| i.icon), 20.).text_color(primary())).child(game_title(id)))
                    .child(hud("stars", p.arena.core.score.to_string()))
                    .children(hearts)
                    .child(hud("timer", format!("{} {}", p.arena.left(), L!("с"))))
                    .child(hud("emoji_events", format!("{}: {best}", L!("Рекорд")))),
            )
            .child(
                div()
                    .id("ev-field")
                    .relative()
                    .h(px(tall))
                    .w_full()
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(border_strong())
                    .overflow_hidden()
                    .when(id == "snowballs", |d| d.cursor(gpui::CursorStyle::Crosshair))
                    .child(
                        canvas(
                            move |b, _, _| field.set([f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), k]),
                            move |b, _, window, _| art.paint(b, k, RADIUS_MD, true, surface_solid(), window),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                        let [ox, oy, _, k] = this.event.field.get();
                        let (x, y) = (((f32::from(e.position.x) - ox) / k) as f64, ((f32::from(e.position.y) - oy) / k) as f64);
                        if let Some(p) = this.event.play.as_mut().filter(|p| p.live) {
                            p.arena.down(x, y);
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, _| {
                        let [ox, _, _, k] = this.event.field.get();
                        let x = ((f32::from(e.position.x) - ox) / k) as f64;
                        if let Some(p) = this.event.play.as_mut().filter(|p| p.live) {
                            p.arena.moved(x);
                        }
                    }))
                    .children(pops)
                    // the time that is left, along the top
                    .when(p.live, |d| {
                        d.child(div().absolute().top_0().left_0().h(px(4.)).w(relative(left)).bg(if left < 0.2 { danger() } else { primary() }))
                    })
                    .children(cover),
            )
    }
}

/// An error text from the core, as the status bar would show it.
fn gift_or_plain(e: &str) -> String {
    if e == "offline" {
        L!("Сервер ивента не отвечает, стороны появятся, когда он ответит")
    } else {
        e.to_string()
    }
}

/// model.ts attrName
fn attr_name(a: &str) -> String {
    match a {
        "str" => L!("силы"),
        "agi" => L!("ловкости"),
        "int" => L!("интеллекта"),
        "all" => L!("универсала"),
        _ => String::new(),
    }
}

fn attr_icon(a: &str) -> &'static str {
    match a {
        "str" => "fitness_center",
        "agi" => "bolt",
        "int" => "psychology",
        "all" => "stars",
        _ => "help",
    }
}

/// EventScreen.tsx Rules
fn rules_card() -> Div {
    let line = |ic: &str, col: Option<Rgba>, t: String| {
        div().flex().items_start().gap_2().child(icon(ic, 18.).text_color(col.unwrap_or_else(primary))).child(div().flex_1().min_w_0().child(t))
    };
    card()
        .gap_2()
        .text_size(px(TEXT_SM))
        .child(line(Side::Pranksters.icon(), None, L!("Проказники голосуют, что спрятать, и получают очки за каждую минуту, пока не нашли предмет, за который они голосовали.")))
        .child(line(Side::Keepers.icon(), None, L!("Дозорные ищут спрятанное в конструкторе: чем раньше находка, тем больше очков.")))
        .child(line("emoji_events", None, L!("Очки игроков идут в счёт их стороны. В 00:00 сторона с большим средним на игравшего за день берёт балл дня.")))
        .child(line("visibility", None, L!("Дозор даёт подсказку, у героя какой силы спрятан предмет.")))
}

/// EventScreen.tsx ScoreHelp: how the score of the sides is counted.
fn score_help(col: Rgba, days: i64) -> Div {
    let plain = |t: String| div().text_color(muted()).child(t);
    let line = |ic: &str, c: Option<Rgba>, t: String| {
        div().flex().items_start().gap_2().text_color(muted()).child(icon(ic, 18.).text_color(c.unwrap_or_else(muted))).child(div().flex_1().min_w_0().child(t))
    };
    let head = |ic: &str, t: String| div().flex().items_center().gap_2().text_size(px(TEXT_MD)).text_color(text()).font_weight(FontWeight::BOLD).child(icon(ic, 20.).text_color(col)).child(t);
    let col_of = |children: Vec<Div>| div().flex_1().min_w(px(240.)).flex().flex_col().gap_2().children(children);
    let round_h = ROUND_MS / 3_600_000;
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap_4()
        .pt_3()
        .border_t_1()
        .border_color(alpha(col, 0.3))
        .text_size(px(TEXT_SM))
        .child(col_of(vec![
            head("emoji_events", L!("Счёт сторон — по дням")),
            plain(L!("Все очки, которые игроки стороны набирают за день, идут в её счёт дня.")),
            plain(L!("В 00:00 сравнивается среднее на игрока, считая только тех, кто набрал за день хоть одно очко. У кого оно больше, тот получает балл. Ни размер стороны, ни её неактивные игроки не решают.")),
            plain(L!("Побеждает сторона, у которой к концу ивента больше баллов. Всего за ивент разыгрывается {0}.", days)),
        ]))
        .child(col_of(vec![
            head("stars", L!("Откуда очки")),
            line("timer", None, L!("Раунд пряток длится {0} ч, в нём прячут {1} предмета.", round_h, HIDDEN)),
            line(Side::Keepers.icon(), Some(side_colour(Side::Keepers)), L!("Дозорный за находку получает от 400 очков сразу после пряток до 100 в конце раунда.")),
            line(Side::Pranksters.icon(), Some(side_colour(Side::Pranksters)), L!("Предмет не нашли до конца раунда — Проказники, голосовавшие за него, получают по очку за каждую минуту, пока он был спрятан, и ещё 100.")),
            line("sports_esports", None, L!("Мини-игры дают очки по счёту игры, но не больше {0} в день.", DAILY_GAME_CAP)),
            line("add_moderator", None, L!("Встал в меньшую сторону, когда в другой больше {0}% игроков, — ещё {1}.", (REINFORCE_SHARE * 100.).round() as i64, REINFORCE_BONUS)),
        ]))
        .child(col_of(vec![
            head("redeem", L!("В конце ивента")),
            plain(L!("Скин получают все участники.")),
            plain(L!("Значок победителя получают все игроки победившей стороны.")),
        ]))
}
