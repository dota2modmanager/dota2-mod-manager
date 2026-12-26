//! What the weekly search report remembers, and where it keeps it.
//!
//! The report compares every number with last week's, and for a month it compared nothing: every
//! row said "first week". The workflow saved the numbers to the Actions cache and had no step that
//! ever restored them, and even a restore would have missed - GitHub evicts a cache nobody has
//! touched for seven days, and the report runs every seven days, so the entry is gone by the time
//! the next run looks for it.
//!
//! So the numbers now travel inside the comment itself, as a compressed block in an HTML comment
//! at the end. The issue is already the history; the state becomes part of it, never expires, and
//! costs no commit. The next run reads the newest report and takes its block.
//!
//! Reports posted before the block existed have none, so for them the headline numbers are read
//! back out of their own tables. That is the only reason the table parser exists, and it only
//! needs to be right about the rows this script itself writes.

use std::cmp::Ordering;
use std::io::{Read, Write};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::fmt::{format_days_iso, js_num, js_round, parse_iso_date};

const MARK: &str = "seo-state:v1";

pub type SeoState = Map<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub struct QueryRow {
    pub query: String,
    pub clicks: f64,
    pub impressions: f64,
    pub position: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BingQueryInput {
    pub date: Option<String>,
    pub query: Option<String>,
    pub clicks: f64,
    pub impressions: f64,
    pub position: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionBucket {
    pub label: &'static str,
    pub queries: usize,
    pub impressions: f64,
    pub clicks: f64,
}

/// The state as a comment line nobody reading the issue will see.
pub fn encode_state(state: &Value) -> Result<String, String> {
    let json = serde_json::to_vec(state).map_err(|e| e.to_string())?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&json).map_err(|e| e.to_string())?;
    let gz = encoder.finish().map_err(|e| e.to_string())?;
    let packed = STANDARD.encode(gz);
    Ok(format!("<!-- {MARK} {packed} -->"))
}

/// The state out of a report that carries the block, or `None`.
pub fn decode_state(body: &str) -> Option<Value> {
    let payload = extract_state_payload(body)?;
    let gz = STANDARD.decode(payload).ok()?;
    let mut decoder = GzDecoder::new(&gz[..]);
    let mut text = String::new();
    decoder.read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

/// Matches `/<!--\s*seo-state:v1\s+([A-Za-z0-9+/=]+)\s*-->/`.
fn extract_state_payload(body: &str) -> Option<&str> {
    let mut rest = body;
    while let Some(pos) = rest.find("<!--") {
        let after_open = &rest[pos + 4..];
        let trimmed = after_open.trim_start();
        if let Some(after_mark) = trimmed.strip_prefix(MARK) {
            let ws_len = after_mark.len() - after_mark.trim_start().len();
            if ws_len > 0 {
                let after_ws = &after_mark[ws_len..];
                let b64_len = after_ws
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
                    .count();
                if b64_len > 0 {
                    let payload = &after_ws[..b64_len];
                    let tail = after_ws[b64_len..].trim_start();
                    if tail.starts_with("-->") {
                        return Some(payload);
                    }
                }
            }
        }
        rest = after_open;
    }
    None
}

/// "14,311" and "1,240 (+180)" both mean the first number.
/// Matches `/-?\d[\d,]*(?:\.\d+)?/`.
fn first_number(cell: &str) -> Option<f64> {
    let bytes = cell.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i] == b'-' {
            if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                i += 1;
            } else {
                i += 1;
                continue;
            }
        } else if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // We are at the first digit
        i += 1;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b',') {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
            i += 2;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        let cleaned = cell[start..i].replace(',', "");
        return cleaned.parse::<f64>().ok();
    }
    None
}

/// The text between one `### Name` heading and the next.
fn section<'a>(body: &'a str, name: &str) -> &'a str {
    let mut heading_starts = Vec::new();
    let mut offset = 0usize;
    for chunk in body.split_inclusive('\n') {
        if chunk.starts_with("### ") {
            heading_starts.push(offset);
        }
        offset += chunk.len();
    }
    for (idx, &start) in heading_starts.iter().enumerate() {
        let end = heading_starts.get(idx + 1).copied().unwrap_or(body.len());
        let part = &body[start + 4..end];
        if let Some(after) = part.strip_prefix(name) {
            if after.starts_with('\n') || after.starts_with("\r\n") {
                return part;
            }
        }
    }
    ""
}

