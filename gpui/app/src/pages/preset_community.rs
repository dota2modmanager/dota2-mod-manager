//! The community presets (presets/community.ts, presets/CommunitySection.tsx, views/presets/community.ts):
//! the list people published, a search and three orders, a vote, taking one in, publishing your own
//! and taking it down. The rules of the search and the orders are pure and tested; the rest calls
//! the catalog's account service, signed in through account:signIn as the title bar does.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use serde_json::{json, Value};

use super::preset_inside::look_group;
use super::presets::{tip, StripTile};
use super::widgets::{btn, Btn, Choice, Size};
use crate::feel::Lit;
use crate::chrome::ToastKind;
use crate::dialog::Dialog;
use crate::i18n::plural;
use crate::icons::icon;
use crate::motion::Enters;
use crate::theme::*;
use crate::words::{cat_icon, cat_name, cosmetic_meta};
use crate::{L, Shell};

/// CommunitySection.tsx PAGE: cards drawn at first, the rest a press away.
pub const PAGE: usize = 24;
/// How often the open page looks for a newer list. The core asks the service only when the list it
/// keeps is old (mm-core presets/community_presets.rs), so most looks cost nothing.
const FRESH_MS: u128 = 5 * 60_000;
/// presets.ts STRIP.
const STRIP: usize = 12;

/// Where a preset of yours stands with the community presets (views/presets/share.ts CommunityShare).
#[derive(Clone, Copy, PartialEq)]
pub enum CommunityShare {
    Off,
    SignedOut,
    Ready,
    Published,
}

/// presets/community.ts Rankable: what the search and the orders read off a card.
#[derive(Clone)]
pub struct Rankable {
    pub up: i64,
    pub down: i64,
    /// zero-padded unix seconds, so the order of the strings is the order of the times
    pub created: String,
    pub haystack: String,
    pub table: bool,
}

