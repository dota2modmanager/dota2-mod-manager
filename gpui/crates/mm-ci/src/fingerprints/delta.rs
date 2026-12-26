//! `mm-ci index-delta <before.json> <after.json>`: commit subject for the scheduled catalog run.
//!
//! Compares two versions of `fingerprints.json` and counts mods, not fingerprints: two catalog
//! entries that ship the same file share one fingerprint, so counting keys would under-report
//! the day a mod is re-uploaded under a second name.
//!
//! Nothing here fails the build: an unreadable or missing file gives the neutral message, because
//! a bot that cannot describe its commit should still make it.

use std::collections::HashSet;

use mm_core::js;
use serde_json::Value;

use crate::Out;

fn format_identity(m: &Value) -> String {
    let cat = m.get("categoryId").map(js::string).unwrap_or_else(|| "undefined".into());
    let name = m.get("name").map(js::string).unwrap_or_else(|| "undefined".into());
    let style = match m.get("styleLabel") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::string(v),
    };
    format!("{cat}|{name}|{style}")
}

/// Every catalog identity the map knows, as `"category|name|style"`.
pub fn identities(index: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Some(mods) = index.get("mods").and_then(Value::as_object) {
        for list in mods.values() {
            if let Some(items) = list.as_array() {
                for m in items {
                    out.insert(format_identity(m));
                }
            }
        }
    }
    if let Some(fonts) = index.get("fonts").and_then(Value::as_array) {
        for f in fonts {
            out.insert(format_identity(f));
        }
    }
    out
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Commit subject describing what changed between `before` and `after`, without `[skip ci]`.
pub fn delta_message(before: Option<&Value>, after: Option<&Value>) -> String {
    // No previous version to compare against — the file was unreadable, or `git show` had nothing
    // to show. Every mod would look new, and a subject claiming 1,300 arrivals on a run that added
    // two is the failure this command exists to avoid.
    let (Some(before), Some(after)) = (before, after) else {
        return "Refresh the catalog index".into();
    };
    if before.is_null() || after.is_null() {
        return "Refresh the catalog index".into();
    }

    let was = identities(before);
    let now = identities(after);
    let added = now.iter().filter(|k| !was.contains(*k)).count();
    let gone = was.iter().filter(|k| !now.contains(*k)).count();

    if added > 0 && gone > 0 {
        return format!("Index {}, drop {gone} that left the catalog", plural(added, "new mod", "new mods"));
    }
    if added > 0 {
        return format!("Index {} from the catalog", plural(added, "new mod", "new mods"));
    }
    if gone > 0 {
        return format!("Drop {} the catalog no longer has", plural(gone, "mod", "mods"));
    }
    // Same mods, changed contents: somebody re-uploaded an archive, or only the hero pages and
    // previews moved. Both are real, neither is countable in mods.
    "Refresh the catalog index".into()
}

fn read_json_opt(path: Option<&String>) -> Option<Value> {
    let text = std::fs::read_to_string(path?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let before = read_json_opt(args.first());
    let after = read_json_opt(args.get(1));
    tell!(out, "{}", delta_message(before.as_ref(), after.as_ref()));
    Ok(0)
}
