//! The app's own crashes, kept for the next start: a Rust panic on any thread is written to
//! `crashes.json` in the app's data the moment it happens, since a panic on the main thread ends the
//! process before anything else could say so.
//!
//! The next start reads it twice. The usage statistics count the new ones (`crash:app`, only a
//! number, app/telemetry.rs), and the window offers to send a report about them
//! (renderer/ui/crash.ts): the report itself goes only on the user's word, or on its own when they
//! ticked "send these without asking" once.
//!
//! The text is the panic's message and where in our code it was raised, with the home folder taken
//! out, the same as everything else in the support report.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

pub const FILE: &str = "crashes.json";
/// Older ones fall off: ten crashes in a row say the same thing as twenty.
const KEPT: usize = 10;
const TEXT_MAX: usize = 4000;

static INSTALLED: OnceLock<()> = OnceLock::new();

/// Chains a panic hook that writes each panic to `dir/crashes.json`. Once per process; the hook
/// before it (the shell's failed-start box) still runs first.
pub fn install(dir: PathBuf, version: String) {
    if INSTALLED.set(()).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let thread = std::thread::current().name().unwrap_or("worker").to_string();
        record(&dir, &version, &thread, &message(info), &crate::mods_listing::iso_now());
    }));
}

/// The panic's message and the line it came from.
fn message(info: &std::panic::PanicHookInfo) -> String {
    let msg = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into());
    match info.location() {
        Some(l) => format!("{msg}\n  at {}:{}", l.file(), l.line()),
        None => msg,
    }
}

/// The home folder written as %USERPROFILE% (or ~) wherever it appears in the text.
pub fn scrub(text: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(String::from).or_else(crate::diagnostics::home_dir) else { return text.into() };
    if home.len() < 3 {
        return text.into();
    }
    let mark = if cfg!(windows) { "%USERPROFILE%" } else { "~" };
    let mut out = String::with_capacity(text.len());
    let (hay, needle) = (text.to_lowercase(), home.to_lowercase());
    // lowercasing keeps byte offsets only for ASCII-length-preserving text: fall back to exact case
    if hay.len() != text.len() {
        return text.replace(&home, mark);
    }
    let mut at = 0;
    while let Some(i) = hay[at..].find(&needle) {
        out.push_str(&text[at..at + i]);
        out.push_str(mark);
        at += i + needle.len();
    }
    out.push_str(&text[at..]);
    out
}

