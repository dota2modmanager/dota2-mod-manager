//! "My work" on the profile (renderer/profile/ProfileScreen.tsx OwnMods, WorkCard.tsx,
//! PublicationHistory.tsx, publications.ts, pins.ts): the works pinned to the top, the history as a
//! timeline of months, or every mod as the catalog's card. A work is pinned by its catalog key, at
//! most six, kept in the app's settings (`profilePinned`).

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;

use super::profile::{grid_cols_fill, grid_cols_fit};
use super::widgets::{btn, Btn, Size};
use crate::data::{format_count, ModCard};
use crate::i18n::{lang, number, Lang};
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::words::{cat_icon, cat_name};
use crate::{L, Shell};

pub const MAX_PINS: usize = 6;
/// PublicationHistory.tsx PAGE: works drawn at first, added by each "Show more".
const PAGE: usize = 36;

/// pins.ts pinKey: category and name.
pub fn pin_key(cat: &str, name: &str) -> String {
    format!("{cat}/{name}")
}

/// pins.ts readPins: strings with a slash, no repeats, at most MAX_PINS.
pub fn read_pins(raw: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for k in raw.as_array().into_iter().flatten() {
        let Some(k) = k.as_str() else { continue };
        if k.contains('/') && k.len() <= 300 && !out.iter().any(|o| o == k) {
            out.push(k.to_string());
        }
        if out.len() == MAX_PINS {
            break;
        }
    }
    out
}

/// pins.ts togglePin: a seventh pin is refused rather than pushing the oldest out unseen.
pub fn toggle_pin(pins: &[String], key: &str) -> (Vec<String>, bool) {
    if pins.iter().any(|k| k == key) {
        return (pins.iter().filter(|k| k.as_str() != key).cloned().collect(), false);
    }
    if pins.len() >= MAX_PINS {
        return (pins.to_vec(), true);
    }
    let mut out = pins.to_vec();
    out.push(key.to_string());
    (out, false)
}

/// pins.ts pinnedFirst: the pinned mods in the order pinned, and the rest as they were.
pub fn pinned_first(mods: &[ModCard], pins: &[String]) -> (Vec<ModCard>, Vec<ModCard>) {
    let pinned: Vec<ModCard> = pins
        .iter()
        .filter_map(|k| mods.iter().find(|m| pin_key(&m.cat_id, &m.name) == *k).cloned())
        .collect();
    let rest = mods.iter().filter(|m| !pinned.iter().any(|p| p.name == m.name && p.cat_id == m.cat_id)).cloned().collect();
    (pinned, rest)
}

/// publications.ts PubEntry, as far as the history draws it.
pub struct PubEntry {
    pub name: String,
    /// ms since 1970, 0 for undated
    pub at: f64,
    pub state: &'static str,
    pub update: bool,
    pub cat: Option<String>,
    pub url: Option<String>,
    pub mod_card: Option<ModCard>,
}

pub struct PubMonth {
    pub key: String,
    pub entries: Vec<PubEntry>,
}

pub struct Publications {
    pub since: Option<f64>,
    pub recent: usize,
    pub moderation: usize,
    pub rejected: usize,
    pub months: Vec<PubMonth>,
    pub undated: Vec<ModCard>,
    pub from_submissions: bool,
}

/// GitHub's ISO timestamp as ms since 1970 (publications.ts Date.parse); the date part is enough
/// for a timeline grouped by month, the time of day kept when it is there.
pub fn iso_ms(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days from the civil calendar, as data.rs short_date works them backwards
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = b.get(11..19).and_then(|t| {
        let t = std::str::from_utf8(t).ok()?;
        let h: i64 = t.get(0..2)?.parse().ok()?;
        let mi: i64 = t.get(3..5)?.parse().ok()?;
        let se: i64 = t.get(6..8)?.parse().ok()?;
        Some(h * 3600 + mi * 60 + se)
    }).unwrap_or(0);
    Some((days * 86_400 + secs) as f64 * 1000.)
}

