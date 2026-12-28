//! Maintainers' CLI for problem reports (`mm-ci reports list|get|mark ...`).
//!
//! Replaces `tools/ops/report-worker/reports.mjs`. Never prints `REPORT_ADMIN_TOKEN`.

use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::dota_watch::http::{Http, UreqHttp};
use crate::js::{encode_uri_component, format_iso_utc, parse_iso_utc_ms, slice_utf16};
use crate::Out;

const DEFAULT_API: &str = "https://report.dota2modmanager.com";

fn scrub(msg: String, token: &str) -> String {
    if token.is_empty() {
        msg
    } else {
        msg.replace(token, "[redacted]")
    }
}

fn clean_id(raw: Option<&str>) -> String {
    raw.unwrap_or("")
        .to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if mm_core::js::is_space(ch) {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

fn format_at(v: Option<&Value>) -> String {
    let ms = match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => parse_iso_utc_ms(s).or_else(|| s.parse::<i64>().ok()),
        _ => None,
    };
    let Some(ms) = ms else {
        return String::new();
    };
    let iso = format_iso_utc(ms);
    iso[..16].replace('T', " ")
}

fn js_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(other) => mm_core::js::string(other),
        None => "undefined".into(),
    }
}

fn truthy_str(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(other) if mm_core::js::truthy(other) => Some(mm_core::js::string(other)),
        _ => None,
    }
}

