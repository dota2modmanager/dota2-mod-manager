//! Tests for `ops-stats`: ports every case from `test/ops-stats-aggregate.test.js` plus `prep`
//! and `fetch` coverage.

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::aggregate::{aggregate, load_rows, sync_pings, SyncOpts};
use super::prep::{build_data, run_prep};
use crate::js::parse_iso_date;

const H: i64 = 3_600_000;

fn ts(day: &str, hour: i64) -> i64 {
    parse_iso_date(day).unwrap() * 86_400_000 + hour * H
}

fn sample_rows() -> Vec<Value> {
    let mk = |mut extra: Value| -> Value {
        let mut base = json!({
            "version": "1.0",
            "os": "win32 x64",
            "lang": "ru",
            "country": "RU",
            "build": "a",
            "discord": 0,
            "beta": 0,
            "mods": 0,
            "own": 0,
            "usage": null,
            "heroes": null,
            "catalog": null
        });
        if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object_mut()) {
            for (k, v) in e.iter() {
                b.insert(k.clone(), v.clone());
            }
        }
        base
    };
    vec![
        mk(json!({
            "day": "2026-12-06", "id": "a", "at": ts("2026-12-06", 10),
            "mods": 10, "discord": 1,
            "usage": "{\"x\":2,\"y\":1}", "heroes": "{\"h\":3}", "catalog": "[\"m1\",\"m2\"]"
        })),
        mk(json!({
            "day": "2026-12-07", "id": "a", "at": ts("2026-12-07", 10),
            "mods": 20, "discord": 1, "own": 1,
            "usage": "{\"x\":3}", "catalog": "[\"m1\"]", "version": "1.1"
        })),
        mk(json!({
            "day": "2026-12-07", "id": "b", "at": ts("2026-12-07", 23),
            "mods": 5,
            "usage": "{\"x\":1}", "heroes": "{\"h\":1,\"g\":2}", "catalog": "[\"m1\"]", "version": "1.1"
        })),
    ]
}