/// publications.ts publications: the submissions and the catalog's dates on one timeline, newest
/// first, grouped by month; a mod a submission already covers by name is not counted twice.
pub fn publications(mods: &[ModCard], submissions: Option<&[Value]>, now_ms: f64) -> Publications {
    const DAY: f64 = 86_400_000.;
    let norm = |s: &str| s.trim().to_lowercase();
    let mut entries: Vec<PubEntry> = vec![];
    let mut covered: Vec<String> = vec![];
    for s in submissions.into_iter().flatten() {
        let Some(at) = s["createdAt"].as_str().and_then(iso_ms) else { continue };
        let name = s["name"].as_str().unwrap_or("").to_string();
        let m = mods.iter().find(|m| norm(&m.name) == norm(&name)).cloned();
        let state = s["state"].as_str().unwrap_or("moderation");
        if state == "accepted" {
            covered.push(norm(&name));
        }
        entries.push(PubEntry {
            name,
            at,
            state: match state { "accepted" => "accepted", "rejected" => "rejected", _ => "moderation" },
            update: s["kind"].as_str() == Some("update"),
            cat: m.as_ref().map(|m| m.cat_id.clone()).or_else(|| s["category"].as_str().map(str::to_string)),
            url: s["url"].as_str().map(str::to_string),
            mod_card: m,
        });
    }
    let mut undated: Vec<ModCard> = vec![];
    for m in mods {
        if covered.iter().any(|c| *c == norm(&m.name)) {
            continue;
        }
        if m.date > 0. {
            entries.push(PubEntry {
                name: m.name.to_string(), at: m.date * 1000., state: "listed", update: false,
                cat: Some(m.cat_id.clone()), url: None, mod_card: Some(m.clone()),
            });
        } else {
            undated.push(m.clone());
        }
    }
    entries.sort_by(|a, b| b.at.total_cmp(&a.at));
    let mut months: Vec<PubMonth> = vec![];
    for e in entries {
        let key = month_key(e.at);
        match months.last_mut() {
            Some(m) if m.key == key => m.entries.push(e),
            _ => months.push(PubMonth { key, entries: vec![e] }),
        }
    }
    let since = months.last().and_then(|m| m.entries.last()).map(|e| e.at);
    Publications {
        since,
        recent: months.iter().flat_map(|m| &m.entries).filter(|e| now_ms - e.at <= 30. * DAY && e.at <= now_ms + DAY).count(),
        moderation: months.iter().flat_map(|m| &m.entries).filter(|e| e.state == "moderation").count(),
        rejected: months.iter().flat_map(|m| &m.entries).filter(|e| e.state == "rejected").count(),
        months,
        undated,
        from_submissions: submissions.is_some(),
    }
}

/// Date.now(), as the history's "last thirty days" is counted against.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.)
}

/// The month an entry falls in, UTC (publications.ts groups by getUTCFullYear/getUTCMonth).
fn month_key(at_ms: f64) -> String {
    let z = (at_ms / 86_400_000.).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}")
}

/// PublicationHistory.tsx monthName: capitalized month name and year in the window's language.
fn month_label(key: &str) -> String {
    let Some((y, m)) = key.split_once('-') else {
        return key.to_string();
    };
    let Ok(idx) = m.parse::<usize>() else {
        return key.to_string();
    };
    if !(1..=12).contains(&idx) {
        return key.to_string();
    }
    const RU: [&str; 12] = ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"];
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    match lang() {
        Lang::Ru => format!("{} {y}", RU[idx - 1]),
        Lang::En => format!("{} {y}", EN[idx - 1]),
        Lang::Zh => format!("{y}年{idx}月"),
    }
}

/// PublicationHistory.tsx dayOf: the day and the short month, as data.rs short_date writes them.
fn day_of(at_ms: f64) -> String {
    match crate::data::short_date(at_ms / 1000.) {
        Some(s) => s.split(',').next().unwrap_or("").to_string(),
        None => String::new(),
    }
}