pub fn run_with(
    args: &[String],
    api: &str,
    token: Option<&str>,
    cwd: &Path,
    http: &dyn Http,
    out: Out,
) -> Result<u8, String> {
    let Some(token) = token.filter(|t| !t.is_empty()) else {
        return Err("REPORT_ADMIN_TOKEN is not set".into());
    };
    let bearer = format!("Bearer {token}");
    let auth = [("Authorization", bearer.as_str())];

    let cmd = args.first().map(String::as_str).unwrap_or("");
    let a = args.get(1).map(String::as_str);
    let b = args.get(2).map(String::as_str);
    let c = args.get(3).map(String::as_str);
    let id = clean_id(a);

    if cmd == "list" {
        let query = match a.filter(|s| !s.is_empty()) {
            Some(status) => format!("?status={}", encode_uri_component(status)),
            None => String::new(),
        };
        let url = format!("{api}/admin/reports{query}");
        let res = http
            .request("reports list", "GET", &url, &auth, None)
            .map_err(|e| scrub(e, token))?;
        // a refused token used to read as an empty list
        if !res.ok() {
            return Err(format!("HTTP {}", res.status));
        }
        let data = res.json().map_err(|e| scrub(e, token))?;
        let reports = data
            .get("reports")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for x in reports {
            let day = format_at(x.get("at"));
            let fixed = match truthy_str(x.get("fixed_in")) {
                Some(f) => format!(" ({f})"),
                None => String::new(),
            };
            let discord = match truthy_str(x.get("discord")) {
                Some(d) => format!("@{d}  "),
                None => String::new(),
            };
            let note_raw = x.get("note").and_then(Value::as_str).unwrap_or("");
            let note_ws = collapse_ws(note_raw);
            let note = slice_utf16(&note_ws, 90);
            tell!(
                out,
                "#{}  {}  {}{}  v{}  {}  {}{}",
                js_str(x.get("id")),
                day,
                js_str(x.get("status")),
                fixed,
                js_str(x.get("version")),
                js_str(x.get("lang")),
                discord,
                note
            );
        }
        tell!(out, "{} report(s)", reports.len());
        Ok(0)
    } else if cmd == "get" && !id.is_empty() {
        let url = format!("{api}/admin/reports/{id}");
        let res = http
            .request("reports get", "GET", &url, &auth, None)
            .map_err(|e| scrub(e, token))?;
        if !res.ok() {
            return Err(format!("HTTP {}", res.status));
        }
        let filename = format!("{id}.zip");
        fs::write(cwd.join(&filename), &res.body).map_err(|e| format!("{filename}: {e}"))?;
        tell!(out, "{filename}");
        Ok(0)
    } else if cmd == "mark" && !id.is_empty() && b.is_some_and(|s| !s.is_empty()) {
        let url = format!("{api}/admin/reports/{id}");
        let mut body_map = Map::new();
        body_map.insert("status".into(), json!(b.unwrap()));
        if let Some(fixed_in) = c {
            body_map.insert("fixed_in".into(), json!(fixed_in));
        }
        let payload = serde_json::to_vec(&Value::Object(body_map)).map_err(|e| e.to_string())?;
        let headers = [("Authorization", bearer.as_str()), ("Content-Type", "application/json")];
        let res = http
            .request("reports mark", "POST", &url, &headers, Some(&payload))
            .map_err(|e| scrub(e, token))?;
        let text = scrub(String::from_utf8_lossy(&res.body).into_owned(), token);
        tell!(out, "{} {}", res.status, text);
        Ok(0)
    } else {
        Err("usage: mm-ci reports list [status] | get <id> | mark <id> <status> [fixed_in]".into())
    }
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let api = std::env::var("REPORT_API")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_API.into());
    let token = std::env::var("REPORT_ADMIN_TOKEN").ok();
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let http = UreqHttp::new();
    run_with(args, &api, token.as_deref(), &cwd, &http, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dota_watch::http::Response;
    use std::cell::RefCell;

    struct FakeHttp {
        calls: RefCell<Vec<(String, String, Option<String>)>>,
        reply: Response,
    }

    impl Http for FakeHttp {
        fn request(
            &self,
            _what: &str,
            method: &str,
            url: &str,
            headers: &[(&str, &str)],
            body: Option<&[u8]>,
        ) -> Result<Response, String> {
            assert!(headers
                .iter()
                .any(|(k, v)| *k == "Authorization" && v.starts_with("Bearer ")));
            self.calls.borrow_mut().push((
                method.into(),
                url.into(),
                body.map(|b| String::from_utf8_lossy(b).into_owned()),
            ));
            Ok(self.reply.clone())
        }
    }

    #[test]
    fn list_formats_rows_like_reports_mjs() {
        let body = serde_json::to_vec(&json!({
            "reports": [
                {
                    "id": "K7Q2MX",
                    "at": 1796551200000i64,
                    "status": "fixed",
                    "fixed_in": "6.8.0",
                    "version": "6.7.0",
                    "lang": "ru",
                    "discord": "misha",
                    "note": "line1\n\tline2   end"
                },
                {
                    "id": "ABC123",
                    "at": 1796551200000i64,
                    "status": "new",
                    "fixed_in": null,
                    "version": "6.8.0",
                    "lang": "en",
                    "discord": null,
                    "note": null
                }
            ]
        }))
        .unwrap();
        let http = FakeHttp {
            calls: RefCell::new(vec![]),
            reply: Response { status: 200, body },
        };
        let mut out = Vec::new();
        let args = vec!["list".into(), "new".into()];
        let code = run_with(
            &args,
            "https://rep.test",
            Some("sec-tok"),
            Path::new("."),
            &http,
            &mut out,
        )
        .unwrap();
        assert_eq!(code, 0);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "#K7Q2MX  2026-12-06 10:00  fixed (6.8.0)  v6.7.0  ru  @misha  line1 line2 end\n\
             #ABC123  2026-12-06 10:00  new  v6.8.0  en  \n\
             2 report(s)\n"
        );
        assert_eq!(http.calls.borrow()[0].1, "https://rep.test/admin/reports?status=new");
    }

    #[test]
    fn get_and_mark_clean_id_and_write_zip() {
        let mut seed = [0u8; 6];
        let _ = getrandom::fill(&mut seed);
        let dir = std::env::temp_dir().join(format!("mm-ci-reports-{}", crate::hex(&seed)));
        fs::create_dir_all(&dir).unwrap();

        let http = FakeHttp {
            calls: RefCell::new(vec![]),
            reply: Response {
                status: 200,
                body: b"PK\x03\x04zip".to_vec(),
            },
        };
        let mut out = Vec::new();
        let args = vec!["get".into(), "#k7-q2mx".into()];
        assert_eq!(
            run_with(&args, "https://rep.test", Some("tok"), &dir, &http, &mut out).unwrap(),
            0
        );
        assert_eq!(String::from_utf8(out).unwrap(), "K7Q2MX.zip\n");
        assert_eq!(fs::read(dir.join("K7Q2MX.zip")).unwrap(), b"PK\x03\x04zip");
        assert_eq!(http.calls.borrow()[0].1, "https://rep.test/admin/reports/K7Q2MX");

        let http2 = FakeHttp {
            calls: RefCell::new(vec![]),
            reply: Response {
                status: 200,
                body: b"{\"ok\":true}".to_vec(),
            },
        };
        let mut out2 = Vec::new();
        let args2 = vec!["mark".into(), "k7q2mx".into(), "fixed".into(), "6.8.1".into()];
        assert_eq!(
            run_with(&args2, "https://rep.test", Some("tok"), &dir, &http2, &mut out2).unwrap(),
            0
        );
        assert_eq!(String::from_utf8(out2).unwrap(), "200 {\"ok\":true}\n");
        let calls = http2.calls.borrow();
        assert_eq!(calls[0].0, "POST");
        assert_eq!(
            calls[0].2.as_deref(),
            Some("{\"status\":\"fixed\",\"fixed_in\":\"6.8.1\"}")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn requires_token_and_valid_args() {
        let http = FakeHttp {
            calls: RefCell::new(vec![]),
            reply: Response {
                status: 200,
                body: vec![],
            },
        };
        let mut out = Vec::new();
        let err = run_with(
            &["list".into()],
            "https://rep.test",
            None,
            Path::new("."),
            &http,
            &mut out,
        )
        .unwrap_err();
        assert_eq!(err, "REPORT_ADMIN_TOKEN is not set");
        let err2 = run_with(&[], "https://rep.test", Some("t"), Path::new("."), &http, &mut out).unwrap_err();
        assert!(err2.contains("usage:"));
    }
}
