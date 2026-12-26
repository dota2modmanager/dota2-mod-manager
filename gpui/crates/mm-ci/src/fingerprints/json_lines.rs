//! JSON written one record per line, for the files a scheduled workflow regenerates and commits.
//!
//! `fingerprints.json`, `hero-index.json`, `mod-paths.json` and `patch-impact.json` are produced
//! by a bot and pushed to `catalog-data`. Keeping any value whose one-line form fits within
//! `inline_at` UTF-16 code units on one line and expanding containers above it makes diffs
//! readable without exploding leaf punctuation the way `serde_json::to_string_pretty` would.

use serde_json::Value;

/// Longest one-line record left alone by default (matching `tools/json-lines.js`).
pub const DEFAULT_INLINE_AT: usize = 200;

/// Renders `value` as JSON, keeping any value whose one-line form is at most `inline_at` UTF-16
/// code units on a single line and expanding containers above it.
pub fn json_lines(value: &Value, inline_at: usize, indent: &str) -> String {
    let flat = serde_json::to_string(value).unwrap_or_default();
    if (!value.is_array() && !value.is_object()) || flat.encode_utf16().count() <= inline_at {
        return flat;
    }
    let pad = format!("{indent}  ");
    match value {
        Value::Array(arr) => {
            if arr.is_empty() {
                return "[]".into();
            }
            let parts: Vec<String> = arr.iter().map(|v| format!("{pad}{}", json_lines(v, inline_at, &pad))).collect();
            format!("[\n{}\n{indent}]", parts.join(",\n"))
        }
        Value::Object(map) => {
            if map.is_empty() {
                return "{}".into();
            }
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| {
                    format!("{pad}{}: {}", serde_json::to_string(k).unwrap_or_default(), json_lines(v, inline_at, &pad))
                })
                .collect();
            format!("{{\n{}\n{indent}}}", parts.join(",\n"))
        }
        _ => flat,
    }
}

/// The same thing with the trailing newline a text file is supposed to end on.
pub fn json_lines_file(value: &Value, inline_at: usize) -> String {
    format!("{}\n", json_lines(value, inline_at, ""))
}