/// Precomputed community preset card, built once when the list, library, catalog or language
/// changes so scroll frames never re-parse JSON, fold search text or scan the catalog.
pub struct CachedCommunityCard {
    pub raw_index: usize,
    pub id: String,
    pub name: String,
    pub about: Option<String>,
    pub author: String,
    pub date: String,
    pub mine: bool,
    pub up: i64,
    pub down: i64,
    pub vote: i64,
    pub count: String,
    pub table: bool,
    pub taken: Option<String>,
    pub strip: Vec<StripTile>,
    pub rest: usize,
    pub chips: Vec<(String, &'static str, usize)>,
    pub rank: Rankable,
}

/// The section's state, kept between draws (views/presets/community.ts).
pub struct CommunityState {
    pub list: Option<Value>,
    pub list_rev: u64,
    pub cache_key: (u64, u64, usize, usize, u8),
    pub cache_rev: u64,
    pub cards: Vec<Arc<CachedCommunityCard>>,
    pub order_key: (u64, String, String, String),
    pub order: Vec<usize>,
    pub loading: bool,
    pub init_attempted: bool,
    pub error: Option<String>,
    pub query: String,
    pub sort: String,
    pub table: String,
    pub shown: usize,
    pub fetched_at: Option<Instant>,
    /// the card whose "Установить" is working
    pub take_busy: Option<String>,
}

impl Default for CommunityState {
    fn default() -> Self {
        Self {
            list: None,
            list_rev: 0,
            cache_key: (u64::MAX, 0, 0, 0, 0),
            cache_rev: 0,
            cards: vec![],
            order_key: (u64::MAX, String::new(), String::new(), String::new()),
            order: vec![],
            loading: false,
            init_attempted: false,
            error: None,
            query: String::new(),
            sort: "top".into(),
            table: "all".into(),
            shown: PAGE,
            fetched_at: None,
            take_busy: None,
        }
    }
}

/// community.ts rating: the Wilson lower bound on the share of likes, 0 with no votes.
pub fn rating(up: i64, down: i64) -> f64 {
    let n = (up + down) as f64;
    if n <= 0. {
        return 0.;
    }
    let z = 1.96;
    let p = up as f64 / n;
    (p + z * z / (2. * n) - z * ((p * (1. - p) + z * z / (4. * n)) / n).sqrt()) / (1. + z * z / n)
}

/// community.ts fold: lower case, ё as е, runs of anything not a letter or digit as one space.
pub fn fold(s: &str) -> String {
    let lower = s.to_lowercase().replace('ё', "е");
    let mut out = String::new();
    let mut gap = false;
    for c in lower.chars() {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

/// community.ts matches: every word of the query somewhere in the folded card.
#[cfg(test)]
pub fn matches(haystack: &str, query: &str) -> bool {
    fold(query).split(' ').filter(|w| !w.is_empty()).all(|w| haystack.contains(w))
}

/// A hero's item, a courier, a ward and an announcer go in by files, every other look by the table.
pub fn needs_table(slots: &[String]) -> bool {
    slots.iter().any(|s| !mm_core::schema::goes_as_files(s))
}

/// community.ts nextVote: the same thumb again takes the vote back.
pub fn next_vote(current: i64, pressed: i64) -> i64 {
    if current == pressed { 0 } else { pressed }
}

/// community.ts revote: the counts after your vote moved from `was` to `now`.
pub fn revote(up: i64, down: i64, was: i64, now: i64) -> (i64, i64) {
    let (mut up, mut down) = (up, down);
    if was == 1 { up -= 1; }
    if was == -1 { down -= 1; }
    if now == 1 { up += 1; }
    if now == -1 { down += 1; }
    (up.max(0), down.max(0))
}

impl AsRef<Rankable> for Rankable {
    fn as_ref(&self) -> &Rankable {
        self
    }
}

impl AsRef<Rankable> for Arc<CachedCommunityCard> {
    fn as_ref(&self) -> &Rankable {
        &self.rank
    }
}

/// community.ts rank: the cards a search leaves, in the sort's order, ties newest first.
pub fn rank<T: AsRef<Rankable>>(cards: &[T], query: &str, sort: &str, table: &str) -> Vec<usize> {
    let folded = fold(query);
    let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    let mut idx: Vec<usize> = (0..cards.len())
        .filter(|&i| {
            let c = cards[i].as_ref();
            words.iter().all(|w| c.haystack.contains(w)) && (table == "all" || c.table == (table == "table"))
        })
        .collect();
    let by_new = |a: &Rankable, b: &Rankable| b.created.cmp(&a.created);
    idx.sort_by(|&a, &b| {
        let (x, y) = (cards[a].as_ref(), cards[b].as_ref());
        match sort {
            "new" => by_new(x, y),
            "liked" => y.up.cmp(&x.up).then(by_new(x, y)),
            _ => rating(y.up, y.down)
                .partial_cmp(&rating(x.up, x.down))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(y.up.cmp(&x.up))
                .then(by_new(x, y)),
        }
    });
    idx
}

impl Shell {
    fn set_community_list(&mut self, v: Value) {
        self.preset_ui.community.list = Some(v);
        self.preset_ui.community.list_rev = self.preset_ui.community.list_rev.wrapping_add(1);
    }

    pub(super) fn community_enabled(&self) -> bool {
        self.preset_ui.community.list.as_ref().is_some_and(|l| l["enabled"].as_bool() == Some(true))
    }

    fn community_signed_in(&self) -> bool {
        self.preset_ui.community.list.as_ref().is_some_and(|l| l["signedIn"].as_bool() == Some(true))
    }

    fn community_can_publish(&self) -> bool {
        self.preset_ui.community.list.as_ref().is_some_and(|l| l["canPublish"].as_bool() != Some(false))
    }

    /// views/presets/community.ts loadCommunity: the cached list at once, then a newer one when it
    /// is old or `pressed` for. A failed refresh keeps what was cached and says why.
    pub fn load_community(&mut self, pressed: bool, cx: &mut Context<Self>) {
        let have = self.preset_ui.community.list.is_some();
        let loading = self.preset_ui.community.loading;
        if !have {
            if loading || (self.preset_ui.community.init_attempted && !pressed) {
                return;
            }
            self.preset_ui.community.init_attempted = true;
            self.preset_ui.community.loading = true;
            cx.notify();
            self.call("community:list", vec![json!(false)], cx, move |this, r, cx| {
                this.preset_ui.community.loading = false;
                if let Ok(v) = r {
                    this.set_community_list(v);
                    this.load_community(pressed, cx);
                }
            });
            return;
        }
        let enabled = self.community_enabled();
        let stale = self.preset_ui.community.fetched_at.is_none_or(|t| t.elapsed().as_millis() > FRESH_MS);
        if !enabled || loading || (!pressed && !stale) {
            return;
        }
        self.fetch_community(pressed, cx);
    }

    fn fetch_community(&mut self, pressed: bool, cx: &mut Context<Self>) {
        self.preset_ui.community.loading = true;
        self.preset_ui.community.fetched_at = Some(Instant::now());
        cx.notify();
        self.call_raw("community:list", vec![json!(true), json!(pressed)], cx, |this, r, _cx| this.community_answered(r));
    }

    /// The list, or the last one kept with why there is no newer.
    fn community_answered(&mut self, r: Result<Value, String>) {
        self.preset_ui.community.loading = false;
        match r {
            Ok(v) => {
                self.preset_ui.community.error = v["error"].as_str().map(str::to_string);
                if v["presets"].is_array() {
                    self.set_community_list(v);
                }
            }
            Err(e) => self.preset_ui.community.error = Some(e),
        }
    }

    /// The kept list as the core has it now; the service is not asked.
    fn reread_community(&mut self, cx: &mut Context<Self>) {
        self.call("community:list", vec![json!(false)], cx, |this, r, _| {
            if let Ok(v) = r {
                this.set_community_list(v);
            }
        });
    }

    /// views/presets/community.ts mm:account listener: refresh community state after sign-in or out.
    pub fn refresh_community_account(&mut self, cx: &mut Context<Self>) {
        if self.community_enabled() {
            self.fetch_community(false, cx);
        }
    }

    /// views/presets/community.ts signIn: the title bar's Discord sign-in, then wait for a fresh
    /// list before running `then` so `canPublish`, `vote`, and `mine` reflect the signed-in account.
    fn ensure_signed_in(&mut self, cx: &mut Context<Self>, then: impl FnOnce(&mut Shell, bool, &mut Context<Self>) + 'static) {
        if self.community_signed_in() {
            then(self, true, cx);
            return;
        }
        self.call("account:signIn", vec![], cx, move |this, r, cx| match r {
            Ok(v) => {
                this.toast(L!("Привет, {0}", v["account"]["username"].as_str().unwrap_or("")), ToastKind::Ok, cx);
                this.profile_account_arrived(&v["account"]);
                this.load_settings(cx);
                this.preset_ui.community.loading = true;
                this.preset_ui.community.fetched_at = Some(Instant::now());
                cx.notify();
                this.call_raw("community:list", vec![json!(true)], cx, move |this, r, cx| {
                    this.community_answered(r);
                    let ok = this.community_signed_in();
                    then(this, ok, cx);
                });
            }
            Err(e) => {
                this.toast(e, ToastKind::Error, cx);
                then(this, false, cx);
            }
        });
    }

    fn too_new(&mut self, cx: &mut Context<Self>) {
        self.toast(L!("Аккаунт Discord слишком новый: оценивать и публиковать можно с аккаунта старше двух недель"), ToastKind::Info, cx);
    }

    /// views/presets/community.ts communityShare: where a preset of yours stands.
    pub fn community_share(&self, p: &Value) -> CommunityShare {
        let Some(list) = self.preset_ui.community.list.as_ref().filter(|l| l["enabled"].as_bool() == Some(true)) else {
            return CommunityShare::Off;
        };
        if let Some(pub_id) = p["source"]["published"].as_str()
            && list["presets"].as_array().into_iter().flatten().any(|x| x["id"].as_str() == Some(pub_id))
        {
            return CommunityShare::Published;
        }
        if list["signedIn"].as_bool() == Some(true) { CommunityShare::Ready } else { CommunityShare::SignedOut }
    }

    /// Set one preset's counts and vote in the cached list, before the service's answer comes.
    fn patch_community(&mut self, id: &str, up: i64, down: i64, vote: i64, cx: &mut Context<Self>) {
        if let Some(list) = self.preset_ui.community.list.as_mut()
            && let Some(arr) = list["presets"].as_array_mut()
        {
            for p in arr.iter_mut() {
                if p["id"].as_str() == Some(id) {
                    p["likes"] = json!(up);
                    p["dislikes"] = json!(down);
                    p["vote"] = json!(vote);
                }
            }
        }
        self.preset_ui.community.list_rev = self.preset_ui.community.list_rev.wrapping_add(1);
        cx.notify();
    }

    fn remove_community(&mut self, id: &str) {
        if let Some(list) = self.preset_ui.community.list.as_mut()
            && let Some(arr) = list["presets"].as_array_mut()
        {
            arr.retain(|p| p["id"].as_str() != Some(id));
        }
        self.preset_ui.community.list_rev = self.preset_ui.community.list_rev.wrapping_add(1);
    }

    /// communityActions.vote: the counts move at once, and take the service's answer when it comes.
    pub fn community_vote(&mut self, id: String, pressed: i64, cx: &mut Context<Self>) {
        self.ensure_signed_in(cx, move |this, ok, cx| {
            if !ok {
                return;
            }
            if !this.community_can_publish() {
                this.too_new(cx);
                return;
            }
            let Some(list) = this.preset_ui.community.list.as_ref() else { return };
            let Some(p) = list["presets"].as_array().into_iter().flatten().find(|x| x["id"].as_str() == Some(id.as_str())) else { return };
            if p["mine"].as_bool() == Some(true) {
                return;
            }
            let (was, up, down) = (p["vote"].as_i64().unwrap_or(0), p["likes"].as_i64().unwrap_or(0), p["dislikes"].as_i64().unwrap_or(0));
            let now = next_vote(was, pressed);
            let (mu, md) = revote(up, down, was, now);
            this.patch_community(&id, mu, md, now, cx);
            let (oid, ou, od) = (id.clone(), up, down);
            this.call("community:vote", vec![json!(id), json!(now)], cx, move |this, r, cx| match r {
                Ok(v) => this.patch_community(&oid, v["likes"].as_i64().unwrap_or(mu), v["dislikes"].as_i64().unwrap_or(md), v["vote"].as_i64().unwrap_or(now), cx),
                Err(e) => {
                    this.patch_community(&oid, ou, od, was, cx);
                    this.toast(e, ToastKind::Error, cx);
                }
            });
        });
    }

    /// communityActions.take: somebody's preset added as a received one and put on.
    pub fn community_take(&mut self, id: String, cx: &mut Context<Self>) {
        if self.preset_ui.community.take_busy.is_some() {
            return;
        }
        self.preset_ui.community.take_busy = Some(id.clone());
        cx.notify();
        self.call("community:take", vec![json!(id)], cx, move |this, r, cx| {
            this.preset_ui.community.take_busy = None;
            match r {
                Ok(v) => {
                    let n = v["installed"].as_u64().unwrap_or(0);
                    let text = if n > 0 {
                        L!("Пресет применён · установлено {0} {1}", n, plural(n as i64, "мод", "мода", "модов"))
                    } else {
                        L!("Пресет применён")
                    };
                    this.toast(text, ToastKind::Ok, cx);
                    for e in v["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).take(3) {
                        this.toast(e.to_string(), ToastKind::Info, cx);
                    }
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            }
            // recomputes `taken` locally without waiting for FRESH_MS
            this.reread_community(cx);
            this.load_library(cx);
            this.refresh_shuffle(cx);
        });
    }

    /// views/presets/community.ts publishPreset: put a preset of yours up, with a few words about it.
    pub fn community_publish(&mut self, id: String, about: Option<String>, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(a) = about {
            self.ensure_signed_in(cx, move |this, ok, cx| {
                if ok {
                    this.do_publish(id, a, cx);
                }
            });
        } else {
            let input = self.prompt_field(L!("Например: всё в аниме-стиле, без лишних эффектов"), cx);
            input.update(cx, |i, cx| i.set_text("", cx));
            let d = Dialog::prompt(L!("Пара слов о пресете для тех, кто его найдёт (можно пусто)"), input, L!("Опубликовать"), move |this, a, cx| {
                let id = id.clone();
                this.ensure_signed_in(cx, move |this, ok, cx| {
                    if ok {
                        this.do_publish(id, a, cx);
                    }
                });
            })
            .allow_empty();
            self.open_dialog(d, window, cx);
        }
    }

    fn do_publish(&mut self, id: String, about: String, cx: &mut Context<Self>) {
        if !self.community_can_publish() {
            self.too_new(cx);
            return;
        }
        self.call("community:publish", vec![json!(id), json!(about)], cx, |this, r, cx| match r {
            Ok(v) => {
                let skipped = v["skipped"].as_array().map_or(0, Vec::len);
                let text = if skipped > 0 {
                    L!("Опубликовано · свои моды ({0}) в пресет сообщества не попали — их нет в каталоге", skipped)
                } else {
                    L!("Опубликовано в «Пресетах сообщества»")
                };
                this.toast(text, ToastKind::Ok, cx);
                // the core has put it on the list already
                this.reread_community(cx);
                this.load_presets(cx);
            }
            Err(e) => this.toast(e, ToastKind::Error, cx),
        });
    }

    /// views/presets/community.ts unpublishPreset: your own, or as a moderator somebody else's.
    pub fn community_unpublish(&mut self, id: String, theirs: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let ask = if theirs { L!("Скрыть этот пресет из «Пресетов сообщества»?") } else { L!("Снять пресет с публикации? Его лайки пропадут.") };
        let ok = if theirs { L!("Скрыть") } else { L!("Снять с публикации") };
        let d = Dialog::confirm(ask, ok, theirs, move |this, cx| {
            let id = id.clone();
            this.call("community:unpublish", vec![json!(id)], cx, move |this, r, cx| match r {
                Ok(_) => {
                    this.remove_community(&id);
                    this.toast(if theirs { L!("Пресет скрыт") } else { L!("Пресет снят с публикации") }, ToastKind::Ok, cx);
                    this.load_presets(cx);
                }
                Err(e) => this.toast(e, ToastKind::Error, cx),
            });
        });
        self.open_dialog(d, window, cx);
    }

    /// Refresh the cached community cards and ranked order only when their inputs changed, so
    /// scroll frames do O(1) work instead of re-parsing, folding and scanning the catalog.
    pub(super) fn prepare_community(&mut self, cx: &mut Context<Self>) -> bool {
        // the first draw asks for the cached list; until it says the service is on, nothing shows
        self.load_community(false, cx);
        if !self.community_enabled() {
            return false;
        }
        let cat_count = self.catalog.categories.len();
        let mod_count: usize = self.catalog.categories.iter().map(|c| c.mods.len()).sum();
        let cache_key = (
            self.preset_ui.community.list_rev,
            self.preset_ui.own_rev,
            cat_count,
            mod_count,
            crate::i18n::lang() as u8,
        );
        if self.preset_ui.community.cache_key != cache_key {
            let built = self.build_community_cache();
            self.preset_ui.community.cards = built;
            self.preset_ui.community.cache_key = cache_key;
            self.preset_ui.community.cache_rev = self.preset_ui.community.cache_rev.wrapping_add(1);
            self.preset_ui.inside_cache.retain(|k, _| !k.starts_with("comm:"));
        }
        let c = &mut self.preset_ui.community;
        let order_key = (c.cache_rev, c.query.clone(), c.sort.clone(), c.table.clone());
        if c.order_key != order_key {
            c.order = rank(&c.cards, &c.query, &c.sort, &c.table);
            c.order_key = order_key;
        }
        true
    }

    /// Build every community card once, with an O(1) catalog lookup for strip covers and taken state.
    fn build_community_cache(&self) -> Vec<Arc<CachedCommunityCard>> {
        let Some(list) = self.preset_ui.community.list.as_ref() else { return vec![] };
        let Some(arr) = list["presets"].as_array() else { return vec![] };
        let mut by_cat_name: HashMap<(&str, &str), &crate::data::ModCard> = HashMap::new();
        for cat in &self.catalog.categories {
            for m in &cat.mods {
                by_cat_name.insert((cat.id.as_str(), m.name.as_ref()), m);
            }
        }
        let own_by_id: HashMap<&str, &Value> = self.presets.iter().filter_map(|p| Some((p["id"].as_str()?, p))).collect();
        arr.iter()
            .enumerate()
            .map(|(raw_index, p)| {
                let mods = p["mods"].as_array();
                let mod_slice: &[Value] = mods.map_or(&[], Vec::as_slice);
                let n = mod_slice.len();
                let mut hay: Vec<String> = vec![
                    p["name"].as_str().unwrap_or("").to_string(),
                    p["about"].as_str().unwrap_or("").to_string(),
                    p["author"].as_str().unwrap_or("").to_string(),
                ];
                let mut slots: Vec<String> = vec![];
                let mut groups: Vec<(String, usize)> = vec![];
                let mut strip: Vec<StripTile> = Vec::with_capacity(STRIP.min(n));
                for m in mod_slice {
                    let is_cos = m["kind"].as_str() == Some("cosmetic");
                    let mname = m["name"].as_str().unwrap_or("");
                    let key = if is_cos {
                        let slot = m["slot"].as_str().unwrap_or("");
                        slots.push(slot.to_string());
                        let meta = cosmetic_meta(if slot.starts_with("item:") { "items" } else { slot });
                        hay.push(meta.0);
                        if strip.len() < STRIP {
                            strip.push(StripTile::Look { item: mname.to_string(), glyph: meta.1 });
                        }
                        look_group(slot)
                    } else {
                        let cat = m["categoryId"].as_str().filter(|s| !s.is_empty()).unwrap_or("other");
                        hay.push(cat_name(cat, self.catalog.category(cat).map(|c| c.label.as_str())));
                        if strip.len() < STRIP {
                            let style = m["styleLabel"].as_str().filter(|s| !s.is_empty());
                            let preview = by_cat_name.get(&(cat, mname)).and_then(|x| {
                                style
                                    .and_then(|st| x.styles.iter().find(|s| s.label == st).and_then(|s| s.preview.clone()))
                                    .or_else(|| x.preview.clone())
                            });
                            strip.push(StripTile::Mod { preview, glyph: cat_icon(cat) });
                        }
                        cat.to_string()
                    };
                    hay.push(mname.to_string());
                    match groups.iter_mut().find(|(g, _)| *g == key) {
                        Some((_, c)) => *c += 1,
                        None => groups.push((key, 1)),
                    }
                }
                groups.sort_by_key(|a| std::cmp::Reverse(a.1));
                let chips: Vec<(String, &'static str, usize)> = groups
                    .into_iter()
                    .map(|(kind, c)| {
                        let (label, ic) = match kind.strip_prefix("cosmetic:") {
                            Some(slot) => cosmetic_meta(slot),
                            None => (cat_name(&kind, self.catalog.category(&kind).map(|x| x.label.as_str())), cat_icon(&kind)),
                        };
                        (label, ic, c)
                    })
                    .collect();
                let created = p["created"].as_u64().unwrap_or(0);
                let up = p["likes"].as_i64().unwrap_or(0);
                let down = p["dislikes"].as_i64().unwrap_or(0);
                let table = needs_table(&slots);
                let taken = p["taken"]["id"].as_str().and_then(|tid| own_by_id.get(tid)).map(|own| {
                    if !own["wanted"].is_null() {
                        "wanted".to_string()
                    } else if own["on"].as_str() == Some("active") {
                        "on".to_string()
                    } else {
                        "own".to_string()
                    }
                });
                Arc::new(CachedCommunityCard {
                    raw_index,
                    id: p["id"].as_str().unwrap_or("").to_string(),
                    name: p["name"].as_str().unwrap_or("").to_string(),
                    about: p["about"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                    author: p["author"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| L!("без имени")),
                    date: super::mod_window_info::fmt_date(created as f64),
                    mine: p["mine"].as_bool() == Some(true),
                    up,
                    down,
                    vote: p["vote"].as_i64().unwrap_or(0),
                    count: format!("{n} {}", plural(n as i64, "мод", "мода", "модов")),
                    table,
                    taken,
                    strip,
                    rest: n.saturating_sub(STRIP),
                    chips,
                    rank: Rankable {
                        up,
                        down,
                        created: format!("{created:012}"),
                        haystack: fold(&hay.join(" ")),
                        table,
                    },
                })
            })
            .collect()
    }

    /// CommunitySection.tsx header, account actions, intro, search/sort/table toolbar and error banner.
    pub(super) fn community_head_row(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.preset_ui.community.loading;
        let total = self.preset_ui.community.cards.len();
        let signed_in = self.community_signed_in();
        let can_vote = !signed_in || self.community_can_publish();
        let user = self.account.as_ref().and_then(|a| a.name.clone()).unwrap_or_else(|| L!("ты"));
        let error = self.preset_ui.community.error.clone();
        let query_has = !self.preset_ui.community.query.is_empty();
        let search_focused = self.preset_ui.community_input.as_ref().is_some_and(|i| i.read(cx).is_focused(window));

        let sort_value = self.preset_ui.community.sort.clone();
        let table_value = self.preset_ui.community.table.clone();
        let sort_dd = self.dropdown(
            "communitySort", "sort", &sort_value, None, None,
            vec![
                Choice { value: "top".into(), label: L!("Лучшие по оценке") },
                Choice { value: "liked".into(), label: L!("Больше всего лайков") },
                Choice { value: "new".into(), label: L!("Новые") },
            ],
            |this, v, cx| { this.preset_ui.community.sort = v; this.preset_ui.community.shown = PAGE; cx.notify(); },
            cx,
        );
        let table_dd = self.dropdown(
            "communityTable", "table_chart", &table_value, None, None,
            vec![
                Choice { value: "all".into(), label: L!("Все пресеты") },
                Choice { value: "files".into(), label: L!("Без items_game") },
                Choice { value: "table".into(), label: L!("С items_game") },
            ],
            |this, v, cx| { this.preset_ui.community.table = v; this.preset_ui.community.shown = PAGE; cx.notify(); },
            cx,
        );

        let user_tip = if can_vote {
            L!("Ты вошёл через Discord: можно оценивать и публиковать")
        } else {
            L!("Аккаунт Discord слишком новый: оценивать и публиковать можно с аккаунта старше двух недель")
        };

        div()
            .mt(px(12.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .mb(px(4.))
                    // catalog.css .group-title + presets.css .community-head
                    .child(div().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).text_color(primary()).child(L!("Пресеты сообщества")))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(if loading { L!("обновляется…") } else { total.to_string() }))
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .when(signed_in, |d| {
                                d.child(
                                    div()
                                        .id("communityUser")
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .text_size(px(12.5))
                                        .text_color(muted())
                                        .tooltip(tip(user_tip.clone()))
                                        .child(icon("person", 15.).text_color(primary()))
                                        .child(user.clone()),
                                )
                            })
                            .when(!signed_in, |d| {
                                d.child(
                                    btn("communitySignIn", Btn::Plain, Size::Sm, Some("login"), L!("Войти через Discord"))
                                        .tooltip(tip(L!("Чтобы ставить лайки и публиковать свои пресеты. Смотреть и устанавливать можно и без входа")))
                                        .on_click(cx.listener(|this, _, _, cx| this.ensure_signed_in(cx, |_, _, _| {}))),
                                )
                            })
                            .child(
                                div()
                                    .id("communityRefresh")
                                    .size(px(26.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .text_color(muted())
                                    .tooltip(tip(L!("Обновить список")))
                                    .when(loading, |d| d.opacity(0.45))
                                    .when(!loading, |d| {
                                        d.cursor_pointer()
                                            .hover(|s| s.text_color(text())).lit(surface(), None)
                                            .on_click(cx.listener(|this, _, _, cx| this.load_community(true, cx)))
                                    })
                                    .child(icon("refresh", 16.)),
                            ),
                    ),
            )
            .child(div().text_size(px(12.5)).text_color(muted()).mb(px(12.)).child(L!("Пресеты, которые опубликовали другие игроки. Свой можно опубликовать из меню его карточки (правая кнопка мыши).")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .flex_wrap()
                    .mb(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .max_w(px(460.))
                            .h(px(32.))
                            .px_3()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .rounded_full()
                            .bg(surface())
                            .border_1()
                            .border_color(if search_focused { primary() } else { border() })
                            .child(icon("search", 16.).text_color(faint()))
                            .children(self.preset_ui.community_input.clone())
                            .when(query_has, |d| {
                                d.child(
                                    div()
                                        .id("communitySearchClear")
                                        .cursor_pointer()
                                        .text_color(faint())
                                        .hover(|s| s.text_color(text()))
                                        .tooltip(tip(L!("Очистить")))
                                        .child(icon("close", 14.))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(inp) = &this.preset_ui.community_input {
                                                inp.update(cx, |i, cx| i.set_text("", cx));
                                            }
                                        })),
                                )
                            }),
                    )
                    .child(sort_dd)
                    .child(table_dd),
            )
            .when_some(error, |d, e| {
                d.child(div().flex().items_center().gap(px(7.)).mb(px(10.)).text_size(px(12.)).text_color(warning()).child(icon("cloud_off", 16.)).child(e))
            })
            .into_any_element()
    }

    /// CommunitySection.tsx empty state when search or list has zero cards.
    pub(super) fn community_empty_row(&self) -> AnyElement {
        let query_empty = self.preset_ui.community.query.is_empty();
        let loading = self.preset_ui.community.loading;
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .py(px(36.))
            .text_color(muted())
            .child(icon(if query_empty { "groups" } else { "search_off" }, 44.).text_color(faint()))
            .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).text_color(text()).child(
                if !query_empty { L!("Ничего не нашлось") } else if loading { L!("Загружаю…") } else { L!("Пока никто ничего не опубликовал") },
            ))
            .when(query_empty && !loading, |d| {
                d.child(div().max_w(px(460.)).text_size(px(TEXT_SM)).text_center().line_height(gpui::relative(1.5)).child(L!("Опубликуй свой пресет первым: правая кнопка мыши на карточке пресета → «Опубликовать в сообществе».")))
            })
            .into_any_element()
    }

    /// CommunitySection.tsx "Показать ещё" button with the remaining count beside it.
    pub(super) fn community_more_row(&self, rest: usize, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .justify_center()
            .child(
                btn("communityMore", Btn::Plain, Size::Md, None, L!("Показать ещё"))
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(rest.to_string()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.preset_ui.community.shown += PAGE;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// CommunitySection.tsx CommunityCard: drawn from the cached card, with lazy "Что внутри".
    pub(super) fn community_card_row(&mut self, card_ix: usize, avail_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(card) = self.preset_ui.community.cards.get(card_ix).cloned() else {
            return div().into_any_element();
        };
        let signed_in = self.community_signed_in();
        let can_vote = !signed_in || self.community_can_publish();
        let moderator = self.preset_ui.community.list.as_ref().is_some_and(|l| l["moderator"].as_bool() == Some(true));
        let on = card.taken.as_deref() == Some("on");
        let busy = self.preset_ui.community.take_busy.as_deref() == Some(card.id.as_str());
        let mine = card.mine;
        let id = card.id.clone();
        let raw_at = card.raw_index;

        let tiles: Vec<AnyElement> = card
            .strip
            .iter()
            .enumerate()
            .map(|(i, tile)| {
                let tile = self.strip_tile(tile, format!("cthumb-{id}-{i}"), cx);
                div()
                    .id(SharedString::from(format!("copen-{id}-{i}")))
                    .flex_none()
                    .rounded(px(RADIUS_XS))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_strip(false, raw_at, i, cx)))
                    .child(tile)
                    .into_any_element()
            })
            .collect();

        let chips: Vec<AnyElement> = card
            .chips
            .iter()
            .map(|(label, ic, c)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded_full()
                    .bg(bg_elev())
                    .border_1()
                    .border_color(border())
                    .text_size(px(11.5))
                    .text_color(muted())
                    .child(icon(ic, 13.).text_color(primary()))
                    .child(label.clone())
                    .child(div().font_weight(FontWeight::BOLD).text_color(text()).child(c.to_string()))
                    .into_any_element()
            })
            .collect();

        // CommunitySection.tsx: vote tooltips explain why voting is blocked when not ready
        let votes = card.up + card.down;
        let votes_tip = if votes > 0 {
            let pct = (rating(card.up, card.down) * 100.).round() as i64;
            L!("Рейтинг {0}% · голосов: {1}", pct, votes)
        } else {
            L!("Ещё никто не оценил")
        };
        let thumb_reason = if mine {
            Some(L!("Свой пресет оценить нельзя"))
        } else if !signed_in {
            Some(L!("Войди через Discord, чтобы оценивать"))
        } else if !can_vote {
            Some(L!("Аккаунт Discord слишком новый: оценивать и публиковать можно с аккаунта старше двух недель"))
        } else {
            None
        };

        let thumb = |glyph: &'static str, count: i64, active: bool, down: bool, what: &str, hint: String| {
            let col = if active { if down { danger() } else { primary() } } else { muted() };
            let bg = if active { if down { alpha(danger(), 0.14) } else { primary_dim() } } else { gpui::rgba(0x00000000) };
            let bd = if active { col } else { border() };
            div()
                .id(SharedString::from(format!("{what}-{id}")))
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(8.))
                .py(px(3.))
                .rounded_full()
                .border_1()
                .border_color(bd)
                .bg(bg)
                .text_size(px(12.))
                .text_color(col)
                .tooltip(tip(hint))
                .when(mine, |d| d.opacity(0.6))
                .when(!mine, |d| d.cursor_pointer().hover(|s| s.text_color(text())).lit(gpui::rgba(0), Some(border_strong())))
                .child(icon(glyph, 15.))
                .child(div().font_weight(FontWeight::BOLD).child(count.to_string()))
        };
        let up_id = id.clone();
        let up_btn = thumb("thumb_up", card.up, card.vote == 1, false, "like", thumb_reason.clone().unwrap_or_else(|| L!("Нравится")))
            .when(!mine, |d| d.on_click(cx.listener(move |this, _, _, cx| this.community_vote(up_id.clone(), 1, cx))));
        let down_id = id.clone();
        let down_btn = thumb("thumb_down", card.down, card.vote == -1, true, "dislike", thumb_reason.unwrap_or_else(|| L!("Не нравится")))
            .when(!mine, |d| d.on_click(cx.listener(move |this, _, _, cx| this.community_vote(down_id.clone(), -1, cx))));

        let action = if mine {
            let un_id = id.clone();
            btn(SharedString::from(format!("unpub-{id}")), Btn::Danger, Size::Sm, None, L!("Снять с публикации"))
                .on_click(cx.listener(move |this, _, window, cx| this.community_unpublish(un_id.clone(), false, window, cx)))
        } else {
            let label = if on { L!("Применён") } else if card.taken.as_deref() == Some("own") { L!("Применить") } else { L!("Установить") };
            let take_id = id.clone();
            btn(
                SharedString::from(format!("take-{id}")),
                if on { Btn::Plain } else { Btn::Primary },
                Size::Sm,
                if on || card.taken.as_deref() == Some("own") { None } else { Some("download") },
                label,
            )
            .when(busy || on, |d| d.opacity(0.45))
            .when(!busy && !on, |d| d.on_click(cx.listener(move |this, _, _, cx| this.community_take(take_id.clone(), cx))))
        };

        let raw_ix = card.raw_index;
        let inside_id = format!("comm:{id}");
        let inside = self.preset_inside_view(
            &inside_id,
            |this| {
                this.preset_ui
                    .community
                    .list
                    .as_ref()
                    .and_then(|l| l["presets"].as_array())
                    .and_then(|a| a.get(raw_ix))
                    .map(|p| (this.community_inside_entries(p), Value::Null))
                    .unwrap_or_default()
            },
            avail_w,
            cx,
        );

        let author_line = if card.date.is_empty() {
            card.author.clone()
        } else {
            format!("{} · {}", card.author, card.date)
        };

        // presets.css: .preset-card.community-card uses explicit child margins (4 / 6 / 12 / 10 / 10),
        // not a uniform flex gap, and active cards draw the same inset 3px bar as own presets.
        div()
            .id(SharedString::from(format!("community-{id}")))
            .enters(crate::motion::CardIn { dur_ms: 350., most: 0, ..self.cards_in() }, 0)
            .flex()
            .flex_col()
            .py(px(14.))
            .px(px(16.))
            .rounded(px(RADIUS_SM))
            .bg(surface())
            .border_1()
            .border_color(if on { primary() } else { border() })
            .when(!on, |d| d.lit(gpui::rgba(0), Some(border_strong())))
            .when(on, |d| {
                d.shadow(vec![gpui::BoxShadow { color: primary().into(), offset: gpui::point(px(3.), px(0.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().truncate().font_family(HEAD).text_size(px(TEXT_BASE)).font_weight(FontWeight::BOLD).child(card.name.clone()))
                    .when(on, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(primary_dim())
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(primary())
                                .child(icon("check_circle", 15.))
                                .child(L!("Выбран")),
                        )
                    })
                    // CommunitySection.tsx:99 .lib-tag.community-table (library.css + presets.css)
                    .when(card.table, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("ctable-{id}")))
                                .flex_none()
                                .px(px(9.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(alpha(primary(), 0.12))
                                .border_1()
                                .border_color(alpha(primary(), 0.28))
                                .font_family(mono())
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(primary())
                                .tooltip(tip(L!("Часть видов ставится через таблицу предметов игры (items_game): нужно разрешить её изменение")))
                                .child("items_game"),
                        )
                    })
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(card.count.clone()))
                    .child(
                        div()
                            .id(SharedString::from(format!("cvotes-{id}")))
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .tooltip(tip(votes_tip))
                            .child(up_btn)
                            .child(down_btn),
                    )
                    .child(action)
                    .when(moderator && !mine, |d| {
                        let hide_id = id.clone();
                        d.child(
                            btn(SharedString::from(format!("hide-{id}")), Btn::Ghost, Size::Sm, Some("visibility_off"), L!("Скрыть"))
                                .tooltip(tip(L!("Скрыть пресет из «Пресетов сообщества» как модератор")))
                                .on_click(cx.listener(move |this, _, window, cx| this.community_unpublish(hide_id.clone(), true, window, cx))),
                        )
                    }),
            )
            .child(
                div()
                    .mt(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(TEXT_XS))
                    .text_color(muted())
                    .child(icon("person", 14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(author_line)
                            .when(mine, |d| d.child(" · ").child(div().font_weight(FontWeight::BOLD).child(L!("твой")))),
                    ),
            )
            .when_some(card.about.clone(), |d, a| d.child(div().mt(px(6.)).text_size(px(12.5)).text_color(muted()).line_height(gpui::relative(1.5)).child(a)))
            .when(!tiles.is_empty(), |d| {
                d.child(div().mt(px(12.)).flex().flex_wrap().gap(px(6.)).children(tiles).when(card.rest > 0, |d| {
                    d.child(
                        div()
                            .w(px(62.))
                            .h(px(39.))
                            .flex_none()
                            .rounded(px(RADIUS_XS))
                            .border_1()
                            .border_dashed()
                            .border_color(border_strong())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted())
                            .child(format!("+{}", card.rest)),
                    )
                }))
            })
            .when(!chips.is_empty(), |d| d.child(div().mt(px(10.)).flex().flex_wrap().gap(px(6.)).children(chips)))
            .child(inside)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(up: i64, down: i64, created: &str, hay: &str, table: bool) -> Rankable {
        Rankable { up, down, created: created.into(), haystack: fold(hay), table }
    }

    #[test]
    fn rating_is_the_wilson_lower_bound() {
        assert_eq!(rating(0, 0), 0.);
        // one like, no dislikes rates below a hundred likes with three dislikes
        assert!(rating(1, 0) < rating(100, 3));
        assert!(rating(10, 0) > rating(1, 0));
    }

    #[test]
    fn fold_lower_cases_and_collapses() {
        assert_eq!(fold("  Пудж,   Arcana! "), "пудж arcana");
        assert_eq!(fold("Ёлка"), "елка");
        assert_eq!(fold("a---b"), "a b");
    }

    #[test]
    fn matches_needs_every_word() {
        assert!(matches("pudge arcana set", "pudge arcana"));
        assert!(!matches("pudge arcana", "pudge lina"));
        assert!(matches("anything", ""));
    }

    #[test]
    fn revote_and_next_vote_move_the_counts() {
        assert_eq!(next_vote(0, 1), 1);
        assert_eq!(next_vote(1, 1), 0);
        assert_eq!(next_vote(-1, 1), 1);
        assert_eq!(revote(5, 2, 0, 1), (6, 2));
        assert_eq!(revote(5, 2, 1, -1), (4, 3));
        assert_eq!(revote(0, 0, 1, 0), (0, 0));
    }

    #[test]
    fn needs_table_only_for_non_item_looks() {
        assert!(!needs_table(&["item:axe:head".into(), "announcer".into(), "mega_kills".into()]));
        assert!(needs_table(&["item:axe:head".into(), "weather".into()]));
        assert!(!needs_table(&[]));
    }

    #[test]
    fn rank_filters_and_orders() {
        let cards = vec![
            card(1, 0, "000000000003", "pudge arcana", false),
            card(100, 3, "000000000001", "lina set", true),
            card(50, 0, "000000000002", "pudge hook", false),
        ];
        // top: Wilson's lower bound puts 50 likes with no dislikes above 100 with 3
        let top = rank(&cards, "", "top", "all");
        assert_eq!(top[0], 2);
        assert!(rating(50, 0) > rating(100, 3));
        // search leaves only the pudge cards
        let found = rank(&cards, "pudge", "new", "all");
        assert_eq!(found, vec![0, 2]);
        // the table filter keeps only the one that needs it
        let tbl = rank(&cards, "", "new", "table");
        assert_eq!(tbl, vec![1]);
        // new: newest first
        let new = rank(&cards, "", "new", "all");
        assert_eq!(new, vec![0, 2, 1]);
    }
}