fn temp_dir(tag: &str) -> PathBuf {
    let mut seed = [0u8; 6];
    let _ = getrandom::fill(&mut seed);
    let dir = std::env::temp_dir().join(format!("mm-ci-ops-stats-{tag}-{}", crate::hex(&seed)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

// Ported from test/ops-stats-aggregate.test.js: "aggregates match hand-computed answers"
#[test]
fn aggregates_match_hand_computed_answers() {
    let rows = sample_rows();
    let r = aggregate(&rows);

    assert_eq!(
        r["dau"],
        json!([
            { "day": "2026-12-06", "users": 1, "discord": 1, "beta": 0, "mods": 10 },
            { "day": "2026-12-07", "users": 2, "discord": 1, "beta": 0, "mods": 12.5 }
        ])
    );
    assert_eq!(
        r["first"],
        json!([{ "day": "2026-12-06", "n": 1 }, { "day": "2026-12-07", "n": 1 }])
    );

    let mut cohort = r["cohort"].as_array().unwrap().clone();
    cohort.sort_by(|p, q| {
        let a = format!("{}{}", p["f"].as_str().unwrap(), p["day"].as_str().unwrap());
        let b = format!("{}{}", q["f"].as_str().unwrap(), q["day"].as_str().unwrap());
        mm_core::js::locale_compare(&a, &b)
    });
    assert_eq!(
        Value::Array(cohort),
        json!([
            { "f": "2026-12-06", "day": "2026-12-06", "n": 1 },
            { "f": "2026-12-06", "day": "2026-12-07", "n": 1 },
            { "f": "2026-12-07", "day": "2026-12-07", "n": 1 }
        ])
    );
    assert_eq!(r["daysPerId"], json!([{ "n": 1, "ids": 1 }, { "n": 2, "ids": 1 }]));
    assert_eq!(r["hour"], json!([{ "h": 10, "n": 2 }, { "h": 23, "n": 1 }]));

    let mut heat = r["heat"].as_array().unwrap().clone();
    heat.sort_by_key(|x| (x["w"].as_i64().unwrap(), x["h"].as_i64().unwrap()));
    assert_eq!(
        Value::Array(heat),
        json!([
            { "w": 0, "h": 10, "n": 1 },
            { "w": 1, "h": 10, "n": 1 },
            { "w": 1, "h": 23, "n": 1 }
        ])
    );

    let mut latest: Vec<(&str, &str, &str)> = r["latest"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["id"].as_str().unwrap(),
                x["day"].as_str().unwrap(),
                x["version"].as_str().unwrap(),
            )
        })
        .collect();
    latest.sort();
    assert_eq!(latest, vec![("a", "2026-12-07", "1.1"), ("b", "2026-12-07", "1.1")]);

    assert_eq!(r["ownTotal"], json!([{ "n": 1 }]));
    assert_eq!(r["discordEver"], json!([{ "n": 1 }]));
    assert_eq!(
        r["usage"],
        json!([{ "k": "x", "calls": 6, "users": 2 }, { "k": "y", "calls": 1, "users": 1 }])
    );
    assert_eq!(
        r["heroes"],
        json!([{ "k": "h", "picks": 4, "users": 2 }, { "k": "g", "picks": 2, "users": 1 }])
    );
    assert_eq!(
        r["catalog"],
        json!([{ "k": "m1", "users": 2 }, { "k": "m2", "users": 1 }])
    );

    let mut vd = r["versionDay"].as_array().unwrap().clone();
    vd.sort_by(|p, q| {
        let a = format!("{}{}", p["day"].as_str().unwrap(), p["version"].as_str().unwrap());
        let b = format!("{}{}", q["day"].as_str().unwrap(), q["version"].as_str().unwrap());
        mm_core::js::locale_compare(&a, &b)
    });
    assert_eq!(
        Value::Array(vd),
        json!([
            { "day": "2026-12-06", "version": "1.0", "n": 1 },
            { "day": "2026-12-07", "version": "1.1", "n": 2 }
        ])
    );
}

// Ported from test/ops-stats-aggregate.test.js: "a finished cached day is not read again; unfinished days are"
#[test]
fn finished_cached_day_is_not_read_again_unfinished_days_are() {
    let dir = temp_dir("cache");
    let rows = sample_rows();
    let extract_day = |sql: &str| -> String {
        let start = sql.find("day = '").unwrap() + 7;
        sql[start..start + 10].to_string()
    };

    let mut asked: Vec<String> = Vec::new();
    let opts1 = SyncOpts {
        now_ms: ts("2026-12-07", 20),
        force: false,
        raw_days: 1,
    };
    sync_pings(
        &dir,
        &opts1,
        |sql| {
            asked.push(sql.to_string());
            let d = extract_day(sql);
            Ok(rows
                .iter()
                .filter(|x| x["day"].as_str() == Some(d.as_str()) && sql.contains("id > ''"))
                .cloned()
                .collect())
        },
        None::<fn(&str, &str) -> Result<Option<u64>, String>>,
        |_| {},
    )
    .unwrap();
    assert_eq!(load_rows(&dir).unwrap().len(), 3);

    asked.clear();
    let opts2 = SyncOpts {
        now_ms: ts("2026-12-09", 1),
        force: false,
        raw_days: 90,
    };
    sync_pings(
        &dir,
        &opts2,
        |sql| {
            asked.push(sql.to_string());
            let d = extract_day(sql);
            Ok(rows
                .iter()
                .filter(|x| x["day"].as_str() == Some(d.as_str()) && sql.contains("id > ''"))
                .cloned()
                .collect())
        },
        None::<fn(&str, &str) -> Result<Option<u64>, String>>,
        |_| {},
    )
    .unwrap();
    let days: Vec<String> = asked.iter().map(|s| extract_day(s)).collect();
    assert!(!days.iter().any(|d| d == "2026-12-06"), "complete day re-read");
    assert!(days.iter().any(|d| d == "2026-12-07") && days.iter().any(|d| d == "2026-12-09"));
    assert_eq!(load_rows(&dir).unwrap().len(), 3);

    let _ = fs::remove_dir_all(&dir);
}

// Ported from test/ops-stats-aggregate.test.js: "refuses a big read without force"
#[test]
fn refuses_a_big_read_without_force() {
    let dir = temp_dir("limit");
    let opts = SyncOpts {
        now_ms: ts("2026-12-07", 20),
        force: false,
        raw_days: 7,
    };
    let err = sync_pings(
        &dir,
        &opts,
        |_| Ok(vec![]),
        Some(|_: &str, _: &str| Ok(Some(400_000))),
        |_| {},
    )
    .unwrap_err();
    assert!(err.contains("--force"), "unexpected error: {err}");

    let opts_force = SyncOpts { force: true, ..opts };
    sync_pings(
        &dir,
        &opts_force,
        |_| Ok(vec![]),
        Some(|_: &str, _: &str| Ok(Some(400_000))),
        |_| {},
    )
    .unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prep_builds_dashboard_html_from_canned_raw_dumps() {
    let dir = temp_dir("prep");
    let raw = dir.join("raw");
    fs::create_dir_all(&raw).unwrap();

    let mut d1 = aggregate(&sample_rows());
    d1["reports"] = json!([{ "id": "R1", "at": ts("2026-12-07", 5), "status": "new" }]);
    fs::write(raw.join("d1.json"), serde_json::to_string(&d1).unwrap()).unwrap();
    fs::write(
        raw.join("releases.json"),
        serde_json::to_string(&json!([{
            "tag_name": "v6.8.0",
            "published_at": "2026-12-07T00:00:00Z",
            "assets": [
                { "name": "Dota-2-Mod-Manager-Setup.exe", "download_count": 100 },
                { "name": "Dota-2-Mod-Manager-Portable.zip", "download_count": 50 },
                { "name": "latest.yml", "download_count": 400 },
                { "name": "latest.yml.sig", "download_count": 10 }
            ]
        }]))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw.join("repo.json"),
        serde_json::to_string(
            &json!({ "stargazers_count": 42, "forks_count": 3, "created_at": "2025-01-01T00:00:00Z" }),
        )
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw.join("stars.json"),
        serde_json::to_string(&json!([
            { "starred_at": "2026-12-06T01:00:00Z" },
            { "starred_at": "2026-12-06T05:00:00Z" },
            { "starred_at": "2026-12-07T01:00:00Z" }
        ]))
        .unwrap(),
    )
    .unwrap();
    fs::write(raw.join("views.json"), "{}").unwrap();
    fs::write(raw.join("clones.json"), "{}").unwrap();
    fs::write(raw.join("referrers.json"), "[]").unwrap();
    fs::write(raw.join("downloads.json"), r#"{"river/a":10,"huds/b":5}"#).unwrap();
    fs::write(raw.join("counts.json"), r#"{"likes":{"a":2},"followers":{"u":3}}"#).unwrap();
    fs::write(
        raw.join("presets.json"),
        r#"{"presets":[{"name":"p","author":"m","mods":2,"likes":1,"dislikes":0,"created":1796515200}]}"#,
    )
    .unwrap();
    fs::write(raw.join("discord.json"), r#"[{"name":"D","members":10,"online":2}]"#).unwrap();
    fs::write(raw.join("pubstats.json"), "{}").unwrap();
    fs::write(
        raw.join("site_human.json"),
        r#"{"data":{"viewer":{"zones":[{"a":[{"dimensions":{"date":"2026-12-06"},"count":7}],"b":[],"c":[],"d":[],"e":[]}]}}}"#,
    )
    .unwrap();
    for dim in ["date", "countryName", "refererHost", "userAgentOS"] {
        fs::write(
            raw.join(format!("rum_{dim}.json")),
            format!(
                r#"{{"data":{{"viewer":{{"accounts":[{{"rumPageloadEventsAdaptiveGroups":[{{"dimensions":{{"{dim}":"x"}},"sum":{{"visits":2}},"count":3}}]}}]}}}}}}"#
            ),
        )
        .unwrap();
    }

    let now_ms = ts("2026-12-07", 12);
    let data = build_data(&raw, now_ms).unwrap();
    assert_eq!(data["dau"][0]["mods"], json!(10));
    assert_eq!(data["dau"][1]["mods"], json!(13)); // Math.round(12.5) === 13
    assert_eq!(data["dau"][1]["partial"], json!(true));
    assert_eq!(data["binTotal"], json!(150));
    assert_eq!(data["updaterChecks"], json!(400));
    assert_eq!(data["stars"], json!([["2026-12-06", 2], ["2026-12-07", 3]]));
    assert_eq!(data["reports"][0]["day"], json!("2026-12-07"));

    let tpl = dir.join("tpl.html");
    let html_out = dir.join("out.html");
    fs::write(&tpl, "<script>const D = /*DATA*/null;</script>").unwrap();
    let mut out = Vec::new();
    run_prep(&raw, &tpl, &html_out, now_ms, &mut out).unwrap();
    assert!(String::from_utf8(out).unwrap().starts_with("ok "));
    let written = fs::read_to_string(&html_out).unwrap();
    assert!(!written.contains("/*DATA*/null"));
    assert!(written.contains("\"binTotal\":150"));

    let _ = fs::remove_dir_all(&dir);
}