/// Rows of every markdown table in a block, as vectors of trimmed cells.
fn rows(block: &str) -> Vec<Vec<&str>> {
    block
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .filter(|l| {
            let Some(after) = l.strip_prefix('|') else {
                return false;
            };
            !after.trim_start().starts_with('-')
        })
        .map(|l| {
            let parts: Vec<&str> = l.split('|').collect();
            if parts.len() >= 2 {
                parts[1..parts.len() - 1].iter().map(|c| c.trim()).collect()
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn cell_of(table: &[Vec<&str>], label: &str) -> Option<f64> {
    let prefix = format!("{label} (");
    let row = table.iter().find(|r| {
        let Some(&first) = r.first() else {
            return false;
        };
        first == label || first.starts_with(&prefix)
    })?;
    row.get(1).and_then(|c| first_number(c))
}

/// Query rows inside a "Top queries" fold: query, impressions, clicks, position.
fn queries(block: &str) -> Option<Map<String, Value>> {
    let open = "<details><summary>Top queries</summary>";
    let start = block.find(open)? + open.len();
    let end = block[start..].find("</details>")?;
    let fold = &block[start..start + end];

    let mut out = Map::new();
    for r in rows(fold) {
        if r.len() < 4 || r[0] == "Query" {
            continue;
        }
        if let (Some(i), Some(p)) = (first_number(r[1]), first_number(r[3])) {
            let mut entry = Map::new();
            entry.insert("i".into(), js_num(i));
            entry.insert("p".into(), js_num(p));
            out.insert(r[0].to_string(), Value::Object(entry));
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// The headline numbers of a report written before the state block, read off its tables.
/// Anything a row does not say is left out rather than guessed, so it compares as "first week".
pub fn state_from_tables(body: &str) -> Option<SeoState> {
    let has_header = body.lines().any(|l| l.starts_with("## Search, week of"));
    if !has_header {
        return None;
    }
    let mut state = SeoState::new();

    let bing = section(body, "Bing");
    if !bing.is_empty() {
        let t = rows(bing);
        if let (Some(clicks), Some(impressions)) =
            (cell_of(&t, "Clicks"), cell_of(&t, "Impressions"))
        {
            let mut m = Map::new();
            m.insert("clicks".into(), js_num(clicks));
            m.insert("impressions".into(), js_num(impressions));
            state.insert("bing".into(), Value::Object(m));
        }
        if let Some(in_index) = cell_of(&t, "In the index") {
            state.insert("bingIndex".into(), js_num(in_index));
        }
        if let Some(crawled) = cell_of(&t, "Pages crawled in 7 days") {
            state.insert("bingCrawled".into(), js_num(crawled));
        }
        if let Some(q) = queries(bing) {
            state.insert("queries".into(), Value::Object(q));
        }
    }

    let google = section(body, "Google");
    if !google.is_empty() {
        let t = rows(google);
        let clicks = cell_of(&t, "Clicks");
        let impressions = cell_of(&t, "Impressions");
        let position = cell_of(&t, "Average position");
        if let (Some(clicks), Some(impressions)) = (clicks, impressions) {
            let mut m = Map::new();
            m.insert("clicks".into(), js_num(clicks));
            m.insert("impressions".into(), js_num(impressions));
            if let Some(pos) = position {
                m.insert("position".into(), js_num(pos));
            }
            state.insert("google".into(), Value::Object(m));
        }
        if let Some(pages) = extract_google_pages(google) {
            state.insert("googlePages".into(), js_num(pages));
        }
        if let Some(q) = queries(google) {
            state.insert("gQueries".into(), Value::Object(q));
        }
    }

    let yandex = section(body, "Yandex");
    if !yandex.is_empty() {
        let t = rows(yandex);
        let sqi = cell_of(&t, "Site quality index");
        let in_search = cell_of(&t, "Pages in search");
        let excluded = cell_of(&t, "Excluded");
        if sqi.is_some() || in_search.is_some() {
            let mut m = Map::new();
            if let Some(v) = sqi {
                m.insert("sqi".into(), js_num(v));
            }
            if let Some(v) = in_search {
                m.insert("inSearch".into(), js_num(v));
            }
            if let Some(v) = excluded {
                m.insert("excluded".into(), js_num(v));
            }
            state.insert("yandex".into(), Value::Object(m));
        }
        if let (Some(shows), Some(clicks)) = (cell_of(&t, "Impressions"), cell_of(&t, "Clicks")) {
            let mut m = Map::new();
            m.insert("shows".into(), js_num(shows));
            m.insert("clicks".into(), js_num(clicks));
            state.insert("yandexTraffic".into(), Value::Object(m));
        }
        if let Some(q) = queries(yandex) {
            state.insert("yQueries".into(), Value::Object(q));
        }
    }

    // Marked, because those tables held 25 queries picked by clicks: next to a list of 60 picked by
    // impressions, most of the difference is the cut and not the week, so "new this week" stays quiet.
    if state.is_empty() {
        None
    } else {
        state.insert("fromTables".into(), Value::Bool(true));
        Some(state)
    }
}

/// Matches `/Pages shown in results this week: \*\*([\d,]+)\*\*/`.
fn extract_google_pages(google: &str) -> Option<f64> {
    let prefix = "Pages shown in results this week: **";
    let start = google.find(prefix)? + prefix.len();
    let tail = &google[start..];
    let len = tail
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b',')
        .count();
    if len == 0 || !tail[len..].starts_with("**") {
        return None;
    }
    tail[..len].replace(',', "").parse::<f64>().ok()
}

/// Last week's numbers from last week's report, whichever way it kept them.
pub fn previous_state(body: &str) -> SeoState {
    if let Some(Value::Object(m)) = decode_state(body) {
        return m;
    }
    state_from_tables(body).unwrap_or_default()
}

/// Click-through rate as a percentage with one decimal, or `None` when nothing was shown.
pub fn ctr(clicks: f64, impressions: f64) -> Option<f64> {
    if impressions == 0.0 || !impressions.is_finite() {
        return None;
    }
    Some(js_round((clicks / impressions) * 1000.0) / 10.0)
}

/// How the queries are spread over the result page. An average position of 6.2 can be ten
/// queries at 1 and ten at 11; the buckets say which, weighted by what people actually saw.
pub fn position_buckets(list: &[QueryRow]) -> Vec<PositionBucket> {
    let bounds: [(&'static str, f64); 4] = [
        ("Top 3", 3.5),
        ("4 to 10 (page one)", 10.5),
        ("11 to 20 (page two)", 20.5),
        ("21 and below", f64::INFINITY),
    ];
    let mut buckets: Vec<PositionBucket> = bounds
        .iter()
        .map(|&(label, _)| PositionBucket {
            label,
            queries: 0,
            impressions: 0.0,
            clicks: 0.0,
        })
        .collect();

    for q in list {
        let pos = if q.position.is_nan() { 0.0 } else { q.position };
        let idx = bounds
            .iter()
            .position(|&(_, up_to)| pos < up_to)
            .unwrap_or(bounds.len() - 1);
        buckets[idx].queries += 1;
        buckets[idx].impressions += q.impressions;
        buckets[idx].clicks += q.clicks;
    }
    buckets
}

/// Bing's query stats as one week. The API answers with a row per query per week going back
/// months, so the same query arrives several times, and the first report printed "dota 2 mods"
/// four times with a different number each. Only the latest seven days count; a query that
/// appears twice inside them is added up, its position weighted by how often each row was shown.
pub fn latest_week_of_queries(rows: &[BingQueryInput]) -> Vec<QueryRow> {
    let dated: Vec<&BingQueryInput> = rows
        .iter()
        .filter(|r| {
            r.query.as_deref().is_some_and(|q| !q.is_empty())
                && r.date.as_deref().is_some_and(|d| !d.is_empty())
        })
        .collect();
    let Some(latest) = dated.iter().filter_map(|r| r.date.as_deref()).max() else {
        return Vec::new();
    };
    let Some(latest_days) = parse_iso_date(latest) else {
        return Vec::new();
    };
    let from = format_days_iso(latest_days - 6);

    struct Acc {
        clicks: f64,
        impressions: f64,
        weighted: f64,
    }
    let mut by_query: IndexMap<&str, Acc> = IndexMap::new();
    for r in dated {
        let date = r.date.as_deref().unwrap_or("");
        if date < from.as_str() {
            continue;
        }
        let q = r.query.as_deref().unwrap_or("");
        let acc = by_query.entry(q).or_insert(Acc {
            clicks: 0.0,
            impressions: 0.0,
            weighted: 0.0,
        });
        acc.clicks += r.clicks;
        acc.impressions += r.impressions;
        acc.weighted += r.position * r.impressions;
    }

    let mut out: Vec<QueryRow> = by_query
        .into_iter()
        .map(|(q, acc)| QueryRow {
            query: q.to_string(),
            clicks: acc.clicks,
            impressions: acc.impressions,
            position: if acc.impressions != 0.0 {
                acc.weighted / acc.impressions
            } else {
                0.0
            },
        })
        .collect();
    out.sort_by(|a, b| {
        b.impressions
            .partial_cmp(&a.impressions)
            .unwrap_or(Ordering::Equal)
    });
    out
}

/// How many addresses a sitemap lists.
pub fn count_locs(xml: &str) -> usize {
    xml.matches("<loc>").count()
}
