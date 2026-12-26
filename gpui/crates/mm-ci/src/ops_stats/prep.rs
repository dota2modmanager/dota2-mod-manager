//! Builds the single dashboard JSON object out of raw dumps and embeds it into `tpl.html`.
//!
//! Ported from `tools/ops/stats/prep.mjs`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use crate::js::{day_of_ms, format_iso_utc, locale_compare_numeric, parse_iso_date, weekday_utc};
use crate::Out;

fn read_json(dir: &Path, file: &str) -> Result<Value, String> {
    let p = dir.join(file);
    let raw = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", p.display()))
}

fn read_json_opt(dir: &Path, file: &str) -> Value {
    read_json(dir, file).unwrap_or_else(|_| Value::Array(Vec::new()))
}

fn tally<F>(rows: &[Value], f: F) -> Vec<(String, u64)>
where
    F: Fn(&Value) -> String,
{
    let mut m: IndexMap<String, u64> = IndexMap::new();
    for r in rows {
        *m.entry(f(r)).or_insert(0) += 1;
    }
    let mut entries: Vec<(String, u64)> = m.into_iter().collect();
    entries.sort_by_key(|a| std::cmp::Reverse(a.1));
    entries
}

fn tally_json(entries: Vec<(String, u64)>) -> Value {
    Value::Array(entries.into_iter().map(|(k, n)| json!([k, n])).collect())
}

fn mods_bucket(m: f64) -> &'static str {
    if m == 0.0 {
        "0"
    } else if m <= 5.0 {
        "1-5"
    } else if m <= 15.0 {
        "6-15"
    } else if m <= 30.0 {
        "16-30"
    } else if m <= 60.0 {
        "31-60"
    } else if m <= 120.0 {
        "61-120"
    } else if m <= 250.0 {
        "121-250"
    } else {
        "250+"
    }
}

fn classify_asset(name: &str) -> Option<&'static str> {
    if [
        "latest",
        "beta",
        "portable.yml",
        ".blockmap",
        ".sig",
        "SHA256",
        "cdx",
        "intoto",
    ]
    .iter()
    .any(|bad| name.contains(bad))
    {
        return None;
    }
    if name.contains("Portable") {
        Some("Windows Portable")
    } else if name.contains("Setup") && name.ends_with(".exe") {
        Some("Windows Setup")
    } else if name.ends_with("AppImage") {
        Some("Linux AppImage")
    } else if name.ends_with(".deb") {
        Some("Linux .deb")
    } else if name.ends_with(".rpm") {
        Some("Linux .rpm")
    } else if name.ends_with(".dmg") {
        Some("macOS")
    } else {
        None
    }
}

fn first_dim(x: &Value) -> Value {
    x.get("dimensions")
        .and_then(Value::as_object)
        .and_then(|o| o.values().next())
        .cloned()
        .unwrap_or(Value::Null)
}

