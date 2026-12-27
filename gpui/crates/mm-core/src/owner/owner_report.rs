//! "Report a problem": the support report (owner/owner_support.rs builds it), what the user wrote and
//! the screenshots they pasted, sent in one zip to our report service
//! (tools/ops/report-worker/worker.mjs) instead of being saved for them to attach somewhere.
//!
//! The service answers a short number the user can say in Discord, and a secret that stays here
//! (`reports-sent.json` in the app's data), so they can see what became of a report or take it back.
//!
//! Nothing leaves without the button: no report is ever sent on its own. The words go to the
//! service as the user typed them; the report itself has the home folder, Steam IDs and the Discord
//! account taken out of every file, as the saved one has (app/report_privacy.rs).

use base64::Engine;
use serde_json::{json, Value};

use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &["diag:send", "diag:sent", "diag:forget", "crash:unseen", "crash:seen", "crash:send"];

/// Ours: a Cloudflare Worker on the project's domain. MM_REPORT_URL points a test elsewhere.
pub const REPORT_API: &str = "https://report.dota2modmanager.com";
const SEND_TIMEOUT_MS: u64 = 90_000;
const ASK_TIMEOUT_MS: u64 = 4_000;
/// What the service takes; checked here too, so a big paste fails before the upload, not after it.
pub const MAX_ZIP: usize = 12 * 1024 * 1024;
const MAX_SHOTS: usize = 3;
const KEPT: usize = 30;
/// How many of the newest reports are asked about when the window opens.
const ASKED: usize = 5;
const NOTE_IN_META: usize = 300;

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    match channel {
        "diag:send" => send(o, &arg(args, 0)).unwrap_or_else(|e| json!({ "error": e })),
        "diag:sent" => sent(o),
        "diag:forget" => forget(o, &crate::js::string(&arg(args, 0))).unwrap_or_else(|e| json!({ "error": e })),
        // the app's own crashes since the window last asked (app/crash_log.rs)
        "crash:unseen" => json!(crate::crash_log::unseen(&o.opts.user_data)),
        "crash:send" => send_crash(o).unwrap_or_else(|e| json!({ "error": e })),
        "crash:seen" => {
            crate::crash_log::mark_seen(&o.opts.user_data);
            Value::Null
        }
        _ => json!({ "error": format!("no handler for {channel}") }),
    }
}

fn api() -> String {
    std::env::var("MM_REPORT_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| REPORT_API.into())
}

fn store(o: &Owner) -> std::path::PathBuf {
    o.opts.user_data.join("reports-sent.json")
}

fn read_sent(o: &Owner) -> Vec<Value> {
    std::fs::read_to_string(store(o))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn write_sent(o: &Owner, list: &[Value]) {
    let keep = &list[list.len().saturating_sub(KEPT)..];
    let _ = std::fs::write(store(o), crate::js::stringify(&json!(keep), "  "));
}

/// A pasted picture, as the window hands it over: a data URL or bare base64 of a PNG or JPEG.
pub fn decode_shot(text: &str) -> Option<(&'static str, Vec<u8>)> {
    let b64 = text.split_once(";base64,").map_or(text, |(_, b)| b);
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else {
        return None;
    };
    Some((ext, bytes))
}

/// The header the service lists a report by: never more than these fields, and the words cut short
/// (the whole text is in the zip).
pub fn meta(version: &str, os: &str, lang: &str, note: &str, discord: Option<&str>, shots: usize) -> String {
    let short: String = note.chars().take(NOTE_IN_META).collect();
    let m = json!({
        "kind": "user",
        "version": version,
        "os": os,
        "lang": lang,
        "note": short,
        "discord": discord,
        "shots": shots,
    });
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::js::stringify(&m, ""))
}

/// The service's refusals, as words the window has its own text for.
fn refused(status: u16, body: &[u8]) -> String {
    let code = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(String::from));
    match (status, code.as_deref()) {
        (429, Some("busy")) => "busy".into(),
        (429, _) => "enough".into(),
        (413, _) => "big".into(),
        _ => format!("HTTP {status}"),
    }
}

/// A report ready to go: the zip's files, the header, and the words `reports-sent.json` keeps.
struct Packed {
    entries: Vec<(String, Vec<u8>)>,
    header: String,
    first_line: String,
}

fn send(o: &Owner, a: &Value) -> Result<Value, String> {
    let p = pack(o, a)?;
    let zip = crate::safe_zip::write_zip(&p.entries)?;
    if zip.len() > MAX_ZIP {
        return Err("big".into());
    }
    let id = post(o, &zip, &p.header, &p.first_line)?;
    Ok(json!({ "ok": true, "id": id }))
}

