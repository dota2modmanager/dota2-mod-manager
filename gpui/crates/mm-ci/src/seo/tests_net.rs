//! Canned-HTTP integration tests for `mm-ci seo-report`: all consoles answering, none
//! configured, one refusing, second-week deltas with `SEO_PREVIOUS`, secret redaction, `--dry`,
//! file output, and `--raw`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::report::{run_with, SeoEnv};
use super::state::previous_state;
use crate::dota_watch::http::{Http, Response};
use crate::google_auth::tests::test_service_account_json;

// 2026-09-21T06:00:00Z
const NOW_MS: i64 = 1_789_970_400_000;

struct FakeHttp {
    routes: HashMap<(String, String), Result<Response, String>>,
    post_by_body: Vec<(String, String, Result<Response, String>)>,
    calls: RefCell<Vec<(String, String, String)>>,
}

impl FakeHttp {
    fn new() -> Self {
        Self {
            routes: HashMap::new(),
            post_by_body: Vec::new(),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn on(&mut self, method: &str, url: impl Into<String>, status: u16, body: impl Into<Vec<u8>>) {
        self.routes.insert(
            (method.into(), url.into()),
            Ok(Response {
                status,
                body: body.into(),
            }),
        );
    }

    fn on_json(&mut self, method: &str, url: impl Into<String>, status: u16, val: &Value) {
        self.on(method, url, status, serde_json::to_vec(val).unwrap());
    }

    fn on_err(&mut self, method: &str, url: impl Into<String>, err: impl Into<String>) {
        self.routes
            .insert((method.into(), url.into()), Err(err.into()));
    }

    fn on_post_matching(
        &mut self,
        url: impl Into<String>,
        needle: impl Into<String>,
        status: u16,
        val: &Value,
    ) {
        self.post_by_body.push((
            url.into(),
            needle.into(),
            Ok(Response {
                status,
                body: serde_json::to_vec(val).unwrap(),
            }),
        ));
    }

    fn on_post_err_matching(
        &mut self,
        url: impl Into<String>,
        needle: impl Into<String>,
        status: u16,
        body: impl Into<Vec<u8>>,
    ) {
        self.post_by_body.push((
            url.into(),
            needle.into(),
            Ok(Response {
                status,
                body: body.into(),
            }),
        ));
    }
}

impl Http for FakeHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        _headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        let body_str = body
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        self.calls
            .borrow_mut()
            .push((what.into(), method.into(), url.into()));
        if method == "POST" {
            for (u, needle, resp) in &self.post_by_body {
                if u == url && body_str.contains(needle) {
                    return resp.clone();
                }
            }
        }
        match self.routes.get(&(method.into(), url.into())) {
            Some(Ok(res)) => Ok(res.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(format!(
                "{what}: unexpected request {method} {url} body={body_str}"
            )),
        }
    }
}

fn base_env(dir: &std::path::Path) -> SeoEnv {
    SeoEnv {
        site: "https://dota2modmanager.com".into(),
        host: "dota2modmanager.com".into(),
        repo: "dota2modmanager/dota2-mod-manager".into(),
        bing_key: String::new(),
        google_key: String::new(),
        yandex_token: String::new(),
        gh_token: String::new(),
        previous_path: None,
        state_path: dir.join("seo-state.json"),
        out_path: dir.join("seo-report.md"),
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mm-ci-seo-test-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_all(http: &mut FakeHttp, bing_key: &str) {
    // Sitemap: 1 index pointing to 1 child with 400 URLs (so Bing/Google/Yandex under-coverage triggers cleanly)
    http.on(
        "GET",
        "https://dota2modmanager.com/sitemap-index.xml",
        200,
        b"<sitemapindex><sitemap><loc>https://dota2modmanager.com/sitemap-0.xml</loc></sitemap></sitemapindex>",
    );
    let mut sm = String::from("<urlset>");
    for i in 0..400 {
        sm.push_str(&format!(
            "<url><loc>https://dota2modmanager.com/p{i}/</loc></url>"
        ));
    }
    sm.push_str("</urlset>");
    http.on(
        "GET",
        "https://dota2modmanager.com/sitemap-0.xml",
        200,
        sm.into_bytes(),
    );

    // GitHub releases + repo
    http.on_json(
        "GET",
        "https://api.github.com/repos/dota2modmanager/dota2-mod-manager/releases?per_page=100&page=1",
        200,
        &json!([
            {
                "tag_name": "v6.7.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    { "name": "Dota-2-Mod-Manager-Setup.exe", "download_count": 1000 },
                    { "name": "Dota-2-Mod-Manager-Portable.exe", "download_count": 200 },
                    { "name": "Dota-2-Mod-Manager.AppImage", "download_count": 50 },
                    { "name": "latest.yml", "download_count": 4000 },
                    { "name": "latest-linux.yml", "download_count": 300 },
                    { "name": "portable.yml", "download_count": 100 }
                ]
            },
            {
                "tag_name": "v6.8.0-draft",
                "draft": true,
                "prerelease": false,
                "assets": []
            }
        ]),
    );
    http.on_json(
        "GET",
        "https://api.github.com/repos/dota2modmanager/dota2-mod-manager",
        200,
        &json!({ "stargazers_count": 321, "forks_count": 45 }),
    );

    // Bing
    let b_url = |m: &str| {
        format!("https://ssl.bing.com/webmaster/api.svc/json/{m}?apikey={bing_key}&siteUrl=https%3A%2F%2Fdota2modmanager.com")
    };
    http.on_json(
        "GET",
        b_url("GetRankAndTrafficStats"),
        200,
        &json!({
            "d": [
                { "Date": "/Date(1789430400000)/", "Clicks": 100, "Impressions": 800 },
                { "Date": "/Date(1789516800000)/", "Clicks": 120, "Impressions": 1000 }
            ]
        }),
    );
    http.on_json(
        "GET",
        b_url("GetQueryStats"),
        200,
        &json!({
            "d": [
                { "Date": "/Date(1789516800000)/", "Query": "dota 2 mods", "Clicks": 15, "Impressions": 200, "AvgImpressionPosition": 3.2 },
                { "Date": "/Date(1789516800000)/", "Query": "new|query", "Clicks": 4, "Impressions": 50, "AvgImpressionPosition": 8.5 }
            ]
        }),
    );
    http.on_json(
        "GET",
        b_url("GetCrawlStats"),
        200,
        &json!({
            "d": [
                {
                    "Date": "/Date(1789516800000)/",
                    "CrawledPages": 900,
                    "InIndex": 300,
                    "BlockedByRobotsTxt": 1,
                    "Code4xx": 2,
                    "Code5xx": 1,
                    "CrawlErrors": 1,
                    "DnsFailures": 0,
                    "ConnectionTimeout": 0
                }
            ]
        }),
    );

    // Google OAuth + Search Console
    http.on_json(
        "POST",
        "https://oauth2.googleapis.com/token",
        200,
        &json!({ "access_token": "ya29.fake-token" }),
    );
    http.on_json(
        "GET",
        "https://www.googleapis.com/webmasters/v3/sites",
        200,
        &json!({ "siteEntry": [{ "siteUrl": "sc-domain:dota2modmanager.com" }] }),
    );
    let g_analytics = "https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Adota2modmanager.com/searchAnalytics/query";
    // Week totals (2026-09-12 to 2026-09-18) vs 28-day totals (2026-08-22 to 2026-09-18)
    http.on_post_matching(
        g_analytics,
        r#""startDate":"2026-09-12","endDate":"2026-09-18","dimensions":[]"#,
        200,
        &json!({ "rows": [{ "clicks": 2100, "impressions": 15000, "position": 5.8 }] }),
    );
    http.on_post_matching(
        g_analytics,
        r#""startDate":"2026-08-22","endDate":"2026-09-18","dimensions":[]"#,
        200,
        &json!({ "rows": [{ "clicks": 8000, "impressions": 60000, "position": 6.1 }] }),
    );
    http.on_post_matching(
        g_analytics,
        r#""dimensions":["page"]"#,
        200,
        &json!({
            "rows": [
                { "keys": ["https://dota2modmanager.com/"], "clicks": 1200, "impressions": 6000, "position": 1.4 },
                { "keys": ["https://dota2modmanager.com/docs/"], "clicks": 300, "impressions": 2000, "position": 4.2 }
            ]
        }),
    );
    http.on_post_matching(
        g_analytics,
        r#""dimensions":["query"]"#,
        200,
        &json!({
            "rows": [
                { "keys": ["dota 2 mod manager"], "clicks": 500, "impressions": 700, "position": 1.2 },
                { "keys": ["dota 2 skins"], "clicks": 40, "impressions": 300, "position": 12.5 }
            ]
        }),
    );
    http.on_post_matching(
        g_analytics,
        r#""dimensions":["country"]"#,
        200,
        &json!({
            "rows": [
                { "keys": ["rus"], "clicks": 1000, "impressions": 7000 },
                { "keys": ["usa"], "clicks": 500, "impressions": 3000 }
            ]
        }),
    );
    http.on_post_matching(
        g_analytics,
        r#""dimensions":["device"]"#,
        200,
        &json!({
            "rows": [
                { "keys": ["DESKTOP"], "clicks": 1800, "impressions": 12000, "position": 5.5 },
                { "keys": ["MOBILE"], "clicks": 300, "impressions": 3000, "position": 7.0 }
            ]
        }),
    );
    http.on_json(
        "GET",
        "https://www.googleapis.com/webmasters/v3/sites/sc-domain%3Adota2modmanager.com/sitemaps",
        200,
        &json!({
            "sitemap": [{
                "path": "https://dota2modmanager.com/sitemap-index.xml",
                "lastDownloaded": "2026-09-20T01:23:45Z",
                "errors": "1",
                "warnings": "0"
            }]
        }),
    );
    let g_inspect = "https://searchconsole.googleapis.com/v1/urlInspection/index:inspect";
    for (p, verdict, cov) in [
        ("/", "PASS", "Submitted and indexed"),
        ("/ru/", "PASS", "Submitted and indexed"),
        ("/facts/", "NEUTRAL", "Crawled - currently not indexed"),
    ] {
        http.on_post_matching(
            g_inspect,
            format!(r#""inspectionUrl":"https://dota2modmanager.com{p}""#),
            200,
            &json!({
                "inspectionResult": {
                    "indexStatusResult": {
                        "verdict": verdict,
                        "coverageState": cov,
                        "lastCrawlTime": "2026-09-19T12:00:00Z"
                    }
                }
            }),
        );
    }
    http.on_post_err_matching(
        g_inspect,
        r#""inspectionUrl":"https://dota2modmanager.com/docs/""#,
        429,
        b"quota exceeded",
    );

    // Yandex
    http.on_json(
        "GET",
        "https://api.webmaster.yandex.net/v4/user",
        200,
        &json!({ "user_id": 42 }),
    );
    http.on_json(
        "GET",
        "https://api.webmaster.yandex.net/v4/user/42/hosts",
        200,
        &json!({
            "hosts": [{
                "host_id": "https:dota2modmanager.com:443",
                "ascii_host_url": "https://dota2modmanager.com/",
                "verified": true,
                "main_mirror": { "host_id": "https:dota2modmanager.com:443" }
            }]
        }),
    );
    http.on_json(
        "GET",
        "https://api.webmaster.yandex.net/v4/user/42/hosts/https%3Adota2modmanager.com%3A443/summary",
        200,
        &json!({
            "sqi": 20,
            "searchable_pages_count": 320,
            "excluded_pages_count": 2,
            "site_problems": { "POSSIBLE_PROBLEM": 1, "RECOMMENDATION": 2 }
        }),
    );
    http.on_json(
        "GET",
        "https://api.webmaster.yandex.net/v4/user/42/hosts/https%3Adota2modmanager.com%3A443/search-queries/popular?order_by=TOTAL_SHOWS&query_indicator=TOTAL_SHOWS&query_indicator=TOTAL_CLICKS&query_indicator=AVG_SHOW_POSITION&date_from=2026-09-13&date_to=2026-09-20&limit=100",
        200,
        &json!({
            "queries": [
                { "query_text": "dota 2 mods", "indicators": { "TOTAL_SHOWS": 500, "TOTAL_CLICKS": 90, "AVG_SHOW_POSITION": 2.4 } }
            ]
        }),
    );
}

#[test]
fn all_consoles_answering_first_and_second_week_with_no_secret_leaks() {
    let dir = temp_dir("all");
    let bing_secret = "BING_SECRET_99999";
    let yandex_secret = "YANDEX_SECRET_88888";
    let gh_secret = "GH_SECRET_77777";
    let mut http = FakeHttp::new();
    seed_all(&mut http, bing_secret);

    let mut env = base_env(&dir);
    env.bing_key = bing_secret.into();
    env.google_key = test_service_account_json();
    env.yandex_token = yandex_secret.into();
    env.gh_token = gh_secret.into();

    // First week: writes seo-report.md and seo-state.json
    let mut out = Vec::new();
    let code = run_with(&[], &http, &env, NOW_MS, &mut out).unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "wrote seo-report.md and seo-state.json\n"
    );

    let md = std::fs::read_to_string(&env.out_path).unwrap();
    let st = std::fs::read_to_string(&env.state_path).unwrap();

    // Glance summary and all sections present
    assert!(md.starts_with("## Search, week of 2026-09-21\n\n"));
    assert!(md.contains("Search sent **2,410** visits to dota2modmanager.com in the last week (Google 2,100, Bing 220, Yandex 90)."));
    assert!(md.contains("The app has been downloaded **1,250** times from GitHub across 1 releases; the latest is v6.7.0."));
    assert!(md.contains("The site lists 400 pages."));
    assert!(md.contains("### Reach\n"));
    assert!(md.contains("### Bing\n"));
    assert!(md.contains("### Google\n"));
    assert!(md.contains("### Yandex\n"));
    assert!(md.contains("### Worth a look\n"));
    assert!(md.contains("| new/query | 50 | 4 | 8.5 |"));
    assert!(md.contains("| /facts/ | neutral | Crawled - currently not indexed | 2026-09-19 |"));
    assert!(md.contains("| /docs/ | n/a | could not inspect (`urlInspection/index:inspect: HTTP 429 quota exceeded`) | |"));
    assert!(md.contains("- Bing holds 300 pages of 400 in the sitemap."));
    assert!(md
        .contains("- Google reports 1 error(s) in https://dota2modmanager.com/sitemap-index.xml."));
    assert!(md.contains("- Google does not have /facts/ indexed: Crawled - currently not indexed."));
    assert!(md.contains("- Yandex lists 1 possible problem under Diagnostics in its console."));
    assert!(md.contains("- Yandex lists 2 recommendations under Diagnostics in its console."));
    assert!(md.contains("<!-- seo-state:v1 "));

    // No secret anywhere in markdown or state
    for secret in [
        bing_secret,
        yandex_secret,
        gh_secret,
        "ya29.fake-token",
        "MIIEvQIBADAN",
    ] {
        assert!(!md.contains(secret), "a secret leaked in markdown");
        assert!(!st.contains(secret), "a secret leaked in state");
    }

    // Exact byte-for-byte match against Node 24 running tools/seo-report.mjs on the same canned data
    let expected_state = concat!(
        r#"{"checkedAt":"2026-09-21","sitemapPages":400,"reach":{"installer":1000,"portable":200,"#,
        r#""appimage":50,"checks":4400,"stars":321,"forks":45},"bing":{"clicks":220,"#,
        r#""impressions":1800},"queries":{"dota 2 mods":{"i":200,"p":3.2},"new|query":{"i":50,"#,
        r#""p":8.5}},"bingIndex":300,"bingCrawled":900,"google":{"clicks":2100,"impressions":15000,"#,
        r#""position":5.8,"ctr":14},"googlePages":2,"gQueries":{"dota 2 mod manager":{"i":700,"#,
        r#""p":1.2},"dota 2 skins":{"i":300,"p":12.5}},"gQueryCount":2,"googleCountries":{"#,
        r#""rus":1000,"usa":500},"yandex":{"sqi":20,"inSearch":320,"excluded":2},"yandexTraffic":{"#,
        r#""shows":500,"clicks":90},"yQueries":{"dota 2 mods":{"i":500,"p":2.4}}}"#,
    );
    assert_eq!(st, expected_state);

    // Compare against the pre-state-block 2026-09-14 fixture and verify deltas match Node 24
    let table_prev = dir.join("prev-tables.md");
    std::fs::write(&table_prev, include_str!("fixture_2026_09_14.md")).unwrap();
    env.previous_path = Some(table_prev);
    let mut tbl_out = Vec::new();
    assert_eq!(
        run_with(&["--dry".into()], &http, &env, NOW_MS, &mut tbl_out).unwrap(),
        0
    );
    let tbl_md = String::from_utf8(tbl_out).unwrap();
    assert!(tbl_md.contains("| Clicks | 220 | +21 |"));
    assert!(tbl_md.contains("| Click-through rate | 12.2% | +0.4 |"));
    assert!(tbl_md.contains("| dota 2 mods | 200 (+190) | 15 | 3.2 (-5.8) |"));
    assert!(tbl_md.contains("| Clicks | 2,100 | +177 | 8,000 |"));
    assert!(tbl_md.contains("| Average position (lower is better) | 5.8 | -0.4 | 6.1 |"));
    assert!(
        tbl_md.contains("Pages shown in results this week: **2** of 400 in the sitemap (-273).")
    );
    assert!(tbl_md.contains("| dota 2 mod manager | 700 (+275) | 500 | 1.2 (+0.2) |"));
    assert!(tbl_md.contains("| Impressions | 500 | -5,020 |"));
    assert!(tbl_md.contains("| Clicks | 90 | -789 |"));
    assert!(!tbl_md.contains("**New this week:**"));
    assert!(!tbl_md.contains("**Stopped showing:**"));

    // Second week: feed week 1's report back via SEO_PREVIOUS, verify deltas and "no change"
    let prev_file = dir.join("prev.md");
    std::fs::write(&prev_file, &md).unwrap();
    let parsed_prev = previous_state(&md);
    assert_eq!(parsed_prev.get("checkedAt"), Some(&json!("2026-09-21")));

    env.previous_path = Some(prev_file);
    let mut dry_out = Vec::new();
    let code = run_with(
        &["--dry".into()],
        &http,
        &env,
        NOW_MS + 7 * 86_400_000,
        &mut dry_out,
    )
    .unwrap();
    assert_eq!(code, 0);
    let md2 = String::from_utf8(dry_out).unwrap();
    assert!(md2.contains("| Clicks | 220 | no change |"));
    assert!(md2.contains("| dota 2 mods | 200 (=) | 15 | 3.2 (=) |"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn none_configured_keeps_all_headings_and_notices() {
    let dir = temp_dir("none");
    let mut http = FakeHttp::new();
    http.on(
        "GET",
        "https://dota2modmanager.com/sitemap-index.xml",
        404,
        b"not found",
    );
    http.on_err(
        "GET",
        "https://api.github.com/repos/dota2modmanager/dota2-mod-manager/releases?per_page=100&page=1",
        "repos/dota2modmanager/dota2-mod-manager/releases?per_page=100&page=1: connection failed",
    );
    let env = base_env(&dir);
    let mut out = Vec::new();
    let code = run_with(&["--dry".into()], &http, &env, NOW_MS, &mut out).unwrap();
    assert_eq!(code, 0);
    let md = String::from_utf8(out).unwrap();
    assert!(md.contains("### Reach\n\nCould not read the release counters:"));
    assert!(md.contains("### Bing\n\nNo `BING_API_KEY` set, so nothing was read."));
    assert!(md.contains("### Google\n\nNo `GOOGLE_SERVICE_ACCOUNT_JSON` set, so nothing was read."));
    assert!(md.contains("### Yandex\n\nNo `YANDEX_OAUTH_TOKEN` set, so nothing was read."));
    assert!(!md.contains("### Worth a look"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_console_refusing_does_not_cost_the_report_or_leak_secrets() {
    let dir = temp_dir("refuse");
    let bing_secret = "BING_FAIL_SECRET_XYZ";
    let yandex_secret = "YANDEX_OK_SECRET_ABC";
    let mut http = FakeHttp::new();
    seed_all(&mut http, bing_secret);
    // Make Bing fail with a transport error that mentions the secret, and Google return 403 on sites
    let bing_traffic_url = format!(
        "https://ssl.bing.com/webmaster/api.svc/json/GetRankAndTrafficStats?apikey={bing_secret}&siteUrl=https%3A%2F%2Fdota2modmanager.com"
    );
    http.on_err(
        "GET",
        bing_traffic_url,
        format!("GetRankAndTrafficStats: failed for {bing_secret}"),
    );
    http.on(
        "GET",
        "https://www.googleapis.com/webmasters/v3/sites",
        403,
        b"forbidden",
    );

    let mut env = base_env(&dir);
    env.bing_key = bing_secret.into();
    env.google_key = test_service_account_json();
    env.yandex_token = yandex_secret.into();

    let mut out = Vec::new();
    let code = run_with(&["--dry".into()], &http, &env, NOW_MS, &mut out).unwrap();
    assert_eq!(code, 0);
    let md = String::from_utf8(out).unwrap();
    assert!(md.contains(
        "### Bing\n\nCould not read it: `GetRankAndTrafficStats: failed for [redacted]`"
    ));
    assert!(md.contains("### Google\n\nCould not read it: `v3/sites: HTTP 403 forbidden`"));
    assert!(md.contains("### Yandex\n\n| | value | vs last week |"));
    assert!(!md.contains(bing_secret));
    assert!(!md.contains(yandex_secret));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn raw_mode_dispatches_bing_google_yandex_and_rejects_missing_method() {
    let dir = temp_dir("raw");
    let bing_secret = "RAW_BING_SECRET";
    let mut http = FakeHttp::new();
    seed_all(&mut http, bing_secret);

    let mut env = base_env(&dir);
    env.bing_key = bing_secret.into();
    env.google_key = test_service_account_json();
    env.yandex_token = "RAW_YANDEX_TOKEN".into();

    // Missing method
    let mut out = Vec::new();
    let err = run_with(&["--raw".into()], &http, &env, NOW_MS, &mut out).unwrap_err();
    assert_eq!(
        err,
        "--raw needs a method, e.g. --raw GetQueryStats, --raw google:sites, --raw yandex:user"
    );

    // Bing raw
    let mut out = Vec::new();
    assert_eq!(
        run_with(
            &["--raw".into(), "GetQueryStats".into()],
            &http,
            &env,
            NOW_MS,
            &mut out
        )
        .unwrap(),
        0
    );
    assert!(String::from_utf8(out).unwrap().contains("dota 2 mods"));

    // Google raw
    let mut out = Vec::new();
    assert_eq!(
        run_with(
            &["--raw".into(), "google:sites".into()],
            &http,
            &env,
            NOW_MS,
            &mut out
        )
        .unwrap(),
        0
    );
    assert!(String::from_utf8(out)
        .unwrap()
        .contains("sc-domain:dota2modmanager.com"));

    // Yandex raw with {u} and {h}
    let mut out = Vec::new();
    assert_eq!(
        run_with(
            &["--raw".into(), "yandex:user/{u}/hosts/{h}/summary".into()],
            &http,
            &env,
            NOW_MS,
            &mut out
        )
        .unwrap(),
        0
    );
    assert!(String::from_utf8(out).unwrap().contains("\"sqi\": 20"));

    http.on_json(
        "GET",
        "https://api.webmaster.yandex.net/v4/user/42/no-such-list",
        404,
        &json!({ "error_code": "RESOURCE_NOT_FOUND" }),
    );
    // a refusal names the request without the account's number: the log of a run is public
    let refused = run_with(
        &["--raw".into(), "yandex:user/{u}/no-such-list".into()],
        &http,
        &env,
        NOW_MS,
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(refused.contains("user/{u}/no-such-list") && !refused.contains("42/"), "{refused}");

    let _ = std::fs::remove_dir_all(&dir);
}
