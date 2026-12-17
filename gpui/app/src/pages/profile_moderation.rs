//! The profile's moderation tab, for the service's moderators only (renderer/profile/
//! ProfileModeration.tsx, give.ts): the author claims waiting for an answer, giving and taking
//! badges back, and the list of awards and events. The form that makes or changes an event is not
//! ported yet; the list shows what the service holds.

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

    fn load_mod_claims(&mut self, cx: &mut Context<Self>) {
        self.call_raw("authors:pending", vec![], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
                this.profile.mod_claims = Some(vec![]);
            }
            Ok(v) => this.profile.mod_claims = Some(v["claims"].as_array().cloned().unwrap_or_default()),
            Err(e) => {
                this.toast(e, crate::chrome::ToastKind::Error, cx);
                this.profile.mod_claims = Some(vec![]);
            }
        });
    }

    /// ProfileModeration.tsx ModerationTab: claims, giving, and the list of what can be given.
    pub(super) fn moderation_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        if self.profile.mod_events.is_none() && !self.profile.mod_loading {
            self.load_mod_events(cx);
            if self.profile.mod_claims.is_none() {
                self.load_mod_claims(cx);
            }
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
        let Some(claims) = claims else {
            return panel.child(div().text_color(muted()).child(L!("Загружаю…"))).into_any_element();
        };
        if claims.is_empty() {
            return panel.child(div().text_color(muted()).child(L!("Новых заявок нет."))).into_any_element();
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
            }
            Ok(_) => {
                this.toast(if approve { L!("Подтверждено: {0}", name) } else { L!("Отклонено: {0}", name) }, crate::chrome::ToastKind::Ok, cx);
                this.profile.mod_claims = None;
                this.load_mod_claims(cx);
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

    /// ProfileModeration.tsx Events: what the service holds, read-only here.
    fn mod_events_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let events = self.profile.mod_events.clone();
        let panel = self.mod_panel("profileModEventsH", L!("Награды и ивенты"));
        let Some(events) = events else {
            return panel.child(div().text_color(muted()).child(L!("Загружаю…"))).into_any_element();
        };
        if events.is_empty() {
            return panel.child(div().text_color(muted()).child(L!("Значков пока нет: создай первый ниже."))).into_any_element();
        }
        let rows: Vec<AnyElement> = events
            .iter()
            .map(|e| {
                let tiers = e["tiers"].as_array().map(|t| t.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default();
                let meta = format!(
                    "{} · {} · {}{}",
                    e["id"].as_str().unwrap_or(""),
                    if e["kind"].as_str() == Some("award") { L!("награда") } else { L!("ивент") },
                    L!("у {0} человек", json_u64(&e["holders"])),
                    if tiers.is_empty() { String::new() } else { format!(" · {tiers}") }
                );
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
                    .into_any_element()
            })
            .collect();
        let _ = cx;
        panel.child(div().w_full().flex().flex_col().gap(px(12.)).children(rows)).into_any_element()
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
