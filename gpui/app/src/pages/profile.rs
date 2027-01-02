//! The profile page (renderer/views/profile.ts, profile/ProfileScreen.tsx, model.ts, identity.ts,
//! AuthorLink.tsx, server.ts): who is signed in, what they do with mods, and what they keep. The
//! account part comes through social:state, people:mine and authors:mine; the numbers of use are
//! this computer's own (profile:stats). All of the page's state sits in ProfileState, one field of
//! the Shell. The badges' memory (localStorage in the web window) is kept for this run only.

use std::collections::HashMap;

use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};
use serde_json::{json, Value};

use super::person::{my_authors, PersonState};
use super::profile_badges::{all_badges, featured_items, remember, risen, toggle_picked, with_levels, BadgeMetrics, BadgeState};
use super::profile_privacy::{read_links, read_privacy, same_choice, to_choice};
use super::profile_works::{now_ms, read_pins};
use super::widgets::{btn, Btn, Size};
use crate::feel::Lit;
use crate::data::ModCard;
use crate::dialog::Dialog;
use crate::i18n::number;
use crate::icons::icon;
use crate::text_input::TextInput;
use crate::theme::*;
use crate::words::{cat_icon, cat_name};
use crate::{L, Shell};

/// model.ts ProfileTab.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum ProfileTab {
    #[default]
    Overview,
    Badges,
    Mods,
    Liked,
    Following,
    Presets,
    Privacy,
    Moderation,
}

impl ProfileTab {
    fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Badges => "badges",
            Self::Mods => "mods",
            Self::Liked => "liked",
            Self::Following => "following",
            Self::Presets => "presets",
            Self::Privacy => "privacy",
            Self::Moderation => "moderation",
        }
    }

    fn label(self) -> (String, &'static str) {
        match self {
            Self::Mods => (L!("Мои работы"), "palette"),
            Self::Overview => (L!("Обзор"), "insights"),
            Self::Badges => (L!("Значки"), "military_tech"),
            Self::Liked => (L!("Понравилось"), "favorite"),
            Self::Following => (L!("Подписки"), "group"),
            Self::Presets => (L!("Пресеты"), "bookmarks"),
            Self::Privacy => (L!("Настройки профиля"), "manage_accounts"),
            Self::Moderation => (L!("Модерация"), "shield_person"),
        }
    }
}

/// model.ts CREATOR_FRAMES: the roles whose holders make mods.
const CREATOR_FRAMES: [&str; 4] = ["owner", "modmaker", "contributor", "modmanager"];
/// model.ts FRAMES: every frame the service sends.
const FRAMES: [&str; 9] = ["owner", "moderator", "booster", "minify", "modmanager", "modmaker", "contributor", "contentcreator", "member"];

pub fn safe_frame(f: &Value) -> Option<&'static str> {
    let f = f.as_str()?;
    FRAMES.iter().find(|x| **x == f).copied()
}

/// model.ts tabsFor: "My work" for a creator, a confirmed author or someone who may claim one;
/// "Moderation" only for the service's moderators.
pub fn tabs_for(frame: Option<&str>, signed_in: bool, author: bool, maker: bool, moderator: bool) -> Vec<ProfileTab> {
    if !signed_in {
        return vec![ProfileTab::Overview, ProfileTab::Badges, ProfileTab::Presets];
    }
    let mut out = vec![];
    if frame.is_some_and(|f| CREATOR_FRAMES.contains(&f)) || author || maker {
        out.push(ProfileTab::Mods);
    }
    out.extend([ProfileTab::Overview, ProfileTab::Badges, ProfileTab::Liked, ProfileTab::Following, ProfileTab::Presets, ProfileTab::Privacy]);
    if moderator {
        out.push(ProfileTab::Moderation);
    }
    out
}

/// model.ts daysSince: at least one.
pub fn days_since(since: Option<f64>, now_ms: f64) -> u64 {
    match since {
        Some(s) if s > 0. && s <= now_ms => (((now_ms - s) / 86_400_000.).ceil() as u64).max(1),
        _ => 1,
    }
}

/// model.ts byCategory: installed mods by category, the biggest first.
pub fn by_category(installed: &[(String, bool)]) -> Vec<(String, usize, usize)> {
    let mut m: Vec<(String, usize, usize)> = vec![];
    for (c, on) in installed {
        if c == "cosmetic" {
            continue;
        }
        let c = if c.is_empty() { "imported" } else { c.as_str() };
        match m.iter_mut().find(|(k, _, _)| k == c) {
            Some((_, count, on_count)) => {
                *count += 1;
                if *on {
                    *on_count += 1;
                }
            }
            None => m.push((c.to_string(), 1, usize::from(*on))),
        }
    }
    m.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    m
}

/// home/model.ts shortCount: a number as the overview reads it.
fn short_count(n: u64) -> String {
    if n >= 10_000 {
        let k = n as f64 / 1000.;
        let s = if n >= 100_000 { format!("{k:.0}") } else { format!("{k:.1}") };
        return format!("{}k", s.trim_end_matches(".0"));
    }
    number(n as i64)
}

/// The core writes counts as JSON floats (e.g. 3.0) the way JS does; serde_json's `as_u64`
/// returns None for floats, so read both integer and non-negative finite float numbers.
pub(super) fn json_u64(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_f64().filter(|n| n.is_finite() && *n >= 0.).map(|n| n.round() as u64)).unwrap_or(0)
}

/// CSS `repeat(auto-fill, minmax(min_w, 1fr))` column count for a content width.
pub(super) fn grid_cols_fill(avail: f32, min_w: f32, gap: f32) -> u16 {
    (((avail + gap) / (min_w + gap)).floor() as u16).max(1)
}

/// CSS `repeat(auto-fit, minmax(min_w, 1fr))` column count, capped at `count` so rows fill evenly.
pub(super) fn grid_cols_fit(avail: f32, min_w: f32, gap: f32, count: usize) -> u16 {
    grid_cols_fill(avail, min_w, gap).min(count.max(1) as u16)
}

/// profile.css `.profile-role`: the role chip with its 6px leading dot (`::before`).
pub(super) fn role_pill(label: &str, role: Rgba) -> gpui::Div {
    div()
        .self_start()
        .flex()
        .items_center()
        .gap(px(6.))
        .py(px(2.))
        .pl(px(8.))
        .pr(px(10.))
        .rounded_full()
        .bg(alpha(role, 0.16))
        .border_1()
        .border_color(alpha(role, 0.4))
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::BOLD)
        .text_color(role)
        .child(div().size(px(6.)).flex_none().rounded_full().bg(role))
        .child(label.to_string())
}

/// profile.css `.profile-head` / `.profile-mini-head`: top-left role wash over `--surface`.
pub(super) fn head_wash(role: Rgba, radius: f32) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .bg(linear_gradient(
            125.,
            linear_color_stop(alpha(role, 0.22), 0.),
            linear_color_stop(alpha(role, 0.), 0.62),
        ))
}

/// profile.css .profile-role--: the role's colour, the same in every theme; default is `--primary-soft`.
pub fn frame_colour(frame: &str) -> Rgba {
    gpui::rgb(match frame {
        "owner" => 0xd4a037,
        "moderator" => 0x4caf64,
        "booster" => 0xf06292,
        "minify" => 0x22b8d6,
        "modmanager" => 0x8b5cf6,
        "modmaker" => 0xba44ff,
        "contributor" => 0xe0901a,
        "contentcreator" => 0x16a394,
        "member" => 0xa8906c,
        _ => return primary(),
    })
}

