//! The profile's badges (renderer/profile/badges.ts, Badge.tsx, ProfileBadges.tsx, EventBadge.tsx,
//! styles/badges.css, event-badges.css): one visual language, the category gives the icon, the tier
//! the material. The shields are svg files in assets/svg rendered as full-colour images (`img`) so
//! gradients, strokes and event art keep their colours (`svg()` in GPUI paints a monochrome mask).
//! The motion of badges.css is `badge_moving`: the glow breathes, a steel shield's sheen, a gold
//! one's embers, a legend's sparks and the icon's own move (hover in the shelf, always when won).
//! Only badges in the shelf and the won card move; the rest are still, as in the web. The flame
//! is a one-colour svg file (badge-flame) that GPUI turns as an `svg()`;
//! text cannot be rotated, so the sway, flip and swirl of the icons are shown as a swing, a dip
//! and a swell. The crown of the fourth tier is the icon font over the shield, as Badge.tsx draws it.

use std::time::Duration;

use gpui::{div, img, linear_color_stop, linear_gradient, prelude::*, px, svg, Animation, AnimationExt, AnyElement, AnyView, App, Context, FontWeight, Hsla, Rgba, SharedString, TimedTransformation, Transformation, Window};
use serde_json::Value;

use crate::feel::Lit;
use crate::i18n::number;
use crate::icons::{icon, icon_filled};
use crate::theme::*;
use crate::{L, Shell};

pub const FEATURED_MAX: usize = 3;
/// An event badge stands by the name under this prefix in the picked list (badges.ts EVENT_PIN).
pub const EVENT_PIN: &str = "event:";

