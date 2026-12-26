//! `mm-ci release-preflight`: before a release is built, will everything after publishing work?
//!
//! The Discord webhook, the bucket keys, the antivirus workflow and a changelog section in both
//! languages have each been wrong once, and the first sign came after the release was public.
//! Nothing here changes anything: a GET on a Discord webhook answers with its name and posts
//! nothing. A beta is held to less: a missing webhook or section is a warning there.

use serde_json::Value;

use super::state::changelog_section;
use super::{borrowed, changelog, World};
use crate::r2::client::R2Client;
use crate::Out;

struct Found {
    beta: bool,
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Found {
    /// An error for a release, a warning for a beta.
    fn release_only(&mut self, s: String) {
        if self.beta {
            self.warnings.push(s);
        } else {
            self.errors.push(s);
        }
    }
}

fn github(w: &World, path: &str) -> Result<(u16, Option<Value>), String> {
    let headers = w.github_headers(&w.env("GH_TOKEN"));
    let url = format!("https://api.github.com/repos/{}/{path}", w.repository());
    let res = w.http.request(&format!("GitHub {path}"), "GET", &url, &borrowed(&headers), None)?;
    let body = if res.ok() { Some(res.json()?) } else { None };
    Ok((res.status, body))
}

fn read(w: &World, file: &str) -> Result<String, String> {
    let raw = std::fs::read(w.dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// What the webhook answers to a GET: its name, or why it cannot be posted to. The address is a
/// secret and is in none of the text.
fn webhook(w: &World, address: &str) -> Result<String, String> {
    let unreachable = |e: String| format!("the Discord webhook could not be reached: {e}");
    let res = w.http.request("Discord webhook", "GET", address, &[], None).map_err(unreachable)?;
    let body = if res.ok() { res.json().map_err(unreachable)? } else { Value::Null };
    let truthy = |k: &str| body.get(k).filter(|v| mm_core::js::truthy(v)).map(mm_core::js::string);
    match truthy("id") {
        Some(id) if res.ok() => Ok(truthy("name").unwrap_or(id)),
        _ => Err(format!("the Discord webhook answers HTTP {}: it was deleted or its address changed", res.status)),
    }
}

pub fn run(w: &World, out: Out) -> Result<u8, String> {
    let tag = w.env("TAG");
    let version = tag.strip_prefix('v').unwrap_or(&tag);
    let mut f = Found { beta: w.env("BETA") == "true", errors: Vec::new(), warnings: Vec::new() };
    macro_rules! ok {
        ($($arg:tt)*) => {
            tell!(out, "ok      {}", format!($($arg)*))
        };
    }

    // The build carries package.json's version: latest.yml announces it, the file names hold it.
    let manifest: Value = serde_json::from_str(&read(w, "package.json")?).map_err(|e| format!("package.json: {e}"))?;
    let carried = manifest.get("version").map_or_else(|| "undefined".into(), mm_core::js::string);
    if manifest.get("version").and_then(Value::as_str) != Some(version) {
        f.errors.push(format!("the tag says {version} and package.json says {carried}: the feed would announce {carried}"));
    } else {
        ok!("package.json carries {version}");
    }

    // A published release cannot be replaced once releases are immutable.
    let (status, existing) = github(w, &format!("releases/tags/{tag}"))?;
    let draft = |v: &Value| v.get("draft").is_some_and(mm_core::js::truthy);
    if status == 200 && existing.as_ref().is_some_and(|v| !draft(v)) {
        f.errors.push(format!("{tag} is already published; a release cannot be built twice. Tag the next version instead"));
    } else if status == 200 || status == 404 {
        ok!("{tag} is not published yet");
    } else {
        f.errors.push(format!("GitHub answered HTTP {status} about {tag}, so whether it is already published is unknown"));
    }

    // The release page, the Discord post and the "What's new" window read these two sections.
    let mut english = false;
    for file in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
        if !changelog_section(&read(w, file)?, version).is_empty() {
            ok!("{file} has a section for {version}");
            english |= file == "CHANGELOG.md";
        } else {
            f.release_only(format!("{file} has no \"## {version}\" section: the release page and the \"What's new\" window would be empty"));
        }
    }
    if english {
        let wrong = changelog::problems(&|file| read(w, file), version)?;
        if wrong.is_empty() {
            ok!("the changelog sections have the shape the \"What's new\" window reads");
        }
        for problem in wrong {
            f.release_only(problem);
        }
    }

    // The webhook the notify job posts to.
    let address = w.env("DISCORD_WEBHOOK_URL");
    if address.is_empty() {
        f.release_only("DISCORD_WEBHOOK_URL is not set, so the release would go out without a Discord post".into());
    } else {
        match webhook(w, &address) {
            Ok(shown) => ok!("the Discord webhook answers ({shown})"),
            Err(why) => f.release_only(why),
        }
    }

    // The bucket the mirror-update job writes to.
    let r2 = R2Client::new(
        w.env("R2_ACCOUNT_ID"),
        w.env("R2_ACCESS_KEY_ID"),
        w.env("R2_SECRET_ACCESS_KEY"),
        w.env("R2_BUCKET"),
    );
    if !r2.configured() {
        f.errors.push("the R2 keys are not set, so the update mirror would stay on the previous version".into());
    } else {
        match r2.list(w.http, "updates/", &|| (w.now_ms)()) {
            Ok(listed) => ok!("the update mirror's bucket answers ({} object(s) under updates/)", listed.len()),
            Err(e) => f.errors.push(format!("the update mirror's bucket refused the keys: {}", e.into_message())),
        }
    }

    // A workflow GitHub disabled takes a dispatch and runs nothing.
    for file in ["virustotal.yml", "release-watch.yml"] {
        let (status, body) = github(w, &format!("actions/workflows/{file}"))?;
        let state = body.as_ref().and_then(|b| b.get("state")).map(mm_core::js::string);
        if state.as_deref() == Some("active") {
            ok!("{file} is active");
        } else {
            let how = match body {
                Some(_) => state.unwrap_or_else(|| "undefined".into()),
                None => format!("unreadable (HTTP {status})"),
            };
            f.errors.push(format!("{file} is {how}, so nothing would run it"));
        }
    }

    for warning in &f.warnings {
        tell!(out, "::warning::{warning}");
    }
    for error in &f.errors {
        tell!(out, "::error::{error}");
    }
    if !f.errors.is_empty() {
        tell!(out, "\n{} thing(s) would break after publishing. Nothing was built; fix them and push the tag again.", f.errors.len());
        return Ok(1);
    }
    let beta = if f.warnings.is_empty() { String::new() } else { format!(" ({} warning(s) for a beta)", f.warnings.len()) };
    tell!(out, "\neverything after publishing has what it needs{beta}");
    Ok(0)
}
