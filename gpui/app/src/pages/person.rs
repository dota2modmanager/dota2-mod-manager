//! Another person's public profile (renderer/views/person.ts, profile/PersonScreen.tsx, person.ts,
//! PersonButton.tsx, lookup.ts): the head as the profile page draws it, the numbers of their mods,
//! and the sections the account service sent. An author without an account gets the letter of their
//! name for a picture and nothing after Works. The page is drawn at once with what the name alone
//! gives and again when the service has answered.

use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, Rgba, SharedString, Window};
use serde_json::{json, Value};

use super::profile::{grid_cols_fill, grid_cols_fit, head_wash, json_u64, role_pill};
use super::profile_badges::{all_badges, award_title, badge, event_badge, featured_items, featured_row, split_awards, with_levels, BadgeMetrics, FeaturedItem};
use super::widgets::{btn, Btn, Size};
use crate::data::{format_count, ModCard};
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::{L, Page, Shell};

/// person.ts personSections: the sections the reply carries; a closed profile carries none.
pub fn person_sections(p: &Value) -> Vec<&'static str> {
    if p["private"].as_bool() == Some(true) {
        return vec![];
    }
    let mut out = vec![];
    if !p["badges"].is_null() {
        out.push("badges");
    }
    if p["links"].as_array().is_some_and(|l| !l.is_empty()) {
        out.push("links");
    }
    if p["presets"].is_array() {
        out.push("presets");
    }
    if p["statsId"].as_str().is_some_and(|s| !s.is_empty()) {
        out.push("stats");
    }
    out
}

/// person.ts readPresets: a list of unknown shape, kept to the entries that have a name.
pub fn read_presets(raw: &Value) -> Vec<(String, u64, u64)> {
    raw.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let name = r["name"].as_str().filter(|n| !n.trim().is_empty())?;
            Some((name.chars().take(120).collect(), json_u64(&r["likes"]), json_u64(&r["dislikes"])))
        })
        .collect()
}

/// person.ts personMetrics: the service's numbers, the catalog's for their mods, the store's for
/// hours and installed mods. A number nobody gave waits.
pub fn person_metrics(p: &Value, catalog: Option<(u64, u64, u64)>, nums: Option<(f64, u64)>) -> BadgeMetrics {
    let b = &p["badges"];
    let n = |v: &Value| v.as_f64().filter(|n| n.is_finite());
    BadgeMetrics {
        tenure_days: n(&b["tenureDays"]),
        likes: catalog.map(|(_, l, _)| l as f64),
        authored: catalog.map(|(a, _, _)| a as f64),
        downloads: catalog.map(|(_, _, d)| d as f64),
        presets: n(&b["presets"]),
        preset_likes: n(&b["presetLikes"]),
        installed: nums.map(|(_, i)| i as f64).unwrap_or(0.),
        hours: nums.map(|(h, _)| h).unwrap_or(0.),
    }
}