fn str_field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn num_f64(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

fn num_i64(v: Option<&Value>) -> i64 {
    v.and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
        .unwrap_or(0)
}

/// Pure transformation of the raw dumps in `raw_dir` into the dashboard `D` object.
pub fn build_data(raw_dir: &Path, now_ms: i64) -> Result<Value, String> {
    let d1 = read_json(raw_dir, "d1.json")?;
    let generated = format_iso_utc(now_ms);
    let today = day_of_ms(now_ms);
    let mut d = Map::new();
    d.insert("generated".into(), Value::String(generated));

    // ---- telemetry ----
    let dau_in = d1
        .get("dau")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let dau: Vec<Value> = dau_in
        .iter()
        .map(|r| {
            let day = str_field(r, "day");
            // JS Math.round(null) === 0
            let mods_rounded = mm_core::js::json_number(mm_core::js::round(num_f64(r.get("mods"))));
            json!({
                "day": day,
                "users": r.get("users").cloned().unwrap_or(json!(0)),
                "discord": r.get("discord").cloned().unwrap_or(json!(0)),
                "mods": mods_rounded,
                "partial": day == today,
            })
        })
        .collect();
    let days: Vec<String> = dau_in.iter().map(|r| str_field(r, "day").to_string()).collect();
    d.insert("dau".into(), Value::Array(dau));
    d.insert("first".into(), d1.get("first").cloned().unwrap_or_else(|| json!([])));

    let latest = d1
        .get("latest")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    d.insert("unique".into(), json!(latest.len()));
    let latest_obj = json!({
        "os": tally_json(tally(latest, |r| {
            str_field(r, "os")
                .replacen(" x64", "", 1)
                .replacen("win32", "Windows", 1)
                .replacen("linux", "Linux", 1)
                .replacen("darwin arm64", "macOS", 1)
        })),
        "version": tally_json(tally(latest, |r| str_field(r, "version").to_string())),
        "lang": tally_json(tally(latest, |r| str_field(r, "lang").to_string())),
        "country": tally_json(tally(latest, |r| {
            let c = str_field(r, "country");
            if c.is_empty() { "??".into() } else { c.into() }
        })),
        "build": tally_json(tally(latest, |r| str_field(r, "build").to_string())),
        "discord": latest.iter().filter(|r| r.get("discord").is_some_and(mm_core::js::truthy)).count(),
    });
    d.insert("latest".into(), latest_obj);

    let bucket_order = ["0", "1-5", "6-15", "16-30", "31-60", "61-120", "121-250", "250+"];
    let mb: HashMap<String, u64> = tally(latest, |r| mods_bucket(num_f64(r.get("mods"))).to_string())
        .into_iter()
        .collect();
    d.insert(
        "modsBuckets".into(),
        Value::Array(
            bucket_order
                .iter()
                .map(|&b| json!([b, mb.get(b).copied().unwrap_or(0)]))
                .collect(),
        ),
    );
    let mut ms: Vec<f64> = latest.iter().map(|r| num_f64(r.get("mods"))).collect();
    ms.sort_by(|a, b| a.total_cmp(b));
    if !ms.is_empty() {
        d.insert("modsMedian".into(), mm_core::js::json_number(ms[ms.len() / 2]));
        let sum = ms.iter().copied().fold(0.0, |a, b| a + b);
        d.insert(
            "modsMean".into(),
            mm_core::js::json_number(mm_core::js::round(sum / ms.len() as f64)),
        );
    } else {
        d.insert("modsMean".into(), Value::Null);
    }

    let own_ever = d1
        .get("ownTotal")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|o| o.get("n"))
        .cloned()
        .unwrap_or(json!(0));
    let discord_ever = d1
        .get("discordEver")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|o| o.get("n"))
        .cloned()
        .unwrap_or(json!(0));
    d.insert("ownEver".into(), own_ever);
    d.insert("discordEver".into(), discord_ever);

    let days_per_id: Vec<Value> = d1
        .get("daysPerId")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|r| {
            json!([
                r.get("n").cloned().unwrap_or(json!(0)),
                r.get("ids").cloned().unwrap_or(json!(0))
            ])
        })
        .collect();
    d.insert("daysPerId".into(), Value::Array(days_per_id));

    // cohorts
    let mut coh: HashMap<String, HashMap<String, i64>> = HashMap::new();
    for r in d1
        .get("cohort")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        coh.entry(str_field(r, "f").to_string())
            .or_default()
            .insert(str_field(r, "day").to_string(), num_i64(r.get("n")));
    }
    let cohort_out: Vec<Value> = days
        .iter()
        .map(|f| {
            let size = coh.get(f).and_then(|m| m.get(f)).copied().unwrap_or(0);
            let cells: Vec<Value> = days
                .iter()
                .filter(|x| x.as_str() >= f.as_str())
                .map(|x| json!(coh.get(f).and_then(|m| m.get(x)).copied().unwrap_or(0)))
                .collect();
            json!({ "f": f, "size": size, "cells": cells })
        })
        .collect();
    d.insert("cohort".into(), Value::Array(cohort_out));

    // hours: UTC -> Moscow (UTC+3)
    let hour_in = d1
        .get("hour")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let hour_msk: Vec<Value> = (0..24)
        .map(|h| {
            let utc_h = (h + 21) % 24;
            let n = hour_in
                .iter()
                .find(|x| num_i64(x.get("h")) == utc_h as i64)
                .map_or(0, |x| num_i64(x.get("n")));
            json!(n)
        })
        .collect();
    d.insert("hourMsk".into(), Value::Array(hour_msk));

    let mut heat = [[0i64; 24]; 7];
    for r in d1
        .get("heat")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        let mut h = num_i64(r.get("h")) + 3;
        let mut w = num_i64(r.get("w"));
        if h >= 24 {
            h -= 24;
            w = (w + 1) % 7;
        }
        if (0..7).contains(&w) && (0..24).contains(&h) {
            heat[w as usize][h as usize] += num_i64(r.get("n"));
        }
    }
    let mon_to_sun = [1usize, 2, 3, 4, 5, 6, 0];
    d.insert(
        "heat".into(),
        Value::Array(
            mon_to_sun
                .iter()
                .map(|&w| Value::Array(heat[w].iter().map(|&n| json!(n)).collect()))
                .collect(),
        ),
    );
    d.insert(
        "weekdayDays".into(),
        Value::Array(
            mon_to_sun
                .iter()
                .map(|&w| {
                    let count = days
                        .iter()
                        .filter(|x| parse_iso_date(x).is_some_and(|dd| weekday_utc(dd) == w))
                        .count();
                    json!(count)
                })
                .collect(),
        ),
    );

    let mut vd: IndexMap<String, HashMap<String, i64>> = IndexMap::new();
    for r in d1
        .get("versionDay")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        vd.entry(str_field(r, "version").to_string())
            .or_default()
            .insert(str_field(r, "day").to_string(), num_i64(r.get("n")));
    }
    let mut vs: Vec<String> = vd.keys().cloned().collect();
    vs.sort_by(|a, b| locale_compare_numeric(a, b));
    let vd_series: Vec<Value> = vs
        .iter()
        .map(|v| {
            let map = &vd[v];
            let values: Vec<Value> = days.iter().map(|x| json!(map.get(x).copied().unwrap_or(0))).collect();
            json!({ "name": v, "values": values })
        })
        .collect();
    d.insert("versionDay".into(), json!({ "days": days, "series": vd_series }));
    d.insert("usage".into(), d1.get("usage").cloned().unwrap_or_else(|| json!([])));
    d.insert("heroes".into(), d1.get("heroes").cloned().unwrap_or_else(|| json!([])));
    d.insert(
        "catalogOn".into(),
        d1.get("catalog").cloned().unwrap_or_else(|| json!([])),
    );

    // ---- reports ----
    let reports: Vec<Value> = d1
        .get("reports")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|r| {
            let mut m = r.as_object().cloned().unwrap_or_default();
            let day = day_of_ms(num_i64(r.get("at")));
            m.insert("day".into(), Value::String(day));
            Value::Object(m)
        })
        .collect();
    d.insert("reports".into(), Value::Array(reports));

    // ---- GitHub ----
    let mut rel: Vec<Value> = read_json(raw_dir, "releases.json")?
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|r| !str_field(r, "published_at").is_empty())
        .collect();
    rel.sort_by(|a, b| mm_core::js::locale_compare(str_field(a, "published_at"), str_field(b, "published_at")));

    let mut pt: IndexMap<&'static str, i64> = IndexMap::new();
    let mut updater_checks = 0i64;
    let releases_out: Vec<Value> = rel
        .iter()
        .map(|r| {
            let tag = str_field(r, "tag_name");
            let date = &str_field(r, "published_at")[..str_field(r, "published_at").len().min(10)];
            let (mut setup, mut portable, mut linux, mut mac, mut manifest) = (0i64, 0i64, 0i64, 0i64, 0i64);
            for a in r
                .get("assets")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                let name = str_field(a, "name");
                let dl = num_i64(a.get("download_count"));
                if let Some(p) = classify_asset(name) {
                    *pt.entry(p).or_insert(0) += dl;
                    if p == "Windows Setup" {
                        setup += dl;
                    } else if p == "Windows Portable" {
                        portable += dl;
                    } else if p.starts_with("Linux") {
                        linux += dl;
                    } else if p == "macOS" {
                        mac += dl;
                    }
                }
                if name == "latest.json" || name == "latest.yml" {
                    manifest += dl;
                }
            }
            updater_checks += manifest;
            json!({
                "tag": tag,
                "date": date,
                "setup": setup,
                "portable": portable,
                "linux": linux,
                "mac": mac,
                "manifest": manifest,
            })
        })
        .collect();
    d.insert("releases".into(), Value::Array(releases_out));
    let mut platforms: Vec<(&'static str, i64)> = pt.into_iter().collect();
    platforms.sort_by_key(|a| std::cmp::Reverse(a.1));
    let bin_total: i64 = platforms.iter().map(|(_, v)| *v).sum();
    d.insert(
        "platforms".into(),
        Value::Array(platforms.into_iter().map(|(k, v)| json!([k, v])).collect()),
    );
    d.insert("binTotal".into(), json!(bin_total));
    d.insert("updaterChecks".into(), json!(updater_checks));

    let repo = read_json(raw_dir, "repo.json")?;
    d.insert(
        "repo".into(),
        json!({
            "stars": repo.get("stargazers_count").cloned().unwrap_or(Value::Null),
            "forks": repo.get("forks_count").cloned().unwrap_or(Value::Null),
            "created": repo.get("created_at").cloned().unwrap_or(Value::Null),
        }),
    );

    let mut star_days: Vec<String> = read_json(raw_dir, "stars.json")?
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            let st = str_field(s, "starred_at");
            st[..st.len().min(10)].to_string()
        })
        .collect();
    star_days.sort_by(|a, b| mm_core::js::cmp_utf16(a, b));
    let mut sc: IndexMap<String, i64> = IndexMap::new();
    let mut acc = 0i64;
    for s in star_days {
        acc += 1;
        sc.insert(s, acc);
    }
    d.insert(
        "stars".into(),
        Value::Array(sc.into_iter().map(|(k, v)| json!([k, v])).collect()),
    );
    d.insert("ghViews".into(), read_json(raw_dir, "views.json")?);
    d.insert("ghClones".into(), read_json(raw_dir, "clones.json")?);
    d.insert("ghRef".into(), read_json(raw_dir, "referrers.json")?);
    let iss = read_json_opt(raw_dir, "issues.json");
    let iss_arr = iss.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let prs = iss_arr
        .iter()
        .filter(|x| x.get("pull_request").is_some_and(mm_core::js::truthy))
        .count();
    let issues = iss_arr
        .iter()
        .filter(|x| !x.get("pull_request").is_some_and(mm_core::js::truthy))
        .count();
    let open = iss_arr
        .iter()
        .filter(|x| !x.get("pull_request").is_some_and(mm_core::js::truthy) && str_field(x, "state") == "open")
        .count();
    d.insert("gh".into(), json!({ "prs": prs, "issues": issues, "open": open }));

    // ---- catalog, likes, presets ----
    let dl_obj = read_json(raw_dir, "downloads.json")?;
    let mut dl: Vec<(String, f64)> = dl_obj
        .as_object()
        .map(|o| {
            mm_core::js::keys(o)
                .into_iter()
                .map(|k| (k.clone(), o[k].as_f64().unwrap_or(0.0)))
                .collect()
        })
        .unwrap_or_default();
    dl.sort_by(|a, b| b.1.total_cmp(&a.1));
    let dl_total = dl.iter().map(|(_, v)| *v).fold(0.0, |a, b| a + b);
    let mut by_cat: IndexMap<String, f64> = IndexMap::new();
    for (k, v) in &dl {
        let c = k.split('/').next().unwrap_or("");
        *by_cat.entry(c.to_string()).or_insert(0.0) += *v;
    }
    let mut by_cat_vec: Vec<(String, f64)> = by_cat.into_iter().collect();
    by_cat_vec.sort_by(|a, b| b.1.total_cmp(&a.1));
    d.insert(
        "modDownloads".into(),
        Value::Array(
            dl.into_iter()
                .map(|(k, v)| json!([k, mm_core::js::json_number(v)]))
                .collect(),
        ),
    );
    d.insert("modDownloadsTotal".into(), mm_core::js::json_number(dl_total));
    d.insert(
        "modDlByCat".into(),
        Value::Array(
            by_cat_vec
                .into_iter()
                .map(|(k, v)| json!([k, mm_core::js::json_number(v)]))
                .collect(),
        ),
    );

    let counts = read_json(raw_dir, "counts.json")?;
    let sorted_obj = |val: Option<&Value>| -> Value {
        let mut pairs: Vec<(String, f64)> = val
            .and_then(Value::as_object)
            .map(|o| {
                mm_core::js::keys(o)
                    .into_iter()
                    .map(|k| (k.clone(), o[k].as_f64().unwrap_or(0.0)))
                    .collect()
            })
            .unwrap_or_default();
        pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
        Value::Array(
            pairs
                .into_iter()
                .map(|(k, v)| json!([k, mm_core::js::json_number(v)]))
                .collect(),
        )
    };
    d.insert("likes".into(), sorted_obj(counts.get("likes")));
    d.insert("followers".into(), sorted_obj(counts.get("followers")));

    let presets_raw = read_json(raw_dir, "presets.json")?;
    let presets: Vec<Value> = presets_raw
        .get("presets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|p| {
            let created_sec = num_i64(p.get("created"));
            json!({
                "name": p.get("name").cloned().unwrap_or(Value::Null),
                "author": p.get("author").cloned().unwrap_or(Value::Null),
                "mods": p.get("mods").cloned().unwrap_or(Value::Null),
                "likes": p.get("likes").cloned().unwrap_or(Value::Null),
                "dislikes": p.get("dislikes").cloned().unwrap_or(Value::Null),
                "created": day_of_ms(created_sec * 1000),
            })
        })
        .collect();
    d.insert("presets".into(), Value::Array(presets));

    let discord_arr = read_json(raw_dir, "discord.json")?;
    if let Some(first) = discord_arr.as_array().and_then(|a| a.first()) {
        d.insert("discordServer".into(), first.clone());
    }
    d.insert("pubstats".into(), read_json(raw_dir, "pubstats.json")?);

    // ---- site ----
    let sh_raw = read_json(raw_dir, "site_human.json")?;
    let sh = sh_raw
        .pointer("/data/viewer/zones/0")
        .ok_or_else(|| "site_human.json missing data.viewer.zones[0]".to_string())?;
    let dim = |key: &str| -> Value {
        let arr = sh.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        Value::Array(
            arr.iter()
                .map(|x| json!([first_dim(x), x.get("count").cloned().unwrap_or(json!(0))]))
                .collect(),
        )
    };
    d.insert(
        "site".into(),
        json!({
            "daily": dim("a"),
            "country": dim("b"),
            "path": dim("c"),
            "browser": dim("d"),
            "device": dim("e"),
        }),
    );

    let read_rum = |name: &str| -> Result<Vec<Value>, String> {
        let r = read_json(raw_dir, &format!("rum_{name}.json"))?;
        let arr = r
            .pointer("/data/viewer/accounts/0/rumPageloadEventsAdaptiveGroups")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("rum_{name}.json missing rumPageloadEventsAdaptiveGroups"))?;
        Ok(arr
            .iter()
            .map(|x| {
                let visits = x.pointer("/sum/visits").cloned().unwrap_or(json!(0));
                let count = x.get("count").cloned().unwrap_or(json!(0));
                json!([first_dim(x), visits, count])
            })
            .collect())
    };
    let mut rum_date = read_rum("date")?;
    rum_date.sort_by(|a, b| {
        let sa = a
            .as_array()
            .and_then(|x| x.first())
            .and_then(Value::as_str)
            .unwrap_or("");
        let sb = b
            .as_array()
            .and_then(|x| x.first())
            .and_then(Value::as_str)
            .unwrap_or("");
        mm_core::js::locale_compare(sa, sb)
    });
    d.insert(
        "rum".into(),
        json!({
            "date": rum_date,
            "country": read_rum("countryName")?,
            "ref": read_rum("refererHost")?,
            "os": read_rum("userAgentOS")?,
        }),
    );

    // ---- history & rerr ----
    let hist_val = read_json_opt(raw_dir, "history.json");
    let hist = hist_val.as_array().map(Vec::as_slice).unwrap_or(&[]);
    if !hist.is_empty() {
        let mut m: IndexMap<String, HashMap<String, Value>> = IndexMap::new();
        let mut hd_set: BTreeSet<String> = BTreeSet::new();
        for r in hist {
            let metric = str_field(r, "metric");
            let key = str_field(r, "key");
            let name = if !key.is_empty() && key != "total" && key != "all" {
                format!("{metric}:{key}")
            } else {
                metric.to_string()
            };
            let day = str_field(r, "day").to_string();
            hd_set.insert(day.clone());
            m.entry(name)
                .or_default()
                .insert(day, r.get("value").cloned().unwrap_or(Value::Null));
        }
        let mut hd: Vec<String> = hd_set.into_iter().collect();
        hd.sort_by(|a, b| mm_core::js::cmp_utf16(a, b));
        let series: Vec<Value> = m
            .into_iter()
            .map(|(name, v)| {
                let group = name.split(':').next().unwrap_or("").to_string();
                let values: Vec<Value> = hd
                    .iter()
                    .map(|day| v.get(day).cloned().unwrap_or(Value::Null))
                    .collect();
                json!({ "name": name, "group": group, "values": values })
            })
            .collect();
        d.insert("history".into(), json!({ "days": hd, "series": series }));
    }

    let rerr_val = read_json_opt(raw_dir, "rerr.json");
    let rerr_arr = rerr_val.as_array().map(Vec::as_slice).unwrap_or(&[]);
    struct RerrAcc {
        key: String,
        total: f64,
        days: u64,
        last: String,
    }
    let mut rerr_map: IndexMap<String, RerrAcc> = IndexMap::new();
    for r in rerr_arr {
        let key = str_field(r, "key").to_string();
        let day = str_field(r, "day");
        let val = num_f64(r.get("value"));
        let entry = rerr_map.entry(key.clone()).or_insert_with(|| RerrAcc {
            key,
            total: 0.0,
            days: 0,
            last: String::new(),
        });
        entry.total += val;
        entry.days += 1;
        if day > entry.last.as_str() {
            entry.last = day.to_string();
        }
    }
    let mut rerr_vec: Vec<RerrAcc> = rerr_map.into_values().collect();
    rerr_vec.sort_by(|a, b| b.total.total_cmp(&a.total));
    d.insert(
        "rerr".into(),
        Value::Array(
            rerr_vec
                .into_iter()
                .map(|o| {
                    json!({
                        "key": o.key,
                        "total": mm_core::js::json_number(o.total),
                        "days": o.days,
                        "last": o.last,
                    })
                })
                .collect(),
        ),
    );

    Ok(Value::Object(d))
}

pub fn run_prep(raw_dir: &Path, tpl_path: &Path, out_path: &Path, now_ms: i64, out: Out) -> Result<(), String> {
    let data = build_data(raw_dir, now_ms)?;
    let json_text = mm_core::js::stringify(&data, "");
    let tpl = fs::read_to_string(tpl_path).map_err(|e| format!("{}: {e}", tpl_path.display()))?;
    let html = tpl.replacen("/*DATA*/null", &json_text, 1);
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(out_path, html).map_err(|e| format!("{}: {e}", out_path.display()))?;
    let kb = mm_core::js::to_fixed(json_text.encode_utf16().count() as f64 / 1024.0, 0);
    tell!(out, "ok {kb} KB");
    Ok(())
}
