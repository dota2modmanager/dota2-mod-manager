//! The profile's moderation tab, for the service's moderators only (renderer/profile/
//! ProfileModeration.tsx, give.ts): the author claims waiting for an answer, giving and taking
//! badges back, and the awards and events: the list and the form that makes or changes one.

use std::time::Duration;

use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use serde_json::{json, Value};

use super::profile::{grid_cols_fit, json_u64};
use super::profile_badges::{event_badge, stamp_date, BADGES, ROMAN};
use super::widgets::{btn, Btn, Choice, Size};
use crate::dialog::Dialog;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::{L, Shell};

/// give.ts GiveWho: who the moderator typed, and the names tried both ways.
#[derive(Default)]
pub struct GiveWho {
    pub ids: Vec<String>,
    pub authors: Vec<String>,
    pub handles: Vec<String>,
    pub both: Vec<String>,
}

impl GiveWho {
    pub fn has_targets(&self) -> bool {
        !self.ids.is_empty() || !self.authors.is_empty() || !self.handles.is_empty()
    }

    pub fn targets_json(&self) -> Value {
        let mut t = serde_json::Map::new();
        if !self.ids.is_empty() {
            t.insert("ids".into(), json!(self.ids));
        }
        if !self.authors.is_empty() {
            t.insert("authors".into(), json!(self.authors));
        }
        if !self.handles.is_empty() {
            t.insert("handles".into(), json!(self.handles));
        }
        Value::Object(t)
    }
}

fn discord_id(t: &str) -> bool {
    (17..=20).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())
}