/// badges.ts BADGES: the seven counted badges, their tiers and thresholds.
pub struct BadgeDef {
    pub id: &'static str,
    pub icon: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub source: &'static str,
    pub tiers: [(&'static str, u64); 4],
    pub what: &'static str,
    /// reach counts in millions and thousands (badges.ts big)
    pub big: bool,
}

pub const BADGES: &[BadgeDef] = &[
    BadgeDef {
        id: "tenure", icon: "calendar_month", name: "Стаж", about: "За то, сколько ты уже в сообществе каталога",
        source: "server", tiers: [("Новичок", 90), ("Свой", 180), ("Старожил", 365), ("Ветеран", 730)], what: "дней", big: false,
    },
    BadgeDef {
        id: "loved", icon: "favorite", name: "Любимчик публики", about: "За лайки на твоих модах",
        source: "server", tiers: [("Заметный", 25), ("Популярный", 100), ("Звезда", 500), ("Кумир", 2000)], what: "лайков", big: false,
    },
    BadgeDef {
        id: "author", icon: "edit", name: "Автор", about: "За моды, которые ты выложил в каталог",
        source: "server", tiers: [("Дебют", 1), ("Практик", 5), ("Известный", 15), ("Мастер", 50)], what: "модов", big: false,
    },
    BadgeDef {
        id: "reach", icon: "download", name: "Охват", about: "За скачивания твоих модов",
        source: "server", tiers: [("Тысяча", 1000), ("10 тысяч", 10_000), ("100 тысяч", 100_000), ("Миллион", 1_000_000)], what: "скачиваний", big: true,
    },
    BadgeDef {
        id: "presets", icon: "star", name: "Пресеты", about: "За пресеты, которыми ты поделился",
        source: "server", tiers: [("Первый пресет", 1), ("Сборщик", 5), ("Знаток", 15), ("Мастер", 30)], what: "пресетов", big: false,
    },
    BadgeDef {
        id: "collector", icon: "inventory_2", name: "Коллекционер", about: "За моды из каталога, которые стоят у тебя в игре",
        source: "app", tiers: [("Первые моды", 10), ("Своя полка", 50), ("Витрина", 150), ("Музей", 500)], what: "модов", big: false,
    },
    BadgeDef {
        id: "hours", icon: "hourglass_top", name: "Часы в Dota", about: "За часы в Dota с включёнными модами",
        source: "app", tiers: [("Разогрев", 10), ("Втянулся", 50), ("Заядлый", 200), ("Одержимый", 500)], what: "часов", big: false,
    },
];

/// badges.ts BadgeMetrics: null is a number the window cannot know yet.
#[derive(Default, Clone, Copy)]
pub struct BadgeMetrics {
    pub tenure_days: Option<f64>,
    pub likes: Option<f64>,
    pub authored: Option<f64>,
    pub downloads: Option<f64>,
    pub presets: Option<f64>,
    pub preset_likes: Option<f64>,
    pub installed: f64,
    pub hours: f64,
}

impl BadgeMetrics {
    fn value_of(&self, id: &str) -> Option<f64> {
        match id {
            "tenure" => self.tenure_days,
            "loved" => self.likes,
            "author" => self.authored,
            "reach" => self.downloads,
            "presets" => self.presets,
            "collector" => Some(self.installed),
            "hours" => Some(self.hours),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct BadgeState {
    pub def: &'static BadgeDef,
    /// 0 for not yet, 1 to 4
    pub tier: usize,
    pub value: Option<f64>,
    pub next: Option<u64>,
    pub progress: f32,
    pub raised: bool,
}

/// badges.ts tierFor: the tier a value reaches against thresholds, lowest first.
pub fn tier_for(value: f64, needs: &[u64]) -> usize {
    needs.iter().enumerate().filter(|(_, n)| value >= **n as f64).map(|(i, _)| i + 1).next_back().unwrap_or(0)
}

/// badges.ts badgeState; likes on presets lift the presets badge as far as publications would.
pub fn badge_state(def: &'static BadgeDef, m: &BadgeMetrics) -> BadgeState {
    let needs: Vec<u64> = def.tiers.iter().map(|(_, n)| *n).collect();
    let Some(value) = m.value_of(def.id) else {
        return BadgeState { def, tier: 0, value: None, next: Some(needs[0]), progress: 0., raised: false };
    };
    let mut tier = tier_for(value, &needs);
    if def.id == "presets" && let Some(pl) = m.preset_likes {
        tier = tier.max(tier_for(pl, &[u64::MAX, 25, 100, 500]));
    }
    let next = needs.get(tier).copied();
    let from = if tier > 0 { needs[tier - 1] } else { 0 };
    let progress = match next {
        None => 1.,
        Some(n) => ((value - from as f64) / (n - from) as f64).clamp(0., 1.) as f32,
    };
    BadgeState { def, tier, value: Some(value), next, progress, raised: false }
}

pub fn all_badges(m: &BadgeMetrics) -> Vec<BadgeState> {
    BADGES.iter().map(|d| badge_state(d, m)).collect()
}

/// badges.ts effectiveTier: a moderator's level above what the numbers reach.
pub fn effective_tier(computed: usize, level: Option<f64>) -> (usize, bool) {
    let set = level.filter(|l| l.is_finite()).map(|l| (l.floor() as i64).clamp(0, 4) as usize).unwrap_or(0);
    if set > computed { (set, true) } else { (computed, false) }
}

/// badges.ts withLevels, over the levels the service sends (`liked` is the likes badge there).
pub fn with_levels(states: Vec<BadgeState>, levels: Option<&Value>, kept: &std::collections::HashMap<String, usize>) -> Vec<BadgeState> {
    states
        .into_iter()
        .map(|mut s| {
            // a tier once reached stays until the service keeps badges (views/profile.ts kept)
            if let Some(k) = kept.get(s.def.id).copied() {
                let k = k.min(s.def.tiers.len());
                if k > s.tier {
                    s.tier = k;
                    s.next = s.def.tiers.get(s.tier).map(|(_, n)| *n);
                    if s.next.is_none() {
                        s.progress = 1.;
                    }
                }
            }
            let server_id = if s.def.id == "loved" { "liked" } else { s.def.id };
            let level = levels.and_then(|l| l[server_id].as_f64());
            let (tier, raised) = effective_tier(s.tier, level);
            if raised {
                let needs: Vec<u64> = s.def.tiers.iter().map(|(_, n)| *n).collect();
                s.tier = tier;
                s.raised = true;
                s.next = needs.get(tier).copied();
                s.progress = if s.next.is_none() { 1. } else { 0. };
            }
            s
        })
        .collect()
}

/// badges.ts featuredItems: up to three by the name, the picked while still held, else the highest.
pub fn featured_items(states: &[BadgeState], events: &[Value], picked: &[String]) -> Vec<FeaturedItem> {
    let mut chosen: Vec<FeaturedItem> = vec![];
    for id in picked {
        if let Some(eid) = id.strip_prefix(EVENT_PIN) {
            if let Some(e) = events.iter().find(|e| e["id"].as_str() == Some(eid)) {
                chosen.push(FeaturedItem::Event(e.clone()));
            }
        } else if let Some(s) = states.iter().find(|s| s.def.id == id && s.tier > 0) {
            chosen.push(FeaturedItem::Tier(*s));
        }
    }
    if !chosen.is_empty() {
        chosen.truncate(FEATURED_MAX);
        return chosen;
    }
    let mut earned: Vec<BadgeState> = states.iter().filter(|s| s.tier > 0).copied().collect();
    earned.sort_by_key(|a| std::cmp::Reverse(a.tier));
    earned.into_iter().take(FEATURED_MAX).map(FeaturedItem::Tier).collect()
}

#[derive(Clone)]
pub enum FeaturedItem {
    Tier(BadgeState),
    Event(Value),
}

impl FeaturedItem {
    pub fn id(&self) -> String {
        match self {
            FeaturedItem::Tier(s) => s.def.id.to_string(),
            FeaturedItem::Event(e) => format!("{EVENT_PIN}{}", e["id"].as_str().unwrap_or("")),
        }
    }
}

/// badges.ts togglePicked: three at most, the oldest pick gives way.
pub fn toggle_picked(picked: &[String], id: &str) -> Vec<String> {
    let rest: Vec<String> = picked.iter().filter(|x| x.as_str() != id).cloned().collect();
    if picked.iter().any(|x| x == id) {
        return rest;
    }
    let mut out = rest;
    out.push(id.to_string());
    out.split_off(out.len().saturating_sub(FEATURED_MAX))
}

/// badges.ts risen: tiers up since the page last looked; the first look only remembers.
pub fn risen(states: &[BadgeState], seen: Option<&std::collections::HashMap<String, usize>>) -> Vec<&'static str> {
    let Some(seen) = seen else { return vec![] };
    states.iter().filter(|s| s.tier > seen.get(s.def.id).copied().unwrap_or(0)).map(|s| s.def.id).collect()
}

/// badges.ts remember: the highest tier each badge has reached, never lowered.
pub fn remember(states: &[BadgeState], seen: Option<&std::collections::HashMap<String, usize>>) -> std::collections::HashMap<String, usize> {
    let mut out = seen.cloned().unwrap_or_default();
    for s in states {
        let e = out.entry(s.def.id.to_string()).or_insert(0);
        *e = (*e).max(s.tier);
    }
    out
}

/// Where the web window keeps these in localStorage (views/profile.ts SEEN_KEY, PINNED_KEY); the
/// GPUI window cannot read Electron's storage, so they live in a file of the user data.
fn memory_file() -> std::path::PathBuf {
    crate::data::real_user_data().join("profile-badges.json")
}

/// The remembered tiers (None before the first look) and the badges picked to stand by the name.
pub fn parse_memory(v: &Value) -> (Option<std::collections::HashMap<String, usize>>, Vec<String>) {
    let seen = v["seen"].as_object().map(|o| o.iter().filter_map(|(k, t)| Some((k.clone(), t.as_u64()? as usize))).collect());
    let pinned = v["pinned"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    (seen, pinned)
}

pub fn load_memory() -> (Option<std::collections::HashMap<String, usize>>, Vec<String>) {
    let v: Value = std::fs::read_to_string(memory_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    parse_memory(&v)
}

/// Written whenever either changes; a failed write only means the next look remembers again.
pub fn save_memory(seen: Option<&std::collections::HashMap<String, usize>>, pinned: &[String]) {
    let v = serde_json::json!({ "seen": seen, "pinned": pinned });
    if let Err(e) = std::fs::write(memory_file(), v.to_string()) {
        log::warn!("profile-badges.json: {e}");
    }
}

/// badges.ts ROMAN and TIER_NAME.
pub const ROMAN: [&str; 7] = ["", "I", "II", "III", "IV", "V", "VI"];
pub fn tier_name(tier: usize) -> String {
    match tier {
        1 => L!("Сталь"),
        2 => L!("Сияние"),
        3 => L!("Золото"),
        4 => L!("Легенда"),
        _ => String::new(),
    }
}

pub fn tier_label(s: &BadgeState) -> String {
    if s.tier == 0 { L!("Не получен") } else { format!("{} · {}", ROMAN[s.tier.min(6)], tier_name(s.tier)) }
}

pub fn tier_title(s: &BadgeState) -> String {
    if s.tier == 0 { L!(s.def.name) } else { L!(s.def.tiers[s.tier - 1].0) }
}

/// What an event or award says when the service sent no text of its own, by what it is.
pub fn event_about(e: &Value) -> String {
    if let Some(a) = e["about"].as_str().filter(|a| !a.trim().is_empty()) {
        return a.to_string();
    }
    L!(event_about_ru(e))
}

fn event_about_ru(e: &Value) -> &'static str {
    match (e["id"].as_str().unwrap_or(""), e["kind"].as_str()) {
        ("verified", _) => "Команда каталога подтвердила, что ты настоящий автор",
        ("hall-of-fame", _) => "За самый заметный вклад в сообщество",
        (_, Some("award")) => "Награда от команды каталога",
        _ => "Память об ивенте, в котором ты участвовал",
    }
}

/// The number a badge stands at and what is left to the next tier, for its card and its tooltip.
pub fn progress_line(s: &BadgeState) -> String {
    match s.value {
        None => {
            if s.def.source == "hand" {
                L!("Выдают модераторы")
            } else {
                L!("Сервер каталога пока не считает")
            }
        }
        Some(v) => match s.def.tiers.get(s.tier) {
            Some((label, need)) if s.next.is_some() => {
                L!("{0} из {1} {2} · дальше «{3}»", badge_count(s.def, v), badge_count(s.def, *need as f64), L!(s.def.what), L!(label))
            }
            _ => L!("{0} {1} · выше некуда", badge_count(s.def, v), L!(s.def.what)),
        },
    }
}

/// ProfileBadges.tsx's hover card of a badge by the name: what it is, its tier and the way on.
struct BadgeTip {
    title: String,
    tier: String,
    about: String,
    line: String,
    progress: Option<f32>,
}

impl gpui::Render for BadgeTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(FONT)
            .w(px(260.))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .rounded(px(RADIUS_SM))
            .bg(surface_solid())
            .border_1()
            .border_color(border_strong())
            .text_size(px(TEXT_XS))
            .line_height(gpui::relative(1.4))
            .text_color(muted())
            .shadow(vec![shadow_of(shadow_ink(0.5), 0., 6., 18.)])
            .child(
                div().flex().items_baseline().gap(px(8.)).flex_wrap()
                    .child(div().text_size(px(TEXT_SM)).font_weight(FontWeight::BOLD).text_color(text()).child(self.title.clone()))
                    .when(!self.tier.is_empty(), |d| d.child(div().child(self.tier.clone()))),
            )
            .child(div().child(self.about.clone()))
            .when(!self.line.is_empty(), |d| d.child(div().child(self.line.clone())))
            .when_some(self.progress, |d, p| {
                d.child(
                    div().mt(px(3.)).h(px(4.)).rounded(px(2.)).bg(surface_hover()).overflow_hidden().child(
                        div().h_full().rounded(px(2.)).w(gpui::relative(p)).bg(linear_gradient(
                            90.,
                            linear_color_stop(gpui::rgb(0xf2a417), 0.),
                            linear_color_stop(gpui::rgb(0xa64dff), 1.),
                        )),
                    ),
                )
            })
    }
}

fn tip_of(item: &FeaturedItem) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (title, tier, about, line, progress) = match item {
        FeaturedItem::Tier(s) => (
            tier_title(s),
            tier_label(s),
            L!(s.def.about),
            progress_line(s),
            (s.value.is_some() && s.next.is_some()).then_some(s.progress),
        ),
        FeaturedItem::Event(e) => (award_title(e), String::new(), event_about(e), stamp_date(e["at"].as_f64().unwrap_or(0.)), None),
    };
    move |_window, cx| cx.new(|_| BadgeTip { title: title.clone(), tier: tier.clone(), about: about.clone(), line: line.clone(), progress }).into()
}

/// badges.ts plain/big: a number as people read it.
pub fn badge_count(def: &BadgeDef, n: f64) -> String {
    if def.big {
        if n >= 1_000_000. {
            return L!("{0} млн", format!("{:.1}", n / 1_000_000.).trim_end_matches(".0"));
        }
        if n >= 1000. {
            return L!("{0} тыс.", format!("{:.1}", n / 1000.).trim_end_matches(".0"));
        }
    }
    if def.id == "hours" && n > 0. && n < 10. {
        return format!("{n:.1}");
    }
    number(n.round() as i64)
}

/// badges.ts splitAwards: the service's own awards apart from the events.
pub fn split_awards(events: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let awards = events.iter().filter(|e| e["kind"].as_str() == Some("award")).cloned().collect();
    let rest = events.iter().filter(|e| e["kind"].as_str() != Some("award")).cloned().collect();
    (awards, rest)
}

/// badges.ts awardTitle: "Зал славы · Легенда".
pub fn award_title(e: &Value) -> String {
    let name = e["name"].as_str().unwrap_or("");
    match e["tierName"].as_str() {
        Some(t) if !t.is_empty() => format!("{name} · {t}"),
        _ => name.to_string(),
    }
}

/// server.ts stampDate: seconds or milliseconds since 1970, either way.
pub fn stamp_date(n: f64) -> String {
    if !n.is_finite() || n <= 0. {
        return String::new();
    }
    let ms = if n < 1e11 { n * 1000. } else { n };
    super::mod_window_info::fmt_date(ms / 1000.)
}

/// The materials of badges.css, the same in every theme as a medal is.
fn tier_colour(tier: usize) -> Rgba {
    match tier {
        2 => gpui::rgb(0x2f8cff),
        3 => gpui::rgb(0xf2a417),
        4 => gpui::rgb(0xa64dff),
        _ => gpui::rgb(0x8c96a3),
    }
}

/// Badge.tsx: the shield of the tier's material with the category's icon on it. Drawn with `img`
/// rather than `svg()` because GPUI's `svg()` rasterizes an alpha mask in one colour and paints
/// nothing when `text_color` is unset, whereas `img` rasterizes the full-colour SVG via resvg.
pub fn badge(icon_name: &str, tier: usize, size: f32) -> gpui::Div {
    badge_view(icon_name, tier, size, true)
}

/// Same as `badge`, with `crown: false` for `.profile-featured` (badges.css hides the crown by the name).
pub fn badge_view(icon_name: &str, tier: usize, size: f32, crown: bool) -> gpui::Div {
    badge_moving(icon_name, tier, size, crown, None)
}

/// How a badge moves (badges.css): `.bdg-motion` in the shelf, `.bdg-live` when won. Without it a
/// badge is still, as in lists. `glyph` is whether its icon moves too (on hover in the shelf).
#[derive(Clone)]
pub struct Live {
    pub id: SharedString,
    pub glyph: bool,
}

/// A repeating animation drawn at most thirty times a second; it asks for frames only while the
/// element it wraps is on screen, so a window with no moving badge is not redrawn for them.
fn looping(secs: f32) -> Animation {
    Animation::new(Duration::from_secs_f32(secs)).repeat().with_max_fps(30.)
}

/// Linear keyframes: `keys` are (time 0..1, value) in order.
fn keyframes(keys: &[(f32, f32)], k: f32) -> f32 {
    for w in keys.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if k <= t1 {
            return if t1 > t0 { v0 + (v1 - v0) * ((k - t0) / (t1 - t0)).clamp(0., 1.) } else { v1 };
        }
    }
    keys.last().map_or(0., |k| k.1)
}

/// event-badges.css evbFlicker: the candle's glow, irregular.
const FLICKER: [(f32, f32); 11] = [(0., 1.), (0.07, 0.78), (0.13, 0.96), (0.24, 0.6), (0.31, 1.), (0.47, 0.85), (0.52, 1.), (0.68, 0.72), (0.74, 0.98), (0.89, 0.82), (1., 1.)];

/// badges.css bdgBreathe: the glow dims to .45 half way through.
fn breathe(k: f32) -> f32 {
    keyframes(&[(0., 1.), (0.5, 0.45), (1., 1.)], k)
}

/// badges.css .m-* and its keyframes: the icon's (scale, lift in px, sideways in px, opacity) at
/// `k` of its turn. Text cannot be turned in GPUI, so a turn becomes what the eye reads of it: the
/// quill's sway a swing to the side, the hourglass's flip a dip and return, the star's twirl a swell.
fn glyph_pose(icon_name: &str, k: f32) -> (f32, f32, f32, f32) {
    let up = 1. - (2. * k - 1.).abs();
    match icon_name {
        // bdgBeat
        "favorite" => (keyframes(&[(0., 1.), (0.15, 1.18), (0.3, 1.04), (0.45, 1.14), (0.6, 1.), (1., 1.)], k), 0., 0., 1.),
        // bdgSway: the nib swings out and back, rising a little
        "edit" => (1., -2. * up, -3. * up, 1.),
        // bdgHop: up, then a small lurch to each side on landing
        "inventory_2" => (1., keyframes(&[(0., 0.), (0.3, -5.), (0.6, 0.), (1., 0.)], k), keyframes(&[(0., 0.), (0.3, -1.), (0.6, 1.), (0.8, 0.), (1., 0.)], k), 1.),
        // bdgTick: steps(2)
        "calendar_month" => (1., if k < 0.5 { 0. } else { -2. }, 0., 1.),
        // bdgTwinkle
        "star" => (1. + 0.15 * up, 0., 0., 0.82 + 0.18 * up),
        // bdgDrop
        "download" => (1., keyframes(&[(0., -4.), (0.6, 2.), (1., 2.)], k), 0., keyframes(&[(0., 0.4), (0.6, 1.), (1., 1.)], k)),
        // bdgFlip: at 40 to 60% the glass turns over, here it narrows to nothing and opens again
        "hourglass_top" => {
            let dip = keyframes(&[(0., 0.), (0.4, 0.), (0.5, 1.), (0.6, 0.), (1., 0.)], k);
            (1. - 0.45 * dip, 0., 0., 1. - 0.5 * dip)
        }
        _ => (1., 0., 0., 1.),
    }
}

fn glyph_moves(icon_name: &str) -> bool {
    matches!(icon_name, "favorite" | "edit" | "inventory_2" | "calendar_month" | "star" | "download" | "hourglass_top")
}

fn glyph_secs(icon_name: &str) -> f32 {
    match icon_name {
        "favorite" => 1.1,
        "edit" => 2.4,
        "inventory_2" => 1.6,
        "calendar_month" => 2.0,
        "star" => 2.0,
        "download" => 1.4,
        "hourglass_top" => 3.0,
        _ => 3.0,
    }
}

fn child_id(live: &Live, part: &str) -> SharedString {
    SharedString::from(format!("{}-{part}", live.id))
}

/// badge_view with the motion of badges.css: the glow breathes, the sheen crosses a steel shield,
/// embers rise from a gold one, sparks circle a legend, and the icon moves its own way.
pub fn badge_moving(icon_name: &str, tier: usize, size: f32, crown: bool, live: Option<Live>) -> gpui::Div {
    let live = live.filter(|_| tier > 0);
    let t = tier.clamp(1, 4);
    let file = if tier == 0 { "badge-locked.svg" } else { ["badge-t1.svg", "badge-t2.svg", "badge-t3.svg", "badge-t4.svg"][t - 1] };
    let glow = tier_colour(t);
    let shield = img(file).absolute().top(px(0.)).left(px(0.)).size(px(size));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when(tier > 0 && t >= 2, |d| {
            let pad = if t == 4 { -size * 0.22 } else { -size * 0.16 };
            let halo = div()
                .absolute()
                .inset(px(pad))
                .rounded_full()
                .shadow(vec![shadow_of(alpha(glow, if t == 4 { 0.55 } else { 0.42 }), 0., 0., size * 0.45)]);
            match &live {
                // the soft backdrop of the web's .bdg-back; the flame itself turns below
                Some(l) => {
                    let secs = [0., 0., 3., 2.4, 2.5][t];
                    d.child(halo.with_animation(child_id(l, "glow"), looping(secs), |h, k| h.opacity(breathe(k))))
                }
                None => d.child(halo),
            }
        })
        // the radiance leaves its shield as a wave of the shield's own shape
        .when_some(live.as_ref().filter(|_| t == 2), |d, l| d.child(wave(size, l)))
        // badges.css .bdg-back of the legend: the violet flame (and a pink tongue) turning every 5 s
        .when(tier > 0 && t == 4, |d| {
            d.child(turning("badge-flame.svg", size, 0.25, alpha(gpui::rgb(0xa64dff), 0.8), 5., live.as_ref()))
                .child(turning("badge-flame2.svg", size, 0.25, alpha(gpui::rgb(0xff5cc8), 0.55), 5., live.as_ref()))
        })
        .child(shield)
        .when_some(live.as_ref().filter(|_| t == 1), |d, l| d.child(sheen(size, l)))
        .when_some(live.as_ref().filter(|_| t == 3), |d, l| d.child(embers(size, l)))
        .child(div().relative().child(glyph(icon_name, size, tier, live.as_ref())))
        .when(tier == 4 && crown, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(-size * 0.26))
                    .left(px(size * 0.5 - size * 0.17))
                    .child(icon_filled("crown", size * 0.34).text_color(gpui::rgb(0xffd86b))),
            )
        })
        // badges.css .bdg-orbit: three sparks around the legend shield
        .when(tier == 4 && crown && size >= 34., |d| d.child(orbit(size, live.as_ref())))
        .when(tier == 0, |d| d.opacity(0.65))
}