impl Shell {
    /// ProfileScreen.tsx OwnMods: the author's works, their counts, the pinned and the history.
    pub(super) fn own_mods_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let own = self.profile_own_mods();
        let authors = self.profile_my_authors();
        let can_claim = self.profile.claims.as_ref().is_some_and(|c| c["canClaim"].as_bool() == Some(true));
        if authors.is_empty() {
            let text = if can_claim {
                L!("Свяжи аккаунт с автором каталога (кнопка наверху страницы): тогда здесь появятся твои моды.")
            } else {
                L!("Твои моды появятся здесь, когда аккаунт будет связан с автором каталога.")
            };
            return self.profile_empty(text, cx);
        }
        if own.is_empty() {
            return self.profile_empty(L!("В каталоге нет модов под именем «{0}».", authors.join(", ")), cx);
        }
        let role = self.profile_role_colour();
        let downloads: u64 = own.iter().map(|m| self.downloads.of(m)).sum();
        let likes: u64 = own.iter().map(|m| self.likes.of(m).0).sum();
        let pins = read_pins(&self.profile.settings_raw["profilePinned"]);
        let (pinned, _) = pinned_first(&own, &pins);
        let history = self.profile.works_view == 0;
        let subs = self.profile.submissions.clone();
        let p = publications(&own, subs.as_deref(), now_ms());
        let author = authors.first().cloned().unwrap_or_default();
        let stat_cols = grid_cols_fit(content_w, 140., 12., 3);
        let grid_cols = grid_cols_fill(content_w, 190., 14.);
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div().grid().grid_cols(stat_cols).gap(px(12.))
                    .child(self.profile_stat("palette", own.len() as u64, L!("модов в каталоге"), role))
                    .child(self.profile_stat("download", downloads, L!("скачиваний"), role))
                    .child(self.profile_stat("favorite", likes, L!("лайков"), role)),
            )
            .child(self.pinned_works(&pinned, grid_cols, cx))
            .child(
                div().flex().gap(px(2.)).p(px(2.)).rounded_full().border_1().border_color(border()).bg(surface()).self_start()
                    .child(self.works_switch("profileWorksHistory", "timeline", L!("История публикаций"), history, 0, cx))
                    .child(self.works_switch("profileWorksGrid", "grid_view", L!("Все моды"), !history, 1, cx)),
            )
            .child(if history {
                self.publication_history(&p, &pins, content_w, cx)
            } else {
                div().grid().grid_cols(grid_cols).gap(px(14.)).children(own.iter().enumerate().map(|(i, m)| {
                    self.mod_card(SharedString::from(format!("pfm-{i}")), m, true, cx).into_any_element()
                })).into_any_element()
            })
            .when(!author.is_empty(), |d| {
                let first_cat = own.first().map(|m| m.cat_id.clone());
                d.child(
                    btn("profileAuthorPage", Btn::Ghost, Size::Sm, Some("person"), L!("Страница автора в каталоге"))
                        .self_start()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(cat) = first_cat.clone() {
                                this.cat.all_recent = false;
                                this.cat.author = author.clone();
                                this.category = Some(cat);
                            } else {
                                this.search_input.update(cx, |i, cx| i.set_text(&author, cx));
                            }
                            this.go(crate::Page::Catalog, cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn works_switch(&self, id: &'static str, ic: &'static str, label: String, on: bool, view: usize, cx: &mut Context<Self>) -> AnyElement {
        let role = self.profile_role_colour();
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(5.))
            .py(px(4.))
            .px(px(12.))
            .rounded_full()
            .text_size(px(TEXT_SM))
            .cursor_pointer()
            .when(on, |d| d.bg(alpha(role, 0.24)).text_color(text()))
            .when(!on, |d| d.text_color(muted()).hover(|s| s.text_color(text())))
            .child(icon(ic, 15.))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.profile.works_view = view;
                cx.notify();
            }))
            .into_any_element()
    }

    /// ProfileScreen.tsx PinnedWorks: the first thing others see on "My work".
    fn pinned_works(&mut self, pinned: &[ModCard], grid_cols: u16, cx: &mut Context<Self>) -> AnyElement {
        let role = self.profile_role_colour();
        let cards: Vec<AnyElement> = pinned
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let key = pin_key(&m.cat_id, &m.name);
                self.work_card(
                    format!("pinw-{i}"),
                    m.name.to_string(),
                    m.preview.as_deref(),
                    Some(&m.cat_id),
                    None,
                    false,
                    self.downloads.of(m),
                    None,
                    Some((true, key)),
                    true,
                    Some(m.clone()),
                    None,
                    cx,
                )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div().flex().items_center().gap(px(12.)).flex_wrap()
                    .child(
                        div().flex().items_center().gap(px(8.)).font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD)
                            .child(icon_filled("push_pin", 16.).text_color(role))
                            .child(L!("Закреплённые работы")),
                    )
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(if pinned.is_empty() {
                        L!("Закрепи до {0} работ булавкой в истории публикаций: они встанут здесь первыми", MAX_PINS)
                    } else {
                        L!("{0} из {1}", pinned.len(), MAX_PINS)
                    })),
            )
            .when(!cards.is_empty(), |d| d.child(div().grid().grid_cols(grid_cols).gap(px(14.)).children(cards)))
            .into_any_element()
    }

    /// WorkCard.tsx: the catalog's card with the pin over its picture and a mark of where it stands.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn work_card(
        &mut self,
        id: String,
        name: String,
        picture: Option<&str>,
        cat: Option<&str>,
        mark: Option<(String, &'static str, bool)>,
        update: bool,
        downloads: u64,
        day: Option<String>,
        pin: Option<(bool, String)>,
        pinned_style: bool,
        open_card: Option<ModCard>,
        url: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let role = self.profile_role_colour();
        let cat_label = cat.map(|c| cat_name(c, self.catalog.category(c).map(|x| x.label.as_str())));
        let fallback = cat.map(cat_icon).unwrap_or("image");
        let pic = self.cover_top(picture, cx);
        let (mark_word, mark_icon, mark_bad) = match mark {
            Some((w, i, bad)) => (Some(w), Some(i), bad),
            None => (None, None, false),
        };
        let pin_id = format!("pin-{id}");
        div()
            .id(SharedString::from(id))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(RADIUS_LG))
            .bg(surface())
            .border_1()
            .border_color(match (&mark_word, mark_bad, pinned_style) {
                (Some(_), true, _) => mix(danger(), 0.3, border()),
                (Some(_), false, _) => mix(warning(), 0.35, border()),
                (_, _, true) => mix(role, 0.45, border()),
                _ => border(),
            })
            .cursor_pointer()
            .hover(|s| s.bg(surface_hover()).border_color(border_strong()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(card) = &open_card {
                    this.open_mod(card.clone(), cx);
                } else if let Some(url) = &url {
                    let _ = crate::backend::open_with_system(url);
                }
            }))
            .child(
                div().w_full().aspect_ratio(16. / 10.).flex_none().relative().overflow_hidden().rounded_t(px(RADIUS_LG - 1.)).bg(bg_elev())
                    .child(pic)
                    .when(picture.is_none(), |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child(icon(fallback, 26.).text_color(faint()))))
                    .when_some(pin, |d, (on, key)| {
                        d.child(
                            div()
                                .id(SharedString::from(pin_id))
                                .absolute()
                                .top(px(8.))
                                .right(px(8.))
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(gpui::rgba(0x0e0c14db))
                                .border_1()
                                .border_color(if on { alpha(role, 0.55) } else { border() })
                                .text_color(if on { role } else { muted() })
                                .cursor_pointer()
                                .hover(|s| s.text_color(text()))
                                .child(if on { icon_filled("push_pin", 15.) } else { icon("push_pin", 15.) })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.profile_pin_work(key.clone(), cx);
                                })),
                        )
                    })
                    .when(update || mark_word.is_some(), |d| {
                        d.child(
                            div().absolute().bottom(px(8.)).left(px(8.)).flex().gap(px(4.))
                                .when(update, |d| {
                                    d.child(
                                        div().flex().items_center().gap(px(4.)).px(px(10.)).py(px(4.)).rounded_full()
                                            .bg(gpui::rgba(0x0e0c14db)).border_1().border_color(alpha(primary(), 0.28))
                                            .text_size(px(10.)).line_height(px(12.)).font_weight(FontWeight::BOLD).text_color(primary())
                                            .child(icon("sync_alt", 12.))
                                            .child(L!("Обновление")),
                                    )
                                })
                                .when_some(mark_word, |d, w| {
                                    d.child(
                                        div().flex().items_center().gap(px(4.)).px(px(10.)).py(px(4.)).rounded_full()
                                            .bg(gpui::rgba(0x0e0c14db)).border_1()
                                            .border_color(if mark_bad { alpha(danger(), 0.45) } else { alpha(warning(), 0.4) })
                                            .text_size(px(10.)).line_height(px(12.)).font_weight(FontWeight::BOLD)
                                            .text_color(if mark_bad { danger() } else { warning() })
                                            .child(icon(mark_icon.unwrap_or("info"), 12.))
                                            .child(w),
                                    )
                                }),
                        )
                    }),
            )
            .child(
                div().flex_1().flex().flex_col().gap(px(5.)).pt(px(11.)).px(px(14.)).pb(px(13.))
                    .child(div().font_weight(FontWeight::BOLD).text_size(px(14.5)).line_height(px(19.)).line_clamp(2).child(name))
                    .child(
                        div().mt_auto().flex().items_center().gap_2().text_size(px(11.5)).text_color(faint())
                            .children(cat_label.map(|c| div().min_w_0().truncate().child(c)))
                            .when(downloads > 0, |d| d.child(div().flex_none().flex().items_center().gap(px(3.)).child(icon("download", 13.)).child(format_count(downloads))))
                            .children(day.map(|d| div().flex_none().ml_auto().child(d))),
                    ),
            )
            .into_any_element()
    }

    /// PublicationHistory.tsx: the facts, then month by month every submission and listed mod.
    fn publication_history(&mut self, p: &Publications, pins: &[String], content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let role = self.profile_role_colour();
        let budget = self.profile.history_budget;
        let mut left = budget;
        let mut months: Vec<(String, usize, Vec<&PubEntry>)> = vec![];
        for m in &p.months {
            if left == 0 {
                break;
            }
            let take = m.entries.len().min(left);
            months.push((m.key.clone(), m.entries.len(), m.entries.iter().take(take).collect()));
            left -= take;
        }
        let dated: usize = p.months.iter().map(|m| m.entries.len()).sum();
        let undated_shown: Vec<&ModCard> = if left > 0 { p.undated.iter().take(left).collect() } else { vec![] };
        let more_count = (dated + p.undated.len()).saturating_sub(budget);
        let more = more_count > 0;
        let mut facts: Vec<String> = vec![];
        if let Some(since) = p.since {
            facts.push(L!("Первая публикация: {0}", month_label(&month_key(since))));
        }
        if p.recent > 0 {
            facts.push(L!("за последние 30 дней: {0}", p.recent));
        }
        if p.moderation > 0 {
            facts.push(L!("на модерации: {0}", p.moderation));
        }
        if p.rejected > 0 {
            facts.push(L!("отклонено: {0}", p.rejected));
        }
        let cols = grid_cols_fill((content_w - 26.).max(200.), 190., 14.);
        let mut seq = 0usize;
        let mut rows: Vec<AnyElement> = vec![];
        for (key, count, entries) in months {
            let cards: Vec<AnyElement> = entries.iter().map(|e| {
                seq += 1;
                self.pub_row(seq, e, pins, cx)
            }).collect();
            rows.push(self.history_month(month_label(&key), count, cards, cols, role));
        }
        if !undated_shown.is_empty() {
            let cards: Vec<AnyElement> = undated_shown.iter().map(|m| {
                seq += 1;
                let e = PubEntry {
                    name: m.name.to_string(), at: 0., state: "listed", update: false,
                    cat: Some(m.cat_id.clone()), url: None, mod_card: Some((*m).clone()),
                };
                self.pub_row(seq, &e, pins, cx)
            }).collect();
            rows.push(self.history_month(L!("Без даты"), p.undated.len(), cards, cols, role));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().flex().items_center().gap(px(12.)).flex_wrap()
                    .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(L!("История публикаций")))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(facts.join(" · "))),
            )
            .child(
                div().relative().pl(px(26.)).flex().flex_col().gap(px(16.))
                    .child(div().absolute().top(px(8.)).bottom(px(8.)).left(px(7.)).w(px(2.)).rounded(px(1.)).bg(border()))
                    .children(rows),
            )
            .when(more, |d| {
                let next_n = more_count.min(PAGE * 2);
                d.child(
                    btn("profilePubsMore", Btn::Ghost, Size::Sm, None, format!("{} ({next_n})", L!("Показать ещё")))
                        .self_start()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.history_budget += PAGE * 2;
                            cx.notify();
                        })),
                )
            })
            .when(!more && budget > PAGE, |d| {
                d.child(
                    btn("profilePubsLess", Btn::Ghost, Size::Sm, None, L!("Свернуть"))
                        .self_start()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.profile.history_budget = PAGE;
                            cx.notify();
                        })),
                )
            })
            .child(
                div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                    .child(icon("info", 16.))
                    .child(div().flex_1().min_w_0().child(if p.from_submissions {
                        L!("По заявкам в репозитории каталога на GitHub, где ты указан автором, и по датам каталога для модов до них.")
                    } else {
                        L!("GitHub не ответил: пока только по датам каталога, без заявок на модерации.")
                    })),
            )
            .into_any_element()
    }

    fn history_month(&self, label: String, count: usize, cards: Vec<AnyElement>, cols: u16, role: gpui::Rgba) -> AnyElement {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div().absolute().top(px(5.)).left(px(-26.)).size(px(16.)).rounded_full()
                    .bg(surface_solid()).border(px(3.)).border_color(role),
            )
            .child(
                div().flex().items_center().gap(px(8.)).font_family(HEAD).text_size(px(TEXT_MD))
                    .child(label)
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(number(count as i64))),
            )
            .child(div().grid().grid_cols(cols).gap(px(14.)).children(cards))
            .into_any_element()
    }

    /// PublicationHistory.tsx Row: a work, or the submission's pull request while the catalog does
    /// not list the mod. The submission's own picture lives on GitHub, out of the picture store's
    /// reach, so the card falls back to the category's glyph.
    fn pub_row(&mut self, seq: usize, e: &PubEntry, pins: &[String], cx: &mut Context<Self>) -> AnyElement {
        let mark = match e.state {
            "moderation" => Some((L!("На модерации"), "hourglass_top", false)),
            "rejected" => Some((L!("Отклонено"), "cancel", true)),
            _ => None,
        };
        let pin = e.mod_card.as_ref().map(|m| {
            let key = pin_key(&m.cat_id, &m.name);
            (pins.contains(&key), key)
        });
        let downloads = e.mod_card.as_ref().map(|m| self.downloads.of(m)).unwrap_or(0);
        let day = (e.at > 0.).then(|| day_of(e.at));
        self.work_card(
            format!("pub-{seq}"),
            e.name.clone(),
            e.mod_card.as_ref().and_then(|m| m.preview.as_deref()),
            e.cat.as_deref(),
            mark,
            e.update,
            downloads,
            day,
            pin,
            false,
            e.mod_card.clone(),
            e.url.clone(),
            cx,
        )
    }

    /// views/profile.ts pinWork: six at most, a seventh says so; saved into the settings at once.
    pub(super) fn profile_pin_work(&mut self, key: String, cx: &mut Context<Self>) {
        let pins = read_pins(&self.profile.settings_raw["profilePinned"]);
        let (next, full) = toggle_pin(&pins, &key);
        if full {
            self.toast(L!("Закрепить можно до {0} работ: открепи одну", MAX_PINS), crate::chrome::ToastKind::Error, cx);
            return;
        }
        self.profile_save_setting("profilePinned", Value::Array(next.into_iter().map(Value::String).collect()), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pins_keep_their_shape_and_refuse_a_seventh() {
        let raw = json!(["a/b", "a/b", "noslash", "c/d", "e/f", "g/h", "i/j", "k/l", "m/n", "o/p"]);
        let pins = read_pins(&raw);
        assert_eq!(pins, vec!["a/b", "c/d", "e/f", "g/h", "i/j", "k/l"]);
        let (next, full) = toggle_pin(&pins, "q/r");
        assert!(full && next == pins);
        let (next, full) = toggle_pin(&pins, "a/b");
        assert!(!full && next == vec!["c/d", "e/f", "g/h", "i/j", "k/l"]);
        let (next, full) = toggle_pin(&next, "q/r");
        assert!(!full && next.last().map(String::as_str) == Some("q/r"));
    }

    #[test]
    fn an_iso_timestamp_reads_as_ms_and_a_bad_one_is_none() {
        assert_eq!(iso_ms("1970-01-01T00:00:00Z"), Some(0.));
        assert_eq!(iso_ms("2026-11-05T12:30:00Z"), Some(1_793_881_800_000.));
        assert_eq!(iso_ms("2026-11-05"), Some(1_793_836_800_000.));
        assert_eq!(iso_ms("not a date"), None);
        assert_eq!(iso_ms("2026-13-01"), None);
    }

    fn card(name: &str, date: f64) -> ModCard {
        ModCard {
            name: name.into(), cat_id: "heroes".into(), cat_label: "Heroes".into(),
            date, ..Default::default()
        }
    }

    #[test]
    fn a_covered_mod_is_not_counted_twice_and_the_undated_wait_last() {
        let a = card("Old", 1000.);
        let b = card("New", 0.);
        let subs = vec![json!({ "name": "Old", "state": "accepted", "kind": "update", "createdAt": "2026-11-05T00:00:00Z", "url": "u" })];
        let p = publications(&[a, b], Some(&subs), 1_794_000_000_000.);
        assert_eq!(p.months.len(), 1);
        assert_eq!(p.months[0].entries.len(), 1);
        assert!(p.months[0].entries[0].update);
        assert_eq!(p.undated.len(), 1);
        assert!(p.from_submissions);
        let p = publications(&[], None, 0.);
        assert!(!p.from_submissions && p.since.is_none());
    }
}
