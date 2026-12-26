//! GitHub Reach, Bing Webmaster and Yandex Webmaster sections of the weekly search report.

use std::cmp::Ordering;

use serde_json::{Map, Value};

use super::clients::SeoClients;
use super::fmt::{
    as_bing_date, day_ago_from, delta, delta_pos, encode_uri_component, fmt_num, js_num, movement, add, total_of,
    num_val, pct, plural, safe,
};
use super::report::{
    from_tables, map_f64, of_sitemap, queries_to_state_map, state_f64, state_obj,
    state_query_before, under_covered, ReportAcc,
};
use super::state::{ctr, latest_week_of_queries, BingQueryInput, QueryRow, SeoState};

pub(crate) fn build_reach(
    clients: &SeoClients<'_>,
    was: &SeoState,
    acc: &mut ReportAcc,
) -> Vec<String> {
    let mut reach = Vec::new();
    let res: Result<(), String> = (|| {
        let mut releases: Vec<Value> = Vec::new();
        for page in 1..=10 {
            let batch_val = clients.github(&format!(
                "repos/{}/releases?per_page=100&page={page}",
                clients.env.repo
            ))?;
            let batch = batch_val
                .as_array()
                .ok_or("releases answer was not a list")?;
            let len = batch.len();
            releases.extend(batch.iter().cloned());
            if len < 100 {
                break;
            }
        }
        let count = |pred: &dyn Fn(&str) -> bool| -> f64 {
            releases
                .iter()
                .map(|r| {
                    r.get("assets")
                        .and_then(Value::as_array)
                        .map(|assets| {
                            assets
                                .iter()
                                .filter(|a| a.get("name").and_then(Value::as_str).is_some_and(pred))
                                .map(|a| num_val(a.get("download_count")))
                                .fold(0.0, add)
                        })
                        .unwrap_or(0.0)
                })
                .fold(0.0, add)
        };
        let installer = count(&|n| n.ends_with("Setup.exe"));
        let portable = count(&|n| n.ends_with("Portable.exe"));
        let appimage = count(&|n| n.ends_with(".AppImage"));
        let checks = count(&|n| matches!(n, "latest.yml" | "latest-linux.yml" | "portable.yml"));
        let is_truthy_bool = |v: Option<&Value>| v.and_then(Value::as_bool).unwrap_or(false);
        let latest = releases
            .iter()
            .find(|r| !is_truthy_bool(r.get("draft")) && !is_truthy_bool(r.get("prerelease")));
        let latest_tag = latest
            .and_then(|r| r.get("tag_name"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let repo = clients.github(&format!("repos/{}", clients.env.repo))?;
        let stars = num_val(repo.get("stargazers_count"));
        let forks = num_val(repo.get("forks_count"));

        let mut reach_state = Map::new();
        reach_state.insert("installer".into(), js_num(installer));
        reach_state.insert("portable".into(), js_num(portable));
        reach_state.insert("appimage".into(), js_num(appimage));
        reach_state.insert("checks".into(), js_num(checks));
        reach_state.insert("stars".into(), js_num(stars));
        reach_state.insert("forks".into(), js_num(forks));
        acc.now.insert("reach".into(), Value::Object(reach_state));

        acc.glance.downloads = Some(installer + portable + appimage);
        acc.glance.releases = releases
            .iter()
            .filter(|r| !is_truthy_bool(r.get("draft")))
            .count();
        acc.glance.latest = latest_tag.clone();

        let was_reach = state_obj(was, "reach");
        let latest_shown = latest_tag
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("n/a");
        reach.push("### Reach".into());
        reach.push(String::new());
        reach.push("| | total | vs last week |".into());
        reach.push("|---|---|---|".into());
        reach.push(format!(
            "| Installer downloads | {} | {} |",
            fmt_num(installer),
            movement(installer, map_f64(was_reach, "installer"))
        ));
        reach.push(format!(
            "| Portable downloads | {} | {} |",
            fmt_num(portable),
            movement(portable, map_f64(was_reach, "portable"))
        ));
        reach.push(format!(
            "| Linux AppImage downloads | {} | {} |",
            fmt_num(appimage),
            movement(appimage, map_f64(was_reach, "appimage"))
        ));
        reach.push(format!(
            "| Update checks served (requests, not people) | {} | {} |",
            fmt_num(checks),
            movement(checks, map_f64(was_reach, "checks"))
        ));
        reach.push(format!(
            "| Releases | {}, latest {latest_shown} | |",
            fmt_num(acc.glance.releases as f64)
        ));
        reach.push(format!(
            "| GitHub stars / forks | {} / {} | {} |",
            fmt_num(stars),
            fmt_num(forks),
            movement(stars, map_f64(was_reach, "stars"))
        ));
        reach.push(String::new());
        reach.push("Counted from GitHub Releases. The same builds are also served from `cdn.dota2modmanager.com`, which keeps no per-file counter, so these are a floor.".into());
        reach.push(String::new());
        Ok(())
    })();
    if let Err(err) = res {
        reach.push("### Reach".into());
        reach.push(String::new());
        reach.push(format!("Could not read the release counters: `{err}`"));
        reach.push(String::new());
    }
    reach
}

pub(crate) fn build_bing(clients: &SeoClients<'_>, was: &SeoState, acc: &mut ReportAcc) {
    if clients.env.bing_key.is_empty() {
        acc.lines.push("### Bing".into());
        acc.lines.push(String::new());
        acc.lines.push("No `BING_API_KEY` set, so nothing was read. Add it as a repository secret and this fills in.".into());
        acc.lines.push(String::new());
        return;
    }

    let res: Result<(), String> = (|| {
        // Traffic: Bing returns a row per day; the last seven are the week.
        let traffic = clients.bing("GetRankAndTrafficStats", &[])?;
        let mut rows: Vec<(String, f64, f64)> = traffic
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let date = as_bing_date(r.get("Date"))?;
                Some((
                    date,
                    num_val(r.get("Clicks")),
                    num_val(r.get("Impressions")),
                ))
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));

        let week = &rows[rows.len().saturating_sub(7)..];
        let clicks: f64 = total_of(week.iter().map(|r| r.1));
        let impressions: f64 = total_of(week.iter().map(|r| r.2));
        let mut bing_state = Map::new();
        bing_state.insert("clicks".into(), js_num(clicks));
        bing_state.insert("impressions".into(), js_num(impressions));
        acc.now.insert("bing".into(), Value::Object(bing_state));
        acc.glance.bing = Some(clicks);

        let was_bing = state_obj(was, "bing");
        let rate = ctr(clicks, impressions);
        let ctr_move = match was_bing {
            Some(wb) => movement(
                rate.unwrap_or(0.0),
                ctr(num_val(wb.get("clicks")), num_val(wb.get("impressions"))),
            ),
            None => "first week".into(),
        };

        acc.lines.push("### Bing".into());
        acc.lines.push(String::new());
        acc.lines
            .push("| | last 7 days | vs the week before |".into());
        acc.lines.push("|---|---|---|".into());
        acc.lines.push(format!(
            "| Clicks | {} | {} |",
            fmt_num(clicks),
            movement(clicks, map_f64(was_bing, "clicks"))
        ));
        acc.lines.push(format!(
            "| Impressions | {} | {} |",
            fmt_num(impressions),
            movement(impressions, map_f64(was_bing, "impressions"))
        ));
        acc.lines.push(format!(
            "| Click-through rate | {} | {ctr_move} |",
            pct(rate)
        ));
        acc.lines.push(String::new());

        let queries = clients.bing("GetQueryStats", &[])?;
        let query_inputs: Vec<BingQueryInput> = queries
            .as_array()
            .into_iter()
            .flatten()
            .map(|q| BingQueryInput {
                date: as_bing_date(q.get("Date")),
                query: q.get("Query").and_then(Value::as_str).map(str::to_string),
                clicks: num_val(q.get("Clicks")),
                impressions: num_val(q.get("Impressions")),
                position: num_val(q.get("AvgImpressionPosition")),
            })
            .collect();
        let list = latest_week_of_queries(&query_inputs);

        // More queries are kept than are shown, so "new this week" means new and not "was 61st last week".
        let now_queries = queries_to_state_map(&list, 200);
        acc.now
            .insert("queries".into(), Value::Object(now_queries.clone()));

        if !list.is_empty() {
            acc.lines
                .push("<details><summary>Top queries</summary>".into());
            acc.lines.push(String::new());
            acc.lines
                .push("| Query | Impressions | Clicks | Position (lower is better) |".into());
            acc.lines.push("|---|---|---|---|".into());
            for q in list.iter().take(25) {
                let (bi, bp) = state_query_before(was, "queries", &q.query);
                acc.lines.push(format!(
                    "| {} | {} | {} | {} |",
                    safe(&q.query),
                    delta(q.impressions, bi),
                    fmt_num(q.clicks),
                    delta_pos(q.position, bp)
                ));
            }
            acc.lines.push(String::new());
            acc.lines.push("</details>".into());
            acc.lines.push(String::new());

            if let Some(was_q) = state_obj(was, "queries").filter(|_| !from_tables(was)) {
                let fresh: Vec<String> = list
                    .iter()
                    .take(60)
                    .filter(|q| !was_q.contains_key(&q.query))
                    .take(15)
                    .map(|q| format!("`{}`", q.query))
                    .collect();
                if !fresh.is_empty() {
                    acc.lines
                        .push(format!("**New this week:** {}", fresh.join(", ")));
                    acc.lines.push(String::new());
                }
            }
            if !from_tables(was) {
                if let Some(was_q) = state_obj(was, "queries") {
                    let mut entries: Vec<(&str, f64)> = was_q
                        .iter()
                        .map(|(k, v)| (k.as_str(), num_val(v.get("i"))))
                        .collect();
                    entries.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
                    let lost: Vec<String> = entries
                        .into_iter()
                        .take(25)
                        .map(|(q, _)| q)
                        .filter(|q| !now_queries.contains_key(*q))
                        .take(15)
                        .map(|q| format!("`{q}`"))
                        .collect();
                    if !lost.is_empty() {
                        acc.lines
                            .push(format!("**Stopped showing:** {}", lost.join(", ")));
                        acc.lines.push(String::new());
                    }
                }
            }
        }

        // Field names read off the API (CrawledPages, Code4xx) rather than guessed.
        let crawl = clients.bing("GetCrawlStats", &[])?;
        struct CrawlRow {
            date: String,
            crawled: f64,
            in_index: f64,
            blocked: f64,
            not_found: f64,
            server_errors: f64,
            errors: f64,
        }
        let mut crawl_rows: Vec<CrawlRow> = crawl
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let date = as_bing_date(r.get("Date"))?;
                Some(CrawlRow {
                    date,
                    crawled: num_val(r.get("CrawledPages")),
                    in_index: num_val(r.get("InIndex")),
                    blocked: num_val(r.get("BlockedByRobotsTxt")),
                    not_found: num_val(r.get("Code4xx")),
                    server_errors: num_val(r.get("Code5xx")),
                    errors: num_val(r.get("CrawlErrors"))
                        + num_val(r.get("DnsFailures"))
                        + num_val(r.get("ConnectionTimeout")),
                })
            })
            .collect();
        crawl_rows.sort_by(|a, b| a.date.cmp(&b.date));

        if let Some(last) = crawl_rows.last() {
            // Crawling is a rate, so the week's worth of it says more than the last day's.
            let crawled_week: f64 = crawl_rows[crawl_rows.len().saturating_sub(7)..]
                .iter()
                .map(|r| r.crawled)
                .fold(0.0, add);
            acc.now.insert("bingIndex".into(), js_num(last.in_index));
            acc.now.insert("bingCrawled".into(), js_num(crawled_week));

            acc.lines.push("| Crawl | value | vs last week |".into());
            acc.lines.push("|---|---|---|".into());
            acc.lines.push(format!(
                "| In the index | {} | {} |",
                fmt_num(last.in_index),
                movement(last.in_index, state_f64(was, "bingIndex"))
            ));
            acc.lines.push(format!(
                "| Pages crawled in 7 days | {} | {} |",
                fmt_num(crawled_week),
                movement(crawled_week, state_f64(was, "bingCrawled"))
            ));
            acc.lines
                .push(format!("| 4xx | {} | |", fmt_num(last.not_found)));
            acc.lines
                .push(format!("| 5xx | {} | |", fmt_num(last.server_errors)));
            acc.lines.push(format!(
                "| Blocked by robots.txt | {} | |",
                fmt_num(last.blocked)
            ));
            acc.lines.push(String::new());

            let of_sm = of_sitemap(acc.sitemap_total);
            if under_covered(acc.sitemap_total, last.in_index) {
                acc.notes.push(format!(
                    "Bing holds {} pages{of_sm}.",
                    fmt_num(last.in_index)
                ));
            }
            if last.not_found > 0.0 {
                acc.notes.push(format!(
                    "Bing got 4xx from {}.",
                    plural(last.not_found, "page")
                ));
            }
            if last.server_errors > 0.0 {
                acc.notes.push(format!(
                    "Bing got 5xx from {}, which is ours to fix.",
                    plural(last.server_errors, "page")
                ));
            }
            if last.errors > 0.0 {
                acc.notes.push(format!(
                    "Bing had {} (DNS, timeouts).",
                    plural(last.errors, "crawl failure")
                ));
            }
            if last.blocked > 0.0 {
                acc.notes.push(format!(
                    "robots.txt blocked Bing from {}.",
                    plural(last.blocked, "page")
                ));
            }
        }
        Ok(())
    })();

    if let Err(err) = res {
        acc.lines.push("### Bing".into());
        acc.lines.push(String::new());
        acc.lines.push(format!("Could not read it: `{err}`"));
        acc.lines.push(String::new());
    }
}