/// A one-colour svg turning once in `secs` (GPUI turns an `svg()`, never an `img`, so what must
/// turn is a mask painted in `colour`); still when the badge is not live. `inset` is how far past
/// the shield it reaches, as a share of the size.
fn turning(path: &'static str, size: f32, inset: f32, colour: Rgba, secs: f32, live: Option<&Live>) -> AnyElement {
    let layer = svg()
        .path(path)
        .absolute()
        .top(px(-size * inset))
        .left(px(-size * inset))
        .size(px(size * (1. + 2. * inset)))
        .text_color(Hsla::from(colour));
    match live {
        Some(_) => layer.with_timed_transformation(TimedTransformation::rotation(Duration::from_secs_f32(secs), Transformation::default()).with_max_fps(30.)).into_any_element(),
        None => layer.into_any_element(),
    }
}

/// The category's icon on the shield; it moves while `live.glyph` says so.
fn glyph(icon_name: &str, size: f32, tier: usize, live: Option<&Live>) -> AnyElement {
    let base = size * 0.42;
    let still = || icon_filled(icon_name, base).text_color(white()).when(tier == 0, |d| d.opacity(0.6));
    let Some(l) = live.filter(|l| l.glyph && glyph_moves(icon_name)) else {
        return still().into_any_element();
    };
    let name = icon_name.to_string();
    div()
        .relative()
        .with_animation(child_id(l, "glyph"), looping(glyph_secs(icon_name)), move |d, k| {
            let (scale, lift, side, op) = glyph_pose(&name, k);
            d.top(px(lift)).left(px(side)).opacity(op).child(icon_filled(&name, base * scale).text_color(white()))
        })
        .into_any_element()
}