fn handle_shaped(t: &str) -> bool {
    t.len() == 10 && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// give.ts giveTargets: a 17-20 digit number is a Discord id, a handle-shaped word is tried as a
/// handle and as an author name, anything else is an author name. At most fifty of each.
pub fn give_targets(text: &str) -> GiveWho {
    let mut out = GiveWho::default();
    let add = |list: &mut Vec<String>, v: &str| {
        if !list.iter().any(|x| x == v) && list.len() < 50 {
            list.push(v.to_string());
        }
    };
    for raw in text.split([',', '\n', '\r', ';']) {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if discord_id(t) {
            add(&mut out.ids, t);
        } else {
            add(&mut out.authors, t);
            if handle_shaped(t) {
                add(&mut out.handles, t);
                add(&mut out.both, t);
            }
        }
    }
    out
}

/// give.ts notFound: a word tried both ways is found when anything was done.
pub fn not_found(unknown: &[String], both: &[String], done: u64) -> Vec<String> {
    unknown.iter().filter(|u| !(done > 0 && both.contains(u))).cloned().collect()
}

/// give.ts revokeTargets: one person, in the order to try.
pub fn revoke_targets(text: &str) -> Vec<Value> {
    let t = text.trim();
    if t.is_empty() {
        return vec![];
    }
    if discord_id(t) {
        return vec![json!({ "id": t })];
    }
    if handle_shaped(t) {
        vec![json!({ "handle": t }), json!({ "author": t })]
    } else {
        vec![json!({ "author": t })]
    }
}

/// give.ts GiveOption: what can be given, the counted badges first, then awards, then events.
pub struct GiveOption {
    pub value: String,
    pub label: String,
    pub names: Option<Vec<String>>,
}

pub fn give_options(events: &[Value]) -> Vec<GiveOption> {
    let mut out: Vec<GiveOption> = BADGES
        .iter()
        .map(|b| GiveOption {
            value: format!("level:{}", if b.id == "loved" { "liked" } else { b.id }),
            label: L!(b.name),
            names: Some(b.tiers.iter().map(|(n, _)| L!(n)).collect()),
        })
        .collect();
    for kind in ["award", "event"] {
        for e in events.iter().filter(|e| if e["kind"].as_str() == Some("award") { "award" } else { "event" } == kind) {
            let names = e["tiers"].as_array().filter(|t| !t.is_empty()).map(|t| t.iter().filter_map(|v| v.as_str().map(str::to_string)).collect());
            out.push(GiveOption {
                value: format!("badge:{}", e["id"].as_str().unwrap_or("")),
                label: e["name"].as_str().unwrap_or("").to_string(),
                names,
            });
        }
    }
    out
}

/// give.ts giveTier: a counted badge needs one; an award with levels takes one, else none.
pub fn give_tier(names: Option<&Vec<String>>, picked: usize) -> Option<u64> {
    let names = names?;
    Some(picked.clamp(1, names.len()) as u64)
}

/// The first ask, once the start's own requests are through.
const FIRST_ASK: Duration = Duration::from_secs(20);
const ASK_EVERY: Duration = Duration::from_secs(30 * 60);

/// Whether the account's role may moderate. The highest role gives the frame, and no role below
/// these moderates; the service itself says who does.
pub fn may_moderate(account: &Value) -> bool {
    matches!(account["frame"].as_str(), Some("owner" | "moderator" | "minify" | "modmanager"))
}

/// authors:pending's answer: the claims, or why there are none to show.
pub fn waiting_of(r: Result<Value, String>) -> Result<Vec<Value>, String> {
    let v = r?;
    match v["error"].as_str() {
        Some(e) => Err(account_error_text(v["code"].as_str(), e)),
        None => Ok(v["claims"].as_array().cloned().unwrap_or_default()),
    }
}

/// The number of waiting claims, on the tab, in the account menu and on the title bar's chip.
pub fn waiting_pill(n: usize) -> gpui::Div {
    div()
        .flex_none()
        .px(px(6.))
        .rounded_full()
        .bg(alpha(warning(), 0.18))
        .text_size(px(TEXT_XS))
        .font_weight(FontWeight::BOLD)
        .text_color(warning())
        .child(n.to_string())
}

/// server.ts accountErrorText: a refusal in plain words.
pub fn account_error_text(code: Option<&str>, fallback: &str) -> String {
    match code {
        Some("author_taken") => L!("Это имя уже выбрал другой человек"),
        Some("author_claimed") => L!("Это имя у тебя уже есть: на проверке или подтверждено"),
        Some("too_many_claims") => L!("Слишком много заявок: отзови одну или дождись ответа"),
        Some("not_a_maker") => L!("Связать автора могут только мододелы сервера"),
        Some("not_a_moderator") => L!("Это доступно только модераторам"),
        Some("unauthorized") => L!("Войди через Discord ещё раз"),
        _ => fallback.to_string(),
    }
}

/// server.ts validEventId: lower case letters, digits and dashes, two to forty.
pub fn valid_event_id(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// give.ts parseTiers: up to six level names from one box, each cut at 30 characters.
pub fn parse_tiers(text: &str) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for raw in text.split([',', ';', '\n']) {
        let t: String = raw.trim().chars().take(30).collect();
        if !t.is_empty() && !names.contains(&t) {
            names.push(t);
        }
    }
    names.truncate(6);
    names
}

/// What the event form holds, trimmed (ProfileModeration.tsx Form).
pub struct EventFields {
    pub id: String,
    pub award: bool,
    pub name: String,
    pub about: String,
    pub icon: String,
    pub role: String,
    pub tiers: String,
}

impl EventFields {
    /// The argument of `badges:saveEvent`, or the words for what is wrong with the form.
    pub fn to_args(&self) -> Result<Value, String> {
        if !valid_event_id(&self.id) {
            return Err(L!("Код: латиница, цифры и дефис, от 2 знаков"));
        }
        if self.name.is_empty() {
            return Err(L!("Впиши название"));
        }
        if !self.role.is_empty() && !discord_id(&self.role) {
            return Err(L!("Номер роли — число из 17–20 цифр"));
        }
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        let mut e = serde_json::Map::new();
        e.insert("id".into(), json!(self.id));
        e.insert("kind".into(), json!(if self.award { "award" } else { "event" }));
        e.insert("name".into(), json!(cut(&self.name, 60)));
        for (key, v, max) in [("about", &self.about, 200), ("icon", &self.icon, 40), ("roleId", &self.role, 20)] {
            if !v.is_empty() {
                e.insert(key.into(), json!(cut(v, max)));
            }
        }
        let tiers = if self.award { parse_tiers(&self.tiers) } else { vec![] };
        if !tiers.is_empty() {
            e.insert("tiers".into(), json!(tiers));
        }
        Ok(Value::Object(e))
    }
}

/// The form's six boxes.
#[derive(Clone)]
pub struct EventBoxes {
    pub id: Entity<TextInput>,
    pub name: Entity<TextInput>,
    pub about: Entity<TextInput>,
    pub icon: Entity<TextInput>,
    pub tiers: Entity<TextInput>,
    pub role: Entity<TextInput>,
}

impl EventBoxes {
    fn all(&self) -> [&Entity<TextInput>; 6] {
        [&self.id, &self.name, &self.about, &self.icon, &self.tiers, &self.role]
    }
}

/// The event form: the kind and the boxes, which are made when the tab first opens.
#[derive(Default)]
pub struct EventForm {
    pub award: bool,
    pub boxes: Option<EventBoxes>,
}

impl Shell {
    fn load_mod_events(&mut self, cx: &mut Context<Self>) {
        if self.profile.mod_loading {
            return;
        }
        self.profile.mod_loading = true;
        self.call_raw("badges:events", vec![], cx, |this, r, cx| {
            this.profile.mod_loading = false;
            match r {
                Ok(v) if v["error"].is_string() => {
                    this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
                    this.profile.mod_events = Some(vec![]);
                }
                Ok(v) => this.profile.mod_events = Some(v["events"].as_array().cloned().unwrap_or_default()),
                Err(e) => {
                    this.toast(e, crate::chrome::ToastKind::Error, cx);
                    this.profile.mod_events = Some(vec![]);
                }
            }
        });
    }

    /// Asks for the waiting claims. A failure stands in the panel, beside the list last answered:
    /// "no new requests" would be a lie, and behind another page nobody asked for a message.
    fn load_mod_claims(&mut self, cx: &mut Context<Self>) {
        self.call_raw("authors:pending", vec![], cx, |this, r, _| match waiting_of(r) {
            Ok(claims) => {
                this.profile.mod_claims = Some(claims);
                this.profile.mod_claims_error = None;
            }
            Err(e) => this.profile.mod_claims_error = Some(e),
        });
    }

    /// The person's own claims and whether they moderate; a moderator's waiting claims after that.
    pub(super) fn ask_my_claims(&mut self, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static) {
        self.call_raw("authors:mine", vec![], cx, move |this, r, cx| {
            if let Ok(v) = r && !v["error"].is_string() {
                this.profile.claims = Some(v);
                if this.moderates() {
                    this.load_mod_claims(cx);
                }
            }
            then(this, cx);
        });
    }

    fn moderates(&self) -> bool {
        self.profile.claims.as_ref().is_some_and(|c| c["moderator"].as_bool() == Some(true))
    }

    /// How many author claims wait for this moderator; nothing for anybody else.
    pub fn claims_waiting(&self) -> usize {
        if self.moderates() { self.profile.mod_claims.as_ref().map_or(0, Vec::len) } else { 0 }
    }

    /// Asks at the start and every half an hour whether somebody waits. Only for an account whose
    /// role may moderate: nobody else's window asks the service for this.
    pub fn watch_claims(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIRST_ASK).await;
            loop {
                let asked = this.update(cx, |this, cx| {
                    this.call("settings:get", vec![], cx, |this, r, cx| {
                        if r.is_ok_and(|v| may_moderate(&v["account"])) {
                            this.ask_my_claims(cx, |_, _| {});
                        }
                    })
                });
                if asked.is_err() {
                    break;
                }
                cx.background_executor().timer(ASK_EVERY).await;
            }
        })
        .detach();
    }

    /// ProfileModeration.tsx ModerationTab: claims, giving, and the list of what can be given.
    pub(super) fn moderation_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if self.profile.mod_events.is_none() && !self.profile.mod_loading {
            self.load_mod_events(cx);
        }
        let cols = grid_cols_fit(content_w, 340., 12., 3);
        div()
            .grid()
            .grid_cols(cols)
            .gap(px(12.))
            .items_start()
            .child(self.mod_claims_panel(cx))
            .child(self.give_panel(cx))
            .child(self.mod_events_panel(cx))
            .into_any_element()
    }

    fn mod_panel(&self, id: &'static str, title: String) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .py_4()
            .px(px(24.))
            .border_1()
            .border_color(border())
            .rounded(px(RADIUS_MD))
            .bg(surface())
            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
    }

    /// ProfileModeration.tsx Claims: the waiting claims, confirmed or refused with a reason.
    fn mod_claims_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let claims = self.profile.mod_claims.clone();
        let panel = self.mod_panel("profileClaimsH", L!("Заявки авторов"));
        let failed = self.profile.mod_claims_error.clone();
        let panel = panel.when_some(failed.clone(), |d, e| {
            d.child(div().text_color(danger()).child(L!("Не удалось загрузить заявки: {0}", e)))
                .child(btn("claimsAgain", Btn::Plain, Size::Sm, Some("refresh"), L!("Повторить")).on_click(cx.listener(|this, _, _, cx| {
                    this.profile.mod_claims_error = None;
                    this.load_mod_claims(cx);
                    cx.notify();
                })))
        });
        let Some(claims) = claims else {
            return panel.when(failed.is_none(), |d| d.child(div().text_color(muted()).child(L!("Загружаю…")))).into_any_element();
        };
        if claims.is_empty() {
            return panel.when(failed.is_none(), |d| d.child(div().text_color(muted()).child(L!("Новых заявок нет.")))).into_any_element();
        }
        let rows: Vec<AnyElement> = claims
            .iter()
            .map(|c| {
                let author = c["author"].as_str().unwrap_or("").to_string();
                let (a1, a2) = (author.clone(), author.clone());
                let created = stamp_date(c["created"].as_f64().unwrap_or(0.));
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .pb(px(12.))
                    .border_b_1()
                    .border_color(border())
                    .child(
                        div().flex().flex_wrap().items_center().gap(px(8.))
                            .child(div().font_weight(FontWeight::BOLD).child(author.clone()))
                            .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("Discord: {} · {}", c["discordName"].as_str().unwrap_or(""), c["discordId"].as_str().unwrap_or(""))))
                            .child(div().text_size(px(TEXT_XS)).text_color(faint()).child(created)),
                    )
                    .child(
                        div().flex().gap(px(8.))
                            .child(
                                btn(SharedString::from(format!("claimOk-{author}")), Btn::Plain, Size::Sm, Some("check"), L!("Подтвердить"))
                                    .on_click(cx.listener(move |this, _, _, cx| this.mod_decide(a1.clone(), true, String::new(), cx))),
                            )
                            .child(
                                btn(SharedString::from(format!("claimNo-{author}")), Btn::Ghost, Size::Sm, Some("close"), L!("Отклонить"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let input = this.profile_reason_input(cx);
                                        input.update(cx, |i, cx| i.set_text("", cx));
                                        let name = a2.clone();
                                        let d = Dialog::prompt(L!("Причина отказа (необязательно)"), input, L!("Отклонить"), move |this, reason, cx| {
                                            this.mod_decide(name.clone(), false, reason, cx);
                                        }).allow_empty();
                                        this.open_dialog(d, window, cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        panel.child(div().w_full().flex().flex_col().gap(px(12.)).children(rows)).into_any_element()
    }

    fn mod_decide(&mut self, author: String, approve: bool, reason: String, cx: &mut Context<Self>) {
        let name = author.clone();
        self.call_raw("authors:decide", vec![json!(author), json!(approve), json!(reason)], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
                // another moderator may have answered it, or the person took it back
                this.load_mod_claims(cx);
            }
            Ok(_) => {
                this.toast(if approve { L!("Подтверждено: {0}", name) } else { L!("Отклонено: {0}", name) }, crate::chrome::ToastKind::Ok, cx);
                // answered: gone from the list and the count before the service is asked again
                if let Some(list) = this.profile.mod_claims.as_mut() {
                    list.retain(|c| c["author"].as_str() != Some(name.as_str()));
                }
                this.profile.server_stale = true;
                this.profile_load_server(cx);
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    /// ProfileModeration.tsx GiveBadge: give a badge or a level, or take it back.
    fn give_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let events = self.profile.mod_events.clone().unwrap_or_default();
        let options = give_options(&events);
        let value = self.profile.give_value.clone();
        let option = options.iter().find(|o| o.value == value).or_else(|| options.first());
        let (opt_value, opt_label, names) = match option {
            Some(o) => (o.value.clone(), o.label.clone(), o.names.clone()),
            None => (String::new(), String::new(), None),
        };
        let tier = give_tier(names.as_ref(), self.profile.give_tier);
        let tier_shown = tier.unwrap_or(1);
        let who_input = self.profile_give_input(cx);
        let result = self.profile.give_result.clone();
        let choices: Vec<Choice> = options.iter().map(|o| Choice { value: o.value.clone(), label: o.label.clone() }).collect();
        let tier_choices: Vec<Choice> = names
            .as_ref()
            .map(|n| {
                n.iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let num = ROMAN.get(i + 1).copied().unwrap_or("");
                        let label = if num.is_empty() { format!("{} · {name}", i + 1) } else { format!("{num} · {name}") };
                        Choice { value: (i + 1).to_string(), label }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let panel = self.mod_panel("profileGiveH", L!("Выдать значок"));
        let (v1, v2) = (opt_value.clone(), opt_value.clone());
        panel
            .child(self.mod_field(L!("Кому"), L!("Имя автора, профиль или номер Discord; несколько через запятую"), who_input))
            .child(
                div().flex().flex_col().gap(px(4.)).w_full()
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(L!("Значок")))
                    .child(self.dropdown("modBadge", "military_tech", &opt_value, None, Some(opt_label), choices, move |this, v, cx| {
                        this.profile.give_value = v;
                        this.profile.give_tier = 1;
                        this.profile.give_result = None;
                        cx.notify();
                    }, cx)),
            )
            .when(!tier_choices.is_empty(), |d| {
                d.child(
                    div().flex().flex_col().gap(px(4.)).w_full()
                        .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(L!("Уровень")))
                        .child(self.dropdown("modTier", "stairs", &tier_shown.to_string(), None, None, tier_choices, |this, v, cx| {
                            this.profile.give_tier = v.parse().unwrap_or(1);
                            cx.notify();
                        }, cx)),
                )
            })
            .child(
                div().flex().gap(px(8.))
                    .child(
                        btn("modGive", Btn::Plain, Size::Sm, Some("military_tech"), L!("Выдать"))
                            .on_click(cx.listener(move |this, _, _, cx| this.mod_give(v1.clone(), tier, false, cx))),
                    )
                    .child(
                        btn("modTake", Btn::Ghost, Size::Sm, Some("remove_circle"), L!("Забрать"))
                            .on_click(cx.listener(move |this, _, _, cx| this.mod_give(v2.clone(), tier, true, cx))),
                    ),
            )
            .when_some(result, |d, r| {
                d.child(div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint()).child(icon("check_circle", 16.).text_color(success())).child(div().flex_1().min_w_0().child(r)))
            })
            .into_any_element()
    }

    fn mod_give(&mut self, value: String, tier: Option<u64>, take: bool, cx: &mut Context<Self>) {
        let who = self.profile.give_input.as_ref().map(|i| i.read(cx).text().to_string()).unwrap_or_default();
        let targets = give_targets(&who);
        if !targets.has_targets() {
            self.toast(L!("Впиши автора, профиль или номер Discord"), crate::chrome::ToastKind::Info, cx);
            return;
        }
        let tj = targets.targets_json();
        let both = targets.both.clone();
        if let Some(badge) = value.strip_prefix("level:") {
            let level = if take { 0 } else { tier.unwrap_or(1) };
            self.call_raw("badges:setLevel", vec![json!(badge), json!(level), tj], cx, move |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => {
                    this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
                }
                Ok(v) => {
                    let changed = v["changed"].as_u64().unwrap_or(0);
                    let unknown: Vec<String> = v["unknown"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
                    let text = if take { L!("Уровень снят: {0}", changed) } else { L!("Уровень выдан: {0}", changed) };
                    this.profile.give_result = Some(give_result_text(text, &unknown, &both, changed));
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            });
            return;
        }
        let Some(event) = value.strip_prefix("badge:").map(str::to_string) else { return };
        if take {
            if who.contains([',', ';', '\n']) {
                self.toast(L!("Забрать можно у одного человека за раз"), crate::chrome::ToastKind::Info, cx);
                return;
            }
            let tries = revoke_targets(&who);
            self.mod_revoke_try(event, tries, 0, cx);
            return;
        }
        let args = grant_args(&event, tj, tier);
        self.call_raw("badges:grant", args, cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
            }
            Ok(v) => {
                let granted = v["granted"].as_u64().unwrap_or(0);
                let unknown: Vec<String> = v["unknown"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
                this.profile.give_result = Some(give_result_text(L!("Выдано: {0}", granted), &unknown, &both, granted));
                this.profile.mod_events = None;
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    /// give.ts take: a handle-shaped word is tried as a handle, then as an author name.
    fn mod_revoke_try(&mut self, event: String, tries: Vec<Value>, at: usize, cx: &mut Context<Self>) {
        let Some(target) = tries.get(at).cloned() else {
            self.toast(L!("Значок отозван"), crate::chrome::ToastKind::Ok, cx);
            self.profile.give_result = Some(L!("Значок отозван"));
            return;
        };
        let last = at + 1 == tries.len();
        self.call_raw("badges:revoke", vec![json!(event.clone()), target], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() && !last => this.mod_revoke_try(event.clone(), tries.clone(), at + 1, cx),
            Ok(v) if v["error"].is_string() => {
                this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
            }
            Ok(_) => {
                this.profile.give_result = Some(L!("Значок отозван"));
                this.profile.mod_events = None;
            }
            Err(_) if !last => this.mod_revoke_try(event.clone(), tries.clone(), at + 1, cx),
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    /// ProfileModeration.tsx Events: what the service holds, and the form that makes or changes one.
    fn mod_events_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let events = self.profile.mod_events.clone();
        let panel = self.mod_panel("profileModEventsH", L!("Награды и ивенты"));
        let list: AnyElement = match events {
            None => div().text_color(muted()).child(L!("Загружаю…")).into_any_element(),
            Some(e) if e.is_empty() => div().text_color(muted()).child(L!("Значков пока нет: создай первый ниже.")).into_any_element(),
            Some(e) => self.mod_event_rows(&e, cx),
        };
        panel
            .child(list)
            .child(div().mt(px(8.)).text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(muted()).child(L!("Создать или изменить значок")))
            .child(self.mod_event_form(cx))
            .into_any_element()
    }

    fn mod_event_rows(&mut self, events: &[Value], cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let tiers = e["tiers"].as_array().map(|t| t.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default();
                let meta = format!(
                    "{} · {} · {}{}",
                    e["id"].as_str().unwrap_or(""),
                    if e["kind"].as_str() == Some("award") { L!("награда") } else { L!("ивент") },
                    L!("у {0} человек", json_u64(&e["holders"])),
                    if tiers.is_empty() { String::new() } else { format!(" · {tiers}") }
                );
                let ev = e.clone();
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(event_badge(e, 56.))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).text_size(px(TEXT_SM))
                            .child(div().font_weight(FontWeight::BOLD).child(e["name"].as_str().unwrap_or("").to_string()))
                            .child(div().text_color(muted()).child(e["about"].as_str().unwrap_or("").to_string()))
                            .child(div().text_size(px(TEXT_XS)).text_color(faint()).child(meta)),
                    )
                    .child(
                        btn(SharedString::from(format!("evEdit-{i}")), Btn::Ghost, Size::Xs, Some("edit"), L!("Изменить"))
                            .on_click(cx.listener(move |this, _, _, cx| this.mod_edit_event(&ev, cx))),
                    )
                    .into_any_element()
            })
            .collect();
        div().w_full().flex().flex_col().gap(px(12.)).children(rows).into_any_element()
    }

    /// The boxes of the form, made on first use.
    fn event_boxes(&mut self, cx: &mut Context<Self>) -> EventBoxes {
        if let Some(b) = &self.profile.event_form.boxes {
            return b.clone();
        }
        let mut make = || cx.new(|cx| TextInput::new("", cx));
        let b = EventBoxes { id: make(), name: make(), about: make(), icon: make(), tiers: make(), role: make() };
        self.profile.event_form.boxes = Some(b.clone());
        b
    }

    /// ProfileModeration.tsx: the Change button fills the form with the event it names.
    fn mod_edit_event(&mut self, e: &Value, cx: &mut Context<Self>) {
        let b = self.event_boxes(cx);
        let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
        let tiers = e["tiers"].as_array().map(|t| t.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        self.profile.event_form.award = e["kind"].as_str() == Some("award");
        for (input, text) in [(&b.id, s("id")), (&b.name, s("name")), (&b.about, s("about")), (&b.icon, s("icon")), (&b.tiers, tiers), (&b.role, String::new())] {
            input.update(cx, |i, cx| i.set_text(&text, cx));
        }
        cx.notify();
    }

    fn mod_clear_event_form(&mut self, cx: &mut Context<Self>) {
        let b = self.event_boxes(cx);
        self.profile.event_form.award = false;
        for input in b.all() {
            input.update(cx, |i, cx| i.set_text("", cx));
        }
        cx.notify();
    }

    fn mod_event_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let b = self.event_boxes(cx);
        let award = self.profile.event_form.award;
        let dirty = !b.id.read(cx).text().is_empty() || !b.name.read(cx).text().is_empty();
        let kinds = vec![Choice { value: "event".into(), label: L!("Ивент") }, Choice { value: "award".into(), label: L!("Награда") }];
        let shown = if award { L!("Награда") } else { L!("Ивент") };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().flex_col().gap(px(4.)).w_full()
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(L!("Вид значка")))
                    .child(self.dropdown("modEvKind", "category", if award { "award" } else { "event" }, None, Some(shown), kinds, |this, v, cx| {
                        this.profile.event_form.award = v == "award";
                        cx.notify();
                    }, cx)),
            )
            .child(self.mod_field(L!("Код значка"), L!("Латиница, цифры и дефис, например halloween-2026"), b.id.clone()))
            .child(self.mod_field(L!("Название"), String::new(), b.name.clone()))
            .child(self.mod_field(L!("За что дают"), String::new(), b.about.clone()))
            .child(self.mod_field(L!("Иконка"), L!("Имя из Material Symbols, например celebration"), b.icon.clone()))
            .when(award, |d| d.child(self.mod_field(L!("Названия уровней"), L!("Через запятую, до четырёх; необязательно"), b.tiers.clone())))
            .child(self.mod_field(L!("Роль Discord"), L!("Номер роли, необязательно"), b.role.clone()))
            .child(
                div().flex().flex_wrap().items_center().gap(px(8.))
                    .child(btn("evSave", Btn::Plain, Size::Sm, Some("save"), L!("Сохранить")).on_click(cx.listener(|this, _, _, cx| this.mod_save_event(cx))))
                    .when(dirty, |d| {
                        d.child(btn("evClear", Btn::Ghost, Size::Sm, None, L!("Очистить")).on_click(cx.listener(|this, _, _, cx| this.mod_clear_event_form(cx))))
                    }),
            )
            .into_any_element()
    }

    /// ProfileModeration.tsx Events save: checked here, then the service answers for the rest.
    fn mod_save_event(&mut self, cx: &mut Context<Self>) {
        let b = self.event_boxes(cx);
        let text = |i: &Entity<TextInput>| i.read(cx).text().trim().to_string();
        let form = EventFields {
            id: text(&b.id).to_lowercase(),
            award: self.profile.event_form.award,
            name: text(&b.name),
            about: text(&b.about),
            icon: text(&b.icon),
            role: text(&b.role),
            tiers: text(&b.tiers),
        };
        let arg = match form.to_args() {
            Ok(a) => a,
            Err(why) => return self.toast(why, crate::chrome::ToastKind::Info, cx),
        };
        let name = form.name.clone();
        self.call_raw("badges:saveEvent", vec![arg], cx, move |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
            }
            Ok(_) => {
                this.toast(L!("Значок «{0}» сохранён", name), crate::chrome::ToastKind::Ok, cx);
                this.mod_clear_event_form(cx);
                this.profile.mod_events = None;
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    fn mod_field(&self, label: String, hint: String, input: Entity<TextInput>) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).child(label))
            .child(div().h(px(32.)).px_3().flex().items_center().rounded(px(RADIUS_XS)).bg(bg_elev()).border_1().border_color(border()).child(input))
            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(hint))
    }

    pub(super) fn profile_give_input(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(i) = &self.profile.give_input {
            return i.clone();
        }
        let i = cx.new(|cx| TextInput::new(L!("Имя автора, профиль или номер Discord"), cx));
        self.profile.give_input = Some(i.clone());
        i
    }

    fn profile_reason_input(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(i) = &self.profile.reason_input {
            return i.clone();
        }
        let i = cx.new(|cx| TextInput::new(L!("Причина отказа (необязательно)"), cx));
        self.profile.reason_input = Some(i.clone());
        i
    }
}

fn give_result_text(text: String, unknown: &[String], both: &[String], done: u64) -> String {
    let missing = not_found(unknown, both, done);
    if missing.is_empty() {
        text
    } else {
        format!("{text} · {}", L!("не нашёл: {0}", missing.join(", ")))
    }
}

/// Arguments to `badges:grant`: omit tier when the event/award has none (give.ts giveTier).
fn grant_args(event: &str, targets: Value, tier: Option<u64>) -> Vec<Value> {
    let mut args = vec![json!(event), targets];
    if let Some(t) = tier.filter(|t| *t > 0) {
        args.push(json!(t));
    }
    args
}

/// ProfileModeration.tsx GiveBadgeBox: the grant form on a person's page, starting with their handle.
pub(super) fn give_box(shell: &mut Shell, handle: &str, cx: &mut Context<Shell>) -> AnyElement {
    if shell.profile.mod_events.is_none() && !shell.profile.mod_loading {
        shell.load_mod_events(cx);
    }
    if shell.profile.give_input.is_none() {
        let i = shell.profile_give_input(cx);
        i.update(cx, |i, cx| i.set_text(handle, cx));
    }
    shell.give_panel(cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> EventFields {
        EventFields { id: "winter-2026".into(), award: true, name: "Зима".into(), about: String::new(), icon: String::new(), role: String::new(), tiers: "A, B; A\n, ".into() }
    }

    #[test]
    fn the_event_form_sends_only_what_is_filled() {
        assert!(valid_event_id("ab") && valid_event_id("halloween-2026") && !valid_event_id("a") && !valid_event_id("-ab") && !valid_event_id("Ab"));
        assert_eq!(fields().to_args().unwrap(), json!({ "id": "winter-2026", "kind": "award", "name": "Зима", "tiers": ["A", "B"] }));
        // an event has no levels, even when the box still holds some
        let event = EventFields { award: false, ..fields() };
        assert!(event.to_args().unwrap()["tiers"].is_null());
        assert!(EventFields { role: "12".into(), ..fields() }.to_args().is_err());
        assert_eq!(EventFields { role: "123456789012345678".into(), ..fields() }.to_args().unwrap()["roleId"], "123456789012345678");
        assert!(EventFields { name: String::new(), ..fields() }.to_args().is_err());
        assert_eq!(parse_tiers("1,2,3,4,5,6,7").len(), 6);
    }

    #[test]
    fn a_failed_ask_is_not_an_empty_list() {
        assert_eq!(waiting_of(Ok(json!({ "claims": [{ "author": "A" }] }))).unwrap().len(), 1);
        assert!(waiting_of(Ok(json!({ "claims": [] }))).unwrap().is_empty());
        assert_eq!(waiting_of(Ok(json!({ "error": "HTTP 503" }))), Err("HTTP 503".to_string()));
        assert_eq!(waiting_of(Err("offline".into())), Err("offline".to_string()));
    }

    #[test]
    fn only_a_role_that_may_moderate_asks_behind_the_page() {
        for frame in ["owner", "moderator", "minify", "modmanager"] {
            assert!(may_moderate(&json!({ "frame": frame })));
        }
        for account in [json!({ "frame": "contributor" }), json!({ "frame": null }), json!(null)] {
            assert!(!may_moderate(&account));
        }
    }

    #[test]
    fn names_read_as_ids_handles_and_authors() {
        let who = give_targets("123456789012345678, abcdef1234, Some Author\nabcdef1234;");
        assert_eq!(who.ids, vec!["123456789012345678"]);
        assert_eq!(who.handles, vec!["abcdef1234"]);
        assert_eq!(who.authors, vec!["abcdef1234", "Some Author"]);
        assert_eq!(who.both, vec!["abcdef1234"]);
        assert!(who.has_targets());
        assert!(!give_targets("  ").has_targets());
    }

    #[test]
    fn a_word_tried_both_ways_is_found_when_anything_was_done() {
        let unknown = vec!["abcdef1234".to_string(), "Ghost".to_string()];
        let both = vec!["abcdef1234".to_string()];
        assert_eq!(not_found(&unknown, &both, 1), vec!["Ghost"]);
        assert_eq!(not_found(&unknown, &both, 0), unknown);
    }

    #[test]
    fn taking_back_tries_a_handle_then_an_author() {
        assert_eq!(revoke_targets("abcdef1234"), vec![json!({ "handle": "abcdef1234" }), json!({ "author": "abcdef1234" })]);
        assert_eq!(revoke_targets("123456789012345678"), vec![json!({ "id": "123456789012345678" })]);
        assert_eq!(revoke_targets("Some Author"), vec![json!({ "author": "Some Author" })]);
        assert!(revoke_targets(" ").is_empty());
    }

    #[test]
    fn the_counted_badges_come_first_and_a_level_is_clamped() {
        let events = vec![json!({ "id": "verified", "kind": "award", "name": "Проверенный", "tiers": ["A", "B"] })];
        let options = give_options(&events);
        assert_eq!(options[0].value, "level:tenure");
        assert_eq!(options.len(), BADGES.len() + 1);
        let award = options.last().unwrap();
        assert_eq!(award.value, "badge:verified");
        assert_eq!(give_tier(award.names.as_ref(), 9), Some(2));
        assert_eq!(give_tier(award.names.as_ref(), 0), Some(1));
        assert_eq!(give_tier(None, 3), None);
        // tierless event badges must not send a synthetic tier = 1 to badges:grant
        assert_eq!(grant_args("winter-2026", json!({}), None).len(), 2);
        assert_eq!(grant_args("verified", json!({}), Some(2)), vec![json!("verified"), json!({}), json!(2)]);
    }
}