/// identity.ts sameName, as far as the catalog's credits compare: trim and case aside.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// identity.ts myAuthors: only the confirmed names are the person's own.
pub fn my_authors(account: &Value) -> Vec<String> {
    account["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().filter(|s| !s.trim().is_empty()).map(str::to_string))
        .collect()
}

/// identity.ts isMyAuthor.
pub fn is_my_author(account: &Value, name: &str) -> bool {
    !name.trim().is_empty() && my_authors(account).iter().any(|a| same_name(a, name))
}

/// The person page's state, kept in ProfileState (views/person.ts current/last).
#[derive(Clone)]
pub struct PersonState {
    pub name: String,
    pub loading: bool,
    /// the service's reply, null while the author has no account
    pub profile: Option<Value>,
    pub numbers: Option<(f64, u64)>,
    pub tab: String,
    /// the moderator's give-badge box open (PersonScreen.tsx giving)
    pub giving: bool,
    /// where Back returns (views/person.ts goBack() ?? switchView('catalog'))
    pub return_page: Page,
}

impl Default for PersonState {
    fn default() -> Self {
        PersonState { name: String::new(), loading: true, profile: None, numbers: None, tab: "works".into(), giving: false, return_page: Page::Catalog }
    }
}

impl Shell {
    /// views/person.ts openPerson: the signed-in user's own author name opens their profile instead.
    pub fn open_person(&mut self, name: String, cx: &mut Context<Self>) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        // views/person.ts closeOverlay: close any open mod window before switching pages
        if self.modal.is_some() {
            self.close_mod(cx);
        }
        let mine = is_my_author(&self.profile.settings_raw["account"], &name)
            || self.profile_my_authors().iter().any(|a| same_name(a, &name));
        if mine {
            self.profile.person = None;
            self.go(Page::Profile, cx);
            return;
        }
        let return_page = if self.page == Page::Profile && self.profile.person.is_some() {
            self.profile.person.as_ref().map(|p| p.return_page).unwrap_or(Page::Catalog)
        } else {
            self.page
        };
        // go(Page::Profile) clears person and refreshes profile state; attach the target person after
        self.go(Page::Profile, cx);
        self.profile.person = Some(PersonState { name: name.clone(), return_page, ..Default::default() });
        // lookup.ts: a person asked once a few minutes shows the cached answer at once
        let key = lookup_key(&name);
        if let Some((at, cached)) = self.profile.lookup.get(&key).cloned()
            && lookup_fresh(at, super::profile_works::now_ms())
        {
            if let Some(person) = self.profile.person.as_mut() {
                person.loading = false;
                person.profile = cached.clone();
            }
            if let Some(profile) = cached {
                self.person_load_stats(name, &profile, cx);
            }
            return;
        }
        // the switch never waits for the fetch: the catalog's mods are drawn at once.
        // call_raw + silent failure matches lookup.ts: a 404 simply means the author has no account.
        let expected = name.clone();
        self.call_raw("people:get", vec![json!(name)], cx, move |this, r, cx| {
            let key = lookup_key(&expected);
            match r {
                Ok(v) if !v["error"].is_string() && !v["profile"].is_null() => {
                    let profile = v["profile"].clone();
                    this.profile.lookup.insert(key, (super::profile_works::now_ms(), Some(profile.clone())));
                    if let Some(person) = this.profile.person.as_mut().filter(|p| p.name == expected) {
                        person.loading = false;
                        person.profile = Some(profile.clone());
                        this.person_load_stats(expected, &profile, cx);
                    }
                }
                Ok(v) if !v["error"].is_string() => {
                    this.profile.lookup.insert(key, (super::profile_works::now_ms(), None));
                    if let Some(p) = this.profile.person.as_mut().filter(|p| p.name == expected) {
                        p.loading = false;
                    }
                }
                _ => {
                    if let Some(p) = this.profile.person.as_mut().filter(|p| p.name == expected) {
                        p.loading = false;
                    }
                }
            }
        });
    }

    fn person_load_stats(&mut self, expected: String, profile: &Value, cx: &mut Context<Self>) {
        let stats_id = profile["statsId"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let private = profile["private"].as_bool() == Some(true);
        if let Some(id) = stats_id.filter(|_| !private) {
            self.call_raw("profile:readStats", vec![json!(id)], cx, move |this, r, _| {
                if let Ok(v) = r && !v.is_null() && !v["error"].is_string()
                    && let Some(p) = this.profile.person.as_mut().filter(|p| p.name == expected)
                {
                    p.numbers = Some((v["hours"].as_f64().unwrap_or(0.), json_u64(&v["installed"])));
                }
            });
        }
    }

    /// The catalog's mods under the names, the pinned ones first (views/person.ts worksOf).
    pub(super) fn person_mods(&self, names: &[String], pinned: Option<&Value>) -> Vec<ModCard> {
        let mut out: Vec<ModCard> = vec![];
        for name in names {
            for c in &self.catalog.categories {
                for m in &c.mods {
                    if !m.authors.iter().any(|a| same_name(a, name)) {
                        continue;
                    }
                    if out.iter().any(|o| o.cat_id == m.cat_id && o.name == m.name) {
                        continue;
                    }
                    out.push(m.clone());
                }
            }
        }
        out.sort_by(|a, b| b.date.total_cmp(&a.date));
        if let Some(pinned) = pinned.and_then(Value::as_array) {
            let order = |m: &ModCard| -> usize {
                let key = format!("{}/{}", m.cat_id, m.name);
                pinned.iter().position(|k| k.as_str() == Some(key.as_str())).unwrap_or(1_000_000)
            };
            out.sort_by_key(order);
        }
        out
    }

    /// PersonScreen.tsx: the whole page of another person.
    pub(super) fn person_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(person) = self.profile.person.clone() else { return div().into_any_element() };
        let content_w = (f32::from(window.viewport_size().width) - 52.).max(320.);
        let p = person.profile.clone().unwrap_or(Value::Null);
        let has_profile = !p.is_null();
        let names: Vec<String> = p["authors"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<String>>()).filter(|a| !a.is_empty()).unwrap_or_else(|| vec![person.name.clone()]);
        let mods = self.person_mods(&names, has_profile.then_some(&p["pinnedWorks"]));
        let downloads: u64 = mods.iter().map(|m| self.downloads.of(m)).sum();
        let likes: u64 = mods.iter().map(|m| self.likes.of(m).0).sum();
        let followers = json_u64(&self.profile.social["counts"]["followers"][person.name.as_str()]);
        let metrics = person_metrics(&p, has_profile.then_some((mods.len() as u64, likes, downloads)), person.numbers);
        let badges = if has_profile { with_levels(all_badges(&metrics), p["levels"].as_object().map(|_| &p["levels"]), &Default::default()) } else { vec![] };
        let events: Vec<Value> = p["events"].as_array().cloned().unwrap_or_default();
        let featured = featured_items(&badges, &events, &p["pinnedBadges"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect::<Vec<_>>());
        let sections = if has_profile { person_sections(&p) } else { vec![] };
        let frame = p["frame"].as_str().unwrap_or("");
        let role = super::profile::frame_colour(frame);
        let tab = if person.tab == "works" || sections.contains(&person.tab.as_str()) { person.tab.clone() } else { "works".to_string() };
        let moderator = self.profile.claims.as_ref().is_some_and(|c| c["moderator"].as_bool() == Some(true));
        let avatar = crate::previews::from_data_uri(p["avatar"].as_str().unwrap_or(""));
        let name_shown = p["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&person.name).to_string();
        let label = p["label"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let links: Vec<(String, String)> = super::profile_privacy::read_links(&p["links"]);
        let private = p["private"].as_bool() == Some(true);
        let mut tabs: Vec<(&str, String, &'static str)> = vec![("works", L!("Работы"), "palette")];
        for s in &sections {
            let (label, ic) = match *s {
                "badges" => (L!("Значки"), "military_tech"),
                "links" => (L!("Ссылки"), "link"),
                "presets" => (L!("Пресеты"), "bookmarks"),
                _ => (L!("Статистика"), "insights"),
            };
            tabs.push((s, label, ic));
        }
        let tab_rows: Vec<AnyElement> = tabs
            .iter()
            .map(|(t, label, ic)| {
                let on = *t == tab;
                let key = t.to_string();
                div()
                    .id(SharedString::from(format!("personTab-{t}")))
                    .flex().items_center().gap(px(8.)).py(px(8.)).px(px(12.)).mb(px(-1.))
                    .border_b_2().border_color(if on { role } else { gpui::rgba(0x00000000) })
                    .font_weight(FontWeight::BOLD).cursor_pointer()
                    .text_color(if on { text() } else { muted() })
                    .hover(|s| s.text_color(text()))
                    .child(icon(ic, 16.))
                    .child(label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.profile.person.as_mut() {
                            p.tab = key.clone();
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let body = if tab == "works" {
            if mods.is_empty() {
                div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("В каталоге пока нет работ")).into_any_element()
            } else {
                let cols = grid_cols_fill(content_w, 190., 14.);
                div().grid().grid_cols(cols).gap(px(14.)).children(mods.iter().enumerate().map(|(i, m)| {
                    self.mod_card(SharedString::from(format!("psm-{i}")), m, true, cx).into_any_element()
                })).into_any_element()
            }
        } else {
            self.person_section(&tab, &p, &badges, &events, &mods, role, cx)
        };
        let giving = person.giving;
        let return_page = person.return_page;
        let stat_cols = grid_cols_fit(content_w, 140., 12., 4);
        div()
            .id("person")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div().pt(px(22.)).px(px(26.)).pb(px(90.)).flex().flex_col().gap(px(24.))
                    .child(
                        btn("personBack", Btn::Ghost, Size::Sm, Some("arrow_back"), L!("Назад"))
                            .self_start()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.profile.person = None;
                                if return_page == Page::Profile {
                                    cx.notify();
                                } else {
                                    this.go(return_page, cx);
                                }
                            })),
                    )
                    .child(self.person_head(&person.name, &name_shown, followers, avatar, &featured, label.as_deref(), &links, role, private, moderator, has_profile, cx))
                    .when(moderator && has_profile && giving, |d| d.child(self.give_badge_box(p["handle"].as_str().unwrap_or(""), cx)))
                    .child(
                        div().grid().grid_cols(stat_cols).gap(px(12.))
                            .child(self.profile_stat("palette", mods.len() as u64, L!("модов в каталоге"), role))
                            .child(self.profile_stat("download", downloads, L!("скачиваний"), role))
                            .child(self.profile_stat("favorite", likes, L!("лайков"), role))
                            .child(self.profile_stat("group", followers, L!("подписчиков"), role)),
                    )
                    .child(div().flex().flex_wrap().gap(px(4.)).border_b_1().border_color(border()).children(tab_rows))
                    .child(body)
                    .when(person.loading, |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Загрузка"))))
                    .when(!person.loading && !has_profile, |d| {
                        d.child(div().text_size(px(TEXT_SM)).text_color(faint()).child(L!("Автор ещё не входил в приложение через Discord, поэтому здесь только его моды из каталога.")))
                    })
                    .when(!person.loading && private, |d| {
                        d.child(div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint()).child(icon("lock", 16.)).child(L!("Автор закрыл профиль")))
                    }),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn person_head(
        &mut self,
        author: &str,
        display_name: &str,
        followers: u64,
        avatar: Option<std::sync::Arc<gpui::Image>>,
        featured: &[FeaturedItem],
        label: Option<&str>,
        links: &[(String, String)],
        role: Rgba,
        private: bool,
        moderator: bool,
        has_profile: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let letter = author.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let follow_name = author.to_string();
        let social_on = self.profile.social["enabled"].as_bool() == Some(true);
        let follows = self.profile.social["follows"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).any(|f| same_name(f, author));
        let follow_btn = social_on.then(|| {
            // catalog/social/Social.tsx FollowButton + styles/social.css .follow-btn
            div()
                .id("personFollow")
                .flex_none()
                .flex().items_center().justify_center().gap(px(7.))
                .py(px(6.)).px(px(13.))
                .rounded_full().border_1()
                .text_size(px(12.5)).line_height(px(15.6)).font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap().cursor_pointer()
                .when(follows, |d| {
                    d.bg(primary_dim()).border_color(alpha(primary(), 0.45)).text_color(primary())
                        .hover(|s| s.bg(alpha(primary(), 0.22)))
                })
                .when(!follows, |d| {
                    d.bg(surface()).border_color(border()).text_color(text())
                        .hover(|s| s.bg(surface_hover()).border_color(border_strong()))
                })
                .child(if follows { icon_filled("notifications_active", 16.) } else { icon("notifications", 16.) })
                .child(if follows { L!("Ты подписан") } else { L!("Подписаться") })
                .when(followers > 0, |d| {
                    d.child(
                        div()
                            .text_color(if follows { alpha(primary(), 0.8) } else { faint() })
                            .child(format_count(followers)),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.profile_cloud() {
                        this.profile_sign_in(cx);
                        return;
                    }
                    let on = !this.profile.social["follows"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).any(|f| same_name(f, &follow_name));
                    this.call("social:mark", vec![json!("follow"), json!(follow_name.clone()), json!(on)], cx, |this, r, cx| match r {
                        Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx),
                        Ok(_) => this.profile_refresh_social(cx),
                        Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
                    });
                }))
        });
        div()
            .relative()
            .flex().items_center().gap(px(16.)).flex_wrap()
            .py(px(16.)).px(px(24.))
            .rounded(px(RADIUS_MD))
            .border_1().border_color(mix(role, 0.45, border()))
            .bg(surface())
            .child(head_wash(role, RADIUS_MD - 1.))
            .child(
                div().relative().size(px(72.)).flex_none().rounded_full().overflow_hidden().bg(surface_hover())
                    .flex().items_center().justify_center()
                    .border(px(3.)).border_color(role)
                    .shadow(vec![shadow_of(alpha(role, 0.55), 0., 0., 18.)])
                    .children(avatar.clone().map(|a| img(a).size_full().object_fit(gpui::ObjectFit::Cover)))
                    .when(avatar.is_none(), |d| d.child(div().font_family(HEAD).font_weight(FontWeight::EXTRA_BOLD).text_size(px(32.)).child(letter))),
            )
            .child(
                div().relative().flex_1().min_w_0().flex().flex_col().items_start().gap(px(4.))
                    .child(
                        div().flex().items_center().gap(px(12.)).flex_wrap()
                            .child(div().font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::BOLD).child(display_name.to_string()))
                            // PersonScreen.tsx: Badge size 24, EventBadge size="sm" (30)
                            .children(featured_row(featured, 24., 30.)),
                    )
                    .when_some(label, |d, l| d.child(role_pill(l, role)))
                    .when(!private, |d| d.children(self.link_buttons(links, role, Some("ph"), cx))),
            )
            .child(
                div().relative().ml_auto().flex().items_center().gap(px(4.))
                    .children(follow_btn)
                    .when(moderator && has_profile, |d| {
                        d.child(
                            btn("personGive", Btn::Ghost, Size::Sm, Some("military_tech"), L!("Значки"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let opening = this.profile.person.as_ref().is_some_and(|p| !p.giving);
                                    if let Some(p) = this.profile.person.as_mut() {
                                        p.giving = !p.giving;
                                    }
                                    if opening {
                                        let handle = this.profile.person.as_ref().and_then(|p| p.profile.as_ref()).and_then(|v| v["handle"].as_str()).unwrap_or("").to_string();
                                        let i = this.profile_give_input(cx);
                                        i.update(cx, |i, cx| i.set_text(&handle, cx));
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    /// PersonScreen.tsx Section: what the service sent for the tab picked.
    #[allow(clippy::too_many_arguments)]
    fn person_section(&mut self, section: &str, p: &Value, badges: &[super::profile_badges::BadgeState], events: &[Value], mods: &[ModCard], role: Rgba, cx: &mut Context<Self>) -> AnyElement {
        let empty = |t: String| div().py(px(12.)).text_size(px(TEXT_SM)).text_color(muted()).child(t).into_any_element();
        match section {
            "badges" => {
                let earned: Vec<_> = badges.iter().filter(|b| b.tier > 0).collect();
                if earned.is_empty() && events.is_empty() {
                    return empty(L!("Значков пока нет"));
                }
                let (awards, evs) = split_awards(events);
                let own = |e: &Value| {
                    div().flex().flex_col().items_center().gap(px(6.)).pt(px(8.))
                        .child(event_badge(e, 56.))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(award_title(e)))
                        .into_any_element()
                };
                div().flex().flex_wrap().gap(px(12.)).items_start()
                    .when(!awards.is_empty(), |d| d.child(div().w_full().text_size(px(TEXT_XS)).font_weight(FontWeight::BOLD).text_color(muted()).child(L!("Награды"))))
                    .children(awards.iter().map(own))
                    .children(earned.iter().map(|b| {
                        div().flex().flex_col().items_center().gap(px(6.)).pt(px(8.))
                            .child(badge(b.def.icon, b.tier, 34.))
                            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(super::profile_badges::tier_title(b)))
                            .into_any_element()
                    }))
                    .when(!evs.is_empty() && !awards.is_empty(), |d| d.child(div().w_full().text_size(px(TEXT_XS)).font_weight(FontWeight::BOLD).text_color(muted()).child(L!("Ивенты"))))
                    .children(evs.iter().map(own))
                    .into_any_element()
            }
            "links" => {
                let links = super::profile_privacy::read_links(&p["links"]);
                self.link_buttons(&links, role, Some("ps"), cx).unwrap_or_else(|| empty(L!("Ссылок пока нет")))
            }
            "presets" => {
                let presets = read_presets(&p["presets"]);
                if presets.is_empty() {
                    return empty(L!("Опубликованных пресетов пока нет."));
                }
                div().flex().flex_col().gap(px(6.)).children(presets.iter().take(8).map(|(name, likes, dislikes)| {
                    div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM))
                        .child(icon("bookmarks", 16.).text_color(role))
                        .child(div().flex_1().truncate().child(name.clone()))
                        .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(format!("{likes} / {dislikes}")))
                        .into_any_element()
                })).into_any_element()
            }
            _ => match self.profile.person.as_ref().and_then(|p| p.numbers) {
                Some((hours, installed)) => {
                    div().grid().grid_cols(3).gap(px(8.)).children([
                        (installed.to_string(), L!("модов стоит")),
                        ((hours.round() as u64).to_string(), L!("часов в Dota")),
                        (mods.len().to_string(), L!("модов в каталоге")),
                    ].map(|(n, label)| {
                        div().flex().flex_col().gap(px(2.)).py(px(8.)).px(px(12.)).rounded(px(RADIUS_SM)).bg(surface_hover())
                            .child(div().text_size(px(TEXT_LG)).font_weight(FontWeight::BOLD).child(n))
                            .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(label))
                            .into_any_element()
                    })).into_any_element()
                }
                None => empty(L!("Цифры пока не пришли")),
            },
        }
    }
}

/// PersonScreen.tsx imports GiveBadgeBox; the box itself is profile_moderation.rs's.
impl Shell {
    fn give_badge_box(&mut self, handle: &str, cx: &mut Context<Self>) -> AnyElement {
        super::profile_moderation::give_box(self, handle, cx)
    }
}

/// lookup.ts TTL_MS: a person asked once a few minutes, not at every redraw.
pub const LOOKUP_TTL_MS: f64 = 5. * 60. * 1000.;

/// lookup.ts lookupPerson's cache key: trim and case aside.
pub fn lookup_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Whether a cached answer is still fresh (lookup.ts TTL_MS).
pub fn lookup_fresh(at_ms: f64, now_ms: f64) -> bool {
    now_ms - at_ms < LOOKUP_TTL_MS
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_closed_profile_carries_no_sections_and_an_open_one_what_it_holds() {
        assert!(person_sections(&json!({ "private": true, "badges": {} })).is_empty());
        let p = json!({ "private": false, "badges": { "tenureDays": 5 }, "links": [{ "type": "github", "url": "https://github.com/a" }], "presets": [], "statsId": "abc" });
        assert_eq!(person_sections(&p), vec!["badges", "links", "presets", "stats"]);
        assert_eq!(person_sections(&json!({})), Vec::<&str>::new());
    }

    #[test]
    fn presets_of_unknown_shape_keep_the_named_entries() {
        let raw = json!([{ "name": "A", "likes": 2 }, { "name": "  " }, { "nope": 1 }, { "name": "B", "likes": "x", "dislikes": 1 }]);
        assert_eq!(read_presets(&raw), vec![("A".into(), 2, 0), ("B".into(), 0, 1)]);
        assert_eq!(read_presets(&Value::Null), vec![]);
    }

    #[test]
    fn only_confirmed_names_are_mine() {
        let acc = json!({ "username": "Nick", "authors": ["H6rd", " "] });
        assert_eq!(my_authors(&acc), vec!["H6rd"]);
        assert!(is_my_author(&acc, "h6rd"));
        assert!(!is_my_author(&acc, "Nick"));
        assert!(!is_my_author(&Value::Null, "x"));
    }

    #[test]
    fn a_number_nobody_gave_waits() {
        let m = person_metrics(&json!({ "badges": { "tenureDays": 400 } }), None, None);
        assert_eq!(m.tenure_days, Some(400.));
        assert_eq!((m.likes, m.authored, m.downloads), (None, None, None));
        assert_eq!((m.installed, m.hours), (0., 0.));
        let m = person_metrics(&json!({}), Some((3, 10, 100)), Some((12.5, 40)));
        assert_eq!((m.authored, m.likes, m.downloads), (Some(3.), Some(10.), Some(100.)));
        assert_eq!((m.installed, m.hours), (40., 12.5));
    }

    #[test]
    fn the_lookup_cache_expires() {
        assert!(lookup_fresh(1000., 1000. + LOOKUP_TTL_MS - 1.));
        assert!(!lookup_fresh(1000., 1000. + LOOKUP_TTL_MS));
        assert_eq!(lookup_key("  Name "), "name");
    }
}