/// The outline of the shield files (badge-t1.svg to badge-t4.svg), in shares of the size.
fn shield() -> Vec<(f32, f32)> {
    let mut out = vec![(0.5, 0.04), (0.88, 0.18)];
    let mut bend = |p: [(f32, f32); 4]| {
        out.extend((0..=12).map(|i| {
            let t = i as f32 / 12.;
            let u = 1. - t;
            let at = |f: fn((f32, f32)) -> f32| u * u * u * f(p[0]) + 3. * u * u * t * f(p[1]) + 3. * u * t * t * f(p[2]) + t * t * t * f(p[3]);
            (at(|p| p.0), at(|p| p.1))
        }))
    };
    bend([(0.88, 0.52), (0.88, 0.74), (0.70, 0.90), (0.50, 0.97)]);
    bend([(0.50, 0.97), (0.30, 0.90), (0.12, 0.74), (0.12, 0.52)]);
    out.push((0.12, 0.18));
    out
}

/// The part of `shape`, which has no hollows, between two upright lines.
fn between(shape: &[(f32, f32)], from: f32, to: f32) -> Vec<(f32, f32)> {
    let cut = |shape: &[(f32, f32)], x: f32, keep: fn(f32, f32) -> bool| {
        let mut out = vec![];
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            if keep(a.0, x) {
                out.push(a);
            }
            if keep(a.0, x) != keep(b.0, x) {
                out.push((x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)));
            }
        }
        out
    };
    cut(&cut(shape, from, |x, at| x >= at), to, |x, at| x <= at)
}