/// What the user put into the window: the words, and the pictures that can be read.
fn from_user(a: &Value) -> (String, Vec<(&'static str, Vec<u8>)>) {
    let note = a.get("note").map(crate::js::string).unwrap_or_default().trim().to_string();
    let shots = a
        .get("shots")
        .and_then(Value::as_array)
        .map(|l| l.iter().take(MAX_SHOTS).filter_map(|s| s.as_str().and_then(decode_shot)).collect())
        .unwrap_or_default();
    (note, shots)
}

/// The same as files of a report that is saved and not sent, in a folder of their own.
pub fn user_files(a: &Value) -> Vec<(String, Vec<u8>)> {
    let (note, shots) = from_user(a);
    let words = (!note.is_empty()).then(|| ("from-user/NOTE.txt".to_string(), note.into_bytes()));
    let pictures = shots.into_iter().enumerate().map(|(i, (ext, bytes))| (format!("from-user/screenshot-{}.{ext}", i + 1), bytes));
    words.into_iter().chain(pictures).collect()
}

fn pack(o: &Owner, a: &Value) -> Result<Packed, String> {
    let lang =
        o.core().settings.get("uiLang").and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "en".into());
    if o.core().remote.feature("report", &lang).0 {
        return Err("off".into());
    }
    let (note, shots) = from_user(a);
    if note.chars().count() < 3 {
        return Err("note".into());
    }
    let discord = if a.get("discord") == Some(&Value::Bool(true)) {
        o.core().settings.get("account").and_then(|acc| acc.get("username").and_then(Value::as_str).map(String::from))
    } else {
        None
    };

    let mut entries = crate::owner_support::report_entries(o);
    entries.insert(0, ("NOTE.txt".into(), note.clone().into_bytes()));
    for (i, (ext, bytes)) in shots.iter().enumerate() {
        entries.push((format!("screenshots/{}.{ext}", i + 1), bytes.clone()));
    }

    let header =
        meta(&o.opts.app_version, &crate::owner_support::platform(), &lang, &note, discord.as_deref(), shots.len());
    let first_line: String = note.lines().next().unwrap_or("").chars().take(120).collect();
    Ok(Packed { entries, header, first_line })
}

/// One zip to the service; the number and secret it answers are kept in `reports-sent.json`.
fn post(o: &Owner, zip: &[u8], header: &str, first_line: &str) -> Result<String, String> {
    let net = o.core().net.clone();
    let headers = [("Content-Type", "application/zip"), ("X-Report-Meta", header)];
    let (status, body) =
        net.direct("POST", &format!("{}/report", api()), &headers, Some(zip), SEND_TIMEOUT_MS).map_err(|e| {
            o.diag(&format!("report: {}", e.message));
            "offline".to_string()
        })?;
    if !(200..300).contains(&status) {
        o.diag(&format!("report: HTTP {status}"));
        return Err(refused(status, &body));
    }
    let got: Value = serde_json::from_slice(&body).map_err(|_| "HTTP 200".to_string())?;
    let id = got.get("id").and_then(Value::as_str).ok_or("HTTP 200")?.to_string();
    let secret = got.get("secret").and_then(Value::as_str).ok_or("HTTP 200")?.to_string();
    let mut list = read_sent(o);
    list.push(json!({ "id": id, "secret": secret, "at": crate::mods_listing::iso_now(), "note": first_line, "status": "new" }));
    write_sent(o, &list);
    o.diag(&format!("report: sent #{id} ({} KB)", zip.len() / 1024));
    Ok(id)
}

/// Lines of the app's log a crash report carries: the end, where the crash is.
const CRASH_LOG_LINES: usize = 50;

/// The short report a crash sends on its own (on by default, Settings → Privacy): the crashes,
/// the same anonymous facts the day's statistics carry (version, system, which catalog mods are
/// on), and the end of the app's log, with every path and the user's own mods taken out of the
/// crashes and the log. Not the full support report: the game path, the settings and the
/// screenshots go only on the user's button.
fn send_crash(o: &Owner) -> Result<Value, String> {
    let Some(p) = pack_crash(o)? else { return Ok(json!({ "ok": false })) };
    let id = post(o, &crate::safe_zip::write_zip(&p.entries)?, &p.header, &p.first_line)?;
    crate::crash_log::mark_seen(&o.opts.user_data);
    Ok(json!({ "ok": true, "id": id }))
}

