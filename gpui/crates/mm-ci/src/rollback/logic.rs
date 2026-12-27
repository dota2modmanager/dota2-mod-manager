//! Pure rollback edits for `config/app.json`, apart from files, environment variables and the
//! clock. Every rule the app enforces comes from `mm_core`.

use mm_core::{beta, js, remote_config};
use serde_json::{json, Map, Value};

pub struct BlockArgs<'a> {
    pub feature: &'a str,
    pub versions: &'a str,
    pub until: &'a str,
    pub en: &'a str,
    pub ru: &'a str,
    pub url: Option<&'a str>,
}

pub struct IssueArgs<'a> {
    pub cat: &'a str,
    pub mod_name: &'a str,
    pub en: &'a str,
    pub ru: &'a str,
    pub until: Option<&'a str>,
    pub revoked: bool,
}

pub struct RequireArgs<'a> {
    pub version: &'a str,
    pub en: &'a str,
    pub ru: &'a str,
    pub until: Option<&'a str>,
    pub force: bool,
}

pub fn readme() -> String {
    format!(
        "What the app reads after it has shipped: gpui/crates/mm-core/src/catalog/remote_config.rs. Everything here is \
         optional; an empty file means the app behaves exactly as built. Switch names the app honours: \
         {}, or channel:<name> for a single switchable channel. \"features\" switches one off in every version. \"blocks\" switch one off \
         for a range of versions until a day, and only copies from {} read them. \"minSupported\" locks copies below \
         its version when a fresh signed copy and a newer release exist. A notice needs \
         an id, text in at least one language and an until date (YYYY-MM-DD, the last day it shows); url \
         must be https; minVersion and maxVersion bound the versions it is meant for. Copies older than \
         the until field ignore it, so take a notice out once its date has passed. Write this file with \
         npm run rollback, which signs it. \"beta\" is who is offered the unreleased build, as hashes; \
         \"mirrors\" name other places the archives can be fetched from, tried after the ones built \
         into the app. \"issues\" mark catalog mods known to misbehave, by category id and catalog name: \
         the card carries a \"!\" and the mod\u{2019}s window says what is wrong, until the until day if there is one.",
        remote_config::SWITCHABLE.join(", "),
        remote_config::BLOCKS_SINCE,
    )
}

fn require_switch(feature: &str) -> Result<(), String> {
    if remote_config::switch_name_ok(feature) {
        return Ok(());
    }
    if let Some(ch) = feature.strip_prefix("channel:") {
        if matches!(mm_core::owner::switches::gate_of(ch), Some(mm_core::owner::switches::Gate::Always)) {
            return Err(format!(
                "\"{feature}\" cannot be switched off (Always); known feature switches: {}",
                remote_config::SWITCHABLE.join(", ")
            ));
        }
    }
    Err(format!(
        "\"{feature}\" is not a switch the app honours; it knows {} (or channel:<name>)",
        remote_config::SWITCHABLE.join(", ")
    ))
}

fn require_text(en: &str, ru: &str) -> Result<(), String> {
    if js::trim(en).is_empty() || js::trim(ru).is_empty() {
        return Err("both --en and --ru are needed: whoever is affected is told why, in their language".into());
    }
    Ok(())
}

