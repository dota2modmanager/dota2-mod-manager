//! Pure unit tests for `seo::state` and `seo::fmt`, porting every test case from
//! `test/seo-state.test.js` plus JS/Rust state-block cross-compatibility and JS formatting checks.

use serde_json::{json, Value};

use super::fmt::{
    as_bing_date, day_ago_from, delta, delta_pos, encode_uri_component, fmt_num, js_num, js_round,
    js_slice_prefix, movement, pct, plural, safe, to_fixed_0, to_fixed_1, total_of,
};
use super::state::{
    count_locs, ctr, decode_state, encode_state, latest_week_of_queries, position_buckets,
    previous_state, state_from_tables, BingQueryInput, QueryRow,
};

const FIXTURE: &str = include_str!("fixture_2026_09_14.md");

// Produced by Node 24 running `tools/seo-state.mjs`'s `encodeState` on:
// { checkedAt: '2026-09-14', sitemapPages: 358, bing: { clicks: 199, impressions: 1681 },
//   google: { clicks: 1923, impressions: 14311, position: 6.2, ctr: 13.4 },
//   gQueries: { 'dota 2 mods': { i: 490, p: 4 } } }
const JS_ENCODED_COMMENT: &str = concat!(
    "## Search, week of 2026-09-14\n\n",
    "<!-- seo-state:v1 H4sIAAAAAAAACl2NOw7CMBQEr4K2dqL4QxS/jhvAEYJjmad8bMWminx3FDooZzXaOeBe3s1+uhUQ",
    "VKf6prONNBDIXPw6pvsYfAbp6yDw5C2ADriF3ZxB0loBXtPuc+a4nUs/yCoQYgyL/1WV/neNllIgxcyF4wbqWyXgyg6S",
    "ujXnzePtdz7zB6ZYxou6rHH6IoOM7QQSyNRaP6pqjVLIAAAA -->\n",
);

#[test]
fn report_from_before_state_block_gives_back_headline_numbers() {
    let s = state_from_tables(FIXTURE).expect("fixture should parse");
    assert_eq!(
        s.get("bing"),
        Some(&json!({ "clicks": 199, "impressions": 1681 }))
    );
    assert_eq!(s.get("bingIndex"), Some(&json!(348)));
    assert_eq!(s.get("bingCrawled"), Some(&json!(853)));
    assert_eq!(
        s.get("google"),
        Some(&json!({ "clicks": 1923, "impressions": 14311, "position": 6.2 }))
    );
    assert_eq!(s.get("googlePages"), Some(&json!(275)));
    assert_eq!(
        s.get("yandex"),
        Some(&json!({ "sqi": 10, "inSearch": 360, "excluded": 0 }))
    );
    assert_eq!(
        s.get("yandexTraffic"),
        Some(&json!({ "shows": 5520, "clicks": 879 }))
    );
    assert_eq!(
        s.get("fromTables"),
        Some(&json!(true)),
        "a state read off tables says so, so \"new this week\" can stay quiet"
    );
}

#[test]
fn query_tables_come_back_from_tables() {
    let s = state_from_tables(FIXTURE).expect("fixture should parse");
    for key in ["queries", "gQueries", "yQueries"] {
        let map = s
            .get(key)
            .and_then(Value::as_object)
            .unwrap_or_else(|| panic!("{key} is missing"));
        assert!(!map.is_empty(), "{key} is empty");
        let first = map.values().next().unwrap();
        assert!(first.get("i").and_then(Value::as_f64).is_some());
        assert!(first.get("p").and_then(Value::as_f64).is_some());
    }
}

#[test]
fn state_block_survives_trip_and_wins_over_tables() {
    let state = json!({
        "google": { "clicks": 1, "impressions": 2, "position": 3 },
        "gQueries": { "dota 2 mods": { "i": 9, "p": 4.5 } },
    });
    let encoded = encode_state(&state).unwrap();
    let body = format!("{FIXTURE}\n\n{encoded}\n");
    assert_eq!(
        Value::Object(previous_state(&body)),
        state,
        "the block, not what the tables above it say"
    );
}

