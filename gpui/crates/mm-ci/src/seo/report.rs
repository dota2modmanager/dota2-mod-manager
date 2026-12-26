//! `mm-ci seo-report`: entry point, CLI flags (`--dry`, `--raw <endpoint>`), environment,
//! state loading, and report assembly.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use url::Url;

use super::clients::SeoClients;
use super::consoles::{build_bing, build_reach, build_yandex};
use super::fmt::{day_ago_from, encode_uri_component, fmt_num, js_num, js_slice_prefix, total_of};
use super::google::build_google;
use super::state::{encode_state, previous_state, QueryRow, SeoState};
use crate::dota_watch::http::{Http, UreqHttp};
use crate::dota_watch::{env_non_empty, github_token};
use crate::Out;

#[derive(Debug, Clone)]
pub struct SeoEnv {
    pub site: String,
    pub host: String,
    pub repo: String,
    pub bing_key: String,
    pub google_key: String,
    pub yandex_token: String,
    pub gh_token: String,
    pub previous_path: Option<PathBuf>,
    pub state_path: PathBuf,
    pub out_path: PathBuf,
}

impl SeoEnv {
    pub fn from_env() -> Result<Self, String> {
        let site =
            env_non_empty("SEO_SITE_URL").unwrap_or_else(|| "https://dota2modmanager.com".into());
        let host = Url::parse(&site)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .ok_or_else(|| format!("Invalid SEO_SITE_URL: {site}"))?;
        Ok(Self {
            site,
            host,
            repo: env_non_empty("GITHUB_REPOSITORY")
                .unwrap_or_else(|| "dota2modmanager/dota2-mod-manager".into()),
            bing_key: std::env::var("BING_API_KEY").unwrap_or_default(),
            google_key: std::env::var("GOOGLE_SERVICE_ACCOUNT_JSON").unwrap_or_default(),
            yandex_token: std::env::var("YANDEX_OAUTH_TOKEN").unwrap_or_default(),
            gh_token: github_token(),
            previous_path: env_non_empty("SEO_PREVIOUS").map(PathBuf::from),
            state_path: PathBuf::from("seo-state.json"),
            out_path: PathBuf::from("seo-report.md"),
        })
    }
}

#[derive(Default)]
pub(crate) struct Glance {
    pub google: Option<f64>,
    pub bing: Option<f64>,
    pub yandex: Option<f64>,
    pub downloads: Option<f64>,
    pub releases: usize,
    pub latest: Option<String>,
}

pub(crate) struct ReportAcc {
    pub now_ms: i64,
    pub sitemap_total: Option<usize>,
    pub now: SeoState,
    pub lines: Vec<String>,
    pub notes: Vec<String>,
    pub glance: Glance,
}

/// Last week: from the comment the workflow hands over, or from a local run's file.
pub fn load_state(env: &SeoEnv) -> SeoState {
    if let Some(prev) = &env.previous_path {
        return std::fs::read_to_string(prev)
            .map(|s| previous_state(&s))
            .unwrap_or_default();
    }
    std::fs::read_to_string(&env.state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

pub(crate) fn state_f64(state: &SeoState, key: &str) -> Option<f64> {
    state.get(key).and_then(Value::as_f64)
}

pub(crate) fn state_obj<'a>(state: &'a SeoState, key: &str) -> Option<&'a Map<String, Value>> {
    state.get(key).and_then(Value::as_object)
}

pub(crate) fn map_f64(map: Option<&Map<String, Value>>, key: &str) -> Option<f64> {
    map.and_then(|m| m.get(key)).and_then(Value::as_f64)
}

pub(crate) fn state_query_before(
    state: &SeoState,
    section: &str,
    query: &str,
) -> (Option<f64>, Option<f64>) {
    let q = state_obj(state, section)
        .and_then(|m| m.get(query))
        .and_then(Value::as_object);
    (map_f64(q, "i"), map_f64(q, "p"))
}

