//! `mm-ci virustotal`: what the antivirus engines say about a release, written into its notes.
//!
//! Each published release is looked up on VirusTotal by the SHA-256 it carries in SHA256SUMS,
//! uploaded if VirusTotal has never seen it, and the verdict goes into the notes as a table with a
//! link per file. Detections are counted rather than obeyed: the job goes red at `FLAG_AT` or more.
//! Without VIRUSTOTAL_API_KEY nothing is checked and the release is not held up.

use std::process::{Command, Stdio};

use mm_core::js::{number, to_fixed, to_number, trim};
use serde_json::Value;

use super::state::{text, VIRUSTOTAL_MARK as MARK};
use super::World;
use crate::js::format_iso_utc;
use crate::Out;

const API: &str = "https://www.virustotal.com/api/v3";
/// Enough engines to be worth reading before anybody downloads anything.
pub const FLAG_AT: f64 = 3.0;

/// The files worth a report: what a person actually runs.
pub fn runnable(name: &str) -> bool {
    name.ends_with(".exe") || name.ends_with(".AppImage")
}

/// The hashes a release publishes, from its own SHA256SUMS, as (name, sha256).
pub fn hashes_from(sums: &str) -> Vec<(String, String)> {
    let space = mm_core::js::is_space;
    sums.split('\n')
        .filter_map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let hash = line.get(..64).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let rest = &line[64..];
            let name = rest.trim_start_matches(space);
            if name.len() == rest.len() {
                return None;
            }
            let name = name.strip_prefix('*').filter(|n| !n.is_empty()).unwrap_or(name);
            let name = name.trim_end_matches(space);
            (!name.is_empty()).then(|| (name.to_string(), hash.to_ascii_lowercase()))
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct Verdict {
    pub malicious: f64,
    pub suspicious: f64,
    pub engines: f64,
    pub flagged: f64,
    pub red: bool,
}

/// What one file's analysis stats mean.
pub fn verdict(stats: &Value) -> Verdict {
    let n = |k: &str| stats.get(k).filter(|v| mm_core::js::truthy(v)).map_or(0.0, to_number);
    let (malicious, suspicious) = (n("malicious"), n("suspicious"));
    let engines = malicious + suspicious + n("harmless") + n("undetected");
    Verdict { malicious, suspicious, engines, flagged: malicious + suspicious, red: malicious >= FLAG_AT }
}

pub struct Row {
    pub name: String,
    pub url: Option<String>,
    pub flagged: f64,
    pub engines: f64,
}

/// The notes section, one row per file. `day` is YYYY-MM-DD.
pub fn report_section(rows: &[Row], day: &str) -> String {
    let mut lines = vec![
        MARK.to_string(),
        String::new(),
        "### Checked with VirusTotal".into(),
        String::new(),
        "| File | Engines | Flagged | Report |".into(),
        "| --- | --- | --- | --- |".into(),
    ];
    for row in rows {
        let link = row.url.as_deref().map_or_else(|| "not available".into(), |u| format!("[open]({u})"));
        let (engines, flagged) = if row.engines != 0.0 && !row.engines.is_nan() {
            (number(row.engines), format!("{} of {}", number(row.flagged), number(row.engines)))
        } else {
            ("-".into(), "not analysed yet".into())
        };
        lines.push(format!("| `{}` | {engines} | {flagged} | {link} |", row.name));
    }
    lines.push(String::new());
    lines.push(format!("Read on {day}. An engine count is a reading, not a verdict: an installer without a paid"));
    lines.push("signature is flagged by a few engines as a matter of course.".into());
    lines.join("\n")
}

/// Put the section into release notes, replacing the one from a previous run.
pub fn with_report(body: &str, section: &str) -> String {
    let notes = body.replace("\r\n", "\n");
    let at = notes.find(MARK);
    let kept = notes[..at.unwrap_or(notes.len())].trim_end_matches(mm_core::js::is_space);
    // Lines other jobs leave after the report, out of sight: release.yml notes there that the Discord
    // post went out, and `release-watch` reads that line so the post is sent once.
    let hidden: Vec<&str> = at.map_or_else(Vec::new, |at| {
        notes[at + MARK.len()..]
            .split('\n')
            .map(trim)
            .filter(|l| l.starts_with("<!--") && l.ends_with("-->"))
            .collect()
    });
    let tail = if hidden.is_empty() { String::new() } else { format!("\n{}\n", hidden.join("\n")) };
    if kept.is_empty() {
        format!("{section}\n{tail}")
    } else {
        format!("{kept}\n\n{section}\n{tail}")
    }
}

/// What `gh` prints, as bytes: an installer read through a string encoding is not the installer.
pub fn gh(args: &[&str]) -> Result<Vec<u8>, String> {
    let done = Command::new("gh")
        .args(args)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("gh could not be started: {e}"))?;
    if !done.status.success() {
        return Err(format!("gh {} failed: {}", args.first().unwrap_or(&""), done.status));
    }
    Ok(done.stdout)
}