/// server.ts claimView: the claims sorted into confirmed, waiting and refused.
pub fn claim_view(claims: &[Value]) -> (Vec<String>, Vec<Value>, Vec<Value>) {
    let confirmed: Vec<String> = claims.iter().filter(|c| c["status"].as_str() == Some("approved")).filter_map(|c| c["author"].as_str().map(str::to_string)).collect();
    let pending: Vec<Value> = claims.iter().filter(|c| c["status"].as_str() == Some("pending")).cloned().collect();
    let taken: Vec<String> = confirmed.iter().map(String::as_str).chain(pending.iter().filter_map(|c| c["author"].as_str())).map(|a| a.to_lowercase()).collect();
    let rejected = claims.iter().filter(|c| c["status"].as_str() == Some("rejected") && !taken.contains(&c["author"].as_str().unwrap_or("").to_lowercase())).cloned().collect();
    (confirmed, pending, rejected)
}

/// Whether the service refuses this account a claim for want of a role: nothing linked or waiting.
pub fn needs_role(claims: &Value) -> bool {
    let (confirmed, pending, _) = claim_view(claims["claims"].as_array().map(Vec::as_slice).unwrap_or(&[]));
    claims["canClaim"].as_bool() == Some(false) && confirmed.is_empty() && pending.is_empty()
}

/// Why there is no "Link to a catalog author" button: the service lets only the server's mod makers
/// claim, and reads the roles at sign-in.
pub(super) fn claim_role_hint() -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(6.))
        .text_size(px(TEXT_SM))
        .text_color(muted())
        .child(icon("info", 16.))
        .child(div().flex_1().min_w_0().child(L!("Связать имя автора с аккаунтом можно с ролью Contributor или выше на сервере Discord. Роль уже есть? Нажми «Обновить роли» в профиле.")))
        .into_any_element()
}

/// server.ts pickable: the authors nobody has taken and that are not mine, matching the query.
pub fn pickable(catalog: &[(String, usize)], taken: &[String], mine: &[String], query: &str, max: usize) -> Vec<(String, usize)> {
    let out: Vec<String> = taken.iter().chain(mine.iter()).map(|n| n.trim().to_lowercase()).collect();
    let q = query.trim().to_lowercase();
    let mut list: Vec<(String, usize)> = catalog
        .iter()
        .filter(|(name, _)| !out.contains(&name.trim().to_lowercase()) && (q.is_empty() || name.to_lowercase().contains(&q)))
        .cloned()
        .collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(max);
    list
}

/// Everything the profile page keeps, one field of the Shell.
pub struct ProfileState {
    /// settings:get's whole answer: the account, profilePrivacy, profileLinks, profilePinned
    pub settings_raw: Value,
    pub stats: Option<Value>,
    pub social: Value,
    pub mine: Option<Value>,
    pub claims: Option<Value>,
    pub community: Option<Value>,
    pub submissions: Option<Vec<Value>>,
    pub server_stale: bool,
    pub pushing: bool,
    /// the title bar's account menu is open, and when it last shut (a press on the chip shuts it first)
    pub menu_open: bool,
    pub menu_shut: Option<std::time::Instant>,
    /// account:signIn is waiting for the browser
    pub signing_in: bool,
    pub tab: ProfileTab,
    tabs_were: String,
    /// the badges' memory (localStorage profileBadgesSeen in the web window; here profile-badges.json)
    pub seen: Option<HashMap<String, usize>>,
    pub pinned_badges: Vec<String>,
    /// the shelf's badge under the pointer: its glyph moves (badges.css .bdg-motion hover)
    pub badge_hover: Option<&'static str>,
    pub won: Vec<&'static str>,
    pub works_view: usize,
    pub history_budget: usize,
    pub preview_tab: Option<String>,
    pub link_type: String,
    pub link_error: String,
    pub link_input: Option<Entity<TextInput>>,
    pub person: Option<PersonState>,
    pub claim_open: bool,
    pub claim_taken: Option<Vec<String>>,
    pub claim_input: Option<Entity<TextInput>>,
    pub mod_events: Option<Vec<Value>>,
    /// the claims waiting for a moderator, as last answered: kept while they are asked again
    pub mod_claims: Option<Vec<Value>>,
    /// why the last ask for them failed
    pub mod_claims_error: Option<String>,
    /// the tab to open once the page has it (the account menu's "Author requests")
    pub tab_asked: Option<ProfileTab>,
    pub mod_loading: bool,
    pub give_value: String,
    pub give_tier: usize,
    pub give_result: Option<String>,
    pub give_input: Option<Entity<TextInput>>,
    pub event_form: super::profile_moderation::EventForm,
    pub reason_input: Option<Entity<TextInput>>,
    /// lookup.ts: a person asked once a few minutes
    pub lookup: HashMap<String, (f64, Option<Value>)>,
}

impl Default for ProfileState {
    fn default() -> Self {
        let (seen, pinned_badges) = super::profile_badges::load_memory();
        ProfileState {
            settings_raw: Value::Null,
            stats: None,
            social: Value::Null,
            mine: None,
            claims: None,
            community: None,
            submissions: None,
            server_stale: true,
            pushing: false,
            menu_open: false,
            menu_shut: None,
            signing_in: false,
            tab: ProfileTab::default(),
            tabs_were: String::new(),
            seen,
            pinned_badges,
            badge_hover: None,
            won: vec![],
            works_view: 0,
            history_budget: 36,
            preview_tab: None,
            link_type: "github".into(),
            link_error: String::new(),
            link_input: None,
            person: None,
            claim_open: false,
            claim_taken: None,
            claim_input: None,
            mod_events: None,
            mod_claims: None,
            mod_claims_error: None,
            tab_asked: None,
            mod_loading: false,
            event_form: Default::default(),
            give_value: String::new(),
            give_tier: 1,
            give_result: None,
            give_input: None,
            reason_input: None,
            lookup: HashMap::new(),
        }
    }
}

impl Shell {
    pub fn profile_cloud(&self) -> bool {
        self.profile.social["enabled"].as_bool() == Some(true) && self.profile.social["signedIn"].as_bool() == Some(true)
    }

    pub(super) fn claim_needs_role(&self) -> bool {
        self.profile.claims.as_ref().is_some_and(needs_role)
    }

    pub fn profile_role_colour(&self) -> Rgba {
        if self.profile_cloud() {
            frame_colour(self.profile.settings_raw["account"]["frame"].as_str().unwrap_or(""))
        } else {
            primary()
        }
    }

    /// identity.ts myAuthors, with the names the service confirmed laid over (views/profile.ts
    /// applyConfirmed): the settings only learn them at sign-in.
    pub fn profile_my_authors(&self) -> Vec<String> {
        if let Some(claims) = &self.profile.claims {
            let (confirmed, _, _) = claim_view(claims["claims"].as_array().map(Vec::as_slice).unwrap_or(&[]));
            if !confirmed.is_empty() {
                return confirmed;
            }
        }
        my_authors(&self.profile.settings_raw["account"])
    }

    /// catalog/author-mods.ts modsOfAuthors: the mods under my confirmed names, newest first.
    pub fn profile_own_mods(&self) -> Vec<ModCard> {
        if !self.profile_cloud() {
            return vec![];
        }
        let names = self.profile_my_authors();
        if names.is_empty() {
            return vec![];
        }
        let mut out: Vec<ModCard> = vec![];
        for name in &names {
            for c in &self.catalog.categories {
                for m in &c.mods {
                    if m.authors.iter().any(|a| super::person::same_name(a, name)) && !out.iter().any(|o| o.cat_id == m.cat_id && o.name == m.name) {
                        out.push(m.clone());
                    }
                }
            }
        }
        out.sort_by(|a, b| b.date.total_cmp(&a.date));
        out
    }