pub(crate) fn from_tables(state: &SeoState) -> bool {
    state
        .get("fromTables")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(crate) fn under_covered(sitemap_total: Option<usize>, n: f64) -> bool {
    sitemap_total.is_some_and(|t| n < (t as f64) * 0.85)
}

pub(crate) fn of_sitemap(sitemap_total: Option<usize>) -> String {
    match sitemap_total {
        Some(t) => format!(" of {} in the sitemap", fmt_num(t as f64)),
        None => String::new(),
    }
}

pub(crate) fn queries_to_state_map(list: &[QueryRow], limit: usize) -> Map<String, Value> {
    let mut m = Map::new();
    for q in list.iter().take(limit) {
        let mut entry = Map::new();
        entry.insert("i".into(), js_num(q.impressions));
        entry.insert("p".into(), js_num(q.position));
        m.insert(q.query.clone(), Value::Object(entry));
    }
    m
}

fn run_raw(method: &str, clients: &SeoClients<'_>, now_ms: i64, out: Out) -> Result<u8, String> {
    let val = if let Some(what) = method.strip_prefix("google:") {
        // The shapes worth dumping are the ones that need a body, so they get names of their own.
        if matches!(what, "query" | "country" | "device" | "page") {
            let prop = clients.google_property()?;
            let body = json!({
                "startDate": day_ago_from(now_ms, 9),
                "endDate": day_ago_from(now_ms, 3),
                "dimensions": [what],
                "rowLimit": 10,
            });
            clients.google(
                &format!(
                    "sites/{}/searchAnalytics/query",
                    encode_uri_component(&prop)
                ),
                Some(&body),
            )?
        } else if what == "inspect" {
            let prop = clients.google_property()?;
            let body = json!({
                "inspectionUrl": format!("{}/", clients.env.site),
                "siteUrl": prop,
            });
            clients.google_call(
                "https://searchconsole.googleapis.com/v1/urlInspection/index:inspect",
                Some(&body),
            )?
        } else {
            clients.google(what, None)?
        }
    } else if let Some(rest) = method.strip_prefix("yandex:") {
        // {u} and {h} save looking the ids up by hand: user/{u}/hosts/{h}/summary reads as it runs.
        let mut where_path = rest.to_string();
        if where_path.contains("{u}") || where_path.contains("{h}") {
            let (user_id, host_id) = clients.yandex_host()?;
            where_path = where_path
                .replace("{u}", &user_id)
                .replace("{h}", &encode_uri_component(&host_id));
        }
        clients.yandex(rest, &where_path, &[])?
    } else {
        clients.bing(method, &[])?
    };

    let pretty = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    tell!(out, "{}", js_slice_prefix(&pretty, 8000));
    Ok(0)
}

pub fn build_report(
    clients: &SeoClients<'_>,
    was: &SeoState,
    now_ms: i64,
) -> Result<(String, SeoState), String> {
    let checked_at = day_ago_from(now_ms, 0);
    let sitemap_total = clients.sitemap_pages();
    let mut now = SeoState::new();
    now.insert("checkedAt".into(), Value::String(checked_at.clone()));
    now.insert(
        "sitemapPages".into(),
        sitemap_total.map_or(Value::Null, |n| js_num(n as f64)),
    );

    let mut acc = ReportAcc {
        now_ms,
        sitemap_total,
        now,
        lines: Vec::new(),
        notes: Vec::new(),
        glance: Glance::default(),
    };

    let reach = build_reach(clients, was, &mut acc);
    build_bing(clients, was, &mut acc);
    build_google(clients, was, &mut acc);
    build_yandex(clients, was, &mut acc);

    if !acc.notes.is_empty() {
        acc.lines.push("### Worth a look".into());
        acc.lines.push(String::new());
        for n in &acc.notes {
            acc.lines.push(format!("- {n}"));
        }
        acc.lines.push(String::new());
    }

    // The top of the comment is the part a stranger reads. Two sentences, then the detail.
    let mut head = vec![format!("## Search, week of {checked_at}"), String::new()];
    let mut visits: Vec<(&str, f64)> = Vec::new();
    if let Some(v) = acc.glance.google {
        visits.push(("Google", v));
    }
    if let Some(v) = acc.glance.bing {
        visits.push(("Bing", v));
    }
    if let Some(v) = acc.glance.yandex {
        visits.push(("Yandex", v));
    }
    if !visits.is_empty() || acc.glance.downloads.is_some() {
        let mut parts = Vec::new();
        if !visits.is_empty() {
            let total: f64 = total_of(visits.iter().map(|(_, v)| *v));
            let breakdown: Vec<String> = visits
                .iter()
                .map(|(k, v)| format!("{k} {}", fmt_num(*v)))
                .collect();
            parts.push(format!(
                "Search sent **{}** visits to {} in the last week ({}).",
                fmt_num(total),
                clients.env.host,
                breakdown.join(", ")
            ));
        }
        if let Some(dl) = acc.glance.downloads {
            let latest = acc.glance.latest.as_deref().unwrap_or("undefined");
            parts.push(format!(
                "The app has been downloaded **{}** times from GitHub across {} releases; the latest is {latest}.",
                fmt_num(dl),
                fmt_num(acc.glance.releases as f64)
            ));
        }
        if let Some(st) = sitemap_total {
            parts.push(format!("The site lists {} pages.", fmt_num(st as f64)));
        }
        head.push(parts.join(" "));
        head.push(String::new());
    }

    let mut all = head;
    all.extend(reach);
    all.extend(acc.lines);
    let report = all.join("\n");
    let state_comment = encode_state(&Value::Object(acc.now.clone()))?;
    let with_state = format!("{report}\n{state_comment}\n");
    Ok((with_state, acc.now))
}

fn display_rel(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_else(|| path.to_str().unwrap_or(""))
        .to_string()
}

pub fn run_with(
    args: &[String],
    http: &dyn Http,
    env: &SeoEnv,
    now_ms: i64,
    out: Out,
) -> Result<u8, String> {
    let dry = args.iter().any(|a| a == "--dry");
    let raw_at = args.iter().position(|a| a == "--raw");
    let clients = SeoClients::new(http, env, now_ms);

    // --raw is a hand-run debugging path and stops here.
    if let Some(idx) = raw_at {
        let method = args
            .get(idx + 1)
            .map(String::as_str)
            .filter(|s| !s.is_empty());
        let Some(method) = method else {
            return Err("--raw needs a method, e.g. --raw GetQueryStats, --raw google:sites, --raw yandex:user".into());
        };
        return run_raw(method, &clients, now_ms, out);
    }

    let was = load_state(env);
    let (with_state, now) = build_report(&clients, &was, now_ms)?;
    if dry {
        tell!(out, "{with_state}");
    } else {
        std::fs::write(&env.out_path, &with_state)
            .map_err(|e| format!("{}: {e}", env.out_path.display()))?;
        let state_json = serde_json::to_string(&Value::Object(now)).map_err(|e| e.to_string())?;
        std::fs::write(&env.state_path, state_json)
            .map_err(|e| format!("{}: {e}", env.state_path.display()))?;
        tell!(
            out,
            "wrote {} and {}",
            display_rel(&env.out_path),
            display_rel(&env.state_path)
        );
    }
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let env = SeoEnv::from_env()?;
    let http = UreqHttp::new();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    run_with(args, &http, &env, now_ms, out)
}
