//! The facts in the READMEs that the repository already knows, written from the repository.
//!
//! README.md said "`package.json` lists exactly four" for five days after eslint became the fifth,
//! and README.ru.md said the same in Russian. Anything between `<!-- facts:NAME -->` and
//! `<!-- /facts:NAME -->` is written by this command, and `--check` exits 1 when a README holds
//! anything else there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::sandbox::tree::repo_root;
use crate::Out;

pub const FILES: [&str; 2] = ["README.md", "README.ru.md"];

const EN: [&str; 13] = [
    "none", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];

const RU: [&str; 13] = [
    "ни одной",
    "одна",
    "две",
    "три",
    "четыре",
    "пять",
    "шесть",
    "семь",
    "восемь",
    "девять",
    "десять",
    "одиннадцать",
    "двенадцать",
];

fn list(items: &[String], and: &str) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} {and} {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

fn word_or_num(words: &[&str], n: usize) -> String {
    words
        .get(n)
        .map(|w| (*w).to_string())
        .unwrap_or_else(|| n.to_string())
}

/// Every generated sentence, by block name.
pub fn render(pkg: &Value) -> BTreeMap<&'static str, String> {
    let mut raw: BTreeSet<&str> = BTreeSet::new();
    for section in ["dependencies", "devDependencies"] {
        if let Some(obj) = pkg.get(section).and_then(Value::as_object) {
            for key in obj.keys() {
                raw.insert(key.as_str());
            }
        }
    }
    // Sort raw package names before wrapping in backticks, matching JS `.sort().map(code)`.
    let names: Vec<String> = raw.into_iter().map(|n| format!("`{n}`")).collect();
    let total = names.len();
    let en_count = word_or_num(&EN, total);
    let ru_count = word_or_num(&RU, total);

    let mut out = BTreeMap::new();
    out.insert(
        "deps-en",
        format!(
            "`package.json` lists {en_count}: {}. They run and check the scripts around the app, and nothing of them is inside it.",
            list(&names, "and")
        ),
    );
    out.insert(
        "deps-ru",
        format!(
            "В `package.json` их {ru_count}: {}. На них работают и ими проверяются скрипты вокруг приложения, внутри него ничего из этого нет.",
            list(&names, "и")
        ),
    );
    out
}

/// The text with every known block replaced by what it should say. Unknown blocks are left alone.
///
/// A Windows checkout has CRLF line endings. The file's own line ending is kept and matched so
/// `--check` recognises stale blocks there too.
pub fn apply(text: &str, facts: &BTreeMap<&str, String>) -> String {
    const OPEN_PREFIX: &str = "<!-- facts:";
    const OPEN_SUFFIX: &str = " -->";

    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;

    while let Some(rel_start) = text[pos..].find(OPEN_PREFIX) {
        let start = pos + rel_start;
        let name_start = start + OPEN_PREFIX.len();
        let mut name_end = name_start;
        while name_end < bytes.len() && matches!(bytes[name_end], b'a'..=b'z' | b'0'..=b'9' | b'-')
        {
            name_end += 1;
        }
        let name = &text[name_start..name_end];
        let after_name = &text[name_end..];
        let Some(after_open) = after_name.strip_prefix(OPEN_SUFFIX) else {
            out.push_str(&text[pos..name_start]);
            pos = name_start;
            continue;
        };
        let open_nl_len = if after_open.starts_with("\r\n") {
            2
        } else if after_open.starts_with('\n') {
            1
        } else {
            0
        };
        if name.is_empty() || open_nl_len == 0 {
            out.push_str(&text[pos..name_start]);
            pos = name_start;
            continue;
        }

        let body_start = name_end + OPEN_SUFFIX.len() + open_nl_len;
        let close_tag = format!("<!-- /facts:{name} -->");
        let mut search = body_start;
        let mut matched_end = None;
        while let Some(rel_close) = text[search..].find(&close_tag) {
            let close_pos = search + rel_close;
            // Closing tag must be preceded by `\r?\n` within the body (matching JS `\r?\n<!-- /facts:\1 -->`).
            if close_pos > body_start && bytes[close_pos - 1] == b'\n' {
                matched_end = Some(close_pos + close_tag.len());
                break;
            }
            search = close_pos + 1;
        }

        let Some(end) = matched_end else {
            out.push_str(&text[pos..name_start]);
            pos = name_start;
            continue;
        };

        out.push_str(&text[pos..start]);
        if let Some(value) = facts.get(name) {
            out.push_str("<!-- facts:");
            out.push_str(name);
            out.push_str(" -->");
            out.push_str(nl);
            out.push_str(value);
            out.push_str(nl);
            out.push_str("<!-- /facts:");
            out.push_str(name);
            out.push_str(" -->");
        } else {
            out.push_str(&text[start..end]);
        }
        pos = end;
    }

    out.push_str(&text[pos..]);
    out
}

pub fn run_in(root: &Path, args: &[String], out: Out, err: Out) -> Result<u8, String> {
    let check = args.iter().any(|a| a == "--check");
    let pkg_path = root.join("package.json");
    let pkg_raw =
        fs::read_to_string(&pkg_path).map_err(|e| format!("{}: {e}", pkg_path.display()))?;
    let pkg: Value =
        serde_json::from_str(&pkg_raw).map_err(|e| format!("{}: {e}", pkg_path.display()))?;
    let facts = render(&pkg);

    let mut stale = 0usize;
    for rel in FILES {
        let file = root.join(rel);
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let next = apply(&text, &facts);
        if next == text {
            continue;
        }
        stale += 1;
        if check {
            writeln!(err, "{rel}: a facts block is out of date, run npm run docs")
                .map_err(|e| e.to_string())?;
        } else {
            fs::write(&file, next).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }

    if check && stale > 0 {
        return Ok(1);
    }
    if check {
        tell!(out, "facts blocks are current");
    } else {
        let suffix = if stale == 1 { "" } else { "s" };
        tell!(out, "facts blocks written ({stale} file{suffix} changed)");
    }
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    run_in(&root, args, out, &mut err)
}