fn pack_crash(o: &Owner) -> Result<Option<Packed>, String> {
    let lang =
        o.core().settings.get("uiLang").and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "en".into());
    if o.core().remote.feature("report", &lang).0 {
        return Err("off".into());
    }
    let mut crashes = crate::crash_log::unseen_full(&o.opts.user_data);
    let Some(last) = crashes.last() else { return Ok(None) };
    let raw = last["text"].as_str().unwrap_or("").to_string();
    let private = crate::owner_support::private(o);
    let own = crate::telemetry::own_names(&crate::owner::owner_telemetry::facts(o));
    let clean = |t: &str| strict(&private, &own, t);
    for c in crashes.iter_mut() {
        c["text"] = json!(crate::crash_log::clean_text(c["text"].as_str().unwrap_or(""), &clean));
        if let Some(f) = c.get("frames").and_then(Value::as_str).map(crate::crash_log::clean_frames) {
            c["frames"] = json!(f);
        }
    }
    let text = crashes.last().and_then(|c| c["text"].as_str()).unwrap_or("").to_string();
    let entries = private.entries(vec![
        ("CRASH.json".to_string(), crate::js::stringify(&json!(crashes), "  ").into_bytes()),
        ("facts.json".to_string(), crate::js::stringify(&crash_facts(o), "  ").into_bytes()),
        ("log-tail.txt".to_string(), clean(&log_tail(o)).into_bytes()),
    ]);
    let note = format!("[app crash] {}", text.lines().next().unwrap_or("panic"));
    let sig = crash_signature(&raw, &text);
    let header = crash_meta(&o.opts.app_version, &crate::owner_support::platform(), &lang, &note, &sig);
    let first_line: String = note.chars().take(120).collect();
    Ok(Some(Packed { entries, header, first_line }))
}

/// Every absolute path and the names of the user's own mods taken out on top of the rest: the
/// notice promises neither ever leaves in a report that goes on its own.
fn strict(private: &crate::report_privacy::Private, own: &[String], text: &str) -> String {
    crate::crash_log::scrub_names(&crate::crash_log::scrub_paths(&private.text(text)), own)
}

/// The statistics' facts without the install number: a crash report is not tied to the day's pings.
fn crash_facts(o: &Owner) -> Value {
    let mut f = crate::owner::owner_telemetry::ping(o);
    if let Some(m) = f.as_object_mut() {
        m.remove("id");
        m.remove("usage");
    }
    f
}

/// The end of the app's log, as written.
fn log_tail(o: &Owner) -> String {
    let log = std::fs::read_to_string(o.opts.user_data.join("logs").join(crate::app_log::LOG_FILE)).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let from = lines.len().saturating_sub(CRASH_LOG_LINES);
    lines[from..].join("\n")
}

/// The signature of a crash from its text as recorded and as sent. The line of code is hashed as
/// recorded, so the crashes the service already knows keep their numbers; without one the message
/// is, and that has to be the cleaned one, or a path in it would make each machine's crash its own.
fn crash_signature(raw: &str, clean: &str) -> String {
    let code = raw.lines().find(|l| crate::crash_log::is_code_line(l));
    signature(code.unwrap_or(clean))
}

/// The same crash from two machines gets the same signature: the line of our code it came from,
/// or the message when there is none. FNV-1a, enough to group by.
pub fn signature(text: &str) -> String {
    let key = text.lines().find(|l| l.trim_start().starts_with("at ")).unwrap_or(text.lines().next().unwrap_or(""));
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.trim().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The header of a crash report: `kind` crash, and the signature to group the same crash by.
pub fn crash_meta(version: &str, os: &str, lang: &str, note: &str, signature: &str) -> String {
    let short: String = note.chars().take(NOTE_IN_META).collect();
    let m = json!({ "kind": "crash", "version": version, "os": os, "lang": lang, "note": short, "shots": 0, "signature": signature });
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::js::stringify(&m, "").as_bytes())
}

/// The reports sent from here, newest first, the newest few asked what became of them. The secret
/// never goes back to the window.
fn sent(o: &Owner) -> Value {
    let mut list = read_sent(o);
    if o.remote.off("report", None, crate::owner::note_lang_now()).is_some() {
        return json!(list);
    }
    let net = o.core().net.clone();
    let base = api();
    let n = list.len();
    let mut changed = false;
    for r in list.iter_mut().skip(n.saturating_sub(ASKED)) {
        let (Some(id), Some(secret)) = (r.get("id").and_then(Value::as_str), r.get("secret").and_then(Value::as_str))
        else {
            continue;
        };
        let url = format!("{base}/report/{id}");
        if let Ok((200, body)) = net.direct("GET", &url, &[("X-Report-Secret", secret)], None, ASK_TIMEOUT_MS) {
            if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                for k in ["status", "fixed_in"] {
                    if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
                        if r.get(k) != Some(x) {
                            r[k] = x.clone();
                            changed = true;
                        }
                    }
                }
            }
        }
    }
    if changed {
        write_sent(o, &list);
    }
    let shown: Vec<Value> = list
        .iter()
        .rev()
        .map(|r| json!({ "id": r["id"], "at": r["at"], "note": r["note"], "status": r["status"], "fixedIn": r.get("fixed_in").cloned().unwrap_or(Value::Null) }))
        .collect();
    json!(shown)
}