#[test]
fn block_is_invisible_in_rendered_comment() {
    let line = encode_state(&json!({ "a": 1 })).unwrap();
    assert!(line.starts_with("<!-- seo-state:v1 "));
    assert!(line.ends_with(" -->"));
    let payload = &line["<!-- seo-state:v1 ".len()..line.len() - " -->".len()];
    assert!(!payload.is_empty());
    assert!(payload
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')));
}

#[test]
fn reads_state_block_written_by_javascript() {
    let decoded = previous_state(JS_ENCODED_COMMENT);
    assert_eq!(
        Value::Object(decoded),
        json!({
            "checkedAt": "2026-09-14",
            "sitemapPages": 358,
            "bing": { "clicks": 199, "impressions": 1681 },
            "google": { "clicks": 1923, "impressions": 14311, "position": 6.2, "ctr": 13.4 },
            "gQueries": { "dota 2 mods": { "i": 490, "p": 4 } },
        })
    );
    assert!(decode_state(JS_ENCODED_COMMENT).is_some());
}

#[test]
fn non_report_comment_gives_nothing() {
    assert!(previous_state("Thanks, looks good").is_empty());
    assert!(previous_state("").is_empty());
    assert!(previous_state("<!-- seo-state:v1 not-base64-gzip -->").is_empty());
}

#[test]
fn click_through_rate_and_position_buckets() {
    assert_eq!(ctr(1923.0, 14311.0), Some(13.4));
    assert_eq!(ctr(5.0, 0.0), None);

    let b = position_buckets(&[
        QueryRow {
            query: String::new(),
            position: 1.2,
            impressions: 100.0,
            clicks: 30.0,
        },
        QueryRow {
            query: String::new(),
            position: 6.8,
            impressions: 50.0,
            clicks: 5.0,
        },
        QueryRow {
            query: String::new(),
            position: 14.0,
            impressions: 20.0,
            clicks: 0.0,
        },
        QueryRow {
            query: String::new(),
            position: 40.0,
            impressions: 5.0,
            clicks: 0.0,
        },
        QueryRow {
            query: String::new(),
            position: 3.4,
            impressions: 10.0,
            clicks: 1.0,
        },
    ]);
    let counts: Vec<usize> = b.iter().map(|x| x.queries).collect();
    assert_eq!(counts, vec![2, 1, 1, 1]);
    assert_eq!(b[0].impressions, 110.0);
    assert_eq!(b[0].clicks, 31.0);
}

#[test]
fn bing_queries_become_one_week_each_query_once() {
    let week = latest_week_of_queries(&[
        BingQueryInput {
            date: Some("2026-09-08".into()),
            query: Some("dota 2 mods".into()),
            clicks: 1.0,
            impressions: 10.0,
            position: 2.0,
        },
        BingQueryInput {
            date: Some("2026-09-08".into()),
            query: Some("dota 2 mods".into()),
            clicks: 2.0,
            impressions: 30.0,
            position: 4.0,
        },
        BingQueryInput {
            date: Some("2026-08-31".into()),
            query: Some("dota 2 mods".into()),
            clicks: 9.0,
            impressions: 99.0,
            position: 9.0,
        },
        BingQueryInput {
            date: Some("2026-09-08".into()),
            query: Some("d2pfx".into()),
            clicks: 0.0,
            impressions: 5.0,
            position: 7.0,
        },
        BingQueryInput {
            date: None,
            query: Some("no date".into()),
            clicks: 0.0,
            impressions: 0.0,
            position: 0.0,
        },
    ]);
    assert_eq!(
        week,
        vec![
            QueryRow {
                query: "dota 2 mods".into(),
                clicks: 3.0,
                impressions: 40.0,
                position: 3.5
            },
            QueryRow {
                query: "d2pfx".into(),
                clicks: 0.0,
                impressions: 5.0,
                position: 7.0
            },
        ]
    );
    assert!(latest_week_of_queries(&[]).is_empty());
}

#[test]
fn sitemap_is_counted_by_its_addresses() {
    assert_eq!(
        count_locs(
            "<urlset><url><loc>https://a/</loc></url><url><loc>https://a/b/</loc></url></urlset>"
        ),
        2
    );
    assert_eq!(count_locs(""), 0);
}

#[test]
fn js_formatting_edge_cases_match_node_24() {
    // Math.round: halves toward +infinity
    assert_eq!(js_round(2.5), 3.0);
    assert_eq!(js_round(-2.5), -2.0);
    assert_eq!(js_round(0.499_999_999_999_999_94), 0.0);

    // toFixed(0) and toFixed(1): exact binary value, halves away from zero
    assert_eq!(to_fixed_0(2.5), "3");
    assert_eq!(to_fixed_0(0.5), "1");
    assert_eq!(to_fixed_0(-2.5), "-3");
    assert_eq!(to_fixed_0(-0.0), "0");
    assert_eq!(to_fixed_1(1.25), "1.3");
    assert_eq!(to_fixed_1(1.75), "1.8");
    assert_eq!(to_fixed_1(-1.25), "-1.3");
    assert_eq!(to_fixed_1(1.15), "1.1");
    assert_eq!(to_fixed_1(6.15), "6.2");
    assert_eq!(to_fixed_1(0.05), "0.1");
    assert_eq!(to_fixed_1(-0.0), "0.0");

    // Number formatting, deltas, movement, plural, pct, safe
    assert_eq!(fmt_num(14311.0), "14,311");
    assert_eq!(fmt_num(-1234.0), "-1,234");
    assert_eq!(delta(1240.0, Some(1060.0)), "1,240 (+180)");
    assert_eq!(delta(1240.0, Some(1240.0)), "1,240 (=)");
    assert_eq!(delta(1240.0, None), "1,240");
    assert_eq!(delta_pos(6.2, Some(6.21)), "6.2 (=)");
    assert_eq!(delta_pos(5.0, Some(6.2)), "5.0 (-1.2)");
    assert_eq!(movement(10.0, None), "first week");
    assert_eq!(movement(10.0, Some(10.0)), "no change");
    assert_eq!(movement(10.5, Some(10.0)), "+0.5");
    assert_eq!(plural(1.0, "page"), "1 page");
    assert_eq!(plural(3.0, "page"), "3 pages");
    assert_eq!(pct(None), "n/a");
    assert_eq!(pct(Some(13.4)), "13.4%");
    assert_eq!(safe("a|b|c"), "a/b/c");
    assert_eq!(js_num(10.0).to_string(), "10");
    assert_eq!(js_num(6.2).to_string(), "6.2");
    assert_eq!(js_slice_prefix("hello мир", 7), "hello м");
    assert_eq!(
        encode_uri_component("sc-domain:example.com"),
        "sc-domain%3Aexample.com"
    );
    assert_eq!(
        encode_uri_component("https://dota2modmanager.com/"),
        "https%3A%2F%2Fdota2modmanager.com%2F"
    );
    assert_eq!(
        as_bing_date(Some(&json!("/Date(1723680000000)/"))),
        Some("2024-08-15".into())
    );
    assert_eq!(day_ago_from(1_789_344_000_000, 0), "2026-09-14");
    assert_eq!(day_ago_from(1_789_344_000_000, 9), "2026-09-05");
}

#[test]
fn nothing_adds_up_to_zero_and_not_to_minus_zero() {
    assert_eq!(fmt_num(total_of(std::iter::empty())), "0");
    assert_eq!(js_num(total_of([].into_iter())).to_string(), "0");
}