/// A pale band across the steel shield every 4.5 s, resting for the first 62%. GPUI cuts what
/// overflows to a rectangle, which let the band out past the shield's corners, so it is cut to the
/// shield here: two halves, each with the light it has at its own edges.
fn sheen(size: f32, l: &Live) -> AnyElement {
    const HALF: f32 = 0.16;
    div()
        .absolute()
        .inset_0()
        .with_animation(child_id(l, "sheen"), looping(4.5), move |d, k| {
            let p = crate::motion::ease_in_out(((k - 0.62) / 0.38).clamp(0., 1.));
            let mid = 0.12 - HALF + (0.76 + 2. * HALF) * p;
            d.when(p > 0. && p < 1., |d| {
                d.child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |b, _, window, _| {
                            let shape = shield();
                            for (from, to) in [(mid - HALF, mid), (mid, mid + HALF)] {
                                let part = between(&shape, from, to);
                                let (Some(x0), Some(x1)) = (part.iter().map(|p| p.0).reduce(f32::min), part.iter().map(|p| p.0).reduce(f32::max)) else { continue };
                                let light = |x: f32| alpha(white(), 0.55 * (1. - (x - mid).abs() / HALF).clamp(0., 1.));
                                let mut path = gpui::PathBuilder::fill();
                                path.add_polygon(&part.iter().map(|p| b.origin + gpui::point(px(size * p.0), px(size * p.1))).collect::<Vec<_>>(), true);
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, linear_gradient(90., linear_color_stop(light(x0), 0.), linear_color_stop(light(x1), 1.)));
                                }
                            }
                        },
                    )
                    .size_full(),
                )
            })
        })
        .into_any_element()
}

/// The radiance of the second tier: its own outline goes out from the shield and fades, every 3 s.
fn wave(size: f32, l: &Live) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .with_animation(child_id(l, "wave"), looping(3.), move |d, k| {
            let far = 1. + 0.26 * crate::motion::ease_out(k);
            let seen = 0.6 * (k / 0.12).min(1.) * (1. - k) * (1. - k);
            d.child(
                gpui::canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        let at = |p: &(f32, f32)| b.origin + gpui::point(px(size * (0.5 + (p.0 - 0.5) * far)), px(size * (0.5 + (p.1 - 0.5) * far)));
                        let mut path = gpui::PathBuilder::stroke(px(1.5));
                        path.add_polygon(&shield().iter().map(at).collect::<Vec<_>>(), true);
                        if let Ok(path) = path.build() {
                            window.paint_path(path, alpha(gpui::rgb(0x9fe0ff), seen));
                        }
                    },
                )
                .size_full(),
            )
        })
        .into_any_element()
}

/// badges.css .bdg-ember: five sparks rising off a gold shield, each a little later than the last.
fn embers(size: f32, l: &Live) -> AnyElement {
    const AT: [f32; 5] = [18., 36., 55., 72., 84.];
    div()
        .absolute()
        .inset_0()
        .with_animation(child_id(l, "embers"), looping(2.2), move |d, k| {
            d.children(AT.iter().enumerate().map(|(i, x)| {
                let p = (k - i as f32 * 0.42 / 2.2).rem_euclid(1.);
                let dot = 4. * (1. - 0.7 * p);
                let drift = if i % 2 == 1 { 6. } else { -6. } * p;
                let op = if p < 0.15 { p / 0.15 } else { 1. - (p - 0.15) / 0.85 };
                div()
                    .absolute()
                    .left(px(size * x / 100. + drift))
                    .top(px(size * 0.88 - 4. - size * 1.05 * p))
                    .size(px(dot))
                    .rounded_full()
                    .bg(gpui::rgb(0xffd27a))
                    .shadow(vec![shadow_of(gpui::rgb(0xff9d2e), 0., 0., 6.)])
                    .opacity(op)
            }))
        })
        .into_any_element()
}

/// The three sparks of the legend tier: still where they sit in the svg, or turning every 6 s.
fn orbit(size: f32, live: Option<&Live>) -> AnyElement {
    let spark = (size * 0.09).clamp(3., 5.);
    // (radius, angle) of each spark from the shield's centre, as badges.css places them
    const AT: [(f32, f32); 3] = [(0.66, -90.), (0.77, 133.), (0.77, 41.)];
    let dots = move |turn: f32| {
        AT.iter().map(move |(r, deg)| {
            let a = deg.to_radians() + turn * std::f32::consts::TAU;
            div()
                .absolute()
                .left(px(size * 0.5 + size * r * a.cos() - spark / 2.))
                .top(px(size * 0.5 + size * r * a.sin() - spark / 2.))
                .size(px(spark))
                .rounded_full()
                .bg(gpui::rgb(0xf6d8ff))
                .shadow(vec![shadow_of(gpui::rgb(0xc77dff), 0., 0., 8.)])
        })
    };
    let layer = div().absolute().inset_0();
    match live {
        Some(l) => layer.with_animation(child_id(l, "orbit"), looping(6.), move |d, k| d.children(dots(k))).into_any_element(),
        None => layer.children(dots(0.)).into_any_element(),
    }
}