fn forget(o: &Owner, id: &str) -> Result<Value, String> {
    let mut list = read_sent(o);
    let Some(at) = list.iter().position(|r| r.get("id").and_then(Value::as_str) == Some(id)) else {
        return Err("unknown".into());
    };
    let secret = list[at].get("secret").and_then(Value::as_str).unwrap_or("").to_string();
    let net = o.core().net.clone();
    match net.direct(
        "DELETE",
        &format!("{}/report/{id}", api()),
        &[("X-Report-Secret", &secret)],
        None,
        ASK_TIMEOUT_MS * 3,
    ) {
        // gone there already counts as gone
        Ok((status, _)) if (200..300).contains(&status) || status == 404 => {}
        Ok((status, body)) => return Err(refused(status, &body)),
        Err(_) => return Err("offline".into()),
    }
    list.remove(at);
    write_sent(o, &list);
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
#[path = "owner_report_tests.rs"]
mod archive_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_picture_is_read_from_a_data_url_and_anything_else_is_dropped() {
        let png = base64::engine::general_purpose::STANDARD.encode([0x89, b'P', b'N', b'G', 1, 2]);
        assert_eq!(decode_shot(&format!("data:image/png;base64,{png}")).map(|s| s.0), Some("png"));
        let jpg = base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff, 0]);
        assert_eq!(decode_shot(&jpg).map(|s| s.0), Some("jpg"));
        let exe = base64::engine::general_purpose::STANDARD.encode(b"MZ\x90\x00");
        assert!(decode_shot(&exe).is_none());
        assert!(decode_shot("not base64 at all !!").is_none());
    }

    #[test]
    fn a_saved_report_holds_the_words_and_the_pictures_of_the_window() {
        let jpeg = base64::engine::general_purpose::STANDARD.encode([0xff, 0xd8, 0xff, 0xe0]);
        let files = user_files(&json!({ "note": " the wards are old\n", "shots": [jpeg, "bm90aGluZw=="] }));
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["from-user/NOTE.txt", "from-user/screenshot-1.jpg"]);
        assert_eq!(files[0].1, b"the wards are old");
        // saved from the settings, or with nothing written
        assert!(user_files(&Value::Null).is_empty());
        assert!(user_files(&json!({ "note": "", "shots": [] })).is_empty());
    }

    #[test]
    fn the_header_carries_only_its_fields_and_the_first_words() {
        let long = "ы".repeat(1000);
        let h = meta("4.9.0", "win32 x64", "ru", &long, None, 2);
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(h).unwrap();
        let v: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(v["note"].as_str().unwrap().chars().count(), NOTE_IN_META);
        assert_eq!(v["shots"], 2);
        assert!(v["discord"].is_null());
        let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["discord", "kind", "lang", "note", "os", "shots", "version"]);
    }

    #[test]
    fn the_same_crash_gets_the_same_signature_wherever_it_happened() {
        let a = signature("called `Option::unwrap()` on a `None` value\n  at crates/mm-core/src/x.rs:3");
        let b = signature("index out of bounds: 7\n  at crates/mm-core/src/x.rs:3");
        assert_eq!(a, b, "the line of code is the crash, not its message");
        assert_ne!(a, signature("boom\n  at crates/mm-core/src/y.rs:3"));
        assert_eq!(signature("no location"), signature("no location"));
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn a_crash_signature_survives_the_cleaning() {
        let sig = |t: &str| crash_signature(t, &crate::crash_log::clean_text(t, &crate::crash_log::scrub_paths));
        // what the service has on record: the hash of the line as it was written
        for known in [
            "cannot open D:\\a.vpk\n  at crates/mm-core/src/x.rs:3",
            "boom\n  at C:\\Users\\runneradmin\\.cargo\\registry\\src\\index-1\\gpui-0.2.2\\src\\app.rs:9",
            "native exception 0xC0000005 (access violation) at foo.dll+0x1a2b",
        ] {
            assert_eq!(sig(known), signature(known), "{known}");
        }
        assert_eq!(sig("cannot open D:\\Ann\\a.vpk: denied"), sig("cannot open E:\\Bob\\Games\\b.vpk: denied"));
        assert_eq!(sig("js\n  at D:\\Ann\\a.js:1\n  at src/x.rs:3"), sig("js\n  at E:\\Bob\\a.js:1\n  at src/x.rs:3"));
    }

    #[test]
    fn the_services_refusals_become_words_the_window_knows() {
        assert_eq!(refused(429, br#"{"error":"enough"}"#), "enough");
        assert_eq!(refused(429, br#"{"error":"busy"}"#), "busy");
        assert_eq!(refused(413, b""), "big");
        assert_eq!(refused(500, b"oops"), "HTTP 500");
    }
}
