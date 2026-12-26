//! Google Search Console section of the weekly search report.

use std::cmp::Ordering;

use serde_json::{json, Map, Value};

use super::clients::SeoClients;
use super::fmt::{
    day_ago_from, delta, delta_pos, encode_uri_component, fmt_num, js_num, js_slice_prefix, total_of,
    movement, num_val, pct, safe, to_fixed_0, to_fixed_1,
};
use super::report::{
    from_tables, map_f64, of_sitemap, queries_to_state_map, state_f64, state_obj,
    state_query_before, under_covered, ReportAcc,
};
use super::state::{ctr, position_buckets, QueryRow, SeoState};

fn run_block(
    title: &str,
    lines: &mut Vec<String>,
    f: impl FnOnce(&mut Vec<String>) -> Result<(), String>,
) {
    if let Err(err) = f(lines) {
        lines.push(format!("{title}: could not read it (`{err}`)"));
        lines.push(String::new());
    }
}

fn parse_google_count(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(0.0)
            }
        }
        _ => 0.0,
    }
}

fn value_display_raw(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
        None => "undefined".into(),
    }
}

pub(crate) fn build_google(clients: &SeoClients<'_>, was: &SeoState, acc: &mut ReportAcc) {
    acc.lines.push("### Google".into());
    acc.lines.push(String::new());

    if clients.env.google_key.is_empty() {
        acc.lines.push("No `GOOGLE_SERVICE_ACCOUNT_JSON` set, so nothing was read. Add the service account key as a repository secret, and add its address as a user in Search Console.".into());
        acc.lines.push(String::new());
        return;
    }

    let res: Result<(), String> = (|| {
        let property = clients.google_property()?;
        // Search Console keeps counting a day for two to three more days, so the week that ended
        // three days ago is the last one that will not quietly change between reports.
        let start_date = day_ago_from(acc.now_ms, 9);
        let end_date = day_ago_from(acc.now_ms, 3);
        let month_start = day_ago_from(acc.now_ms, 30);
        let analytics = format!(
            "sites/{}/searchAnalytics/query",
            encode_uri_component(&property)
        );
        let ask = |extra: Value, sd: &str, ed: &str| -> Result<Value, String> {
            let mut body = Map::new();
            body.insert("startDate".into(), Value::String(sd.into()));
            body.insert("endDate".into(), Value::String(ed.into()));
            if let Value::Object(m) = extra {
                for (k, v) in m {
                    body.insert(k, v);
                }
            }
            clients.google(&analytics, Some(&Value::Object(body)))
        };

        let totals = ask(json!({ "dimensions": [] }), &start_date, &end_date)?;
        let month = ask(json!({ "dimensions": [] }), &month_start, &end_date)?;
        let row = totals
            .get("rows")
            .and_then(Value::as_array)
            .and_then(|r| r.first());
        let mrow = month
            .get("rows")
            .and_then(Value::as_array)
            .and_then(|r| r.first());
        let clicks = num_val(row.and_then(|r| r.get("clicks")));
        let impressions = num_val(row.and_then(|r| r.get("impressions")));
        let position = num_val(row.and_then(|r| r.get("position")));
        let mclicks = num_val(mrow.and_then(|r| r.get("clicks")));
        let mimpressions = num_val(mrow.and_then(|r| r.get("impressions")));
        let mposition = num_val(mrow.and_then(|r| r.get("position")));
        let rate = ctr(clicks, impressions);

        let mut g_state = Map::new();
        g_state.insert("clicks".into(), js_num(clicks));
        g_state.insert("impressions".into(), js_num(impressions));
        g_state.insert("position".into(), js_num(position));
        g_state.insert("ctr".into(), rate.map_or(Value::Null, js_num));
        acc.now.insert("google".into(), Value::Object(g_state));
        acc.glance.google = Some(clicks);

        let was_google = state_obj(was, "google");
        let was_rate = map_f64(was_google, "ctr").or_else(|| {
            was_google.and_then(|wg| ctr(num_val(wg.get("clicks")), num_val(wg.get("impressions"))))
        });
        let ctr_move = match (rate, was_rate) {
            (Some(r), Some(wr)) => movement(r, Some(wr)),
            _ => "first week".into(),
        };

        acc.lines.push(format!(
            "| | {start_date} to {end_date} | vs the week before | last 28 days |"
        ));
        acc.lines.push("|---|---|---|---|".into());
        acc.lines.push(format!(
            "| Clicks | {} | {} | {} |",
            fmt_num(clicks),
            movement(clicks, map_f64(was_google, "clicks")),
            fmt_num(mclicks)
        ));
        acc.lines.push(format!(
            "| Impressions | {} | {} | {} |",
            fmt_num(impressions),
            movement(impressions, map_f64(was_google, "impressions")),
            fmt_num(mimpressions)
        ));
        acc.lines.push(format!(
            "| Click-through rate | {} | {ctr_move} | {} |",
            pct(rate),
            pct(ctr(mclicks, mimpressions))
        ));
        acc.lines.push(format!(
            "| Average position (lower is better) | {} | {} | {} |",
            to_fixed_1(position),
            movement(position, map_f64(was_google, "position")),
            to_fixed_1(mposition)
        ));
        acc.lines.push(String::new());

        let of_sm = of_sitemap(acc.sitemap_total);
        let mut page_rows: Vec<Value> = Vec::new();
        run_block("Pages", &mut acc.lines, |lines| {
            let pages = ask(
                json!({ "dimensions": ["page"], "rowLimit": 1000 }),
                &start_date,
                &end_date,
            )?;
            page_rows = pages
                .get("rows")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let shown = page_rows.len() as f64;
            acc.now.insert("googlePages".into(), js_num(shown));
            lines.push(format!(
                "Pages shown in results this week: **{}**{of_sm} ({}).",
                fmt_num(shown),
                movement(shown, state_f64(was, "googlePages"))
            ));
            lines.push(String::new());
            if shown > 0.0 && under_covered(acc.sitemap_total, shown) {
                acc.notes
                    .push(format!("Google showed {} pages{of_sm}.", fmt_num(shown)));
            }
            Ok(())
        });

        run_block("Queries", &mut acc.lines, |lines| {
            let queries = ask(
                json!({ "dimensions": ["query"], "rowLimit": 1000 }),
                &start_date,
                &end_date,
            )?;
            let mut query_rows: Vec<QueryRow> = queries
                .get("rows")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    let q = r
                        .get("keys")
                        .and_then(Value::as_array)
                        .and_then(|k| k.first())
                        .and_then(Value::as_str)?;
                    if q.is_empty() {
                        return None;
                    }
                    Some(QueryRow {
                        query: q.to_string(),
                        clicks: num_val(r.get("clicks")),
                        impressions: num_val(r.get("impressions")),
                        position: num_val(r.get("position")),
                    })
                })
                .collect();
            query_rows.sort_by(|a, b| {
                b.impressions
                    .partial_cmp(&a.impressions)
                    .unwrap_or(Ordering::Equal)
            });
            acc.now.insert(
                "gQueries".into(),
                Value::Object(queries_to_state_map(&query_rows, 200)),
            );
            acc.now
                .insert("gQueryCount".into(), js_num(query_rows.len() as f64));

            let count_move = match state_f64(was, "gQueryCount") {
                Some(wc) => format!(
                    ", {} on last week",
                    movement(query_rows.len() as f64, Some(wc))
                ),
                None => String::new(),
            };
            lines.push(format!("| Where the site shows up ({} queries{count_move}) | Queries | Impressions | Clicks |", fmt_num(query_rows.len() as f64)));
            lines.push("|---|---|---|---|".into());
            for b in position_buckets(&query_rows) {
                lines.push(format!(
                    "| {} | {} | {} | {} |",
                    b.label,
                    fmt_num(b.queries as f64),
                    fmt_num(b.impressions),
                    fmt_num(b.clicks)
                ));
            }
            lines.push(String::new());

            if !query_rows.is_empty() {
                lines.push("<details><summary>Top queries</summary>".into());
                lines.push(String::new());
                lines.push("| Query | Impressions | Clicks | Position (lower is better) |".into());
                lines.push("|---|---|---|---|".into());
                for q in query_rows.iter().take(25) {
                    let (bi, bp) = state_query_before(was, "gQueries", &q.query);
                    lines.push(format!(
                        "| {} | {} | {} | {} |",
                        safe(&q.query),
                        delta(q.impressions, bi),
                        fmt_num(q.clicks),
                        delta_pos(q.position, bp)
                    ));
                }
                lines.push(String::new());
                lines.push("</details>".into());
                lines.push(String::new());

                if let Some(was_gq) = state_obj(was, "gQueries").filter(|_| !from_tables(was)) {
                    let fresh: Vec<String> = query_rows
                        .iter()
                        .take(60)
                        .filter(|q| !was_gq.contains_key(&q.query))
                        .take(15)
                        .map(|q| format!("`{}`", q.query))
                        .collect();
                    if !fresh.is_empty() {
                        lines.push(format!("**New this week:** {}", fresh.join(", ")));
                        lines.push(String::new());
                    }
                }
            } else {
                lines.push("No queries came back for the week, which is what a property that was added days ago looks like.".into());
                lines.push(String::new());
            }
            Ok(())
        });

        run_block("Top pages", &mut acc.lines, |lines| {
            let mut top = page_rows.clone();
            top.sort_by(|a, b| {
                num_val(b.get("clicks"))
                    .partial_cmp(&num_val(a.get("clicks")))
                    .unwrap_or(Ordering::Equal)
            });
            top.truncate(10);
            if top.is_empty() {
                return Ok(());
            }
            lines.push("<details><summary>Top pages by clicks</summary>".into());
            lines.push(String::new());
            lines.push("| Page | Clicks | Impressions | CTR | Position |".into());
            lines.push("|---|---|---|---|---|".into());
            for p in &top {
                let raw_url = p
                    .get("keys")
                    .and_then(Value::as_array)
                    .and_then(|k| k.first())
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let stripped = raw_url.replacen(&clients.env.site, "", 1);
                let url = if stripped.is_empty() {
                    "/"
                } else {
                    stripped.as_str()
                };
                let c = num_val(p.get("clicks"));
                let i = num_val(p.get("impressions"));
                lines.push(format!(
                    "| {} | {} | {} | {} | {} |",
                    safe(url),
                    fmt_num(c),
                    fmt_num(i),
                    pct(ctr(c, i)),
                    to_fixed_1(num_val(p.get("position")))
                ));
            }
            lines.push(String::new());
            lines.push("</details>".into());
            lines.push(String::new());
            Ok(())
        });

        run_block("Countries", &mut acc.lines, |lines| {
            let countries = ask(
                json!({ "dimensions": ["country"], "rowLimit": 12 }),
                &start_date,
                &end_date,
            )?;
            let mut list = countries
                .get("rows")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            list.sort_by(|a, b| {
                num_val(b.get("clicks"))
                    .partial_cmp(&num_val(a.get("clicks")))
                    .unwrap_or(Ordering::Equal)
            });
            if list.is_empty() {
                return Ok(());
            }
            let sum_clicks: f64 = total_of(list.iter().map(|r| num_val(r.get("clicks"))));
            let total = if sum_clicks == 0.0 { 1.0 } else { sum_clicks };

            let mut gc_state = Map::new();
            for r in &list {
                let code = r
                    .get("keys")
                    .and_then(Value::as_array)
                    .and_then(|k| k.first())
                    .and_then(Value::as_str)
                    .unwrap_or("");
                gc_state.insert(code.to_string(), js_num(num_val(r.get("clicks"))));
            }
            acc.now
                .insert("googleCountries".into(), Value::Object(gc_state));

            let was_countries = state_obj(was, "googleCountries");
            lines.push("<details><summary>Countries</summary>".into());
            lines.push(String::new());
            lines.push(
                "| Country | Clicks | Share of clicks | Impressions | vs last week (clicks) |"
                    .into(),
            );
            lines.push("|---|---|---|---|---|".into());
            for r in &list {
                let code = r
                    .get("keys")
                    .and_then(Value::as_array)
                    .and_then(|k| k.first())
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let c = num_val(r.get("clicks"));
                let i = num_val(r.get("impressions"));
                lines.push(format!(
                    "| {} | {} | {}% | {} | {} |",
                    code.to_uppercase(),
                    fmt_num(c),
                    to_fixed_0((c / total) * 100.0),
                    fmt_num(i),
                    movement(c, map_f64(was_countries, code))
                ));
            }
            lines.push(String::new());
            lines.push("</details>".into());
            lines.push(String::new());
            Ok(())
        });

        run_block("Devices", &mut acc.lines, |lines| {
            let devices = ask(json!({ "dimensions": ["device"] }), &start_date, &end_date)?;
            let mut list = devices
                .get("rows")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if list.is_empty() {
                return Ok(());
            }
            list.sort_by(|a, b| {
                num_val(b.get("clicks"))
                    .partial_cmp(&num_val(a.get("clicks")))
                    .unwrap_or(Ordering::Equal)
            });
            lines.push("| Device | Clicks | Impressions | CTR | Position |".into());
            lines.push("|---|---|---|---|---|".into());
            for r in &list {
                let name = r
                    .get("keys")
                    .and_then(Value::as_array)
                    .and_then(|k| k.first())
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase();
                let c = num_val(r.get("clicks"));
                let i = num_val(r.get("impressions"));
                lines.push(format!(
                    "| {name} | {} | {} | {} | {} |",
                    fmt_num(c),
                    fmt_num(i),
                    pct(ctr(c, i)),
                    to_fixed_1(num_val(r.get("position")))
                ));
            }
            lines.push(String::new());
            Ok(())
        });

        run_block("Sitemaps", &mut acc.lines, |lines| {
            let res = clients.google(
                &format!("sites/{}/sitemaps", encode_uri_component(&property)),
                None,
            )?;
            let sitemaps = res
                .get("sitemap")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if sitemaps.is_empty() {
                acc.notes
                    .push("Search Console has no sitemap on record for the site.".into());
                return Ok(());
            }
            lines.push("| Sitemap | Last read by Google | Errors | Warnings |".into());
            lines.push("|---|---|---|---|".into());
            for s in sitemaps {
                let path = s.get("path").and_then(Value::as_str).unwrap_or("");
                let last_dl = s
                    .get("lastDownloaded")
                    .and_then(Value::as_str)
                    .filter(|x| !x.is_empty())
                    .unwrap_or("never");
                let errs = parse_google_count(s.get("errors"));
                let warns = parse_google_count(s.get("warnings"));
                lines.push(format!(
                    "| {} | {} | {} | {} |",
                    safe(&path.replacen(&clients.env.site, "", 1)),
                    js_slice_prefix(last_dl, 10),
                    fmt_num(errs),
                    fmt_num(warns)
                ));
                if errs > 0.0 {
                    acc.notes.push(format!(
                        "Google reports {} error(s) in {path}.",
                        value_display_raw(s.get("errors"))
                    ));
                }
            }
            lines.push(String::new());
            Ok(())
        });

        // Indexing: spot check of the pages that matter most, since the API is rationed per URL.
        run_block("Indexing", &mut acc.lines, |lines| {
            let key_pages = ["/", "/ru/", "/facts/", "/docs/"];
            lines.push("| Page | Indexed | Coverage | Last crawled |".into());
            lines.push("|---|---|---|---|".into());
            for p in key_pages {
                let body = json!({
                    "inspectionUrl": format!("{}{p}", clients.env.site),
                    "siteUrl": property,
                });
                match clients.google_call(
                    "https://searchconsole.googleapis.com/v1/urlInspection/index:inspect",
                    Some(&body),
                ) {
                    Ok(res) => {
                        let r = res
                            .get("inspectionResult")
                            .and_then(|v| v.get("indexStatusResult"));
                        let raw_verdict = r
                            .and_then(|v| v.get("verdict"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty());
                        let verdict = match raw_verdict {
                            Some("PASS") => "yes".to_string(),
                            Some(v) => v.to_lowercase(),
                            None => "n/a".to_string(),
                        };
                        let coverage = r
                            .and_then(|v| v.get("coverageState"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty());
                        let crawled = r
                            .and_then(|v| v.get("lastCrawlTime"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("n/a");
                        lines.push(format!(
                            "| {p} | {verdict} | {} | {} |",
                            safe(coverage.unwrap_or("n/a")),
                            js_slice_prefix(crawled, 10)
                        ));
                        if let Some(v) = raw_verdict.filter(|&v| v != "PASS") {
                            acc.notes.push(format!(
                                "Google does not have {p} indexed: {}.",
                                coverage.unwrap_or(v)
                            ));
                        }
                    }
                    Err(err) => {
                        let s = safe(&err);
                        lines.push(format!(
                            "| {p} | n/a | could not inspect (`{}`) | |",
                            js_slice_prefix(&s, 80)
                        ));
                    }
                }
            }
            lines.push(String::new());
            Ok(())
        });

        Ok(())
    })();

    if let Err(err) = res {
        acc.lines.push(format!("Could not read it: `{err}`"));
        acc.lines.push(String::new());
    }
}
