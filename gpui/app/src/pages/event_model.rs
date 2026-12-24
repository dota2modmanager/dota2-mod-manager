//! What the Event screen shows, worked out from the event's state (renderer/event/model.ts,
//! source.ts, rewards.ts, views/event.ts). Pure: the screen in event.rs only draws it.

use serde_json::Value;

use crate::L;

/// source.ts: an account has to be this old to take a side.
pub const MIN_AGE_DAYS: i64 = 14;
/// source.ts: one round, ms.
pub const ROUND_MS: i64 = 3 * 3600 * 1000;
/// source.ts: items hidden per round, votes of a prankster, votes of a keeper, sections watched.
pub const HIDDEN: usize = 3;
pub const VOTES: usize = 3;
pub const WATCH_VOTES: usize = 2;
pub const WATCHED: usize = 2;
/// source.ts: most personal points the mini-games give in a day.
pub const DAILY_GAME_CAP: i64 = 300;
pub const REINFORCE_SHARE: f64 = 0.6;
pub const REINFORCE_BONUS: i64 = 150;
/// source.ts: lines of the feed kept, candidates shown.
const FEED_LIMIT: usize = 80;
const SHOWN: usize = 6;

/// ui/season.ts WINDOWS.winter: exact winter event window (2026-12-11T15:00Z .. 2027-01-15T21:00Z), ms.
pub const WINTER_WINDOW: (i64, i64) = (1_797_001_200_000, 1_800_046_800_000);

/// ui/season.ts eventToday('winter'): whether a moment falls inside the winter event window.
pub fn event_season_at(now_ms: i64) -> bool {
    now_ms >= WINTER_WINDOW.0 && now_ms < WINTER_WINDOW.1
}

pub fn event_season_on() -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    event_season_at(now)
}

/// rewards.ts REWARD_LIST: the marks of the road, with the category's own word (never the reward's name).
pub const MARKS: [(i64, &str, &str); 5] = [
    (5000, "visibility", "Вид вардов"),
    (15000, "landscape", "Карта"),
    (30000, "local_shipping", "Курьер"),
    (50000, "pets", "Вид Рошана"),
    (80000, "person", "Набор героя"),
];

/// What the clock asks the Worker for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Poll {
    Game,
    Road,
}

/// source.ts and views/event.ts: the Worker has a daily quota shared by every open app, so it is
/// asked often while the screen is seen (the game every minute, the road every two) and every half
/// an hour otherwise. `since` is the time from the last ask, None when it was never asked.
pub fn poll_due(on_screen: bool, what: Poll, since: Option<std::time::Duration>) -> bool {
    let every = match (on_screen, what) {
        (true, Poll::Game) => 60,
        (true, Poll::Road) => 120,
        (false, _) => 1800,
    };
    since.is_none_or(|s| s.as_secs() >= every)
}