fn vt(w: &World, what: &str, url: &str) -> Result<(u16, Value), String> {
    let key = w.env("VIRUSTOTAL_API_KEY");
    let res = w.http.request(what, "GET", url, &[("x-apikey", &key)], None)?;
    Ok((res.status, res.json().unwrap_or(Value::Null)))
}

/// The stats of a report for a hash, or null when VirusTotal has never seen the file.
fn report_for(w: &World, sha256: &str) -> Result<Value, String> {
    let (status, body) = vt(w, "VirusTotal report", &format!("{API}/files/{sha256}"))?;
    if status == 404 {
        return Ok(Value::Null);
    }
    let short = sha256.get(..12).unwrap_or(sha256);
    if status != 200 {
        return Err(format!("VirusTotal answered HTTP {status} for {short}"));
    }
    let attributes = body.pointer("/data/attributes").ok_or_else(|| format!("VirusTotal gave no report for {short}"))?;
    Ok(attributes.get("last_analysis_stats").cloned().unwrap_or(Value::Null))
}

/// The multipart body around a file: what goes before its bytes and after them.
pub fn form_around(name: &str, boundary: &str) -> (Vec<u8>, Vec<u8>) {
    let name = name.replace('\n', "%0A").replace('\r', "%0D").replace('"', "%22");
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    (head.into_bytes(), format!("\r\n--{boundary}--\r\n").into_bytes())
}

/// Hand VirusTotal a file it has not seen. Above 32 MB it wants an address of its own.
fn upload(w: &World, name: &str, bytes: &[u8]) -> Result<String, String> {
    let mut url = format!("{API}/files");
    if bytes.len() > 32 * 1024 * 1024 {
        let (status, body) = vt(w, "VirusTotal upload address", &format!("{API}/files/upload_url"))?;
        if status != 200 {
            return Err(format!("VirusTotal would not give an upload address: HTTP {status}"));
        }
        url = body.get("data").and_then(Value::as_str).ok_or("VirusTotal gave no upload address")?.to_string();
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| format!("random bytes: {e}"))?;
    let boundary = format!("----mm-ci-{}", crate::hex(&random));
    let (head, tail) = form_around(name, &boundary);
    let form = format!("multipart/form-data; boundary={boundary}");
    let key = w.env("VIRUSTOTAL_API_KEY");
    let headers = [("x-apikey", key.as_str()), ("Content-Type", form.as_str())];
    let res = w.http.post_parts("VirusTotal upload", &url, &headers, &[&head, bytes, &tail])?;
    if res.status != 200 {
        return Err(format!("VirusTotal refused the upload: HTTP {}", res.status));
    }
    let body = res.json()?;
    let id = body.pointer("/data/id").and_then(Value::as_str).ok_or("VirusTotal gave no analysis id")?;
    Ok(id.to_string())
}

