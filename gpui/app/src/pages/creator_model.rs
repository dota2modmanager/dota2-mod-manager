//! The author's desk without a window: the catalog's rules for a mod's name (creator/naming.ts),
//! the author's own mods (published.ts), the history's states (history.ts), the role colours
//! (roles.ts) and the rule for when a draft may be sent. Tests port test/creator-*.test.ts.

use serde_json::Value;

/// naming.ts HERO_CATEGORIES: a hero's mod carries the hero's name.
pub const HERO_CATEGORIES: [&str; 4] = ["heroes", "hero-items", "herofx", "hero-sounds"];
const LONG_HEROES: [&str; 2] = ["keeperofthelight", "naturesprophet"];
const DEFAULT_LIMIT: usize = 29;
/// published.ts AUTHOR_MAX
pub const AUTHOR_MAX: usize = 80;

pub fn is_hero_category(c: &str) -> bool {
    HERO_CATEGORIES.contains(&c)
}

/// naming.ts bare: lower case letters and digits only.
pub fn bare(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

pub fn name_limit(hero: &str) -> usize {
    if LONG_HEROES.contains(&bare(hero).as_str()) { 39 } else { DEFAULT_LIMIT }
}

/// naming.ts heroAsName: a hyphen stays, other symbols and apostrophes do not.
pub fn hero_as_name(hero: &str) -> String {
    let mut s = String::new();
    for c in hero.chars() {
        if c == '\'' || c == '\u{2019}' {
            continue;
        }
        s.push(if c.is_ascii_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' });
    }
    let mut out = String::new();
    let mut last = ' ';
    for c in s.chars() {
        if c == '-' && last == '-' {
            continue;
        }
        out.push(c);
        last = c;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// naming.ts cleanName: what the catalog takes, one space between words, at most `max` characters.
pub fn clean_name(raw: &str, max: usize) -> String {
    let mut kept = String::new();
    for ch in raw.chars() {
        if !(ch.is_ascii_alphanumeric() || ch == ' ' || ch == '-') {
            continue;
        }
        let after_break = kept.is_empty() || kept.ends_with([' ', '-']);
        if (ch == ' ' || ch == '-') && after_break {
            continue;
        }
        if kept.chars().count() >= max {
            break;
        }
        kept.push(ch);
    }
    kept.trim().trim_end_matches([' ', '-']).to_string()
}

/// naming.ts titleCaseWords: a first capital on every word, apostrophes kept inside a word.
pub fn title_case_words(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            // one apostrophe followed by letters stays inside the word
            if j + 1 < chars.len() && chars[j] == '\'' && chars[j + 1].is_ascii_alphabetic() {
                j += 1;
                while j < chars.len() && chars[j].is_ascii_alphabetic() {
                    j += 1;
                }
            }
            let mut start = true;
            for &c in &chars[i..j] {
                if c == '\'' {
                    start = false;
                    out.push(c);
                } else {
                    out.push(if start { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
                    start = false;
                }
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// naming.ts ensureHero: the hero's name at the front when the name does not carry it yet.
pub fn ensure_hero(name: &str, hero: &str) -> String {
    let label = hero_as_name(hero);
    if label.is_empty() {
        return name.to_string();
    }
    if name.is_empty() {
        return label;
    }
    if bare(name).contains(&bare(hero)) {
        return name.to_string();
    }
    let combined = format!("{label} {name}");
    if combined.chars().count() <= name_limit(hero) { combined } else { name.to_string() }
}

/// naming.ts nameFor: the name as it is saved.
pub fn name_for(raw: &str, hero: &str, hero_category: bool) -> String {
    let cleaned = title_case_words(&clean_name(raw, name_limit(hero)));
    if hero_category { ensure_hero(&cleaned, hero) } else { cleaned }
}

/// naming.ts heroIn: the longest hero a name already carries.
pub fn hero_in(name: &str, heroes: &[String]) -> Option<String> {
    let key = bare(name);
    let mut found: Option<&String> = None;
    for hero in heroes {
        let token = bare(hero);
        if !token.is_empty() && key.contains(&token) && found.is_none_or(|f| token.len() > bare(f).len()) {
            found = Some(hero);
        }
    }
    found.cloned()
}

/// naming.ts swapHero: the hero a name carries replaced by the picked one.
pub fn swap_hero(name: &str, next: &str, heroes: &[String]) -> Option<String> {
    let found = hero_in(name, heroes)?;
    if next.is_empty() {
        return None;
    }
    let joined: String = found
        .to_lowercase()
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .collect();
    if joined.is_empty() {
        return None;
    }
    // the name's letters and digits with where each sits, matched at word edges only
    let alnum: Vec<(usize, char)> =
        name.char_indices().filter(|(_, c)| c.is_ascii_alphanumeric()).map(|(i, c)| (i, c.to_ascii_lowercase())).collect();
    let want: Vec<char> = joined.chars().collect();
    let adjacent = |a: usize, b: usize| alnum[b].0 == alnum[a].0 + alnum[a].1.len_utf8();
    for p in 0..alnum.len() {
        if p + want.len() > alnum.len() || (p > 0 && adjacent(p - 1, p)) {
            continue;
        }
        let end = p + want.len() - 1;
        if (p..=end).zip(&want).any(|(k, w)| alnum[k].1 != *w) || (end + 1 < alnum.len() && adjacent(end, end + 1)) {
            continue;
        }
        let (from, to) = (alnum[p].0, alnum[end].0 + 1);
        let swapped = format!("{}{}{}", &name[..from], hero_as_name(next), &name[to..]);
        return Some(swapped.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    None
}

// ---- published.ts

pub fn same_mod(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && bare(a) == bare(b)
}

/// published.ts knownAuthor: the catalog's own spelling of `name`, or "".
pub fn known_author(name: &str, authors: &[String]) -> String {
    let want = name.trim();
    if want.is_empty() {
        return String::new();
    }
    authors.iter().find(|a| a.trim().eq_ignore_ascii_case(want)).cloned().unwrap_or_default()
}

/// published.ts authorAsTyped.
pub fn author_as_typed(value: &str, authors: &[String]) -> String {
    let typed: String = value.trim().chars().take(AUTHOR_MAX).collect::<String>().trim().to_string();
    if typed.is_empty() {
        return typed;
    }
    let known = known_author(&typed, authors);
    if known.is_empty() { typed } else { known }
}

/// published.ts startingAuthor: the name kept before, else the signed-in one.
pub fn starting_author(saved: &str, account: &str, authors: &[String]) -> String {
    let s = author_as_typed(saved, authors);
    if s.is_empty() { author_as_typed(account, authors) } else { s }
}

/// published.ts draftAuthor: (author, authorMode) for a new draft.
pub fn draft_author(name: &str, authors: &[String]) -> (String, &'static str) {
    let author = author_as_typed(name, authors);
    if author.is_empty() {
        return (String::new(), "skip");
    }
    let mode = if known_author(&author, authors).is_empty() { "new" } else { "existing" };
    (author, mode)
}

// ---- history.ts

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryState {
    Moderation,
    Accepted,
    Rejected,
}

pub fn state_of(item: &Value) -> HistoryState {
    match item["status"].as_str().unwrap_or("").to_lowercase().as_str() {
        "accepted" => HistoryState::Accepted,
        "rejected" => HistoryState::Rejected,
        _ => HistoryState::Moderation,
    }
}

/// history.ts countStates: all, on moderation, accepted, rejected.
pub fn count_states(items: &[Value]) -> [usize; 4] {
    let mut out = [items.len(), 0, 0, 0];
    for it in items {
        out[match state_of(it) {
            HistoryState::Moderation => 1,
            HistoryState::Accepted => 2,
            HistoryState::Rejected => 3,
        }] += 1;
    }
    out
}

/// A parsed `2026-11-27T12:00:00Z` as milliseconds since 1970, or None.
pub fn parse_iso(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let num = |a: usize, n: usize| -> Option<i64> { s.get(a..a + n)?.parse().ok() };
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (h, mi, sec) = if b.len() >= 19 && (b[10] == b'T' || b[10] == b' ') { (num(11, 2)?, num(14, 2)?, num(17, 2)?) } else { (0, 0, 0) };
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 24 + h) * 3600 + mi * 60 + sec) as f64 * 1000.)
}

/// history.ts newestFirst: a submission with no date goes last, in the order given.
pub fn newest_first(items: &[Value]) -> Vec<Value> {
    let t = |it: &Value| it["createdAt"].as_str().and_then(parse_iso).unwrap_or(f64::NEG_INFINITY);
    let mut v: Vec<(usize, &Value)> = items.iter().enumerate().collect();
    v.sort_by(|a, b| t(b.1).partial_cmp(&t(a.1)).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
    v.into_iter().map(|(_, x)| x.clone()).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgoUnit {
    Now,
    Min,
    Hour,
    Day,
    Month,
}

/// history.ts ago: how long ago, in the largest whole unit.
pub fn ago(iso: &str, now: f64) -> Option<(u64, AgoUnit)> {
    let at = parse_iso(iso)?;
    let min = ((now - at).max(0.) / 60_000.).floor() as u64;
    Some(if min < 1 {
        (0, AgoUnit::Now)
    } else if min < 60 {
        (min, AgoUnit::Min)
    } else if min < 60 * 24 {
        (min / 60, AgoUnit::Hour)
    } else if min < 60 * 24 * 30 {
        (min / (60 * 24), AgoUnit::Day)
    } else {
        (min / (60 * 24 * 30), AgoUnit::Month)
    })
}

/// published.ts recentSubmission: what the catalog last said about a mod, if worth a chip.
pub fn recent_submission(items: &[Value], name: &str, now: f64, days: f64) -> Option<Value> {
    let same: Vec<Value> = items.iter().filter(|it| same_mod(it["name"].as_str().unwrap_or(""), name)).cloned().collect();
    let last = newest_first(&same).into_iter().next()?;
    if state_of(&last) == HistoryState::Moderation {
        return Some(last);
    }
    let at = last["createdAt"].as_str().and_then(parse_iso)?;
    (now - at <= days * 86_400_000.).then_some(last)
}

/// published.ts publishedStats: mods, updates on moderation, updates turned down.
pub fn published_stats(mods: usize, items: &[Value]) -> (usize, usize, usize) {
    let updates: Vec<&Value> = items.iter().filter(|it| it["kind"] == "update").collect();
    let n = |s| updates.iter().filter(|it| state_of(it) == s).count();
    (mods, n(HistoryState::Moderation), n(HistoryState::Rejected))
}

/// One of the author's mods as the catalog lists it now.
#[derive(Clone)]
pub struct Published {
    pub name: String,
    pub category: String,
    pub category_label: String,
    pub preview: Option<String>,
    pub at: f64,
    pub styles: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    New,
    Name,
}

/// published.ts filterPublished: a name holding the query as typed or bare, in the category, in order.
pub fn filter_published(list: &[Published], query: &str, category: &str, sort: Sort) -> Vec<Published> {
    let q = query.trim().to_lowercase();
    let qb = bare(&q);
    let hit = |name: &str| q.is_empty() || name.to_lowercase().contains(&q) || (!qb.is_empty() && bare(name).contains(&qb));
    let mut kept: Vec<Published> = list.iter().filter(|p| (category.is_empty() || p.category == category) && hit(&p.name)).cloned().collect();
    match sort {
        Sort::Name => kept.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        Sort::New => kept.sort_by(|a, b| b.at.partial_cmp(&a.at).unwrap_or(std::cmp::Ordering::Equal)),
    }
    kept
}

/// published.ts categoryCounts: (id, label, n), the fullest first.
pub fn category_counts(list: &[Published]) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = vec![];
    for p in list {
        match out.iter_mut().find(|c| c.0 == p.category) {
            Some(c) => c.2 += 1,
            None => out.push((p.category.clone(), p.category_label.clone(), 1)),
        }
    }
    out.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
    out
}

// ---- roles.ts

/// What the head takes from the account's role: the card's tint and the chip's colour, 0xRRGGBB.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RoleLook {
    pub card: Option<u32>,
    pub chip: Option<u32>,
    pub glow: Option<u32>,
    pub rain: Option<u32>,
}

pub fn role_look(frame: &str) -> RoleLook {
    let none = RoleLook { card: None, chip: None, glow: None, rain: None };
    let key = frame.trim().to_lowercase();
    let (card, chip, glow, rain) = match key.as_str() {
        "" => return none,
        "owner" => (Some(0xd4a037), Some(0xd4a037), None, None),
        "moderator" => (Some(0x2f8f4e), Some(0x4caf64), None, None),
        "booster" => (Some(0xf06292), Some(0xf06292), None, None),
        "modmaker" => (Some(0x8a15c4), Some(0xba44ff), Some(0xa78bfa), None),
        "contributor" => (Some(0xd98a1c), Some(0xe0901a), None, None),
        "contentcreator" => (Some(0x0e7490), Some(0x16a394), None, None),
        "minify" => (Some(0x22d3ee), Some(0x22b8d6), None, Some(0x67e8f9)),
        "modmanager" => (Some(0x8b5cf6), Some(0x8b5cf6), None, Some(0xb79cff)),
        "member" => (None, Some(0xa8906c), None, None),
        _ => (Some(0x64748b), Some(0x64748b), None, None),
    };
    RoleLook { card, chip, glow, rain }
}

// ---- sending

/// Whether a draft may be sent now: the build has a key, the terms are accepted, the core finds
/// nothing missing or refused, no sending of any draft is under way, and this one is not the one
/// already sent. A new try is the author's own press, never automatic: the first may have made
/// the pull request.
pub fn may_send(uploader: bool, consent: bool, missing: usize, problems: usize, sending_any: bool, busy: bool) -> bool {
    uploader && consent && missing == 0 && problems == 0 && !sending_any && !busy
}

/// Why the send button is off, as the update panel words it (UpdatePanel.tsx blocked), or None.
pub fn blocked_reason(uploader: bool, consent: bool, missing: usize, problems: usize) -> Option<&'static str> {
    if !uploader {
        Some("no_key")
    } else if !consent {
        Some("terms")
    } else if missing > 0 || problems > 0 {
        Some("missing")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn title_case() {
        assert_eq!(title_case_words("blue GLOW of the anti-mage"), "Blue Glow Of The Anti-Mage");
        assert_eq!(title_case_words("nature's prophet"), "Nature's Prophet");
    }

    #[test]
    fn cleaning_and_limits() {
        assert_eq!(clean_name("  Blue   glow!!  ", 29), "Blue glow");
        assert_eq!(clean_name("  Anti--Mage   Glow-  ", 29), "Anti-Mage Glow");
        assert_eq!(clean_name("Синий свет", 29), "");
        assert_eq!(clean_name(&"a".repeat(40), 29), "a".repeat(29));
        assert_eq!(name_limit("Anti-Mage"), 29);
        assert_eq!(name_limit("Nature's Prophet"), 39);
        assert_eq!(name_limit("Keeper of the Light"), 39);
    }

    #[test]
    fn hero_in_name() {
        assert_eq!(hero_as_name("Nature's Prophet"), "Natures Prophet");
        assert_eq!(hero_as_name("Anti-Mage"), "Anti-Mage");
        assert_eq!(ensure_hero("", "Anti-Mage"), "Anti-Mage");
        assert_eq!(ensure_hero("Blue Glow", "Anti-Mage"), "Anti-Mage Blue Glow");
        assert_eq!(ensure_hero("Anti-Mage Blue Glow", "Anti-Mage"), "Anti-Mage Blue Glow");
        assert_eq!(ensure_hero("Blue Glow", "Keeper of the Light"), "Keeper of the Light Blue Glow");
        assert_eq!(ensure_hero("Blue Glow", "Nature's Prophet"), "Natures Prophet Blue Glow");
    }

    #[test]
    fn swapping_hero() {
        let heroes = s(&["Anti-Mage", "Axe", "Nature's Prophet"]);
        assert_eq!(hero_in("Anti-Mage Blue Glow", &heroes).as_deref(), Some("Anti-Mage"));
        assert_eq!(swap_hero("Anti-Mage Blue Glow", "Axe", &heroes).as_deref(), Some("Axe Blue Glow"));
        assert_eq!(swap_hero("Blue Glow", "Axe", &heroes), None);
        assert_eq!(swap_hero("Antimage Blue Glow", "Axe", &s(&["Anti-Mage"])).as_deref(), Some("Axe Blue Glow"));
    }

    #[test]
    fn saved_name() {
        assert_eq!(name_for("  blue   glow  ", "Anti-Mage", true), "Anti-Mage Blue Glow");
        assert_eq!(name_for("blue glow", "", false), "Blue Glow");
        assert_eq!(name_for("Синий свет", "", false), "");
    }

    #[test]
    fn names_and_authors() {
        assert!(same_mod("Anti-Mage Blade", "Anti Mage Blade"));
        assert!(!same_mod("", ""));
        let authors = s(&["H6rd", "Fleece"]);
        assert_eq!(author_as_typed("  h6rd ", &authors), "H6rd");
        assert_eq!(author_as_typed("Newbie", &authors), "Newbie");
        assert_eq!(author_as_typed(&"x".repeat(100), &authors).chars().count(), 80);
        assert_eq!(starting_author("", "fleece", &authors), "Fleece");
        assert_eq!(draft_author("fleece", &authors), ("Fleece".to_string(), "existing"));
        assert_eq!(draft_author("Newbie", &authors), ("Newbie".to_string(), "new"));
        assert_eq!(draft_author("  ", &authors), (String::new(), "skip"));
    }

    #[test]
    fn states() {
        assert_eq!(state_of(&json!({"status": "Accepted"})), HistoryState::Accepted);
        assert_eq!(state_of(&json!({"status": "rejected"})), HistoryState::Rejected);
        assert_eq!(state_of(&json!({"status": "queued"})), HistoryState::Moderation);
        assert_eq!(state_of(&json!({})), HistoryState::Moderation);
        let items = vec![json!({"status": "accepted"}), json!({"status": "rejected"}), json!({}), json!({"status": "accepted"})];
        assert_eq!(count_states(&items), [4, 1, 2, 1]);
        assert_eq!(count_states(&[]), [0, 0, 0, 0]);
    }

    #[test]
    fn newest_and_ago() {
        let a = json!({"name": "a", "createdAt": "2026-11-01T10:00:00Z"});
        let b = json!({"name": "b", "createdAt": "2026-11-20T10:00:00Z"});
        let c = json!({"name": "c"});
        let d = json!({"name": "d", "createdAt": "not a date"});
        let order: Vec<String> = newest_first(&[a, c, b, d]).iter().map(|x| x["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(order, ["b", "a", "c", "d"]);
        let now = parse_iso("2026-11-27T12:00:00Z").unwrap();
        assert_eq!(ago("2026-11-27T11:59:40Z", now), Some((0, AgoUnit::Now)));
        assert_eq!(ago("2026-11-27T11:15:00Z", now), Some((45, AgoUnit::Min)));
        assert_eq!(ago("2026-11-27T07:00:00Z", now), Some((5, AgoUnit::Hour)));
        assert_eq!(ago("2026-11-20T12:00:00Z", now), Some((7, AgoUnit::Day)));
        assert_eq!(ago("2026-08-01T12:00:00Z", now), Some((3, AgoUnit::Month)));
        assert_eq!(ago("", now), None);
        assert_eq!(ago("2026-11-28T12:00:00Z", now), Some((0, AgoUnit::Now)));
    }

    #[test]
    fn recent_and_stats() {
        let now = parse_iso("2026-11-27T12:00:00Z").unwrap();
        let old = json!({"name": "Anti Mage Blade", "status": "accepted", "createdAt": "2026-08-01T12:00:00Z"});
        let waiting = json!({"name": "Axe", "kind": "update", "createdAt": "2026-01-01T12:00:00Z"});
        let fresh = json!({"name": "Pudge", "status": "rejected", "kind": "update", "createdAt": "2026-11-20T12:00:00Z"});
        let items = vec![old, waiting, fresh];
        assert!(recent_submission(&items, "Anti-Mage Blade", now, 30.).is_none());
        assert!(recent_submission(&items, "Axe", now, 30.).is_some());
        assert!(recent_submission(&items, "Pudge", now, 30.).is_some());
        assert_eq!(published_stats(5, &items), (5, 1, 1));
    }

    #[test]
    fn toolbar() {
        let p = |name: &str, cat: &str, at: f64| Published {
            name: name.into(), category: cat.into(), category_label: cat.into(), preview: None, at, styles: 1,
        };
        let list = vec![p("Anti-Mage Blade", "heroes", 1.), p("Zeus Cloud", "weather", 3.), p("Axe Fire", "heroes", 2.)];
        let names = |v: Vec<Published>| v.into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(filter_published(&list, "antimage", "", Sort::New)), ["Anti-Mage Blade"]);
        assert_eq!(names(filter_published(&list, "", "heroes", Sort::New)), ["Axe Fire", "Anti-Mage Blade"]);
        assert_eq!(names(filter_published(&list, "", "", Sort::Name)), ["Anti-Mage Blade", "Axe Fire", "Zeus Cloud"]);
        assert_eq!(category_counts(&list)[0], ("heroes".to_string(), "heroes".to_string(), 2));
    }

    #[test]
    fn roles() {
        assert_eq!(role_look("moderator"), RoleLook { card: Some(0x2f8f4e), chip: Some(0x4caf64), glow: None, rain: None });
        assert_eq!(role_look("ModManager").rain, Some(0xb79cff));
        assert_eq!(role_look("modmaker").glow, Some(0xa78bfa));
        assert_eq!(role_look("member"), RoleLook { card: None, chip: Some(0xa8906c), glow: None, rain: None });
        assert_eq!(role_look(""), RoleLook { card: None, chip: None, glow: None, rain: None });
        assert_eq!(role_look("somethingnew").card, Some(0x64748b));
    }

    #[test]
    fn sending_rule() {
        assert!(may_send(true, true, 0, 0, false, false));
        assert!(!may_send(false, true, 0, 0, false, false), "no key in the build");
        assert!(!may_send(true, false, 0, 0, false, false), "terms not accepted");
        assert!(!may_send(true, true, 1, 0, false, false), "something missing");
        assert!(!may_send(true, true, 0, 2, false, false), "something refused");
        assert!(!may_send(true, true, 0, 0, true, false), "a sending is under way");
        assert!(!may_send(true, true, 0, 0, false, true), "a file is being attached");
        assert_eq!(blocked_reason(true, true, 0, 0), None);
        assert_eq!(blocked_reason(true, false, 0, 0), Some("terms"));
    }
}
