//! Tests for `ops-stats`: the ping cache and the page builder on a made-up fixture.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::aggregate::{cached_days, load_day, sync_pings, SyncOpts};
use super::prep::{automatic_channels, build_data, periods, run_prep, Paths};
use crate::js::parse_iso_date;

const H: i64 = 3_600_000;

fn ts(day: &str, hour: i64) -> i64 {
    parse_iso_date(day).unwrap() * 86_400_000 + hour * H
}

fn sample_rows() -> Vec<Value> {
    [("2026-12-06", "a"), ("2026-12-07", "a"), ("2026-12-07", "b")]
        .map(|(day, id)| json!({ "day": day, "id": id }))
        .to_vec()
}

fn cached_rows(dir: &Path) -> usize {
    cached_days(dir).unwrap().iter().map(|d| load_day(dir, &d.day).unwrap().1.len()).sum()
}

fn temp_dir(tag: &str) -> PathBuf {
    let mut seed = [0u8; 6];
    let _ = getrandom::fill(&mut seed);
    let dir = std::env::temp_dir().join(format!("mm-ci-ops-stats-{tag}-{}", crate::hex(&seed)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn finished_cached_day_is_not_read_again_unfinished_days_are() {
    let dir = temp_dir("cache");
    let rows = sample_rows();
    let extract_day = |sql: &str| -> String {
        let start = sql.find("day = '").unwrap() + 7;
        sql[start..start + 10].to_string()
    };

    let mut asked: Vec<String> = Vec::new();
    let opts1 = SyncOpts { now_ms: ts("2026-12-07", 20), force: false, raw_days: 1 };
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
    assert_eq!(cached_rows(&dir), 3);

    asked.clear();
    let opts2 = SyncOpts { now_ms: ts("2026-12-09", 1), force: false, raw_days: 90 };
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
    assert_eq!(cached_rows(&dir), 3);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refuses_a_big_read_without_force() {
    let dir = temp_dir("limit");
    let opts = SyncOpts { now_ms: ts("2026-12-07", 20), force: false, raw_days: 7 };
    let err = sync_pings(&dir, &opts, |_| Ok(vec![]), Some(|_: &str, _: &str| Ok(Some(400_000))), |_| {}).unwrap_err();
    assert!(err.contains("--force"), "unexpected error: {err}");

    let opts_force = SyncOpts { force: true, ..opts };
    sync_pings(&dir, &opts_force, |_| Ok(vec![]), Some(|_: &str, _: &str| Ok(Some(400_000))), |_| {}).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

fn put(path: &Path, v: &Value) {
    fs::write(path, v.to_string()).unwrap();
}

/// Whole days 16, 17 (before the outage), 30 and 31; the 27th is trimmed, 1 January unfinished.
fn raw_fixture(dir: &Path) {
    let pings = dir.join("pings");
    fs::create_dir_all(&pings).unwrap();
    let days: [(&str, &str, &[&str]); 6] = [
        ("2026-12-16", "5.1.0", &["x"]),
        ("2026-12-17", "5.1.0", &["x"]),
        ("2026-12-27", "6.4.0", &["w"]),
        ("2026-12-30", "6.13.1", &["x", "y"]),
        ("2026-12-31", "6.13.1", &["x", "z"]),
        ("2027-01-01", "6.13.1", &["x"]),
    ];
    for (day, version, ids) in days {
        let rows: Vec<Value> = ids
            .iter()
            .map(|id| {
                json!({
                    "id": id, "at": ts(day, 10), "version": version, "os": "win32 x64", "mods": 3,
                    "usage": r#"{"mods:install":1,"app:version":1,"crash:app":1}"#,
                })
            })
            .collect();
        let read = if day == "2027-01-01" { ts(day, 5) } else { ts("2027-01-01", 5) };
        put(&pings.join(format!("{day}.json")), &json!({ "fetched": read, "rows": rows }));
    }
    put(&dir.join("d1.json"), &json!({ "reports": [{ "id": "R1", "at": 0, "note": "</script>" }] }));
    for empty in ["releases", "stars", "issues", "referrers"] {
        put(&dir.join(format!("{empty}.json")), &json!([]));
    }
    for empty in ["pubstats", "repo", "views", "downloads", "counts", "presets"] {
        put(&dir.join(format!("{empty}.json")), &json!({}));
    }
    put(&dir.join("discord.json"), &json!([{ "members": 1 }]));
    put(&dir.join("site_human.json"), &json!({ "data": { "viewer": { "zones": [{}] } } }));
    let rum = json!({ "data": { "viewer": { "accounts": [{ "rumPageloadEventsAdaptiveGroups": [] }] } } });
    put(&dir.join("rum_date.json"), &rum);
    put(&dir.join("rum_refererHost.json"), &rum);
}

fn automatic() -> HashSet<String> {
    ["app:version", "crash:app"].map(String::from).into()
}

#[test]
fn counts_installs_in_the_two_periods() {
    let dir = temp_dir("counts");
    raw_fixture(&dir);
    let d = build_data(&dir, &automatic()).unwrap();

    assert_eq!(d["A"], json!(["2026-12-30", "2026-12-31"]));
    assert_eq!(d["B"], json!(["2026-12-16", "2026-12-17"]));
    assert_eq!(d["unique"], json!(4));
    assert_eq!(d["wa"]["wau"], json!(3));
    assert_eq!(d["wa"]["new"], json!(2));
    assert_eq!(d["wa"]["days"], json!([2, 1]));
    assert_eq!(d["back"], json!(1));
    assert_eq!((&d["gen"]["new"], &d["gen"]["old"]), (&json!("6.13"), &json!("5")));
    assert_eq!((&d["gen"]["n6"], &d["gen"]["n5"]), (&json!(3), &json!(1)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn channels_the_app_calls_itself_are_not_features() {
    let dir = temp_dir("automatic");
    raw_fixture(&dir);
    let d = build_data(&dir, &automatic()).unwrap();

    let used: BTreeSet<&str> = d["usage"].as_array().unwrap().iter().map(|x| x[0].as_str().unwrap()).collect();
    // crash:app stays whatever the list says: the quality sections read it
    assert_eq!(used, BTreeSet::from(["crash:app", "mods:install"]));
    assert!(d["gen"]["u"].get("app:version").is_none());
    assert_eq!(d["gen"]["u"]["mods:install"], json!([3, 1]));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_workers_list_of_automatic_channels_is_readable() {
    let root = crate::repo::repo_root().unwrap();
    let worker = fs::read_to_string(root.join("tools/ops/report-worker/worker.mjs")).unwrap();
    let names = automatic_channels(&worker).unwrap();
    assert!(names.contains("app:version") && names.contains("win:isMaximized"));
    assert!(automatic_channels("nothing here").is_err());
}

#[test]
fn the_periods_step_over_missing_days() {
    let set = |days: &[&str]| -> BTreeSet<String> { days.iter().map(|d| format!("2026-12-{d}")).collect() };
    // 14 days back only the 17th is whole, so the comparison goes 21 days back
    let (a, b) = periods(&set(&["09", "10", "17", "28", "30", "31"]));
    assert_eq!(a, ["2026-12-30", "2026-12-31"]);
    assert_eq!(b, ["2026-12-09", "2026-12-10"]);

    assert!(periods(&set(&["30", "31"])).1.is_empty());
    let long = ["20", "21", "22", "23", "24", "25", "26", "27", "28"];
    assert_eq!(periods(&set(&long)).0.len(), 7);
}

#[test]
fn the_page_cannot_be_closed_by_its_data() {
    let dir = temp_dir("page");
    raw_fixture(&dir);
    let paths = Paths {
        raw: dir.clone(),
        tpl: dir.join("tpl.html"),
        worker: dir.join("worker.mjs"),
        findings: dir.join("findings.json"),
        html: dir.join("out.html"),
    };
    fs::write(&paths.tpl, "<script>const D=/*DATA*/null,F=/*FIND*/[];</script>").unwrap();
    fs::write(&paths.worker, "export const AUTOMATIC = new Set([\n  'app:version',\n]);").unwrap();

    run_prep(&paths, &mut Vec::new()).unwrap();
    assert!(fs::read_to_string(&paths.html).unwrap().contains(",F=[];"));

    put(&paths.findings, &json!([["t", "</script>"]]));
    run_prep(&paths, &mut Vec::new()).unwrap();
    let html = fs::read_to_string(&paths.html).unwrap();
    assert_eq!(html.matches("</").count(), 1, "only the template's own closing tag");
    assert!(html.contains(r#"F=[["t","<\/script>"]]"#));
    let _ = fs::remove_dir_all(&dir);
}