/// badges.css bdgUnlock: a badge just won grows from small, a little past its size, and settles.
fn won_badge(icon_name: &'static str, tier: usize) -> AnyElement {
    let live = Live { id: SharedString::from(format!("won-badge-{icon_name}")), glyph: true };
    div()
        .size(px(56.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .with_animation(SharedString::from(format!("won-unlock-{icon_name}")), Animation::new(Duration::from_millis(1000)).with_easing(gpui::ease_out_quint()), move |d, k| {
            let scale = keyframes(&[(0., 0.6), (0.6, 1.15), (1., 1.)], k);
            d.child(badge_moving(icon_name, tier, 56. * scale, true, Some(live.clone())))
        })
        .into_any_element()
}

/// EventBadge.tsx: an event's own art where event-art.tsx has it, else the generic shield.
/// An own art's glow flickers as the candle does (event-badges.css evbFlicker); the bats, wisps
/// and the hover sheen are inside the svg and stay still.
pub fn event_badge(e: &Value, size: f32) -> gpui::Div {
    let id = e["id"].as_str().unwrap_or("");
    let award = e["kind"].as_str() == Some("award");
    let own = match id {
        "halloween-2026" => Some(("evb-season.svg", gpui::rgb(0xff7a1a), 0.45)),
        "verified" => Some(("evb-verified.svg", gpui::rgb(0x46a0ff), 0.50)),
        // the generic event shield: cold blue glow, its icon drawn over the art
        _ if !award => Some(("evb-season2.svg", gpui::rgb(0x6cc4ff), 0.42)),
        "hall-of-fame" => Some(("evb-fame.svg", gpui::rgb(0xffc83c), 0.55)),
        _ => None,
    };
    let drawn = matches!(id, "halloween-2026" | "verified" | "hall-of-fame");
    let file = own.map(|(f, _, _)| f).unwrap_or(if award { "evb-award.svg" } else { "evb-season2.svg" });
    let glyph = e["icon"].as_str().filter(|s| !s.is_empty()).unwrap_or(if award { "workspace_premium" } else { "celebration" });
    let tier = super::profile::json_u64(&e["tier"]) as usize;
    let tier_name = e["tierName"].as_str().unwrap_or("");
    let edge = if award { gpui::rgb(0xffd966) } else { gpui::rgb(0xf7a8ff) };
    let foot = if award { gpui::rgb(0x5b3a06) } else { gpui::rgb(0x5b1a6b) };
    let flicker_id = SharedString::from(format!("evb-{id}-{size}"));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when_some(own, |d, (_, glow, op)| {
            d.child(
                div()
                    .absolute()
                    .inset(px(-size * 0.08))
                    .rounded_full()
                    .shadow(vec![shadow_of(alpha(glow, op), 0., 0., size * 0.24)])
                    .with_animation(flicker_id, looping(3.7), |h, k| h.opacity(keyframes(&FLICKER, k))),
            )
        })
        .child(img(file).absolute().top(px(0.)).left(px(0.)).size(px(size)))
        .when(!drawn, |d| d.child(div().relative().child(icon_filled(glyph, size * 0.42).text_color(white()))))
        .when(tier > 0 && !tier_name.is_empty() && size > 30., |d| {
            d.child(
                div()
                    .absolute()
                    .bottom(px(-size * 0.06))
                    .left(px(size * 0.5 - size * 0.17))
                    .min_w(px(size * 0.34))
                    .px(px(size * 0.06))
                    .rounded_full()
                    // a plaque in the tier's light metal with the numeral in its dark ink, so it
                    // reads as a number rather than a dark round button
                    .bg(edge)
                    .border_1()
                    .border_color(foot)
                    .text_size(px(size * 0.24))
                    .line_height(px(size * 0.3))
                    .font_family("Georgia")
                    .font_weight(FontWeight::BOLD)
                    .text_color(foot)
                    .text_center()
                    .child(ROMAN[tier.min(6)].to_string()),
            )
        })
}

/// ProfileBadges.tsx FeaturedBadges: the three by the name, still; no crown on tier IV (badges.css).
/// Returns None when empty so the caller does not add a phantom flex gap.
pub fn featured_row(featured: &[FeaturedItem], badge_size: f32, event_size: f32) -> Option<gpui::Div> {
    if featured.is_empty() {
        return None;
    }
    Some(div().flex().items_center().gap(px(4.)).children(featured.iter().map(|f| {
        let shown = match f {
            FeaturedItem::Tier(s) => badge_view(s.def.icon, s.tier, badge_size, false),
            FeaturedItem::Event(e) => event_badge(e, event_size),
        };
        div().id(SharedString::from(format!("feat-{}-{}", f.id(), badge_size as u32))).tooltip(tip_of(f)).child(shown).into_any_element()
    })))
}

impl Shell {
    /// ProfileBadges.tsx WonBadge: a badge won since the page last looked, until closed.
    pub(super) fn won_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.profile.won.last().copied()?;
        let badges = self.profile_badges_now();
        let s = badges.iter().find(|b| b.def.id == id)?;
        let more = self.profile.won.len() - 1;
        let mut line = format!("{} · {}", L!(s.def.name), tier_label(s));
        if let Some(v) = s.value {
            line += &format!(" · {} {}", badge_count(s.def, v), L!(s.def.what));
        }
        if more > 0 {
            line += &format!(" · {}", L!("и ещё {0}", more));
        }
        Some(
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(16.))
                .py(px(12.))
                .px(px(16.))
                .rounded(px(RADIUS_MD))
                .bg(surface())
                .border_1()
                .border_color(mix(gpui::rgb(0xa64dff), 0.45, border()))
                // badges.css .profile-won: violet wash on the left over --surface
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(RADIUS_MD - 1.))
                        .bg(linear_gradient(
                            110.,
                            linear_color_stop(alpha(gpui::rgb(0xa64dff), 0.22), 0.),
                            linear_color_stop(alpha(gpui::rgb(0xa64dff), 0.), 0.62),
                        )),
                )
                .child(won_badge(s.def.icon, s.tier))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().font_family(HEAD).font_weight(FontWeight::BOLD).child(L!("Новый значок: «{0}»", tier_title(s))))
                        .child(div().text_size(px(TEXT_SM)).text_color(muted()).child(line)),
                )
                .child(
                    div().relative().child(
                        super::widgets::btn("profileWonOk", super::widgets::Btn::Plain, super::widgets::Size::Sm, None, L!("Здорово"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.profile.won.clear();
                                cx.notify();
                            })),
                    ),
                )
                // badges.css bdgPop: the card rises into place
                .with_animation(SharedString::from(format!("won-{id}")), Animation::new(Duration::from_millis(600)).with_easing(gpui::ease_out_quint()), |d, k| {
                    d.opacity(k).top(px(10. * (1. - k)))
                })
                .into_any_element(),
        )
    }

    /// ProfileBadges.tsx BadgesTab: the shelf, every badge with its tier and the way to the next.
    pub(super) fn badges_tab(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let badges = self.profile_badges_now();
        let events = self.profile_events();
        let earned = badges.iter().filter(|s| s.tier > 0).count();
        let featured = featured_items(&badges, &events, &self.profile.pinned_badges);
        let stands: Vec<String> = featured.iter().map(|f| f.id()).filter(|id| self.profile.pinned_badges.contains(id)).collect();
        let (awards, evs) = split_awards(&events);
        // badges.css .profile-badges: repeat(auto-fill, minmax(230px, 1fr)), gap 12px; seven cards
        // leave a short last row at five or six columns, so those settle on four
        let cols = match super::profile::grid_cols_fill(content_w, 250., 12.) {
            5 | 6 => 4,
            n => n,
        };
        let cards: Vec<AnyElement> = badges.iter().map(|s| self.badge_card(s, stands.contains(&s.def.id.to_string()), cx)).collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div().flex().items_center().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                    .child(icon("military_tech", 16.))
                    .child(L!("Получено {0} из {1}. Нажми на значок, чтобы вынести его к нику (до {2}).", earned, badges.len(), FEATURED_MAX)),
            )
            .child(div().grid().grid_cols(cols).gap(px(12.)).children(cards))
            .children(self.event_shelf("profileAwardsH", L!("Награды"), &awards, &stands, cols, cx))
            .children(self.event_shelf("profileEventsH", L!("Ивенты"), &evs, &stands, cols, cx))
            .child(
                div().flex().items_start().gap(px(8.)).text_size(px(TEXT_SM)).text_color(faint())
                    .child(icon("info", 16.))
                    .child(div().flex_1().min_w_0().child(L!("Стаж, пресеты, награды и ивенты считает сервер. Моды, скачивания и лайки берутся из каталога, часы и коллекция — из приложения. Другие видят твои значки, только если ты разрешил это в настройках профиля."))),
            )
            .into_any_element()
    }

    fn badge_card(&mut self, s: &BadgeState, pinned: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = s.def.id;
        let role = self.profile_role_colour();
        let line = progress_line(s);
        let hovered = self.profile.badge_hover == Some(id);
        // at rest: the tier's name, then the badge it belongs to with the numeral; the description
        // and the tier's material are in the hover card
        let label = if s.tier > 0 { format!("{} · {}", L!(s.def.name), ROMAN[s.tier.min(6)]) } else { tier_label(s) };
        div()
            .id(SharedString::from(format!("bdg-{id}")))
            .tooltip(tip_of(&FeaturedItem::Tier(*s)))
            .relative()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(12.))
            .pl(px(16.))
            .pr(px(12.))
            .rounded(px(RADIUS_MD))
            .bg(surface())
            .border_1()
            .border_color(if pinned { mix(role, 0.6, border()) } else { border() })
            .when(s.tier > 0, |d| {
                d.cursor_pointer().lit(surface_hover(), Some(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.profile_pin_badge(id, cx)))
                    // badges.css .bdg-motion: the icon moves under the pointer
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        let now = if *over { Some(id) } else { this.profile.badge_hover.filter(|h| *h != id) };
                        if this.profile.badge_hover != now {
                            this.profile.badge_hover = now;
                            cx.notify();
                        }
                    }))
            })
            .child(badge_moving(s.def.icon, s.tier, 52., true, Some(Live { id: SharedString::from(format!("bdg-{id}")), glyph: hovered })))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div().flex().items_center().gap(px(6.))
                            .child(div().min_w_0().font_weight(FontWeight::BOLD).when(s.tier == 0, |d| d.text_color(muted())).child(tier_title(s)))
                            .when(s.raised, |d| d.child(icon("shield_person", 13.).text_color(muted()))),
                    )
                    .child(div().text_size(px(TEXT_XS)).text_color(muted()).child(label))
                    .child(div().mt(px(2.)).text_size(px(TEXT_XS)).text_color(faint()).child(line))
                    .when(s.value.is_some() && s.next.is_some(), |d| {
                        d.child(
                            div().mt(px(3.)).h(px(4.)).rounded(px(2.)).bg(surface_hover()).overflow_hidden().child(
                                div().h_full().rounded(px(2.))
                                    .w(gpui::relative(s.progress))
                                    .bg(linear_gradient(90., linear_color_stop(gpui::rgb(0xf2a417), 0.), linear_color_stop(gpui::rgb(0xa64dff), 1.))),
                            ),
                        )
                    }),
            )
            .when(pinned, |d| {
                d.child(div().absolute().top(px(6.)).right(px(8.)).child(icon_filled("push_pin", 16.).text_color(role)))
            })
            .into_any_element()
    }

    /// ProfileBadges.tsx Shelf: the service's own badges, each can be pinned by the name.
    fn event_shelf(&mut self, id: &'static str, title: String, list: &[Value], stands: &[String], cols: u16, cx: &mut Context<Self>) -> Option<AnyElement> {
        if list.is_empty() {
            return None;
        }
        let role = self.profile_role_colour();
        let cards: Vec<AnyElement> = list
            .iter()
            .map(|e| {
                let eid = e["id"].as_str().unwrap_or("").to_string();
                let pin_id = format!("{EVENT_PIN}{eid}");
                let pinned = stands.contains(&pin_id);
                let at = stamp_date(e["at"].as_f64().unwrap_or(0.));
                div()
                    .id(SharedString::from(format!("evb-{eid}")))
                    .tooltip(tip_of(&FeaturedItem::Event(e.clone())))
                    .relative()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .py(px(12.))
                    .pl(px(16.))
                    .pr(px(12.))
                    .rounded(px(RADIUS_MD))
                    .bg(surface())
                    .border_1()
                    .border_color(if pinned { mix(role, 0.6, border()) } else { border() })
                    .cursor_pointer()
                    .lit(surface_hover(), Some(border_strong()))
                    .on_click(cx.listener(move |this, _, _, cx| this.profile_pin_badge(&pin_id.clone(), cx)))
                    // ProfileBadges.tsx Shelf uses EventBadge size="lg" (96px)
                    .child(event_badge(e, 80.))
                    .child(
                        div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
                            .child(div().font_weight(FontWeight::BOLD).child(award_title(e)))
                            .when(!at.is_empty(), |d| d.child(div().text_size(px(TEXT_XS)).text_color(muted()).child(at))),
                    )
                    .when(pinned, |d| {
                        d.child(div().absolute().top(px(6.)).right(px(8.)).child(icon_filled("push_pin", 16.).text_color(role)))
                    })
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().font_family(HEAD).text_size(px(TEXT_MD)).font_weight(FontWeight::BOLD).child(title))
                .child(div().grid().grid_cols(cols).gap(px(12.)).children(cards))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &str) -> &'static BadgeDef {
        BADGES.iter().find(|d| d.id == id).unwrap()
    }

    #[test]
    fn a_tier_is_reached_at_its_threshold_and_kept() {
        assert_eq!(tier_for(0., &[10, 50, 150]), 0);
        assert_eq!(tier_for(10., &[10, 50, 150]), 1);
        assert_eq!(tier_for(149., &[10, 50, 150]), 2);
        assert_eq!(tier_for(150., &[10, 50, 150]), 3);
    }

    #[test]
    fn an_unknown_number_waits_and_says_the_first_threshold() {
        let s = badge_state(def("tenure"), &BadgeMetrics::default());
        assert_eq!((s.tier, s.value, s.next), (0, None, Some(90)));
    }

    #[test]
    fn preset_likes_lift_the_presets_badge() {
        let m = BadgeMetrics { presets: Some(1.), preset_likes: Some(120.), ..Default::default() };
        assert_eq!(badge_state(def("presets"), &m).tier, 3);
    }

    #[test]
    fn a_moderators_level_above_the_numbers_is_shown_and_marked() {
        let m = BadgeMetrics { installed: 12., ..Default::default() };
        let counted = all_badges(&m);
        let levels = serde_json::json!({ "collector": 4 });
        let laid = with_levels(counted, Some(&levels), &Default::default());
        let c = laid.iter().find(|s| s.def.id == "collector").unwrap();
        assert_eq!((c.tier, c.raised, c.next), (4, true, None));
        assert_eq!(effective_tier(2, Some(1.)), (2, false));
    }

    #[test]
    fn three_picks_at_most_and_the_oldest_gives_way() {
        let picked = toggle_picked(&[], "a");
        let picked = toggle_picked(&picked, "b");
        let picked = toggle_picked(&picked, "c");
        let picked = toggle_picked(&picked, "d");
        assert_eq!(picked, vec!["b", "c", "d"]);
        assert_eq!(toggle_picked(&picked, "c"), vec!["b", "d"]);
    }

    #[test]
    fn the_first_look_only_remembers_and_the_next_shows_what_rose() {
        let m = BadgeMetrics { installed: 12., ..Default::default() };
        let states = all_badges(&m);
        assert!(risen(&states, None).is_empty());
        let seen = remember(&states, None);
        assert!(risen(&states, Some(&seen)).is_empty());
        let more = all_badges(&BadgeMetrics { installed: 60., ..Default::default() });
        assert_eq!(risen(&more, Some(&seen)), vec!["collector"]);
        let kept = remember(&more, Some(&seen));
        assert_eq!(kept["collector"], 2);
        // a tier once reached is never lowered
        let less = all_badges(&BadgeMetrics { installed: 1., ..Default::default() });
        assert_eq!(remember(&less, Some(&kept))["collector"], 2);
    }

    #[test]
    fn featured_are_the_picked_while_held_else_the_highest() {
        let m = BadgeMetrics { installed: 60., hours: 12., ..Default::default() };
        let states = all_badges(&m);
        let f = featured_items(&states, &[], &["hours".into()]);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].id(), "hours");
        let f = featured_items(&states, &[], &[]);
        assert_eq!(f[0].id(), "collector");
        // a pick no longer earned falls away
        let f = featured_items(&states, &[], &["tenure".into(), "hours".into()]);
        assert_eq!(f.len(), 1);
    }

    #[test]
    fn kept_max_tier_clears_next_so_rendering_never_indexes_past_tiers() {
        let states = all_badges(&BadgeMetrics { installed: 1., ..Default::default() });
        let mut kept = std::collections::HashMap::new();
        kept.insert("collector".to_string(), 4);
        let out = with_levels(states, None, &kept);
        let col = out.iter().find(|s| s.def.id == "collector").unwrap();
        assert_eq!(col.tier, 4);
        assert_eq!(col.next, None);
        assert_eq!(col.progress, 1.);
    }

    #[test]
    fn the_remembered_tiers_and_picks_come_back_from_the_file() {
        let (seen, pinned) = parse_memory(&serde_json::json!({ "seen": { "loved": 2 }, "pinned": ["loved", 7] }));
        assert_eq!(seen.unwrap()["loved"], 2);
        assert_eq!(pinned, vec!["loved"]);
        // no file: the first look only remembers, nothing counts as won
        assert!(parse_memory(&Value::Null).0.is_none());
    }

    #[test]
    fn every_badge_has_a_description_in_every_language() {
        let en = crate::i18n::table_has;
        for d in BADGES {
            assert!(!d.about.is_empty(), "{}", d.id);
            for lang in ["en", "zh"] {
                assert!(en(lang, d.about), "{lang}: {}", d.about);
            }
        }
        for e in [
            serde_json::json!({ "id": "verified" }),
            serde_json::json!({ "id": "hall-of-fame" }),
            serde_json::json!({ "id": "x", "kind": "award" }),
            serde_json::json!({ "id": "x", "about": "  " }),
        ] {
            let a = event_about_ru(&e);
            for lang in ["en", "zh"] {
                assert!(en(lang, a), "{lang}: {a}");
            }
        }
        assert_eq!(event_about(&serde_json::json!({ "about": "Own" })), "Own");
    }

    #[test]
    fn the_way_to_the_next_tier_says_where_it_stands() {
        let s = badge_state(def("collector"), &BadgeMetrics { installed: 42., ..Default::default() });
        let line = progress_line(&s);
        assert!(line.starts_with("42") && line.contains("50"), "{line}");
        let top = badge_state(def("collector"), &BadgeMetrics { installed: 900., ..Default::default() });
        assert!(progress_line(&top).starts_with("900"));
    }

    #[test]
    fn the_light_on_a_steel_shield_stays_inside_its_outline() {
        let part = between(&shield(), 0.12, 0.3);
        assert!(part.iter().all(|p| p.0 >= 0.12 - 1e-4 && p.0 <= 0.3 + 1e-4));
        // the corner of the box over the shield's slope has none of it
        let top = part.iter().map(|p| p.1).fold(1., f32::min);
        assert!((top - 0.106).abs() < 0.01, "{top}");
        assert!(between(&shield(), 0.9, 1.2).is_empty());
    }

    #[test]
    fn every_badge_svg_rasterizes_in_colour() {
        use gpui::AssetSource;
        let assets = std::sync::Arc::new(crate::assets::Assets);
        let renderer = gpui::SvgRenderer::new(assets.clone());
        for file in [
            "badge-t1.svg", "badge-t2.svg", "badge-t3.svg", "badge-t4.svg", "badge-locked.svg",
            "evb-event.svg", "evb-award.svg", "evb-verified.svg", "evb-fame.svg", "evb-season.svg", "evb-season2.svg",
            "badge-flame.svg", "badge-flame2.svg",
        ] {
            let bytes = assets.load(file).unwrap().expect(file);
            let img = renderer.render_single_frame(&bytes, 1.0).expect(file);
            let size = img.size(0);
            assert!(size.width.0 >= 100 && size.height.0 >= 100, "{file}: {size:?}");
        }
    }
}