/// Every absolute path in the text written as `<path>`: a drive letter (`D:\\Games\\...`), a UNC
/// share, or a Unix home or mount. A path runs to the end of the line, a quote, or a `: ` / `, ` /
/// `; ` after it, so a folder with spaces in its name goes whole.
pub fn scrub_paths(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let starts_path = |i: usize| -> bool {
        let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
        let drive = i + 2 < chars.len()
            && chars[i].is_ascii_alphabetic()
            && chars[i + 1] == ':'
            && (chars[i + 2] == '\\' || chars[i + 2] == '/');
        let unc = i + 1 < chars.len() && chars[i] == '\\' && chars[i + 1] == '\\';
        let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
        let unix = ["/home/", "/Users/", "/mnt/", "/media/", "/run/"].iter().any(|p| rest.starts_with(p));
        before_ok && (drive || unc || unix)
    };
    while i < chars.len() {
        if starts_path(i) {
            let mut j = i;
            while j < chars.len() {
                let c = chars[j];
                if c == '\n' || c == '"' || c == '\'' || c == '«' || c == '»' || c == '`' {
                    break;
                }
                if (c == ':' || c == ',' || c == ';') && chars.get(j + 1) == Some(&' ') {
                    break;
                }
                j += 1;
            }
            out.push_str("<path>");
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The user's own mod names written as `<own mod>`, longest first so one inside another goes whole.
pub fn scrub_names(text: &str, names: &[String]) -> String {
    let mut names: Vec<&String> = names.iter().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut out = text.to_string();
    for n in names {
        out = out.replace(n.as_str(), "<own mod>");
    }
    out
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn read(dir: &Path) -> Vec<Value> {
    std::fs::read(path(dir))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn write(dir: &Path, list: &[Value]) {
    let from = list.len().saturating_sub(KEPT);
    let _ = std::fs::write(path(dir), serde_json::to_vec_pretty(&list[from..]).unwrap_or_default());
}

/// One panic, added to the file. Never panics itself: it runs inside the panic hook.
pub fn record(dir: &Path, version: &str, thread: &str, text: &str, at: &str) {
    let text: String = scrub(text, None).chars().take(TEXT_MAX).collect();
    let mut list = read(dir);
    list.push(json!({ "at": at, "version": version, "thread": thread, "text": text }));
    write(dir, &list);
}

/// The crashes the statistics have not counted yet, marked counted.
pub fn count_new(dir: &Path) -> usize {
    let mut list = read(dir);
    let mut n = 0;
    for c in list.iter_mut() {
        if c.get("counted") != Some(&Value::Bool(true)) {
            c["counted"] = json!(true);
            n += 1;
        }
    }
    if n > 0 {
        write(dir, &list);
    }
    n
}

/// The crashes the window has not offered a report about yet.
pub fn unseen(dir: &Path) -> Vec<Value> {
    read(dir)
        .into_iter()
        .filter(|c| c.get("seen") != Some(&Value::Bool(true)))
        .map(|c| json!({ "at": c["at"], "version": c["version"], "thread": c["thread"], "text": c["text"] }))
        .collect()
}

/// After the window asked (or sent on its own): the next start does not ask about these again.
pub fn mark_seen(dir: &Path) {
    let mut list = read(dir);
    if list.is_empty() {
        return;
    }
    for c in list.iter_mut() {
        c["seen"] = json!(true);
    }
    write(dir, &list);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mm-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_crash_is_kept_counted_once_and_asked_about_once() {
        let d = tmp("once");
        record(&d, "4.1.0", "main", "index out of bounds\n  at crates/mm-core/src/x.rs:3", "2026-12-02T10:00:00Z");
        assert_eq!(count_new(&d), 1);
        assert_eq!(count_new(&d), 0, "the statistics count a crash once");
        let u = unseen(&d);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0]["version"], "4.1.0");
        assert!(u[0].get("counted").is_none(), "the window gets only what the user reads");
        mark_seen(&d);
        assert!(unseen(&d).is_empty());
        record(&d, "4.1.0", "worker", "again", "2026-12-02T11:00:00Z");
        assert_eq!(unseen(&d).len(), 1, "a new crash is asked about again");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_newest_ten_stay() {
        let d = tmp("kept");
        for i in 0..14 {
            record(&d, "4.1.0", "main", &format!("crash {i}"), "2026-12-02T10:00:00Z");
        }
        let all = read(&d);
        assert_eq!(all.len(), KEPT);
        assert_eq!(all[0]["text"], "crash 4");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_home_folder_is_taken_out_of_the_text() {
        let home = if cfg!(windows) { r"C:\Users\Misha" } else { "/home/misha" };
        let text = format!("cannot open {home}\\AppData\\x.vpk; {}", home.to_uppercase());
        let out = scrub(&text, Some(home));
        assert!(!out.to_lowercase().contains(&home.to_lowercase()), "{out}");
        assert_eq!(scrub("no paths here", Some(home)), "no paths here");
    }

    #[test]
    fn paths_anywhere_and_own_mod_names_leave_the_text() {
        let t = "cannot open D:\\Steam Library\\dota 2 beta\\game\\pak01_dir.vpk: denied\n\
                 copied \"E:/mods/My Pudge.vpk\", then \\\\nas\\share\\x; done\n\
                 linux /home/misha/.local/share/x.vpk\n\
                 kept: https://dota2modmanager.com/a/b and crates/mm-core/src/x.rs:3\n\
                 installed My Pudge and My Pudge Arcana";
        let out = scrub_names(&scrub_paths(t), &["My Pudge".into(), "My Pudge Arcana".into()]);
        for gone in ["Steam Library", "pak01_dir", "E:/mods", "nas", "misha", "My Pudge"] {
            assert!(!out.contains(gone), "{gone} stayed in:\n{out}");
        }
        assert!(out.contains("<path>: denied"), "{out}");
        assert!(out.contains("https://dota2modmanager.com/a/b"), "a link is not a path");
        assert!(out.contains("crates/mm-core/src/x.rs:3"), "our source line stays");
        assert!(out.contains("installed <own mod> and <own mod>"), "{out}");
    }

    #[test]
    fn a_broken_file_reads_as_no_crashes() {
        let d = tmp("broken");
        std::fs::write(d.join(FILE), b"{not json").unwrap();
        assert!(read(&d).is_empty());
        record(&d, "4.1.0", "main", "x", "2026-12-02T10:00:00Z");
        assert_eq!(read(&d).len(), 1, "and is replaced by the next crash");
        let _ = std::fs::remove_dir_all(&d);
    }
}