    /// model.ts likedMods: the liked keys turned back into mods, newest like first; a like on a mod
    /// the catalog no longer lists is counted, not shown.
    pub fn profile_liked_mods(&self) -> Vec<ModCard> {
        self.profile_liked().0
    }

    pub fn profile_liked_gone(&self) -> usize {
        self.profile_liked().1
    }

    fn profile_liked(&self) -> (Vec<ModCard>, usize) {
        let keys: Vec<&str> = self.profile.social["likes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut mods: Vec<ModCard> = vec![];
        let mut gone = 0;
        for k in keys.iter().rev() {
            let found = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).find(|m| m.count_key() == *k);
            match found {
                Some(m) if !mods.iter().any(|o| o.count_key() == m.count_key()) => mods.push(m.clone()),
                Some(_) => {}
                None => gone += 1,
            }
        }
        (mods, gone)
    }

    /// views/profile.ts following: each followed author with their mods and followers.
    pub fn profile_following(&self) -> Vec<(String, usize, u64)> {
        if !self.profile_cloud() {
            return vec![];
        }
        self.profile.social["follows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|name| {
                let mods = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).filter(|m| m.authors.iter().any(|a| super::person::same_name(a, name))).count();
                let followers = json_u64(&self.profile.social["counts"]["followers"][name]);
                (name.to_string(), mods, followers)
            })
            .collect()
    }

    /// The published presets that are mine (community:list).
    pub fn profile_published(&self) -> Vec<Value> {
        self.profile.community.as_ref().map(|c| c["presets"].as_array().into_iter().flatten().filter(|p| p["mine"].as_bool() == Some(true)).cloned().collect()).unwrap_or_default()
    }

    pub fn profile_events(&self) -> Vec<Value> {
        self.profile.mine.as_ref().map(|m| m["profile"]["events"].as_array().cloned().unwrap_or_default()).unwrap_or_default()
    }

    /// Installed mods, the cosmetic looks aside (views/profile.ts installed).
    fn profile_installed(&self) -> Vec<(String, bool)> {
        self.installed.iter().filter(|m| !m.cosmetic && m.category_id != "cosmetic").map(|m| (m.category_id.clone(), m.enabled)).collect()
    }

    pub fn profile_installed_count(&self) -> u64 {
        self.profile_installed().len() as u64
    }

    /// How many of the installed mods the catalog still lists (the collector badge).
    fn profile_in_catalog(&self) -> u64 {
        self.installed
            .iter()
            .filter(|m| !m.cosmetic)
            .filter(|m| self.catalog.categories.iter().flat_map(|c| c.mods.iter()).any(|x| x.cat_id == m.category_id && x.name.as_ref().eq_ignore_ascii_case(&m.catalog_name)))
            .count() as u64
    }

    /// views/profile.ts counted: the badges from what the window knows now. The memory of tiers is
    /// updated here, once per draw; the first look only remembers (badges.ts risen).
    pub fn profile_badges_now(&mut self) -> Vec<BadgeState> {
        let own = self.profile_own_mods();
        let cloud = self.profile_cloud();
        let has_acc = self.profile.settings_raw["account"].is_object();
        // views/profile.ts: signed-in accounts count 0 authored mods rather than waiting for the server
        let authored = (cloud && has_acc).then_some(own.len() as f64);
        let likes: u64 = own.iter().map(|m| self.likes.of(m).0).sum();
        let downloads: u64 = own.iter().map(|m| self.downloads.of(m)).sum();
        let published = self.profile_published();
        let sb = self.profile.mine.as_ref().map(|m| &m["profile"]["badges"]);
        let num = |v: Option<&Value>| v.and_then(Value::as_f64);
        let metrics = BadgeMetrics {
            tenure_days: num(sb.map(|b| &b["tenureDays"])),
            likes: authored.map(|_| likes as f64),
            authored,
            downloads: authored.map(|_| downloads as f64),
            presets: num(sb.map(|b| &b["presets"])).or_else(|| cloud.then_some(published.len() as f64)),
            preset_likes: num(sb.map(|b| &b["presetLikes"])).or_else(|| cloud.then_some(published.iter().map(|p| json_u64(&p["likes"])).sum::<u64>() as f64)),
            installed: self.profile_in_catalog() as f64,
            hours: self.profile.stats.as_ref().and_then(|s| s["playedHours"].as_f64()).unwrap_or(0.),
        };
        let counted = all_badges(&metrics);
        let up = risen(&counted, self.profile.seen.as_ref());
        for id in up {
            if !self.profile.won.contains(&id) {
                self.profile.won.push(id);
            }
        }
        let kept = remember(&counted, self.profile.seen.as_ref());
        if self.profile.seen.as_ref() != Some(&kept) {
            super::profile_badges::save_memory(Some(&kept), &self.profile.pinned_badges);
        }
        self.profile.seen = Some(kept.clone());
        let levels = self.profile.mine.as_ref().map(|m| &m["profile"]["levels"]);
        with_levels(counted, levels, &kept)
    }

    /// views/profile.ts: every visit reads the page again; its numbers move while it is not on show.
    /// Previous server answers stay on screen until the fresh ones arrive so chips and tabs do not blink.
    pub fn profile_visit(&mut self, cx: &mut Context<Self>) {
        self.profile.server_stale = true;
        self.profile.mod_events = None;
        self.profile.mod_loading = false;
        self.call("settings:get", vec![], cx, |this, r, _| {
            if let Ok(v) = r {
                this.profile.settings_raw = v;
            }
        });
        self.call("profile:stats", vec![], cx, |this, r, _| {
            this.profile.stats = r.ok().filter(|v| !v.is_null());
        });
        self.profile_refresh_social(cx);
    }

    pub fn profile_refresh_social(&mut self, cx: &mut Context<Self>) {
        self.call("social:state", vec![], cx, |this, r, cx| {
            if let Ok(v) = r {
                this.profile.social = v.clone();
                this.likes = crate::data::Likes::from(&v);
                // social:state may have filled settings.account (frame, label, authors, handle)
                this.call("settings:get", vec![], cx, |this, r, _| {
                    if let Ok(v) = r {
                        this.profile.settings_raw = v;
                    }
                });
            }
            if !this.profile_cloud() {
                this.profile.mine = None;
                this.profile.claims = None;
                this.profile.mod_claims = None;
                this.profile.mod_claims_error = None;
                this.profile.community = None;
                this.profile.submissions = None;
            }
            this.profile_load_server(cx);
        });
    }

    /// views/profile.ts loadServer: the person's page, their claims, the published presets and the
    /// event badges, asked once per visit while signed in to the service.
    pub fn profile_load_server(&mut self, cx: &mut Context<Self>) {
        if !self.profile_cloud() || !self.profile.server_stale {
            return;
        }
        self.profile.server_stale = false;
        self.call_raw("people:mine", vec![], cx, |this, r, cx| {
            if let Ok(v) = r && !v["error"].is_string() && !v["profile"].is_null() {
                this.profile.mine = Some(v);
                this.profile_claim_key_badge(cx);
                this.profile_sync_choice(cx);
            }
        });
        self.ask_my_claims(cx, |this, cx| this.profile_load_submissions(cx));
        // with an error beside it, the list is the last one kept
        self.call_raw("community:list", vec![json!(true)], cx, |this, r, _| {
            if let Ok(v) = r && v["presets"].is_array() {
                this.profile.community = Some(v);
            }
        });
        // the running event's own badges, asked quietly (server.ts claimEventBadges)
        for id in ["season-2-road", "season-2-sides"] {
            self.call("badges:claimEvent", vec![json!(id)], cx, |this, r, cx| {
                if let Ok(v) = r && v["granted"].as_u64() == Some(1) {
                    this.call("people:mine", vec![], cx, |this, r, _| {
                        if let Ok(v) = r && v["error"].is_null() && !v["profile"].is_null() {
                            this.profile.mine = Some(v);
                        }
                    });
                }
            });
        }
        self.call("profile:syncStats", vec![json!(false)], cx, |_, _, _| {});
    }

    fn profile_load_submissions(&mut self, cx: &mut Context<Self>) {
        let authors = self.profile_my_authors();
        for name in authors {
            self.call("profile:submissions", vec![json!(name)], cx, |this, r, _| {
                if let Ok(v) = r && v["error"].is_null() {
                    let items = v["items"].as_array().cloned().unwrap_or_default();
                    let mut merged = this.profile.submissions.take().unwrap_or_default();
                    for s in items {
                        if !merged.iter().any(|x| x["number"] == s["number"]) {
                            merged.push(s);
                        }
                    }
                    merged.sort_by(|a, b| b["number"].as_u64().unwrap_or(0).cmp(&a["number"].as_u64().unwrap_or(0)));
                    this.profile.submissions = Some(merged);
                }
            });
        }
    }

    /// server.ts hasPumpkin / claimPumpkin: the badge this install's key earned, asked quietly; the
    /// page is read again when it was given.
    fn profile_claim_key_badge(&mut self, cx: &mut Context<Self>) {
        let held = self.profile_events().iter().any(|e| e["id"].as_str() == Some("halloween-2026"));
        if held {
            return;
        }
        self.call("badges:claimPumpkin", vec![], cx, |this, r, cx| {
            if let Ok(v) = r && v["granted"].as_u64() == Some(1) {
                this.call("people:mine", vec![], cx, |this, r, _| {
                    if let Ok(v) = r && v["error"].is_null() && !v["profile"].is_null() {
                        this.profile.mine = Some(v);
                    }
                });
            }
        });
    }

    /// views/profile.ts syncChoice: the local choice is the source of truth; when the service holds
    /// another one, it is sent.
    pub fn profile_sync_choice(&mut self, cx: &mut Context<Self>) {
        if !self.profile_cloud() || self.profile.pushing {
            return;
        }
        let Some(mine) = self.profile.mine.clone() else { return };
        let privacy = read_privacy(&self.profile.settings_raw["profilePrivacy"]);
        let links = read_links(&self.profile.settings_raw["profileLinks"]);
        let works = read_pins(&self.profile.settings_raw["profilePinned"]);
        let badges = self.profile_badges_now();
        let events = self.profile_events();
        let featured: Vec<String> = featured_items(&badges, &events, &self.profile.pinned_badges).iter().map(|f| f.id()).collect();
        let local = to_choice(&privacy, &links, &works, &featured);
        if same_choice(&mine["choice"], &local) {
            return;
        }
        self.profile.pushing = true;
        self.call("people:save", vec![local.clone()], cx, |this, r, cx| {
            this.profile.pushing = false;
            match r {
                Ok(v) if v["error"].is_string() => {}
                Ok(_) => {
                    if let Some(m) = this.profile.mine.as_mut() {
                        m["choice"] = local;
                    }
                    this.call("profile:syncStats", vec![json!(false)], cx, |_, _, _| {});
                }
                Err(_) => {}
            }
        });
    }

    /// views/profile.ts setPrivacy/setLinks/pinWork: saved at once; a compound setting is read again
    /// before it is written, and the page redraws from what the settings kept.
    pub fn profile_save_setting(&mut self, key: &'static str, value: Value, cx: &mut Context<Self>) {
        self.call("settings:get", vec![], cx, move |this, r, cx| {
            if let Ok(v) = r {
                this.profile.settings_raw = v;
            }
            this.call("settings:set", vec![json!(key), value], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx),
                Ok(v) => {
                    this.profile.settings_raw = v;
                    this.load_settings(cx);
                    this.profile_sync_choice(cx);
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            });
        });
    }

    /// badges.ts togglePicked, kept in the file and sent to the service.
    pub fn profile_pin_badge(&mut self, id: &str, cx: &mut Context<Self>) {
        self.profile.pinned_badges = toggle_picked(&self.profile.pinned_badges, id);
        super::profile_badges::save_memory(self.profile.seen.as_ref(), &self.profile.pinned_badges);
        self.profile_sync_choice(cx);
        cx.notify();
    }

    /// views/profile.ts signIn: the service reads the roles at sign-in.
    pub fn profile_sign_in(&mut self, cx: &mut Context<Self>) {
        // titlebar.ts: the button is off while the browser is waited for
        if self.profile.signing_in {
            return;
        }
        self.profile.signing_in = true;
        self.call("account:signIn", vec![], cx, |this, r, cx| {
            this.profile.signing_in = false;
            match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx),
                Ok(v) => {
                    let name = v["account"]["username"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
                    let label = v["account"]["label"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
                    let words = match (name, label) {
                        (Some(n), _) => L!("Привет, {0}", n),
                        (None, Some(l)) => L!("Роль на сервере: {0}", l),
                        (None, None) => L!("Роли обновлены"),
                    };
                    this.toast(words, crate::chrome::ToastKind::Ok, cx);
                    this.profile_account_arrived(&v["account"]);
                    // the chip and the profile are read again from the settings at once
                    this.load_settings(cx);
                    this.profile_visit(cx);
                    this.refresh_community_account(cx);
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Another account than the one on the page: what the service said of that one goes, the
    /// moderation tab too. The same one signing in again keeps it until the new answers come.
    pub fn profile_account_arrived(&mut self, account: &Value) {
        if self.profile.settings_raw["account"]["id"] != account["id"] {
            self.profile.mine = None;
            self.profile.claims = None;
            self.profile.mod_claims = None;
            self.profile.mod_claims_error = None;
            self.profile.community = None;
            self.profile.submissions = None;
        }
    }

    /// titlebar.ts signOut: asked once, in a dialog.
    pub fn profile_sign_out(&mut self, name: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let d = Dialog::confirm(L!("Выйти из аккаунта «{0}»?", name), L!("Выйти"), false, |this, cx| {
            this.call("account:signOut", vec![], cx, |this, r, cx| match r {
                Ok(v) if v["error"].is_string() => this.toast(v["error"].as_str().unwrap_or("").to_string(), crate::chrome::ToastKind::Error, cx),
                Ok(_) => {
                    this.load_settings(cx);
                    this.profile_visit(cx);
                    this.refresh_community_account(cx);
                }
                Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    pub fn profile_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.profile.person.is_some() {
            return self.person_page(window, cx);
        }
        let content_w = (f32::from(window.viewport_size().width) - 52.).max(320.);
        let cloud = self.profile_cloud();
        let acc = self.profile.settings_raw["account"].clone();
        let has_acc = acc.is_object();
        let name = has_acc.then(|| acc["username"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).flatten();
        let frame = if cloud { safe_frame(&self.profile.settings_raw["account"]["frame"]) } else { None };
        let role = self.profile_role_colour();
        let author = !self.profile_my_authors().is_empty();
        let maker = self.profile.claims.as_ref().is_some_and(|c| c["canClaim"].as_bool() == Some(true));
        let moderator = self.profile.claims.as_ref().is_some_and(|c| c["moderator"].as_bool() == Some(true));
        let tabs = tabs_for(frame, cloud, author, maker, moderator);
        let keys: Vec<&str> = tabs.iter().map(|t| t.key()).collect();
        let joined = keys.join(",");
        if !tabs.contains(&self.profile.tab) || joined != self.profile.tabs_were {
            self.profile.tab = tabs[0];
        }
        self.profile.tabs_were = joined;
        if let Some(asked) = self.profile.tab_asked.take_if(|t| tabs.contains(t)) {
            self.profile.tab = asked;
        }
        let tab = self.profile.tab;
        let waiting = self.claims_waiting();
        let badges = self.profile_badges_now();
        let events = self.profile_events();
        let featured = featured_items(&badges, &events, &self.profile.pinned_badges);
        let avatar = has_acc.then(|| crate::previews::from_data_uri(acc["avatar"].as_str().unwrap_or(""))).flatten();
        let label = (has_acc && cloud).then(|| acc["label"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).flatten();
        let links = read_links(&self.profile.settings_raw["profileLinks"]);
        let sub = if cloud {
            L!("Вход через сервер Dota2PornFx")
        } else if has_acc {
            L!("Вход через Discord без сервиса каталога")
        } else {
            L!("Без входа видна только статистика этого компьютера")
        };
        let tab_rows: Vec<AnyElement> = tabs
            .iter()
            .map(|t| {
                let (label, ic) = t.label();
                let on = *t == tab;
                let key = *t;
                div()
                    .id(SharedString::from(format!("profileTab-{}", t.key())))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(8.))
                    .px(px(12.))
                    .mb(px(-1.))
                    .border_b_2()
                    .border_color(if on { role } else { gpui::rgba(0x00000000) })
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .text_color(if on { text() } else { muted() })
                    .hover(|s| s.text_color(text()))
                    .child(icon(ic, 16.))
                    .child(label)
                    .when(key == ProfileTab::Moderation && waiting > 0, |d| d.child(super::profile_moderation::waiting_pill(waiting)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profile.tab = key;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let body = match tab {
            ProfileTab::Overview => self.profile_overview(content_w, cx),
            ProfileTab::Badges => self.badges_tab(content_w, cx),
            ProfileTab::Mods => self.own_mods_tab(content_w, cx),
            ProfileTab::Liked => self.profile_liked_tab(content_w, cx),
            ProfileTab::Following => self.profile_following_tab(content_w, cx),
            ProfileTab::Presets => self.profile_presets_tab(content_w, cx),
            ProfileTab::Privacy => self.privacy_tab(content_w, cx),
            ProfileTab::Moderation => self.moderation_tab(content_w, cx),
        };
        div()
            .id("profile")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .child(
                div()
                    .pt(px(22.))
                    .px(px(26.))
                    .pb(px(90.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .flex_wrap()
                            .py(px(16.))
                            .px(px(24.))
                            .rounded(px(RADIUS_MD))
                            .border_1()
                            .border_color(mix(role, 0.45, border()))
                            .bg(surface())
                            .child(head_wash(role, RADIUS_MD - 1.))
                            .child(
                                div()
                                    .relative()
                                    .size(px(72.))
                                    .flex_none()
                                    .rounded_full()
                                    .overflow_hidden()
                                    .bg(surface_hover())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border(px(3.))
                                    .border_color(role)
                                    .shadow(vec![shadow_of(alpha(role, 0.55), 0., 0., 18.)])
                                    .children(avatar.clone().map(|a| crate::cover_of(Some(a), gpui::Corners::all(px(33.)))))
                                    .when(avatar.is_none(), |d| d.child(icon("person", 40.).text_color(muted()))),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(12.))
                                            .flex_wrap()
                                            .child(div().font_family(HEAD).text_size(px(TEXT_XL)).font_weight(FontWeight::BOLD).child(name.unwrap_or_else(|| L!("Профиль"))))
                                            .children(super::profile_badges::featured_row(&featured, 30., 30.)),
                                    )
                                    .when_some(label, |d, l| d.child(role_pill(&l, role)))
                                    .children(self.link_buttons(&links, role, Some("pf"), cx))
                                    .children(self.author_link(cx))
                                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(sub)),
                            )
                            .when(cloud || !has_acc, |d| {
                                d.child(
                                    div().relative().ml_auto().flex().gap(px(4.)).child(
                                        btn("profileSignIn", Btn::Ghost, Size::Sm, Some(if cloud { "badge" } else { "login" }), if cloud { L!("Обновить роли") } else { L!("Войти") })
                                            .on_click(cx.listener(|this, _, _, cx| this.profile_sign_in(cx))),
                                    ),
                                )
                            }),
                    )
                    .children(self.won_card(cx))
                    .child(div().flex().flex_wrap().gap(px(4.)).border_b_1().border_color(border()).children(tab_rows))
                    .child(body),
            )
            .into_any_element()
    }

    /// ProfileScreen.tsx Overview: this computer's numbers, the most used and the collection.
    fn profile_overview(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let stats = self.profile.stats.clone().unwrap_or(Value::Null);
        let installed = self.profile_installed();
        let on = installed.iter().filter(|(_, e)| *e).count() as u64;
        let days = days_since(stats["since"].as_f64(), now_ms());
        let role = self.profile_role_colour();
        let cats = by_category(&installed);
        let top: Vec<Value> = stats["mods"].as_array().into_iter().flatten().filter(|u| u["score"].as_f64().unwrap_or(0.) > 0.).take(10).cloned().collect();
        let top_rows: Vec<AnyElement> = top
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let cat = u["categoryId"].as_str().unwrap_or("");
                let uname = u["name"].as_str().unwrap_or("");
                let found = self.catalog.categories.iter().flat_map(|c| c.mods.iter()).find(|m| m.cat_id == cat && m.name.as_ref().eq_ignore_ascii_case(uname)).cloned();
                let mut parts: Vec<String> = vec![];
                for (k, key) in [("launches", "запусков игры: {0}"), ("enables", "включений: {0}"), ("installs", "установок: {0}")] {
                    let n = json_u64(&u[k]);
                    if n > 0 {
                        parts.push(L!(key, n));
                    }
                }
                let cat_label = cat_name(cat, self.catalog.category(cat).map(|c| c.label.as_str()));
                let line = if parts.is_empty() { cat_label } else { format!("{cat_label} · {}", parts.join(" · ")) };
                let pic = match found.as_ref().and_then(|m| m.preview.as_deref()) {
                    Some(rel) => self.cover_in(Some(rel), RADIUS_SM, cx),
                    None => div().size_full().flex().items_center().justify_center().child(icon(cat_icon(cat), 18.).text_color(muted())).into_any_element(),
                };
                let open = found.clone();
                div()
                    .flex().items_center().gap(px(12.)).min_w_0()
                    .child(div().w(px(22.)).flex_none().text_right().text_color(faint()).child((i + 1).to_string()))
                    .child(div().w(px(56.)).h(px(32.)).flex_none().rounded(px(RADIUS_SM)).overflow_hidden().bg(surface_hover()).child(pic))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col()
                            .child(
                                div().id(SharedString::from(format!("top-{i}"))).truncate().font_weight(FontWeight::BOLD)
                                    .when_some(open, |d, card| d.cursor_pointer().hover(|s| s.text_color(primary()).underline()).on_click(cx.listener(move |this, _, _, cx| this.open_mod(card.clone(), cx))))
                                    .child(uname.to_string()),
                            )
                            .child(div().text_size(px(TEXT_SM)).text_color(muted()).truncate().child(line)),
                    )
                    .into_any_element()
            })
            .collect();
        let max = cats.first().map(|(_, n, _)| *n).unwrap_or(1).max(1);
        let cat_rows: Vec<AnyElement> = cats
            .iter()
            .map(|(c, count, on_count)| {
                let label = if c == "imported" { L!("Свои файлы") } else { cat_name(c, self.catalog.category(c).map(|x| x.label.as_str())) };
                let n = if on_count == count { count.to_string() } else { format!("{on_count} / {count}") };
                div()
                    .flex().items_center().gap(px(12.))
                    .child(icon(cat_icon(c), 16.).text_color(muted()))
                    .child(div().w(px(150.)).flex_none().truncate().child(label))
                    .child(div().flex_1().h(px(6.)).rounded(px(3.)).bg(surface_hover()).overflow_hidden().child(div().h_full().rounded(px(3.)).bg(role).w(gpui::relative(*count as f32 / max as f32))))
                    .child(div().min_w(px(48.)).flex_none().text_right().text_size(px(TEXT_SM)).text_color(muted()).child(n))
                    .into_any_element()
            })
            .collect();
        let stat_cols = grid_cols_fit(content_w, 140., 12., 6);
        let col_cols = grid_cols_fit(content_w, 340., 12., 2);
        div()
            .flex().flex_col().gap(px(16.))
            .child(
                div().grid().grid_cols(stat_cols).gap(px(12.))
                    .child(self.profile_stat("inventory_2", installed.len() as u64, L!("Установлено модов"), role))
                    .child(self.profile_stat("toggle_on", on, L!("Из них включено"), role))
                    .child(self.profile_stat("sports_esports", json_u64(&stats["launches"]), L!("Запуски игры"), role))
                    .child(self.profile_stat("download", json_u64(&stats["installs"]), L!("Установки"), role))
                    .child(self.profile_stat("bookmarks", json_u64(&stats["presetsApplied"]), L!("Применено пресетов"), role))
                    .child(self.profile_stat("calendar_month", days, L!("Дни со статистикой"), role)),
            )
            .child(
                div().grid().grid_cols(col_cols).gap(px(12.)).items_start()
                    .child(
                        self.profile_panel("profileTopH", L!("Чем пользуешься чаще всего"))
                            .when(top_rows.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Пока пусто: установи мод, включи его или запусти игру кнопкой «Играть», и он появится здесь."))))
                            .when(!top_rows.is_empty(), |d| d.child(div().w_full().flex().flex_col().gap(px(8.)).children(top_rows))),
                    )
                    .child(
                        self.profile_panel("profileCatsH", L!("Что стоит по разделам"))
                            .when(cat_rows.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Модов пока нет."))))
                            .when(!cat_rows.is_empty(), |d| d.child(div().w_full().flex().flex_col().gap(px(8.)).children(cat_rows)))
                            .child(btn("profileGoLibrary", Btn::Ghost, Size::Sm, None, L!("Открыть «Мои моды»")).on_click(cx.listener(|this, _, _, cx| this.go(crate::Page::MyMods, cx)))),
                    ),
            )
            .child(
                div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                    .child(icon("lock", 16.))
                    .child(div().flex_1().min_w_0().child(L!("Статистика считается на этом компьютере. Раз в день она отправляется на сервер, пока не выключена в Настройки → Приватность. Цифры в профиле уходят на сервер, только пока ты их показываешь."))),
            )
            .into_any_element()
    }

    /// ProfileScreen.tsx Liked.
    fn profile_liked_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let liked = self.profile_liked_mods();
        let gone = self.profile_liked_gone();
        let cols = grid_cols_fill(content_w, 190., 14.);
        div()
            .flex().flex_col().gap(px(16.))
            .when(liked.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Лайков пока нет: нажми на сердце в окне мода."))))
            .when(!liked.is_empty(), |d| {
                d.child(div().grid().grid_cols(cols).gap(px(14.)).children(liked.iter().enumerate().map(|(i, m)| {
                    self.mod_card(SharedString::from(format!("pfl-{i}")), m, true, cx).into_any_element()
                })))
            })
            .when(gone > 0, |d| d.child(div().text_size(px(TEXT_SM)).text_color(faint()).child(L!("Ещё {0} — моды, которых в каталоге больше нет.", gone))))
            .into_any_element()
    }

    /// ProfileScreen.tsx Following: each row opens the person's page.
    fn profile_following_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let follows = self.profile_following();
        if follows.is_empty() {
            return div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Подписок пока нет: подписаться можно на странице автора.")).into_any_element();
        }
        let cols = grid_cols_fill(content_w, 220., 12.);
        div().grid().grid_cols(cols).gap(px(12.)).children(follows.into_iter().map(|(name, mods, followers)| {
            let open = name.clone();
            div()
                .id(SharedString::from(format!("follow-{name}")))
                .min_w_0()
                .flex().items_start().gap(px(12.))
                .p(px(16.))
                .rounded(px(RADIUS_MD))
                .bg(surface()).border_1().border_color(border())
                .cursor_pointer()
                .lit(surface_hover(), Some(border_strong()))
                .child(icon("person", 24.).text_color(primary()))
                .child(
                    div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
                        .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).truncate().child(name))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(format!("{} · {}", L!("Модов: {0}", mods), L!("подписчиков: {0}", followers)))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_person(open.clone(), cx)))
                .into_any_element()
        })).into_any_element()
    }

    /// ProfileScreen.tsx Presets: my own and, while signed in to the service, the published ones.
    fn profile_presets_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let presets = self.presets.clone();
        let published = self.profile_published();
        let cloud = self.profile_cloud();
        let rows = |list: Vec<Value>, is_pub: bool| -> Vec<AnyElement> {
            list.iter()
                .map(|p| {
                    let name = p["name"].as_str().unwrap_or("").to_string();
                    let ic = if is_pub { "public" } else if p["on"].as_str() == Some("active") { "radio_button_checked" } else { "bookmark" };
                    let tail: AnyElement = if is_pub {
                        div().flex().items_center().gap(px(4.)).flex_none().text_size(px(TEXT_SM)).text_color(muted())
                            .child(icon("thumb_up", 16.))
                            .child(json_u64(&p["likes"]).to_string())
                            .child(div().ml(px(4.)).flex().items_center().gap(px(4.)).child(icon("thumb_down", 16.)).child(json_u64(&p["dislikes"]).to_string()))
                            .into_any_element()
                    } else {
                        let count = p["modIds"].as_array().map(Vec::len).unwrap_or(0);
                        let mut line = L!("модов: {0}", count);
                        if p["source"]["published"].as_bool() == Some(true) {
                            line += &format!(" · {}", L!("опубликован"));
                        }
                        div().flex_none().text_size(px(TEXT_SM)).text_color(muted()).child(line).into_any_element()
                    };
                    div().flex().items_center().gap(px(8.)).min_w_0()
                        .child(icon(ic, 16.).text_color(muted()))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(tail)
                        .into_any_element()
                })
                .collect()
        };
        let cols = grid_cols_fit(content_w, 340., 12., if cloud { 2 } else { 1 });
        div()
            .grid().grid_cols(cols).gap(px(12.)).items_start()
            .child(
                self.profile_panel("profileMyPresetsH", L!("Мои пресеты"))
                    .when(presets.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Своих пресетов пока нет."))))
                    .when(!presets.is_empty(), |d| d.child(div().w_full().flex().flex_col().gap(px(8.)).children(rows(presets, false))))
                    .child(btn("profileGoPresets", Btn::Ghost, Size::Sm, None, L!("Открыть «Пресеты»")).on_click(cx.listener(|this, _, _, cx| this.go(crate::Page::Presets, cx)))),
            )
            .when(cloud, |d| {
                d.child(
                    self.profile_panel("profilePublishedH", L!("Опубликовано для всех"))
                        .when(published.is_empty(), |d| d.child(div().text_size(px(TEXT_SM)).text_color(muted()).child(L!("Опубликованных пресетов пока нет."))))
                        .when(!published.is_empty(), |d| d.child(div().w_full().flex().flex_col().gap(px(8.)).children(rows(published, true)))),
                )
            })
            .into_any_element()
    }

    /// AuthorLink.tsx: the claim's chips and, while nothing is confirmed, the picker.
    fn author_link(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (can_claim, confirmed, pending, rejected) = match self.profile.claims.clone() {
            Some(claims) => {
                let can_claim = claims["canClaim"].as_bool() == Some(true);
                let (c, p, r) = claim_view(claims["claims"].as_array().map(Vec::as_slice).unwrap_or(&[]));
                (can_claim, c, p, r)
            }
            // while authors:mine is still in flight or offline, show the confirmed authors already on the account
            None if self.profile_cloud() => {
                let c = my_authors(&self.profile.settings_raw["account"]);
                if c.is_empty() {
                    return None;
                }
                (false, c, vec![], vec![])
            }
            None => return None,
        };
        if !can_claim && confirmed.is_empty() && pending.is_empty() {
            // only somebody the catalog knows by this name: to a player the words mean nothing
            let name = self.profile.settings_raw["account"]["username"].as_str().unwrap_or("").to_string();
            let known = !name.is_empty() && self.catalog.categories.iter().flat_map(|c| &c.mods).any(|m| m.authors.iter().any(|a| super::person::same_name(a, &name)));
            return (known && self.claim_needs_role()).then(claim_role_hint);
        }
        let mut chips: Vec<AnyElement> = vec![];
        for name in &confirmed {
            let n = name.clone();
            chips.push(
                div().flex().items_center().gap(px(6.)).py(px(2.)).pl(px(8.)).pr(px(6.)).rounded_full()
                    .border_1().border_color(alpha(success(), 0.45)).bg(surface_hover()).text_size(px(TEXT_SM)).text_color(success())
                    .child(icon("verified", 16.))
                    .child(L!("Автор в каталоге: {0}", name))
                    .child(
                        div().id(SharedString::from(format!("unclaim-{name}"))).size(px(22.)).flex().items_center().justify_center().rounded_full().cursor_pointer()
                            .lit(alpha(success(), 0.18), None)
                            .child(icon("link_off", 14.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let n = n.clone();
                                let d = Dialog::confirm(L!("Отвязать автора «{0}» от аккаунта? Твои моды перестанут показываться как твои.", n), L!("Отвязать"), false, move |this, cx| {
                                    this.profile_unclaim(n.clone(), cx);
                                });
                                this.open_dialog(d, window, cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        for c in &pending {
            let author = c["author"].as_str().unwrap_or("").to_string();
            let a = author.clone();
            chips.push(
                div().flex().items_center().gap(px(6.)).py(px(2.)).pl(px(8.)).pr(px(6.)).rounded_full()
                    .border_1().border_color(alpha(warning(), 0.4)).bg(surface_hover()).text_size(px(TEXT_SM)).text_color(warning())
                    .child(icon("hourglass_top", 16.))
                    .child(L!("На проверке: {0}", author))
                    .child(
                        btn(SharedString::from(format!("withdraw-{author}")), Btn::Ghost, Size::Xs, None, L!("Отозвать"))
                            .on_click(cx.listener(move |this, _, _, cx| this.profile_unclaim(a.clone(), cx))),
                    )
                    .into_any_element(),
            );
        }
        if confirmed.is_empty() && can_claim && !self.profile.claim_open {
            chips.push(
                btn("profileClaim", Btn::Ghost, Size::Sm, Some("link"), L!("Связать с автором каталога"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.profile.claim_open = true;
                        this.call_raw("authors:list", vec![], cx, |this, r, _| {
                            this.profile.claim_taken = Some(r.ok().filter(|v| !v["error"].is_string()).map(|v| v["authors"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default());
                        });
                    }))
                    .into_any_element(),
            );
        }
        let mut refused: Vec<AnyElement> = vec![];
        if confirmed.is_empty() {
            for c in &rejected {
                let author = c["author"].as_str().unwrap_or("");
                let text = match c["reason"].as_str().filter(|r| !r.is_empty()) {
                    Some(r) => L!("Отклонено: {0} — {1}", author, r),
                    None => L!("Отклонено: {0}", author),
                };
                refused.push(
                    div().flex().items_center().gap(px(6.)).py(px(2.)).px(px(8.)).rounded_full()
                        .border_1().border_color(alpha(danger(), 0.4)).bg(surface_hover()).text_size(px(TEXT_SM)).text_color(danger())
                        .child(icon("block", 16.))
                        .child(text)
                        .into_any_element(),
                );
            }
        }
        Some(
            div().flex().flex_col().items_start().gap(px(8.))
                .when(!chips.is_empty(), |d| d.child(div().flex().flex_wrap().items_center().gap(px(8.)).children(chips)))
                .children(refused)
                .when(self.profile.claim_open, |d| d.child(self.claim_picker(cx)))
                .into_any_element(),
        )
    }

    /// AuthorLink.tsx Picker: the catalog's authors nobody has taken, matching what is typed.
    fn claim_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let input = self.profile_claim_input(cx);
        let query = input.read(cx).text().to_string();
        let taken = self.profile.claim_taken.clone().unwrap_or_default();
        let mut counts: Vec<(String, usize)> = vec![];
        for c in &self.catalog.categories {
            for m in &c.mods {
                for a in &m.authors {
                    match counts.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(a)) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((a.clone(), 1)),
                    }
                }
            }
        }
        let mine = self.profile_my_authors();
        let choices = pickable(&counts, &taken, &mine, &query, 40);
        let rows: Vec<AnyElement> = choices
            .into_iter()
            .map(|(name, count)| {
                let n = name.clone();
                div()
                    .id(SharedString::from(format!("claimPick-{name}")))
                    .w_full().flex().items_center().gap(px(8.)).py(px(6.)).px(px(8.))
                    .rounded(px(RADIUS_SM)).cursor_pointer().lit(surface_hover(), None)
                    .child(icon("person", 16.).text_color(muted()))
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(L!("Модов: {0}", count)))
                    .on_click(cx.listener(move |this, _, _, cx| this.profile_claim(n.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        div()
            .w(px(420.))
            .flex().flex_col().gap(px(8.)).p(px(12.))
            .rounded(px(RADIUS_MD)).border_1().border_color(border()).bg(surface())
            .child(
                div().flex().items_center().gap(px(8.))
                    .child(icon("search", 16.).text_color(muted()))
                    .child(div().flex_1().h(px(32.)).px_3().flex().items_center().rounded(px(RADIUS_XS)).bg(bg_elev()).border_1().border_color(border()).child(input))
                    .child(
                        div().id("claimClose").size(px(24.)).flex().items_center().justify_center().rounded_full().cursor_pointer()
                            .text_color(muted()).hover(|s| s.text_color(text())).lit(surface_hover(), None)
                            .child(icon("close", 14.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.profile.claim_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .when(rows.is_empty(), |d| d.child(div().py(px(12.)).text_size(px(TEXT_SM)).text_color(muted()).text_center().child(L!("Таких авторов нет или их уже заняли"))))
            .child(div().id("claimList").max_h(px(240.)).overflow_y_scroll().flex().flex_col().gap(px(2.)).children(rows))
            .child(div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint()).child(icon("info", 16.)).child(div().flex_1().min_w_0().child(L!("Заявку проверят модераторы. Выбирай только своё имя."))))
            .into_any_element()
    }

    fn profile_claim_input(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(i) = &self.profile.claim_input {
            return i.clone();
        }
        let i = cx.new(|cx| TextInput::new(L!("Имя автора в каталоге"), cx));
        cx.subscribe(&i, |_, _, _: &crate::text_input::Changed, cx| cx.notify()).detach();
        self.profile.claim_input = Some(i.clone());
        i
    }

    /// views/profile.ts claim: the service decides; a refusal comes back as words and a code.
    fn profile_claim(&mut self, name: String, cx: &mut Context<Self>) {
        self.call_raw("authors:claim", vec![json!(name)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(super::profile_moderation::account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
            }
            Ok(_) => {
                this.toast(L!("Заявка отправлена: её проверят модераторы"), crate::chrome::ToastKind::Ok, cx);
                this.profile.claim_open = false;
                this.profile.server_stale = true;
                this.profile_load_server(cx);
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    fn profile_unclaim(&mut self, name: String, cx: &mut Context<Self>) {
        self.call_raw("authors:unclaim", vec![json!(name)], cx, |this, r, cx| match r {
            Ok(v) if v["error"].is_string() => {
                this.toast(super::profile_moderation::account_error_text(v["code"].as_str(), v["error"].as_str().unwrap_or("")), crate::chrome::ToastKind::Error, cx);
            }
            Ok(_) => {
                this.profile.server_stale = true;
                this.profile_load_server(cx);
            }
            Err(e) => this.toast(e, crate::chrome::ToastKind::Error, cx),
        });
    }

    /// `.profile-stat`: an icon in the page's role colour, the number and what it counts.
    pub(super) fn profile_stat(&self, ic: &'static str, value: u64, label: String, role: Rgba) -> gpui::Div {
        div()
            .min_w_0()
            .flex().items_center().gap(px(12.))
            .py(px(12.)).px(px(16.))
            .rounded(px(RADIUS_MD)).border_1().border_color(border()).bg(surface())
            .child(icon(ic, 24.).text_color(role))
            .child(
                div().min_w_0().flex().flex_col()
                    .child(div().text_size(px(TEXT_LG)).line_height(px(24.)).font_weight(FontWeight::BOLD).child(short_count(value)))
                    .child(div().text_size(px(TEXT_SM)).text_color(muted()).truncate().child(label)),
            )
    }

    /// `.home-panel.profile-panel`: a section of the page.
    pub(super) fn profile_panel(&self, id: &'static str, title: String) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .min_w_0()
            .flex().flex_col().items_start().gap_3()
            .py_4().px(px(24.))
            .border_1().border_color(border()).rounded(px(RADIUS_MD)).bg(surface())
            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
    }

    /// `.profile-empty`: a quiet word and the way to the catalog.
    pub(super) fn profile_empty(&self, text: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex().flex_col().items_start().gap(px(12.))
            .child(div().text_color(muted()).child(text))
            .child(btn("profileEmptyCatalog", Btn::Plain, Size::Sm, None, L!("Открыть каталог")).on_click(cx.listener(|this, _, _, cx| this.go(crate::Page::Catalog, cx))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_follow_the_role_and_the_claims() {
        assert_eq!(tabs_for(None, false, false, false, false), vec![ProfileTab::Overview, ProfileTab::Badges, ProfileTab::Presets]);
        let maker = tabs_for(Some("member"), true, false, true, false);
        assert_eq!(maker[0], ProfileTab::Mods);
        let creator = tabs_for(Some("modmaker"), true, false, false, false);
        assert_eq!(creator[0], ProfileTab::Mods);
        let plain = tabs_for(Some("member"), true, false, false, false);
        assert!(!plain.contains(&ProfileTab::Mods));
        let modr = tabs_for(Some("moderator"), true, false, false, true);
        assert_eq!(*modr.last().unwrap(), ProfileTab::Moderation);
        assert_eq!(safe_frame(&json!("owner")), Some("owner"));
        assert_eq!(safe_frame(&json!("nope")), None);
    }

    #[test]
    fn only_an_account_with_nothing_linked_is_told_of_the_role() {
        assert!(needs_role(&json!({ "claims": [], "canClaim": false })));
        assert!(needs_role(&json!({ "claims": [{ "author": "A", "status": "rejected" }], "canClaim": false })));
        assert!(!needs_role(&json!({ "claims": [{ "author": "A", "status": "pending" }], "canClaim": false })));
        assert!(!needs_role(&json!({ "claims": [{ "author": "A", "status": "approved" }], "canClaim": false })));
        assert!(!needs_role(&json!({ "claims": [], "canClaim": true })));
        // an answer without the field says nothing about the role
        assert!(!needs_role(&json!({ "claims": [] })));
    }

    #[test]
    fn days_since_is_at_least_one() {
        assert_eq!(days_since(None, 1_000_000.), 1);
        assert_eq!(days_since(Some(2_000_000.), 1_000_000.), 1);
        assert_eq!(days_since(Some(1.), 86_400_000. * 3.5), 4);
    }

    #[test]
    fn categories_count_the_biggest_first_and_leave_cosmetics_out() {
        let rows = by_category(&[("heroes".into(), true), ("heroes".into(), false), ("cursors".into(), true), ("cosmetic".into(), true), ("".into(), true)]);
        assert_eq!(rows, vec![("heroes".into(), 2, 1), ("cursors".into(), 1, 1), ("imported".into(), 1, 1)]);
    }

    #[test]
    fn claims_sort_into_confirmed_waiting_and_refused() {
        let claims = vec![
            json!({ "author": "A", "status": "approved" }),
            json!({ "author": "B", "status": "pending" }),
            json!({ "author": "A", "status": "rejected", "reason": "old" }),
            json!({ "author": "C", "status": "rejected", "reason": "no" }),
        ];
        let (confirmed, pending, rejected) = claim_view(&claims);
        assert_eq!(confirmed, vec!["A"]);
        assert_eq!(pending.len(), 1);
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0]["author"], json!("C"));
    }

    #[test]
    fn the_picker_leaves_out_taken_and_mine_and_matches_the_query() {
        let catalog = vec![("Alpha".to_string(), 5), ("Beta".to_string(), 9), ("Alphabet".to_string(), 2)];
        let out = pickable(&catalog, &["Beta".into()], &["alpha".into()], "alp", 40);
        assert_eq!(out, vec![("Alphabet".to_string(), 2)]);
        assert_eq!(pickable(&catalog, &[], &[], "", 1), vec![("Beta".to_string(), 9)]);
    }

    #[test]
    fn short_count_reads_as_the_overview_writes_it() {
        assert_eq!(short_count(950), "950");
        assert_eq!(short_count(12_345), "12.3k");
        assert_eq!(short_count(123_456), "123k");
    }

    #[test]
    fn json_u64_reads_both_integers_and_float_counts() {
        assert_eq!(json_u64(&json!(5)), 5);
        assert_eq!(json_u64(&json!(3.0)), 3);
        assert_eq!(json_u64(&json!(-1.0)), 0);
        assert_eq!(json_u64(&Value::Null), 0);
    }
}