/// views/event.ts eventDownload: the road's key of a catalog mod, "<category>/<group>/<name>" with
/// the group left out when the mod has none. None for a tool, which is not a download of the road.
pub fn download_key(category: &str, group: Option<&str>, name: &str) -> Option<String> {
    if category == "tools" || name.is_empty() {
        return None;
    }
    let parts = [category, group.unwrap_or(""), name];
    Some(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
}

/// source.ts take: the highest mark the count crossed between two answers, if any.
pub fn crossed_mark(was: i64, now: i64) -> Option<i64> {
    MARKS.iter().rfind(|(at, _, _)| was < *at && now >= *at).map(|(at, _, _)| *at)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Keepers,
    Pranksters,
}

impl Side {
    pub fn parse(s: &str) -> Option<Side> {
        match s {
            "keepers" => Some(Side::Keepers),
            "pranksters" => Some(Side::Pranksters),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Side::Keepers => "keepers",
            Side::Pranksters => "pranksters",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Side::Keepers => "shield",
            Side::Pranksters => "theater_comedy",
        }
    }

    /// model.ts sideName
    pub fn name(self) -> String {
        match self {
            Side::Keepers => L!("Дозорные"),
            Side::Pranksters => L!("Проказники"),
        }
    }

    /// model.ts sideRole
    pub fn role(self) -> String {
        match self {
            Side::Keepers => L!("Дозорный"),
            Side::Pranksters => L!("Проказник"),
        }
    }
}

/// source.ts Join: whether this account may take a side.
#[derive(Clone, Debug, PartialEq)]
pub enum Join {
    Ok,
    No(JoinWhy, i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JoinWhy {
    SignIn,
    Young,
    Unknown,
    Chosen,
    Offline,
}

pub struct Stash {
    pub name: String,
    pub cat: String,
    pub hero: String,
    /// the attribute hint, only for a keeper and only for a watched section
    pub attr: String,
    pub watched: bool,
    pub found: Option<String>,
}

pub struct Cand {
    pub name: String,
    pub cat: String,
    pub votes: i64,
    pub mine: bool,
    pub top: bool,
}

pub struct CatRow {
    pub equip: String,
    pub cat: String,
    pub votes: i64,
    pub mine: bool,
    pub top: bool,
}

/// The panel of the player's own side; the other side's is never drawn.
pub enum Panel {
    Pranksters { cands: Vec<Cand>, used: usize },
    Keepers { cats: Vec<CatRow>, used: usize },
}

pub struct FeedRow {
    pub who: String,
    pub side: Option<Side>,
    pub text: String,
    pub points: Option<i64>,
    pub at: i64,
}

/// views/event.ts model(): the Worker's answer, ready to draw.
pub struct View {
    pub starts_at: i64,
    pub ends_at: i64,
    pub day_ends_at: i64,
    pub round_ends_at: i64,
    pub days: [i64; 2],
    pub day_avg: [i64; 2],
    pub reinforce: Option<Side>,
    pub mine: i64,
    pub today: i64,
    pub side: Option<Side>,
    pub join: Join,
    pub stashes: Vec<Stash>,
    pub panel: Option<Panel>,
    pub feed: Vec<FeedRow>,
}

impl Default for View {
    fn default() -> Self {
        View {
            starts_at: 0,
            ends_at: 0,
            day_ends_at: 0,
            round_ends_at: 0,
            days: [0; 2],
            day_avg: [0; 2],
            reinforce: None,
            mine: 0,
            today: 0,
            side: None,
            join: Join::No(JoinWhy::Offline, 0),
            stashes: Vec::new(),
            panel: None,
            feed: Vec::new(),
        }
    }
}

/// source.ts Stash, as far as the builder needs it: an item hidden in a round.
#[derive(Clone, Debug, PartialEq)]
pub struct Hidden {
    pub id: String,
    pub item_id: String,
    pub name: String,
    /// the slot the item was taken out of
    pub from: String,
    /// the Worker's key of the slot it went to (`stash_key`)
    pub to_key: String,
    pub found: bool,
}

/// The stashes of an `event:state` answer.
pub fn hidden_of(g: &Value) -> Vec<Hidden> {
    let text = |t: &Value, k: &str| t[k].as_str().unwrap_or("").to_string();
    g["stashes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| Hidden { id: text(t, "id"), item_id: text(t, "itemId"), name: text(t, "name"), from: text(t, "from"), to_key: text(t, "toKey"), found: t["found"].is_string() })
        .collect()
}

/// source.ts stashKey: the first 8 bytes of sha256("<id>:<slot>"), hex.
pub fn stash_key(id: &str, slot: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(format!("{id}:{slot}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// source.ts place: where each open stash went, found by trying the builder's own slots against its
/// key. A stash already placed is left as it is: it never moves within its round.
pub fn place_hidden(stashes: &[Hidden], slots: &[&str], placed: &mut std::collections::HashMap<String, String>) -> bool {
    placed.retain(|id, _| stashes.iter().any(|t| &t.id == id));
    let mut any = false;
    for t in stashes.iter().filter(|t| !t.found) {
        if placed.contains_key(&t.id) {
            continue;
        }
        if let Some(slot) = slots.iter().find(|s| stash_key(&t.id, s) == t.to_key) {
            placed.insert(t.id.clone(), slot.to_string());
            any = true;
        }
    }
    any
}

const STASH_PREFIX: &str = "stash:";
/// hide.ts stashId, isStashId: a hidden item's card is told from the others by its id.
pub fn stash_card_id(stash: &str) -> String {
    format!("{STASH_PREFIX}{stash}")
}
pub fn stash_of_card(id: &str) -> Option<&str> {
    id.strip_prefix(STASH_PREFIX)
}

/// hide.ts withStashes: the slot's items as they stand while things are hidden. What was taken out
/// is gone (unless it is worn), what was hidden here is in, at a place fixed by its id and never
/// first. `orig` gives the original item of a stash, for its rarity and year.
pub fn with_stashes(
    slot: &str,
    mut options: Vec<crate::items_data::ItemOption>,
    stashes: &[Hidden],
    placed: &std::collections::HashMap<String, String>,
    wearing: Option<&str>,
    orig: &dyn Fn(&str, &str) -> Option<crate::items_data::ItemOption>,
) -> Vec<crate::items_data::ItemOption> {
    let open: Vec<&Hidden> = stashes.iter().filter(|t| !t.found).collect();
    if open.is_empty() {
        return options;
    }
    options.retain(|o| !open.iter().any(|t| t.from == slot && t.item_id == o.id && Some(t.item_id.as_str()) != wearing));
    for t in open.into_iter().filter(|t| placed.get(&t.id).is_some_and(|s| s == slot)) {
        let o = orig(&t.from, &t.item_id);
        let card = crate::items_data::ItemOption {
            id: stash_card_id(&t.id),
            name: t.name.clone().into(),
            rarity: o.as_ref().and_then(|o| o.rarity.clone()),
            year: o.map(|o| o.year).unwrap_or_default(),
            ..Default::default()
        };
        let hash = t.id.chars().fold(7u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
        let at = if options.len() > 1 { 1 + hash as usize % (options.len() - 1) } else { options.len() };
        options.insert(at, card);
    }
    options
}

/// hide.ts HideVote: the prankster's button under an item.
#[derive(Clone, Debug, PartialEq)]
pub struct HideVote {
    pub label: String,
    pub icon: &'static str,
    pub on: bool,
    pub off: bool,
}

/// hide.ts hideVote: the vote to hide the chosen item. None where it does not belong: another side,
/// no item, the stock or an empty slot, a persona or ability effects slot, an item hidden already.
pub fn hide_vote(side: Option<Side>, item_id: &str, empty_id: Option<&str>, plain_slot: bool, stashes: &[Hidden], my_votes: &[String]) -> Option<HideVote> {
    if side != Some(Side::Pranksters) || item_id.is_empty() || Some(item_id) == empty_id || stash_of_card(item_id).is_some() || !plain_slot {
        return None;
    }
    if stashes.iter().any(|t| t.item_id == item_id && !t.found) {
        return None;
    }
    Some(if my_votes.iter().any(|v| v == item_id) {
        HideVote { label: L!("Снять голос"), icon: "undo", on: true, off: false }
    } else if my_votes.len() >= VOTES {
        HideVote { label: L!("Голоса потрачены"), icon: "how_to_vote", on: false, off: true }
    } else {
        HideVote { label: L!("Голос: спрятать"), icon: "visibility_off", on: false, off: false }
    })
}

fn int(v: &Value) -> i64 {
    v.as_f64().map(|n| n.round() as i64).unwrap_or(0)
}

fn pair(v: &Value) -> [i64; 2] {
    [int(&v["keepers"]), int(&v["pranksters"])]
}

/// The builder's title of a section: the equip's word with a capital (source.ts catOf, where no slot has it).
#[cfg(test)]
pub fn equip_title(equip: &str) -> String {
    let mut c = equip.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// source.ts state(): the Worker's answer for the window, from `event:state`.
#[cfg(test)]
pub fn view_of(g: &Value) -> View {
    view_with(g, &equip_title)
}

/// The same, with the builder's own titles of the sections: the title of an equip, from the slots it has.
pub fn view_with(g: &Value, title: &dyn Fn(&str) -> String) -> View {
    let me = g.get("me").filter(|m| m.is_object());
    let side = me.and_then(|m| m["side"].as_str()).and_then(Side::parse);
    let hints = me.map(|m| &m["hints"]).filter(|h| h.is_object());
    let join = match me {
        None => Join::No(JoinWhy::SignIn, 0),
        Some(m) if m["join"]["ok"].as_bool() == Some(true) => Join::Ok,
        Some(m) if m["join"]["why"].as_str() == Some("young") => {
            Join::No(JoinWhy::Young, (MIN_AGE_DAYS - m["join"]["days"].as_i64().unwrap_or(0)).max(0))
        }
        Some(m) if m["join"]["why"].as_str() == Some("unknown") => Join::No(JoinWhy::Unknown, 0),
        Some(_) => Join::No(JoinWhy::Chosen, 0),
    };
    let stashes = g["stashes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let id = t["id"].as_str().unwrap_or("").to_string();
            let hint = hints.and_then(|h| h.get(&id));
            Stash {
                name: t["name"].as_str().unwrap_or("").to_string(),
                cat: title(t["fromEquip"].as_str().unwrap_or("")),
                hero: t["fromHero"].as_str().unwrap_or("").to_string(),
                // the one hint: only for a keeper, and only for an item taken from a watched section
                attr: if side == Some(Side::Keepers) { hint.and_then(Value::as_str).unwrap_or("").to_string() } else { String::new() },
                watched: hint.is_some(),
                found: t["found"].as_str().map(str::to_string),
            }
        })
        .collect();
    let panel = me.and_then(|m| match side {
        Some(Side::Pranksters) => {
            let mine: Vec<&str> = m["myVotes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let cands = m["candidates"]
                .as_array()
                .into_iter()
                .flatten()
                .take(SHOWN)
                .enumerate()
                .map(|(i, c)| Cand {
                    name: c["name"].as_str().unwrap_or("").to_string(),
                    cat: title(c["fromEquip"].as_str().unwrap_or("")),
                    votes: int(&c["votes"]),
                    mine: mine.contains(&c["itemId"].as_str().unwrap_or("\u{0}")),
                    top: i < HIDDEN,
                })
                .collect();
            Some(Panel::Pranksters { cands, used: mine.len() })
        }
        Some(Side::Keepers) => {
            let mine: Vec<&str> = m["myWatch"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let votes = |e: &str| {
                m["watch"].as_array().into_iter().flatten().find(|w| w["equip"] == e).map(|w| int(&w["votes"])).unwrap_or(0)
            };
            let mut cats: Vec<CatRow> = g["watchable"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|e| CatRow { equip: e.to_string(), cat: title(e), votes: votes(e), mine: mine.contains(&e), top: false })
                .collect();
            // the sections are the Worker's, most votes first; the two on top are watched if the round ended now
            cats.sort_by(|a, b| b.votes.cmp(&a.votes).then(a.cat.cmp(&b.cat)));
            let mut left = WATCHED;
            for c in cats.iter_mut().filter(|c| c.votes > 0) {
                if left == 0 {
                    break;
                }
                c.top = true;
                left -= 1;
            }
            Some(Panel::Keepers { cats, used: mine.len() })
        }
        None => None,
    });
    let mut feed: Vec<FeedRow> = g["feed"].as_array().into_iter().flatten().filter_map(feed_row).collect();
    feed.sort_by_key(|a| std::cmp::Reverse(a.at));
    feed.truncate(FEED_LIMIT);
    View {
        starts_at: g["startsAt"].as_str().and_then(parse_iso).unwrap_or(0),
        ends_at: g["endsAt"].as_str().and_then(parse_iso).unwrap_or(0),
        day_ends_at: g["dayEndsAt"].as_str().and_then(parse_iso).unwrap_or(0),
        round_ends_at: g["roundEndsAt"].as_str().and_then(parse_iso).unwrap_or(0),
        days: pair(&g["days"]),
        day_avg: pair(&g["today"]),
        reinforce: g["reinforce"].as_str().and_then(Side::parse),
        mine: me.map(|m| int(&m["mine"])).unwrap_or(0),
        today: me.map(|m| int(&m["todayGames"])).unwrap_or(0),
        side,
        join,
        stashes,
        panel,
        feed,
    }
}

/// One of a few ways to say a line, chosen by its id: the same line keeps its words on every redraw.
fn pick(id: i64, ways: Vec<String>) -> String {
    let n = ways.len() as i64;
    ways.into_iter().nth(id.rem_euclid(n) as usize).unwrap_or_default()
}

fn q(s: &str) -> String {
    format!("«{s}»")
}

/// views/event.ts feedRow: a line of the feed in words, or None for one that is not news.
pub fn feed_row(e: &Value) -> Option<FeedRow> {
    let id = e["id"].as_i64().unwrap_or(0);
    let kind = e["kind"].as_str().unwrap_or("");
    let title = e["title"].as_str().filter(|s| !s.is_empty()).map(q).unwrap_or_default();
    let m = e["minutes"].as_i64().unwrap_or(0);
    let side = e["side"].as_str().and_then(Side::parse);
    let side_name = side.map(Side::name).unwrap_or_default();
    let score = e["score"].as_i64().unwrap_or(0);
    let pts = |k: &str| e[k].as_i64();
    let mut points = None;
    let text = match kind {
        "join" => {
            points = pts("points");
            if e["reinforce"].as_bool() == Some(true) {
                pick(id, vec![
                    L!("приходит на подмогу: {0}", side_name),
                    L!("усиливает меньшую сторону — {0}", side_name),
                    L!("выравнивает силы и встаёт за сторону «{0}»", side_name),
                ])
            } else {
                pick(id, vec![
                    L!("теперь за сторону «{0}»", side_name),
                    L!("вступает в ряды: {0}", side_name),
                    L!("делает выбор — {0}", side_name),
                ])
            }
        }
        "hide" => {
            let names: Vec<String> = e["titles"].as_array().into_iter().flatten().filter_map(Value::as_str).map(q).collect();
            let what = match names.len() {
                0 => title,
                1 => names[0].clone(),
                n => L!("{0} и {1}", names[..n - 1].join(", "), names[n - 1]),
            };
            pick(id, vec![
                L!("спрятали {0}. Дозорные, ищите", what),
                L!("растащили по чужим героям {0}", what),
                L!("начали раунд: пропали {0}", what),
            ])
        }
        "find" => {
            points = pts("points");
            if m < 2 {
                L!("и пары минут не понадобилось: {0}", title)
            } else if m < 10 {
                L!("моментально вычисляет {0} — {1} мин", title, m)
            } else if m >= 45 {
                pick(id, vec![L!("в последний момент вытаскивает {0} — {1} мин", title, m), L!("успевает впритык: {0}, {1} мин", title, m)])
            } else {
                pick(id, vec![
                    L!("находит {0} за {1} мин", title, m),
                    L!("раскрывает тайник: {0}, {1} мин", title, m),
                    L!("возвращает на место {0} — {1} мин поисков", title, m),
                ])
            }
        }
        "escape" => {
            points = pts("held");
            pick(id, vec![
                L!("уберегли {0}: {1} мин, и никто не нашёл", title, m),
                L!("смеются последними: {0} так и не нашли за {1} мин", title, m),
                L!("спрятали {0} так, что {1} мин поисков ничего не дали", title, m),
            ])
        }
        "day" => {
            let tally = |i: usize| e["tally"][i].as_i64().unwrap_or(0);
            let avg = |i: usize| e["avg"][i].as_i64().unwrap_or(0);
            let (a, b, x, y) = (tally(0), tally(1), avg(0), avg(1));
            if side.is_none() {
                L!("закончился вничью: по {0} очков на игрока, балл никому · счёт {1}:{2}", x, a, b)
            } else {
                let how = pick(id, vec![
                    L!("забирают день: {0} очков на игрока против {1}", x, y),
                    L!("берут балл дня — {0} на игрока против {1}", x, y),
                    L!("оказались сильнее за день: {0} против {1} в среднем", x, y),
                ]);
                let tail = if a > b {
                    L!(" · ведут {0}:{1}", a, b)
                } else if a == b {
                    L!(" · счёт сравнялся, {0}:{1}", a, b)
                } else {
                    L!(" · отстают {0}:{1}", a, b)
                };
                how + &tail
            }
        }
        "record" => {
            points = pts("points");
            let game = super::event_games::game_title(e["game"].as_str().unwrap_or(""));
            pick(id, vec![L!("ставит личный рекорд в «{0}»: {1}", game, score), L!("бьёт свой рекорд в «{0}» — {1}", game, score)])
        }
        "cap" => pick(id, vec![
            L!("выжимает из мини-игр всё за сегодня: {0} очков", score),
            L!("добирает дневной максимум мини-игр — {0}", score),
        ]),
        "milestone" => L!(
            "скачивает {0}, и это {1}-е скачивание: открыт новый этап дороги",
            title,
            crate::i18n::number(score)
        ),
        _ => return None,
    };
    // a line the Worker says on a side's behalf names the side by its id, or `draw`: in words
    let who = match e["who"].as_str().unwrap_or("") {
        "keepers" => Side::Keepers.name(),
        "pranksters" => Side::Pranksters.name(),
        "draw" => L!("День"),
        other => other.to_string(),
    };
    Some(FeedRow { who, side, text, points, at: e["at"].as_i64().unwrap_or(0) })
}

/// model.ts ago: "5 min ago" and the like, for the feed.
pub fn ago(at: i64, now: i64) -> String {
    let min = ((now - at) / 60_000).max(0);
    if min < 1 {
        return L!("только что");
    }
    if min < 60 {
        return L!("{0} мин назад", min);
    }
    let h = min / 60;
    if h < 24 {
        return L!("{0} ч назад", h);
    }
    L!("{0} дн назад", h / 24)
}

/// model.ts clock: m:ss to the end of a round, or h:mm:ss for a long one.
pub fn clock(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    let (h, m, r) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{r:02}")
    } else {
        format!("{m}:{r:02}")
    }
}

/// EventScreen.tsx roadFill: how far along the road the count is, in percent. The marks are
/// spaced evenly, so the bar runs between them by the count.
pub fn road_fill(downloads: i64) -> f64 {
    let n = MARKS.len() as f64;
    let mut from = 0;
    for (i, (at, _, _)) in MARKS.iter().enumerate() {
        if downloads < *at {
            return ((i as f64 + (downloads - from) as f64 / (*at - from) as f64) / n) * 100.;
        }
        from = *at;
    }
    100.
}

/// EventScreen.tsx TimeLeft: days, hours and minutes to a moment.
pub fn time_left(ms: i64) -> String {
    let ms = ms.max(0);
    let (d, h, min) = (ms / 86_400_000, (ms % 86_400_000) / 3_600_000, (ms % 3_600_000) / 60_000);
    if d > 0 {
        L!("Осталось {0} дн {1} ч", d, h)
    } else {
        L!("Осталось {0} ч {1} мин", h, min)
    }
}

/// How many whole days of the event, both ends included: as many points of a day are played for.
pub fn event_days(starts: i64, ends: i64) -> i64 {
    if ends <= starts {
        return 0;
    }
    // the end is the end of the last day: a moment past midnight still counts the day it closes
    ((ends - 1) / 86_400_000) - (starts / 86_400_000) + 1
}

/// The Worker's moment ("2026-12-15T10:00:00.000Z") in ms, or None for anything else.
pub fn parse_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, se) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    // days from civil (proleptic Gregorian), the 1970 epoch
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + se * 1000)
}

/// Calendar (day, month 1..12) for a UTC epoch millisecond.
fn civil_day_month(ms: i64) -> (i64, i64) {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (d, m)
}

/// "15.12" for a moment: kept for tests; the banner uses `day_month_long` like views/event.ts.
#[cfg(test)]
pub fn day_month(ms: i64) -> String {
    let (d, m) = civil_day_month(ms);
    format!("{d:02}.{m:02}")
}

/// views/event.ts dates(): "11 декабря" / "December 11" / "12月11日".
pub fn day_month_long(ms: i64) -> String {
    const RU: [&str; 12] = [
        "января", "февраля", "марта", "апреля", "мая", "июня",
        "июля", "августа", "сентября", "октября", "ноября", "декабря",
    ];
    const EN: [&str; 12] = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let (d, m) = civil_day_month(ms);
    let idx = (m - 1).clamp(0, 11) as usize;
    match crate::i18n::lang() {
        crate::i18n::Lang::Ru => format!("{d} {}", RU[idx]),
        crate::i18n::Lang::Zh => format!("{m}月{d}日"),
        crate::i18n::Lang::En => format!("{} {d}", EN[idx]),
    }
}

/// rewards.ts giftRefusal: the Worker's refusal of a gift key, in words.
pub fn gift_refusal(code: &str) -> String {
    match code {
        "signin" => L!("Войди через кнопку «Войти»"),
        "empty" => L!("Введи код с сайта"),
        "taken" => L!("Этот код уже использован другим аккаунтом"),
        "already" => L!("Подарок уже открыт на этом аккаунте"),
        "notoken" => L!("Эта сборка не умеет принимать коды"),
        "offline" => L!("Воркер ивента не ответил. Попробуй позже"),
        _ => L!("Такого кода нет. Проверь буквы и цифры"),
    }
}

/// views/event.ts join: why a side cannot be taken now, in words ("" when it can, or when it is taken).
pub fn why_blocked(join: &Join) -> String {
    match join {
        Join::Ok | Join::No(JoinWhy::Chosen, _) => String::new(),
        Join::No(JoinWhy::SignIn, _) => L!("Войди через Discord, чтобы выбрать сторону"),
        Join::No(JoinWhy::Young, age_days) => {
            L!("Сторону выбирают аккаунты старше {0} дн., твоему {1} дн.", MIN_AGE_DAYS, age_days)
        }
        Join::No(JoinWhy::Unknown, _) => L!("Не удалось узнать возраст аккаунта, сторона закрыта"),
        Join::No(JoinWhy::Offline, _) => L!("Сервер ивента не отвечает, стороны появятся, когда он ответит"),
    }
}

/// "3 votes of 3": the chip over a panel.
pub fn votes_chip(used: usize, of: usize) -> String {
    L!("Голосов: {0} из {1}", used, of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_download_key_names_category_group_and_mod() {
        assert_eq!(download_key("heroes", Some("pudge"), "Crown").as_deref(), Some("heroes/pudge/Crown"));
        assert_eq!(download_key("terrains", None, "Plain").as_deref(), Some("terrains/Plain"));
        assert_eq!(download_key("terrains", Some(""), "Plain").as_deref(), Some("terrains/Plain"));
        assert_eq!(download_key("tools", None, "Viewer"), None);
        assert_eq!(download_key("heroes", None, ""), None);
    }

    #[test]
    fn the_worker_is_asked_seldom_off_the_screen() {
        use std::time::Duration;
        let s = Duration::from_secs;
        assert!(poll_due(false, Poll::Game, None));
        assert!(!poll_due(true, Poll::Game, Some(s(59))));
        assert!(poll_due(true, Poll::Game, Some(s(60))));
        assert!(!poll_due(true, Poll::Road, Some(s(119))));
        assert!(poll_due(true, Poll::Road, Some(s(120))));
        assert!(!poll_due(false, Poll::Game, Some(s(1799))));
        assert!(poll_due(false, Poll::Road, Some(s(1800))));
    }

    fn hidden(id: &str, item: &str, from: &str, to: &str) -> Hidden {
        Hidden { id: id.into(), item_id: item.into(), name: item.to_uppercase(), from: from.into(), to_key: stash_key(id, to), found: false }
    }

    fn opt(id: &str) -> crate::items_data::ItemOption {
        crate::items_data::ItemOption { id: id.into(), name: id.to_string().into(), ..Default::default() }
    }

    #[test]
    fn a_stash_is_found_among_the_slots_by_its_key() {
        assert_eq!(stash_key("s1", "item:pudge:head"), "a79d61a49e300f60");
        let t = hidden("s1", "crown", "item:axe:head", "item:pudge:head");
        let mut placed = std::collections::HashMap::new();
        assert!(place_hidden(std::slice::from_ref(&t), &["item:axe:head", "item:pudge:head"], &mut placed));
        assert_eq!(placed.get("s1").map(String::as_str), Some("item:pudge:head"));
        // placed once, and dropped with the stash
        assert!(!place_hidden(&[t], &["item:pudge:head"], &mut placed));
        assert!(!place_hidden(&[], &[], &mut placed));
        assert!(placed.is_empty());
    }

    #[test]
    fn a_hidden_item_leaves_its_slot_and_shows_in_another() {
        let t = hidden("s1", "crown", "item:axe:head", "item:pudge:head");
        let placed = std::collections::HashMap::from([("s1".to_string(), "item:pudge:head".to_string())]);
        let none = |_: &str, _: &str| None;
        let ids = |v: Vec<crate::items_data::ItemOption>| v.into_iter().map(|o| o.id).collect::<Vec<_>>();
        let mine = vec![opt("a"), opt("crown"), opt("b")];
        assert_eq!(ids(with_stashes("item:axe:head", mine.clone(), std::slice::from_ref(&t), &placed, None, &none)), ["a", "b"]);
        // what is worn stays
        assert_eq!(ids(with_stashes("item:axe:head", mine, std::slice::from_ref(&t), &placed, Some("crown"), &none)), ["a", "crown", "b"]);
        let there = ids(with_stashes("item:pudge:head", vec![opt("x"), opt("y"), opt("z")], std::slice::from_ref(&t), &placed, None, &none));
        assert_eq!(there.len(), 4);
        assert_ne!(there[0], "stash:s1");
        assert!(there.contains(&"stash:s1".to_string()));
        // a found one is an ordinary item again
        let found = Hidden { found: true, ..t };
        assert_eq!(ids(with_stashes("item:axe:head", vec![opt("crown")], &[found], &placed, None, &none)), ["crown"]);
        assert_eq!(stash_of_card("stash:s1"), Some("s1"));
        assert_eq!(stash_of_card("s1"), None);
    }

    #[test]
    fn the_hide_vote_follows_the_votes_left() {
        let mine = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p = Some(Side::Pranksters);
        assert!(hide_vote(Some(Side::Keepers), "a", None, true, &[], &[]).is_none());
        assert!(hide_vote(p, "", None, true, &[], &[]).is_none());
        assert!(hide_vote(p, "e", Some("e"), true, &[], &[]).is_none());
        assert!(hide_vote(p, "a", None, false, &[], &[]).is_none());
        assert!(hide_vote(p, "stash:s", None, true, &[], &[]).is_none());
        assert!(hide_vote(p, "crown", None, true, &[hidden("s1", "crown", "f", "t")], &[]).is_none());
        let free = hide_vote(p, "a", None, true, &[], &mine(&["b"])).unwrap();
        assert!(!free.on && !free.off);
        assert!(hide_vote(p, "a", None, true, &[], &mine(&["a"])).unwrap().on);
        assert!(hide_vote(p, "a", None, true, &[], &mine(&["x", "y", "z"])).unwrap().off);
        assert!(hide_vote(p, "x", None, true, &[], &mine(&["x", "y", "z"])).unwrap().on);
    }

    #[test]
    fn a_mark_is_crossed_once_by_the_count() {
        assert_eq!(crossed_mark(4999, 5000), Some(5000));
        assert_eq!(crossed_mark(5000, 5001), None);
        assert_eq!(crossed_mark(4000, 16000), Some(15000));
        assert_eq!(crossed_mark(10, 10), None);
    }

    #[test]
    fn the_road_fills_between_marks_by_the_count() {
        assert_eq!(road_fill(0), 0.);
        assert_eq!(road_fill(2500), 10.);
        assert_eq!(road_fill(5000), 20.);
        assert_eq!(road_fill(80_000), 100.);
        assert_eq!(road_fill(500_000), 100.);
    }

    #[test]
    fn the_clock_runs_in_minutes_and_hours() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(61_000), "1:01");
        assert_eq!(clock(60_001), "1:01");
        assert_eq!(clock(3_600_000), "1:00:00");
        assert_eq!(clock(-5), "0:00");
    }

    #[test]
    fn moments_are_read_from_the_workers_text() {
        assert_eq!(parse_iso("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso("2000-03-01T00:00:00Z"), Some(951_868_800_000));
        assert_eq!(parse_iso("2000-02-29T12:00:01Z"), Some(951_825_601_000));
        assert_eq!(parse_iso("soon"), None);
        assert_eq!(parse_iso("2026-13-01T00:00:00Z"), None);
        assert_eq!(day_month(951_868_800_000), "01.03");
        assert_eq!(day_month(951_868_800_000 - 1), "29.02");
    }

    #[test]
    fn the_days_of_an_event_include_both_ends() {
        let a = parse_iso("2026-12-20T00:00:00Z").unwrap();
        let b = parse_iso("2027-01-03T00:00:00Z").unwrap();
        assert_eq!(event_days(a, b), 14);
        let end = parse_iso("2027-01-02T23:59:59Z").unwrap();
        assert_eq!(event_days(a, end), 14);
        assert_eq!(event_days(b, a), 0);
    }

    #[test]
    fn a_line_keeps_its_words_by_its_id() {
        let ways = || vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(pick(4, ways()), "b");
        assert_eq!(pick(4, ways()), pick(4, ways()));
        assert_eq!(pick(-1, ways()), "c");
    }

    #[test]
    fn the_players_own_side_and_hints_are_read() {
        let g = json!({
            "days": { "keepers": 2, "pranksters": 1 },
            "today": { "keepers": 10.4, "pranksters": 7 },
            "watchable": ["head", "weapon", "back"],
            "stashes": [
                { "id": "s1", "name": "Crown", "fromEquip": "head", "fromHero": "pudge", "found": null, "toKey": "k" },
                { "id": "s2", "name": "Blade", "fromEquip": "weapon", "fromHero": "axe", "found": "Ann", "toKey": "k" }
            ],
            "feed": [{ "id": 1, "kind": "unknown", "who": "x", "side": null, "at": 5 }],
            "me": {
                "side": "keepers", "mine": 40, "todayGames": 25, "join": { "ok": false, "why": "chosen" },
                "myWatch": ["head"], "watch": [{ "equip": "head", "votes": 3, "mine": true }, { "equip": "back", "votes": 1, "mine": false }],
                "hints": { "s1": "str" }
            }
        });
        let v = view_of(&g);
        assert_eq!(v.side, Some(Side::Keepers));
        assert_eq!(v.days, [2, 1]);
        assert_eq!(v.day_avg, [10, 7]);
        assert_eq!(v.today, 25);
        assert_eq!(v.join, Join::No(JoinWhy::Chosen, 0));
        assert_eq!(v.stashes[0].attr, "str");
        assert!(v.stashes[0].watched && !v.stashes[1].watched);
        assert_eq!(v.stashes[1].found.as_deref(), Some("Ann"));
        // a line that is not news is dropped
        assert!(v.feed.is_empty());
        let Some(Panel::Keepers { cats, used }) = v.panel else { panic!("a keeper has the watch panel") };
        assert_eq!(used, 1);
        assert_eq!(cats.iter().map(|c| c.equip.as_str()).collect::<Vec<_>>(), ["head", "back", "weapon"]);
        assert!(cats[0].top && cats[1].top && !cats[2].top);
        assert!(cats[0].mine && !cats[1].mine);
    }

    #[test]
    fn a_pranksters_candidates_are_marked_by_votes_and_rank() {
        let cands: Vec<Value> = (0..8).map(|i| json!({ "itemId": format!("i{i}"), "name": "N", "fromEquip": "head", "votes": 8 - i })).collect();
        let g = json!({ "me": { "side": "pranksters", "join": { "ok": true }, "myVotes": ["i1"], "candidates": cands } });
        let Some(Panel::Pranksters { cands, used }) = view_of(&g).panel else { panic!("a prankster has the vote panel") };
        assert_eq!(used, 1);
        assert_eq!(cands.len(), SHOWN);
        assert_eq!(cands.iter().filter(|c| c.top).count(), HIDDEN);
        assert!(cands[1].mine && !cands[0].mine);
    }

    #[test]
    fn without_an_account_or_a_young_one_a_side_is_closed() {
        assert_eq!(view_of(&json!({})).join, Join::No(JoinWhy::SignIn, 0));
        let g = json!({ "me": { "join": { "ok": false, "why": "young", "days": 5 } } });
        assert_eq!(view_of(&g).join, Join::No(JoinWhy::Young, 9));
        let late = json!({ "me": { "join": { "ok": false, "why": "young", "days": 99 } } });
        assert_eq!(view_of(&late).join, Join::No(JoinWhy::Young, 0));
        assert_eq!(view_of(&json!({ "me": { "join": { "ok": true } } })).join, Join::Ok);
    }

    #[test]
    fn the_feed_gives_points_of_a_find_and_of_an_escape() {
        let find = feed_row(&json!({ "id": 3, "kind": "find", "who": "Ann", "side": "keepers", "title": "Crown", "minutes": 20, "points": 120, "at": 9 })).unwrap();
        assert_eq!((find.points, find.at, find.side), (Some(120), 9, Some(Side::Keepers)));
        assert!(find.text.contains("«Crown»") && find.text.contains("20"));
        let esc = feed_row(&json!({ "id": 4, "kind": "escape", "who": "pranksters", "title": "Crown", "minutes": 30, "held": 130, "at": 10 })).unwrap();
        assert_eq!(esc.points, Some(130));
        let ms = feed_row(&json!({ "id": 6, "kind": "milestone", "who": "Ann", "title": "Ward", "score": 5000, "at": 12 })).unwrap();
        assert!(ms.text.contains("«Ward»"));
        assert!(feed_row(&json!({ "id": 5, "kind": "download", "who": "Ann", "at": 1 })).is_none());
    }

    #[test]
    fn why_blocked_reports_account_age_and_unknown() {
        let msg = why_blocked(&Join::No(JoinWhy::Young, 9));
        assert!(msg.contains("14") && msg.contains("9"), "unexpected msg: {msg}");
        let unk = view_of(&json!({ "me": { "join": { "ok": false, "why": "unknown" } } }));
        assert_eq!(unk.join, Join::No(JoinWhy::Unknown, 0));
        assert!(!why_blocked(&unk.join).is_empty());
        assert!(event_season_at(WINTER_WINDOW.0));
        assert!(!event_season_at(WINTER_WINDOW.1));
    }
}