fn is_semver(s: &str) -> bool {
    let mut parts = s.split('.');
    let ok = |p: Option<&str>| p.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// "2.7.0" or "2.7.0-2.7.2" into bounds, refusing anything else.
pub fn parse_versions(text: &str) -> Result<(String, String), String> {
    let trimmed = js::trim(text);
    let (min_v, max_v) = match trimmed.split_once('-') {
        Some((a, b)) => (js::trim(a), js::trim(b)),
        None => (trimmed, trimmed),
    };
    if !is_semver(min_v) || !is_semver(max_v) {
        return Err(format!("--versions must look like 2.7.0 or 2.7.0-2.7.2, not \"{text}\""));
    }
    if remote_config::cmp_version(min_v, max_v) > 0 {
        return Err(format!("{min_v} comes after {max_v}"));
    }
    Ok((min_v.to_string(), max_v.to_string()))
}

/// `YYYY-MM-DD` where `Date.parse(`${s}T00:00:00Z`)` in Node 24 is not `NaN` (months 01..=12, days
/// 01..=31 — V8 rolls over days like 2026-02-31 rather than returning NaN, matching mm-core's
/// `remote_config::valid_day`).
pub fn is_valid_day(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !digits(0..4) || !digits(5..7) || !digits(8..10) {
        return false;
    }
    let month: u32 = s[5..7].parse().unwrap_or(0);
    let day: u32 = s[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn clone_obj(config: &Value) -> Map<String, Value> {
    config.as_object().cloned().unwrap_or_default()
}

fn array_of(map: &Map<String, Value>, key: &str) -> Vec<Value> {
    map.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

pub(super) fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The config with a feature switched off for a range of versions until a day, and a notice that
/// says so to exactly those versions.
pub fn add_block(config: &Value, args: &BlockArgs<'_>, today: &str) -> Result<(Value, String), String> {
    require_switch(args.feature)?;
    let (min_version, max_version) = parse_versions(args.versions)?;
    if remote_config::cmp_version(&min_version, remote_config::BLOCKS_SINCE) < 0 {
        return Err(format!(
            "copies before {} do not read blocks, so a block reaching down to {min_version} would do nothing there. \
             For those, switch the feature off everywhere (npm run rollback -- everywhere \u{2026}) until the fix is out, \
             and take it out again after.",
            remote_config::BLOCKS_SINCE
        ));
    }
    if !is_valid_day(args.until) {
        return Err(format!("--until must be a day like 2026-09-27, not \"{}\"", args.until));
    }
    if args.until < today {
        return Err(format!("--until {} is already past, and a block past its day does nothing", args.until));
    }
    require_text(args.en, args.ru)?;
    if let Some(u) = args.url {
        if !u.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
            return Err("--url must be https".into());
        }
    }

    let range = if min_version == max_version { min_version.clone() } else { format!("{min_version}-{max_version}") };
    let id = format!("{today}-{}-{range}", args.feature);

    let mut next = clone_obj(config);
    let mut blocks: Vec<Value> = array_of(&next, "blocks").into_iter().filter(|b| str_field(b, "id") != id).collect();
    let mut notices: Vec<Value> = array_of(&next, "notices").into_iter().filter(|n| str_field(n, "id") != id).collect();

    blocks.push(json!({
        "id": id,
        "feature": args.feature,
        "minVersion": min_version,
        "maxVersion": max_version,
        "until": args.until,
        "en": args.en,
        "ru": args.ru,
    }));

    let mut notice = Map::new();
    notice.insert("id".into(), json!(id));
    notice.insert("date".into(), json!(today));
    notice.insert("until".into(), json!(args.until));
    notice.insert("level".into(), json!("warn"));
    notice.insert("minVersion".into(), json!(min_version));
    notice.insert("maxVersion".into(), json!(max_version));
    notice.insert("en".into(), json!(args.en));
    notice.insert("ru".into(), json!(args.ru));
    if let Some(u) = args.url.filter(|u| !u.is_empty()) {
        notice.insert("url".into(), json!(u));
    }
    notices.push(Value::Object(notice));

    next.insert("blocks".into(), Value::Array(blocks));
    next.insert("notices".into(), Value::Array(notices));
    let next = Value::Object(next);

    // the app has to agree it is a block, or this wrote a file that does nothing
    let honoured = remote_config::normalize(&next)["blocks"]
        .as_array()
        .is_some_and(|a| a.iter().any(|b| str_field(b, "id") == id));
    if !honoured {
        return Err(format!("the app would not honour block {id}"));
    }
    Ok((next, id))
}

/// Take a block and the notice that came with it back out.
pub fn lift_block(config: &Value, id: &str) -> Result<Value, String> {
    let mut next = clone_obj(config);
    let old_blocks = array_of(&next, "blocks");
    let old_notices = array_of(&next, "notices");
    let before = old_blocks.len() + old_notices.len();
    let blocks: Vec<Value> = old_blocks.into_iter().filter(|b| str_field(b, "id") != id).collect();
    let notices: Vec<Value> = old_notices.into_iter().filter(|n| str_field(n, "id") != id).collect();
    if before == blocks.len() + notices.len() {
        return Err(format!("nothing has the id {id}; see: npm run rollback -- list"));
    }
    if blocks.is_empty() {
        next.shift_remove("blocks");
    } else {
        next.insert("blocks".into(), Value::Array(blocks));
    }
    next.insert("notices".into(), Value::Array(notices));
    Ok(Value::Object(next))
}

/// Switch a feature off in every version, the old ones included.
pub fn switch_off(config: &Value, feature: &str, en: &str, ru: &str) -> Result<Value, String> {
    require_switch(feature)?;
    require_text(en, ru)?;
    let mut next = clone_obj(config);
    let mut features = next.get("features").and_then(Value::as_object).cloned().unwrap_or_default();
    features.insert(feature.into(), json!({ "off": true, "en": en, "ru": ru }));
    next.insert("features".into(), Value::Object(features));
    Ok(Value::Object(next))
}

pub fn switch_on(config: &Value, feature: &str) -> Result<Value, String> {
    let active = config
        .get("features")
        .and_then(Value::as_object)
        .and_then(|f| f.get(feature))
        .is_some_and(js::truthy);
    if !active {
        return Err(format!("{feature} is not switched off everywhere; see: npm run rollback -- list"));
    }
    let mut next = clone_obj(config);
    if let Some(features) = next.get_mut("features").and_then(Value::as_object_mut) {
        features.shift_remove(feature);
    }
    Ok(Value::Object(next))
}

/// Require at least `args.version` for running copies (`minSupported`). Refuses a version with no
/// published release unless `args.force` is set.
pub fn require_version(
    config: &Value,
    args: &RequireArgs<'_>,
    today: &str,
    release_exists: impl FnOnce(&str) -> Result<bool, String>,
) -> Result<Value, String> {
    let version = js::trim(args.version);
    if !remote_config::is_version(version) {
        return Err(format!("version must look like 6.12.0, not \"{}\"", args.version));
    }
    require_text(args.en, args.ru)?;
    let until = args.until.map(js::trim).filter(|u| !u.is_empty());
    if let Some(u) = until {
        if !is_valid_day(u) {
            return Err(format!("--until must be a day like 2026-09-27, not \"{u}\""));
        }
        if u < today {
            return Err(format!("--until {u} is already past, and a requirement past its day does nothing"));
        }
    }
    if !args.force {
        match release_exists(version) {
            Ok(true) => {}
            Ok(false) => {
                return Err(format!(
                    "no published release v{version} was found; publish it first, or pass --force"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "could not check whether release v{version} is published ({e}); pass --force to write anyway"
                ));
            }
        }
    }
    let mut entry = Map::new();
    entry.insert("version".into(), json!(version));
    if let Some(u) = until {
        entry.insert("until".into(), json!(u));
    }
    entry.insert("en".into(), json!(args.en));
    entry.insert("ru".into(), json!(args.ru));

    let mut next = clone_obj(config);
    next.insert("minSupported".into(), Value::Object(entry));
    let next = Value::Object(next);
    if remote_config::normalize(&next)["minSupported"]["version"].as_str() != Some(version) {
        return Err(format!("the app would not honour minSupported {version}"));
    }
    Ok(next)
}

/// Remove `minSupported`.
pub fn clear_require(config: &Value) -> Result<Value, String> {
    if config.get("minSupported").is_none_or(Value::is_null) {
        return Err("no minimum version is set; see: npm run rollback -- list".into());
    }
    let mut next = clone_obj(config);
    next.shift_remove("minSupported");
    Ok(Value::Object(next))
}

/// Drop the blocks, notices and minimum-version requirement whose last day has gone.
pub fn prune_expired(config: &Value, today: &str) -> (Value, Vec<String>) {
    let mut next = clone_obj(config);
    let mut gone = Vec::new();
    let mut keep = |e: &Value| {
        let until = str_field(e, "until");
        if !until.is_empty() && until < today {
            let id = str_field(e, "id").to_string();
            if !gone.contains(&id) {
                gone.push(id);
            }
            return false;
        }
        true
    };
    let blocks: Vec<Value> = array_of(&next, "blocks").into_iter().filter(|e| keep(e)).collect();
    let notices: Vec<Value> = array_of(&next, "notices").into_iter().filter(|e| keep(e)).collect();
    if blocks.is_empty() {
        next.shift_remove("blocks");
    } else {
        next.insert("blocks".into(), Value::Array(blocks));
    }
    next.insert("notices".into(), Value::Array(notices));
    if let Some(min) = next.get("minSupported").filter(|v| v.is_object()) {
        let until = str_field(min, "until");
        if !until.is_empty() && until < today {
            let v = str_field(min, "version").to_string();
            gone.push(format!("minSupported ({v})"));
            next.shift_remove("minSupported");
        }
    }
    (Value::Object(next), gone)
}

/* ---------- who is offered the beta ---------- */

/// A Discord account id is a snowflake: 17-20 digits. Anything else is a typo, not an account.
fn require_account(discord_id: &str) -> Result<&str, String> {
    let id = js::trim(discord_id);
    if !(17..=20).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "\"{id}\" is not a Discord account id. It is 17-20 digits, from Discord's own \
             Developer Mode: right-click the person, Copy User ID."
        ));
    }
    Ok(id)
}