/// Wait for an analysis to finish, within reason: null when it did not.
fn wait_for(w: &World, analysis: &str) -> Result<Value, String> {
    for _ in 0..20 {
        let (status, body) = vt(w, "VirusTotal analysis", &format!("{API}/analyses/{analysis}"))?;
        let attributes = body.pointer("/data/attributes").filter(|_| status == 200);
        if let Some(a) = attributes.filter(|a| text(a, "status") == "completed") {
            return Ok(a.get("stats").cloned().unwrap_or(Value::Null));
        }
        (w.sleep)(30_000);
    }
    Ok(Value::Null)
}

/// `gh` with these arguments, giving what it printed.
pub type Gh<'a> = &'a dyn Fn(&[&str]) -> Result<Vec<u8>, String>;

pub fn run(
    args: &[String],
    w: &World,
    gh: Gh,
    out: Out,
) -> Result<u8, String> {
    let tag = args.first().filter(|t| !t.is_empty()).ok_or("usage: mm-ci virustotal <tag>")?;
    if w.env("VIRUSTOTAL_API_KEY").is_empty() {
        tell!(out, "VIRUSTOTAL_API_KEY is not set: nothing checked, nothing written");
        return Ok(0);
    }
    let repo = w.repository();
    let listed = gh(&[
        "api",
        &format!("repos/{repo}/releases/tags/{tag}"),
        "--jq",
        "{body: .body, assets: [.assets[] | {name, id}]}",
    ])?;
    let release: Value = serde_json::from_slice(&listed).map_err(|e| format!("invalid JSON from gh: {e}"))?;
    let assets = release.get("assets").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let download = |name: &str| {
        let asset = assets.iter().find(|a| text(a, "name") == name)?;
        let id = asset.get("id").map(mm_core::js::string)?;
        Some(gh(&["api", "-H", "Accept: application/octet-stream", &format!("repos/{repo}/releases/assets/{id}")]))
    };
    let sums = download("SHA256SUMS").ok_or_else(|| format!("{tag} carries no SHA256SUMS"))??;
    let files: Vec<(String, String)> =
        hashes_from(&String::from_utf8_lossy(&sums)).into_iter().filter(|(n, _)| runnable(n)).collect();
    tell!(out, "{tag}: {} file(s) to check", files.len());

    let mut rows = Vec::new();
    let mut worst: f64 = 0.0;
    for (name, sha256) in files {
        let mut stats = report_for(w, &sha256)?;
        if stats.is_null() {
            let bytes = download(&name).ok_or_else(|| format!("{tag} carries no {name}"))??;
            let mb = to_fixed(bytes.len() as f64 / (1024.0 * 1024.0), 0);
            tell!(out, "{name}: new to VirusTotal, uploading {mb} MB");
            out.flush().map_err(|e| e.to_string())?;
            stats = wait_for(w, &upload(w, &name, &bytes)?)?;
        }
        let v = verdict(&stats);
        worst = worst.max(v.malicious);
        tell!(out, "{name}: {} of {} engines", number(v.flagged), number(v.engines));
        let url = Some(format!("https://www.virustotal.com/gui/file/{sha256}"));
        rows.push(Row { name, url, flagged: v.flagged, engines: v.engines });
    }

    let day = format_iso_utc((w.now_ms)());
    let body = with_report(text(&release, "body"), &report_section(&rows, &day[..10]));
    let notes = w.dir.join("vt-notes.md");
    std::fs::write(&notes, body).map_err(|e| format!("vt-notes.md: {e}"))?;
    gh(&["release", "edit", tag, "--repo", &repo, "--notes-file", &notes.to_string_lossy()])?;
    let _ = std::fs::remove_file(&notes);
    tell!(out, "the report is in the release notes");

    if worst >= FLAG_AT {
        tell!(out, "::error::{} engines call a file of {tag} malicious. Read the report before telling anybody the release is fine.", number(worst));
        return Ok(1);
    }
    Ok(0)
}