pub(crate) fn build_yandex(clients: &SeoClients<'_>, was: &SeoState, acc: &mut ReportAcc) {
    acc.lines.push("### Yandex".into());
    acc.lines.push(String::new());

    if clients.env.yandex_token.is_empty() {
        acc.lines.push("No `YANDEX_OAUTH_TOKEN` set, so nothing was read. Add the token as a repository secret and this fills in.".into());
        acc.lines.push(String::new());
        return;
    }

    let res: Result<(), String> = (|| {
        let (user_id, host_id) = clients.yandex_host()?;
        let host = format!("user/{user_id}/hosts/{}", encode_uri_component(&host_id));
        let date_from = day_ago_from(acc.now_ms, 8);
        let date_to = day_ago_from(acc.now_ms, 1);

        // Missing numbers print as n/a rather than zero, so a renamed API field stands out.
        let summary = clients.yandex("hosts/summary", &format!("{host}/summary"), &[])?;
        let sqi = summary.get("sqi").and_then(Value::as_f64);
        let in_search = summary
            .get("searchable_pages_count")
            .and_then(Value::as_f64);
        let excluded = summary.get("excluded_pages_count").and_then(Value::as_f64);

        let mut y_state = Map::new();
        if let Some(v) = sqi {
            y_state.insert("sqi".into(), js_num(v));
        }
        if let Some(v) = in_search {
            y_state.insert("inSearch".into(), js_num(v));
        }
        if let Some(v) = excluded {
            y_state.insert("excluded".into(), js_num(v));
        }
        acc.now.insert("yandex".into(), Value::Object(y_state));

        let was_yandex = state_obj(was, "yandex");
        let cell = |v: Option<f64>| v.map_or_else(|| "n/a".into(), fmt_num);
        let moved = |v: Option<f64>, before: Option<f64>| {
            v.map_or_else(String::new, |x| movement(x, before))
        };

        acc.lines.push("| | value | vs last week |".into());
        acc.lines.push("|---|---|---|".into());
        acc.lines.push(format!(
            "| Site quality index | {} | {} |",
            cell(sqi),
            moved(sqi, map_f64(was_yandex, "sqi"))
        ));
        acc.lines.push(format!(
            "| Pages in search | {} | {} |",
            cell(in_search),
            moved(in_search, map_f64(was_yandex, "inSearch"))
        ));
        acc.lines.push(format!(
            "| Excluded | {} | {} |",
            cell(excluded),
            moved(excluded, map_f64(was_yandex, "excluded"))
        ));
        acc.lines.push(String::new());

        let popular = clients.yandex(
            "hosts/search-queries/popular",
            &format!("{host}/search-queries/popular"),
            &[
                ("order_by", "TOTAL_SHOWS"),
                ("query_indicator", "TOTAL_SHOWS"),
                ("query_indicator", "TOTAL_CLICKS"),
                ("query_indicator", "AVG_SHOW_POSITION"),
                ("date_from", &date_from),
                ("date_to", &date_to),
                ("limit", "100"),
            ],
        )?;
        let list: Vec<QueryRow> = popular
            .get("queries")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|q| {
                let text = q
                    .get("query_text")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())?;
                let ind = q.get("indicators");
                Some(QueryRow {
                    query: text.to_string(),
                    impressions: num_val(ind.and_then(|i| i.get("TOTAL_SHOWS"))),
                    clicks: num_val(ind.and_then(|i| i.get("TOTAL_CLICKS"))),
                    position: num_val(ind.and_then(|i| i.get("AVG_SHOW_POSITION"))),
                })
            })
            .collect();

        // Yandex answers per query, not per site, so this is the sum of what came back.
        let shows: f64 = total_of(list.iter().map(|q| q.impressions));
        let clicks: f64 = total_of(list.iter().map(|q| q.clicks));
        let mut yt_state = Map::new();
        yt_state.insert("shows".into(), js_num(shows));
        yt_state.insert("clicks".into(), js_num(clicks));
        acc.now
            .insert("yandexTraffic".into(), Value::Object(yt_state));
        acc.now.insert(
            "yQueries".into(),
            Value::Object(queries_to_state_map(&list, 100)),
        );
        acc.glance.yandex = Some(clicks);

        let was_yt = state_obj(was, "yandexTraffic");
        acc.lines.push(format!(
            "| Across the top {} queries, {date_from} to {date_to} | | |",
            list.len()
        ));
        acc.lines.push("|---|---|---|".into());
        acc.lines.push(format!(
            "| Impressions | {} | {} |",
            fmt_num(shows),
            movement(shows, map_f64(was_yt, "shows"))
        ));
        acc.lines.push(format!(
            "| Clicks | {} | {} |",
            fmt_num(clicks),
            movement(clicks, map_f64(was_yt, "clicks"))
        ));
        acc.lines.push(format!(
            "| Click-through rate | {} | |",
            pct(ctr(clicks, shows))
        ));
        acc.lines.push(String::new());

        if !list.is_empty() {
            acc.lines
                .push("<details><summary>Top queries</summary>".into());
            acc.lines.push(String::new());
            acc.lines
                .push("| Query | Impressions | Clicks | Position (lower is better) |".into());
            acc.lines.push("|---|---|---|---|".into());
            for q in list.iter().take(25) {
                let (bi, bp) = state_query_before(was, "yQueries", &q.query);
                acc.lines.push(format!(
                    "| {} | {} | {} | {} |",
                    safe(&q.query),
                    delta(q.impressions, bi),
                    fmt_num(q.clicks),
                    delta_pos(q.position, bp)
                ));
            }
            acc.lines.push(String::new());
            acc.lines.push("</details>".into());
            acc.lines.push(String::new());

            if let Some(was_yq) = state_obj(was, "yQueries").filter(|_| !from_tables(was)) {
                let fresh: Vec<String> = list
                    .iter()
                    .take(40)
                    .filter(|q| !was_yq.contains_key(&q.query))
                    .take(15)
                    .map(|q| format!("`{}`", q.query))
                    .collect();
                if !fresh.is_empty() {
                    acc.lines
                        .push(format!("**New this week:** {}", fresh.join(", ")));
                    acc.lines.push(String::new());
                }
            }
        }

        if let Some(problems) = summary.get("site_problems").and_then(Value::as_object) {
            for (grade, count_val) in problems {
                let noun = match grade.as_str() {
                    "FATAL" => "fatal problem".to_string(),
                    "CRITICAL" => "critical problem".to_string(),
                    "POSSIBLE_PROBLEM" => "possible problem".to_string(),
                    "RECOMMENDATION" => "recommendation".to_string(),
                    other => format!("{} problem", other.to_lowercase().replace('_', " ")),
                };
                let count = num_val(Some(count_val));
                if count > 0.0 {
                    acc.notes.push(format!(
                        "Yandex lists {} under Diagnostics in its console.",
                        plural(count, &noun)
                    ));
                }
            }
        }
        if let Some(n) = in_search {
            if under_covered(acc.sitemap_total, n) {
                acc.notes.push(format!(
                    "Yandex holds {} pages{}.",
                    fmt_num(n),
                    of_sitemap(acc.sitemap_total)
                ));
            }
        }
        Ok(())
    })();

    if let Err(err) = res {
        acc.lines.push(format!("Could not read it: `{err}`"));
        acc.lines.push(String::new());
    }
}