/// Put an account on the beta list as sha256(salt:id); `make_salt` runs only when the list has no
/// salt yet.
pub fn invite(
    config: &Value,
    discord_id: &str,
    make_salt: impl FnOnce() -> Result<String, String>,
) -> Result<(Value, bool), String> {
    let id = require_account(discord_id)?;
    let mut next = clone_obj(config);
    let mut beta_obj = next.get("beta").and_then(Value::as_object).cloned().unwrap_or_default();
    let salt = match beta_obj.get("salt").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(existing) => existing.to_string(),
        None => make_salt()?,
    };
    beta_obj.insert("salt".into(), Value::String(salt.clone()));
    let mut ids = beta_obj.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
    let hash = beta::id_hash(id, &salt);
    let already = ids.iter().any(|x| x.as_str() == Some(hash.as_str()));
    if !already {
        ids.push(Value::String(hash));
    }
    if ids.len() > remote_config::MAX_TESTERS {
        return Err(format!(
            "the app reads the first {} on the list and ignores the rest; take somebody off before adding another",
            remote_config::MAX_TESTERS
        ));
    }
    beta_obj.insert("ids".into(), Value::Array(ids));
    next.insert("beta".into(), Value::Object(beta_obj));
    Ok((Value::Object(next), already))
}

/// Take an account back off. An empty list loses the `beta` block entirely.
pub fn uninvite(config: &Value, discord_id: &str) -> Result<(Value, bool), String> {
    let id = require_account(discord_id)?;
    let salt = config
        .get("beta")
        .and_then(Value::as_object)
        .and_then(|b| b.get("salt"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("nobody is on the list yet")?;
    let mut next = clone_obj(config);
    let hash = beta::id_hash(id, salt);
    let mut beta_obj = next.get("beta").and_then(Value::as_object).cloned().unwrap_or_default();
    let old_ids = beta_obj.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
    let ids: Vec<Value> = old_ids.iter().filter(|x| x.as_str() != Some(hash.as_str())).cloned().collect();
    let found = ids.len() != old_ids.len();
    if ids.is_empty() {
        next.shift_remove("beta");
    } else {
        beta_obj.insert("ids".into(), Value::Array(ids));
        next.insert("beta".into(), Value::Object(beta_obj));
    }
    Ok((Value::Object(next), found))
}

/* ---------- where else the archives can be fetched from ---------- */

pub fn add_mirror(config: &Value, base: &str, id: &str) -> Result<(Value, String), String> {
    let mut next = clone_obj(config);
    let list = array_of(&next, "mirrors");
    if list.len() >= remote_config::MAX_MIRRORS {
        return Err(format!(
            "the app reads the first {} mirrors and ignores the rest; take one out first",
            remote_config::MAX_MIRRORS
        ));
    }
    let before = remote_config::normalize(&json!({ "mirrors": list }))["mirrors"]
        .as_array()
        .map_or(0, Vec::len);
    let mut candidate_list = list.clone();
    let entry = if id.is_empty() { json!({ "base": base }) } else { json!({ "id": id, "base": base }) };
    candidate_list.push(entry);
    let normalized = remote_config::normalize(&json!({ "mirrors": candidate_list }));
    let kept = normalized["mirrors"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mine_id = (kept.len() == before + 1)
        .then(|| kept.last().and_then(|m| m.get("id")).and_then(Value::as_str))
        .flatten();
    let Some(mine_id) = mine_id else {
        return Err(format!(
            "the app would not take \"{base}\". It has to be https, with no query and no \
             credentials, a path ending in /, not raw.githubusercontent.com, and not one already here."
        ));
    };
    let mine_id = mine_id.to_string();
    let mut updated = list;
    updated.push(json!({ "id": mine_id, "base": base }));
    next.insert("mirrors".into(), Value::Array(updated));
    Ok((Value::Object(next), mine_id))
}

fn url_host(base: &str) -> String {
    match url::Url::parse(base) {
        Ok(u) => match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            _ => String::new(),
        },
        Err(_) => String::new(),
    }
}

/// Stop sending anybody there, by the id it was given or by its host.
pub fn drop_mirror(config: &Value, which: &str) -> Result<Value, String> {
    let name = js::trim(which);
    let list = config.get("mirrors").and_then(Value::as_array).cloned().unwrap_or_default();
    let rest: Vec<Value> = list
        .iter()
        .filter(|m| str_field(m, "id") != name && url_host(str_field(m, "base")) != name)
        .cloned()
        .collect();
    if rest.len() == list.len() {
        return Err(format!("no mirror here is called \"{name}\""));
    }
    let mut next = clone_obj(config);
    if rest.is_empty() {
        next.shift_remove("mirrors");
    } else {
        next.insert("mirrors".into(), Value::Array(rest));
    }
    Ok(Value::Object(next))
}

/* ---------- catalog mods marked as misbehaving ---------- */

pub fn mark_issue(config: &Value, issue: &IssueArgs<'_>) -> Result<Value, String> {
    let until = issue.until.filter(|u| !u.is_empty());
    if let Some(u) = until {
        if !is_valid_day(u) {
            return Err(format!("--until has to be a day, YYYY-MM-DD, not \"{u}\""));
        }
    }
    if issue.en.is_empty() || issue.ru.is_empty() {
        return Err("an issue needs --en and --ru: the card is read in both".into());
    }
    let mut entry = Map::new();
    entry.insert("cat".into(), json!(issue.cat));
    entry.insert("mod".into(), json!(issue.mod_name));
    entry.insert("en".into(), json!(issue.en));
    entry.insert("ru".into(), json!(issue.ru));
    if let Some(u) = until {
        entry.insert("until".into(), json!(u));
    }
    if issue.revoked {
        entry.insert("revoked".into(), json!(true));
    }
    let entry_val = Value::Object(entry);
    let accepted = remote_config::normalize(&json!({ "issues": [&entry_val] }))["issues"]
        .as_array()
        .map_or(0, Vec::len);
    if accepted != 1 {
        return Err("an issue needs the category id and the mod\u{2019}s name in the catalog".into());
    }
    let mut next = clone_obj(config);
    let mut rest: Vec<Value> = array_of(&next, "issues")
        .into_iter()
        .filter(|i| !(str_field(i, "cat") == issue.cat && str_field(i, "mod") == issue.mod_name))
        .collect();
    rest.push(entry_val);
    next.insert("issues".into(), Value::Array(rest));
    Ok(Value::Object(next))
}

pub fn clear_issue(config: &Value, cat: &str, mod_name: &str) -> Result<Value, String> {
    let list = config.get("issues").and_then(Value::as_array).cloned().unwrap_or_default();
    let rest: Vec<Value> = list
        .iter()
        .filter(|i| !(str_field(i, "cat") == cat && str_field(i, "mod") == mod_name))
        .cloned()
        .collect();
    if rest.len() == list.len() {
        return Err(format!("no issue here for \"{mod_name}\" in {cat}"));
    }
    let mut next = clone_obj(config);
    if rest.is_empty() {
        next.shift_remove("issues");
    } else {
        next.insert("issues".into(), Value::Array(rest));
    }
    Ok(Value::Object(next))
}
