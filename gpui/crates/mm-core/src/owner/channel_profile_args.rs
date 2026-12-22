//! What the profile's channels may be handed: the badge events a moderator edits, the people a badge is
//! given to, and what a person chose to show on their page. channel_args.rs lists the channels and
//! the settings and builds each check from these.

use serde_json::Value;

use super::channel_args::{bool_, custom, fail, list, one_of, optional, shape, str_, Check};

/// The services a profile link may name; the address is checked apart (https_link).
pub(super) fn link_types() -> Check {
    one_of(&[
        Some("github"),
        Some("telegram"),
        Some("steam"),
        Some("discord"),
        Some("youtube"),
        Some("twitch"),
        Some("vk"),
        Some("site"),
    ])
}

/// An event's id on the account service: 2-40 of a-z, 0-9 and a dash, not starting with a dash.
pub(super) fn badge_id() -> Check {
    custom(|v| {
        let ok = v.and_then(Value::as_str).is_some_and(|s| {
            (2..=40).contains(&s.len())
                && !s.starts_with('-')
                && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
        if ok {
            None
        } else {
            fail("an event id of a-z, 0-9 and dashes, 2-40 characters")
        }
    })
}

pub(super) fn badge_event() -> Check {
    shape(vec![
        ("id", badge_id()),
        ("kind", one_of(&[Some("event"), Some("award")])),
        ("name", str_(60, 1)),
        ("about", optional(str_(200, 0))),
        ("icon", optional(str_(40, 1))),
        ("roleId", optional(str_(25, 0))),
        ("tiers", optional(tier_names())),
    ])
}

/// The names of a multi-level award's levels: one to six.
fn tier_names() -> Check {
    let names = list(str_(30, 1), 6);
    Box::new(move |v| match v.and_then(Value::as_array) {
        Some(a) if a.is_empty() => fail("1-6 level names"),
        _ => names(v),
    })
}

/// A badge level a moderator sets: a whole number, 0 takes it away.
pub(super) fn level() -> Check {
    Box::new(|v| match v.and_then(Value::as_f64) {
        Some(x) if x.fract() == 0.0 && (0.0..=4.0).contains(&x) => None,
        _ => fail("a whole number from 0 to 4"),
    })
}

/// The level an award with levels is given at: a whole number up to six, 0 for its first.
pub(super) fn award_level() -> Check {
    Box::new(|v| match v.and_then(Value::as_f64) {
        Some(x) if x.fract() == 0.0 && (0.0..=6.0).contains(&x) => None,
        _ => fail("a whole number from 0 to 6"),
    })
}

/// The badges the service works out itself, which a moderator may raise.
pub(super) fn level_badge() -> Check {
    one_of(&[
        Some("tenure"),
        Some("liked"),
        Some("author"),
        Some("reach"),
        Some("presets"),
        Some("collector"),
        Some("hours"),
    ])
}

/// People a moderator names: Discord ids, author names, profile handles; fifty of each at most.
pub(super) fn targets() -> Check {
    shape(vec![
        ("ids", optional(list(str_(25, 5), 50))),
        ("authors", optional(list(str_(crate::social::MAX_AUTHOR, 1), 50))),
        ("handles", optional(list(str_(40, 1), 50))),
    ])
}

/// One person: a Discord id, a profile handle or an author name, and only one of them.
pub(super) fn target() -> Check {
    let one = shape(vec![
        ("id", optional(str_(25, 5))),
        ("handle", optional(str_(40, 1))),
        ("author", optional(str_(crate::social::MAX_AUTHOR, 1))),
    ]);
    Box::new(move |v| {
        one(v).or_else(|| {
            let named = v.and_then(Value::as_object).map_or(0, |o| o.values().filter(|x| !x.is_null()).count());
            if named == 1 {
                None
            } else {
                fail("exactly one of id, handle, author")
            }
        })
    })
}

/// A link as the account service takes it: a string, and an https address.
fn link_url() -> Check {
    let text = str_(300, 9);
    Box::new(move |v| text(v).or_else(|| https_link(v)))
}

/// What a person chose to show on their profile page, as the account service reads it.
pub(super) fn people_choice() -> Check {
    let sections = ["works", "badges", "links", "presets", "likes", "follows", "stats"];
    shape(vec![
        ("visibility", optional(one_of(&[Some("public"), Some("private")]))),
        ("show", optional(shape(sections.iter().map(|k| (*k, optional(bool_()))).collect()))),
        ("links", optional(list(shape(vec![("type", link_types()), ("url", link_url())]), 8))),
        (
            "pinned",
            optional(shape(vec![
                ("works", optional(list(str_(300, 1), 6))),
                ("badges", optional(list(str_(40, 1), 3))),
            ])),
        ),
    ])
}

/// A profile link: https, short, nothing a page could be fooled by. Which host goes with which
/// service the window checks (renderer/profile/links.ts); here only that it is a plain https address.
pub(super) fn https_link(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    let ok = s.len() <= 300
        && s.starts_with("https://")
        && s.len() > "https://".len()
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        && !s["https://".len()..].split('/').next().unwrap_or("").contains('@');
    (!ok).then(|| "an https address".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner::channel_args::check_args;
    use serde_json::json;

    fn bad(channel: &str, args: Vec<Value>) -> bool {
        check_args(channel, &args).is_some()
    }

    #[test]
    fn a_grant_takes_targets_and_a_level() {
        assert!(!bad("badges:grant", vec![json!("verified"), json!({ "handles": ["abc123"] })]));
        assert!(!bad(
            "badges:grant",
            vec![json!("hall-of-fame"), json!({ "ids": ["123456789012345678"], "authors": ["Name"] }), json!(3)]
        ));
        assert!(bad("badges:grant", vec![json!("verified"), json!({ "nick": ["x"] })]));
        assert!(bad("badges:grant", vec![json!("verified"), json!({}), json!(7)]));
        assert!(bad("badges:grant", vec![json!("verified"), json!({}), json!(1.5)]));
        let many: Vec<String> = (0..51).map(|i| format!("name{i}")).collect();
        assert!(bad("badges:grant", vec![json!("verified"), json!({ "authors": many })]));
    }

    #[test]
    fn a_revoke_names_exactly_one_person() {
        assert!(!bad("badges:revoke", vec![json!("verified"), json!({ "handle": "abc123" })]));
        assert!(bad("badges:revoke", vec![json!("verified"), json!({})]));
        assert!(bad("badges:revoke", vec![json!("verified"), json!({ "id": "123456789012345678", "handle": "x" })]));
        assert!(bad("badges:revoke", vec![json!("verified"), json!("123456789012345678")]));
    }

    #[test]
    fn a_level_is_for_a_computed_badge_from_zero_to_four() {
        let who = json!({ "authors": ["Name"] });
        assert!(!bad("badges:setLevel", vec![json!("reach"), json!(0), who.clone()]));
        assert!(!bad("badges:setLevel", vec![json!("liked"), json!(4), who.clone()]));
        assert!(bad("badges:setLevel", vec![json!("verified"), json!(1), who.clone()]));
        assert!(bad("badges:setLevel", vec![json!("reach"), json!(5), who.clone()]));
        assert!(bad("badges:setLevel", vec![json!("reach"), json!(-1), who]));
    }

    #[test]
    fn an_award_carries_one_to_six_level_names() {
        let event = |extra: Value| {
            let mut e = json!({ "id": "verified", "kind": "award", "name": "Проверенный" });
            e.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            e
        };
        assert!(!bad("badges:saveEvent", vec![event(json!({}))]));
        assert!(!bad("badges:saveEvent", vec![event(json!({ "tiers": ["A", "B"] }))]));
        assert!(bad("badges:saveEvent", vec![event(json!({ "tiers": [] }))]));
        assert!(!bad("badges:saveEvent", vec![event(json!({ "tiers": ["1", "2", "3", "4", "5", "6"] }))]));
        assert!(bad("badges:saveEvent", vec![event(json!({ "tiers": ["1", "2", "3", "4", "5", "6", "7"] }))]));
        assert!(!bad("badges:grant", vec![json!("verified"), json!({ "ids": ["123456"] }), json!(6)]));
        assert!(bad("badges:grant", vec![json!("verified"), json!({ "ids": ["123456"] }), json!(7)]));
        assert!(!bad("badges:claimEvent", vec![json!("season-2-road")]));
        assert!(bad("badges:claimEvent", vec![json!("Season 2")]));
        assert!(bad("badges:saveEvent", vec![event(json!({ "kind": "medal" }))]));
    }
}
