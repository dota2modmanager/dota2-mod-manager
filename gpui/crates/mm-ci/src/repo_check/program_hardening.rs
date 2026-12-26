//! Rules ported from `test/program-hardening.test.js`: runtime DLL loads must use full paths or
//! System32, and `[profile.release]` must stay stripped with no debug switches.

use std::collections::BTreeMap;

use super::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "hardening/dll-loads",
            run: dll_loads,
        },
        Rule {
            id: "hardening/release-profile",
            run: release_profile,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LoadHow {
    FullPath,
    System32,
    Unsafe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadCall {
    what: String,
    how: LoadHow,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn strip_block_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    while let Some(rel) = s[pos..].find("/*") {
        let start = pos + rel;
        out.push_str(&s[pos..start]);
        match s[start + 2..].find("*/") {
            Some(end) => pos = start + 2 + end + 2,
            None => return out,
        }
    }
    out.push_str(&s[pos..]);
    out
}

fn is_hex_match(s: &str, suffix: &str) -> bool {
    let low = s.to_ascii_lowercase();
    let Some(rest) = low.strip_prefix("0x") else {
        return false;
    };
    let trimmed = rest.trim_start_matches('0');
    trimmed == suffix
}

fn classify_load(is_load_with_flags: bool, args: &str) -> LoadCall {
    let mut parts = args.split(',').map(|s| strip_block_comments(s).trim().to_string());
    let what = parts.next().unwrap_or_default();
    let flags = parts.next().unwrap_or_default();
    let how = if is_load_with_flags
        && (is_hex_match(&flags, "800") || flags.eq_ignore_ascii_case("LOAD_LIBRARY_SEARCH_SYSTEM32"))
    {
        LoadHow::System32
    } else if is_load_with_flags
        && what == "path"
        && (is_hex_match(&flags, "8") || flags.eq_ignore_ascii_case("LOAD_WITH_ALTERED_SEARCH_PATH"))
    {
        LoadHow::FullPath
    } else {
        LoadHow::Unsafe
    };
    LoadCall { what, how }
}

fn loads(text: &str) -> Vec<LoadCall> {
    let mut kept = Vec::new();
    let mut skip_next = false;
    for line in text.lines() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if line.trim_start().starts_with("//") {
            kept.push("");
            continue;
        }
        if line.contains("#[cfg(not(windows))]") {
            skip_next = true;
            continue;
        }
        kept.push(line);
    }
    let code = kept.join("\n");
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let word_start = i == 0 || !is_word_byte(bytes[i - 1]);
        if !word_start {
            i += 1;
            continue;
        }
        let rest = &code[i..];
        let matched = if let Some(after) = rest.strip_prefix("Library::") {
            ["load_with_flags", "new", "open"].iter().find_map(|m| {
                let r = after.strip_prefix(m)?;
                let r = r.strip_prefix('(')?;
                Some((*m == "load_with_flags", r))
            })
        } else if rest.starts_with("LoadLibrary") {
            let mut end = "LoadLibrary".len();
            while end < rest.len() && is_word_byte(rest.as_bytes()[end]) {
                end += 1;
            }
            rest[end..].strip_prefix('(').map(|r| (false, r))
        } else {
            rest.strip_prefix("dlopen(").map(|after| (false, after))
        };

        if let Some((is_lwf, after_open)) = matched {
            if let Some(close) = after_open.find(')') {
                let args = &after_open[..close];
                if !args.contains('(') {
                    out.push(classify_load(is_lwf, args));
                    let offset = (after_open.as_ptr() as usize - code.as_ptr() as usize) + close + 1;
                    i = offset;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn mentions_loader(text: &str) -> bool {
    let bytes = text.as_bytes();
    for (needle, need_right_boundary) in [("libloading", true), ("LoadLibrary", false), ("dlopen", true)] {
        let mut pos = 0;
        while let Some(rel) = text[pos..].find(needle) {
            let at = pos + rel;
            let end = at + needle.len();
            let left_ok = at == 0 || !is_word_byte(bytes[at - 1]);
            let right_ok = !need_right_boundary || end == bytes.len() || !is_word_byte(bytes[end]);
            if left_ok && right_ok {
                return true;
            }
            pos = at + 1;
        }
    }
    false
}

fn dll_loads(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "hardening/dll-loads";
    let mut found: BTreeMap<String, Vec<LoadCall>> = BTreeMap::new();
    let mut out = Vec::new();
    for dir in ["gpui/app/src", "gpui/crates/mm-core/src", "gpui/crates/mm-render/src"] {
        let entries = match repo.walk(dir, &[]) {
            Ok(e) => e,
            Err(e) => {
                out.push(Problem::new(ID, dir, e));
                continue;
            }
        };
        for rel in entries {
            if !rel.ends_with(".rs") {
                continue;
            }
            let text = match repo.read_lf(&rel) {
                Ok(s) => s,
                Err(e) => {
                    out.push(Problem::new(ID, rel, e));
                    continue;
                }
            };
            if !mentions_loader(&text) {
                continue;
            }
            let calls = loads(&text);
            for c in &calls {
                if c.how == LoadHow::Unsafe {
                    out.push(Problem::new(
                        ID,
                        &rel,
                        format!(
                            "unsafe library load ({}): load only by full path or with LOAD_LIBRARY_SEARCH_SYSTEM32",
                            c.what
                        ),
                    ));
                }
            }
            found.insert(rel, calls);
        }
    }

    let video_ok = found
        .get("gpui/app/src/video.rs")
        .is_some_and(|v| v.len() == 1 && v[0].how == LoadHow::FullPath);
    if !video_ok {
        out.push(Problem::new(
            ID,
            "gpui/app/src/video.rs",
            "scanner did not find the expected single full-path library load",
        ));
    }
    let sys_ok = found
        .get("gpui/app/src/video/system.rs")
        .is_some_and(|v| v.len() == 1 && v[0].how == LoadHow::System32);
    if !sys_ok {
        out.push(Problem::new(
            ID,
            "gpui/app/src/video/system.rs",
            "scanner did not find the expected single System32 library load",
        ));
    }
    out
}

fn release_profile(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "hardening/release-profile";
    const FILE: &str = "gpui/Cargo.toml";
    let text = match repo.read_lf(FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, FILE, e)],
    };
    let needle = "\n[profile.release]\n";
    let Some(start) = text.find(needle) else {
        return vec![Problem::new(ID, FILE, "missing `[profile.release]` section")];
    };
    let rest = &text[start + needle.len()..];
    let end = rest.find("\n\n").unwrap_or(rest.len());
    let profile = &rest[..end];

    let mut out = Vec::new();
    if !profile.lines().any(|l| l == "strip = true") {
        out.push(Problem::new(
            ID,
            FILE,
            "`[profile.release]` must contain `strip = true`",
        ));
    }
    let has_debug = profile.contains("debug-assertions")
        || profile.lines().any(|l| {
            l.strip_prefix("debug")
                .is_some_and(|r| r.is_empty() || !is_word_byte(r.as_bytes()[0]))
        });
    if has_debug {
        out.push(Problem::new(
            ID,
            FILE,
            "`[profile.release]` must not enable `debug` or `debug-assertions`",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    #[test]
    fn bare_name_without_system32_flag_is_caught() {
        let how = |code: &str| -> Vec<LoadHow> { loads(code).into_iter().map(|l| l.how).collect() };
        assert_eq!(
            how("Library::load_with_flags(name, 0x800 /* LOAD_LIBRARY_SEARCH_SYSTEM32 */)"),
            vec![LoadHow::System32]
        );
        assert_eq!(how("Library::load_with_flags(name, 0x8)"), vec![LoadHow::Unsafe]);
        assert_eq!(how("Library::load_with_flags(name, 0)"), vec![LoadHow::Unsafe]);
        assert_eq!(how("Library::new(\"mfplat.dll\")"), vec![LoadHow::Unsafe]);
        assert_eq!(how("LoadLibraryW(name)"), vec![LoadHow::Unsafe]);
        assert_eq!(how("// Library::new(\"mfplat.dll\")"), Vec::<LoadHow>::new());
    }

    #[test]
    fn dll_loads_passes_and_catches_bare_load() {
        let mut repo = MemRepo::new()
            .with_file(
                "gpui/app/src/video.rs",
                "use libloading::Library;\nunsafe { Library::load_with_flags(path, 0x8) }\n",
            )
            .with_file(
                "gpui/app/src/video/system.rs",
                "use libloading::Library;\nunsafe { Library::load_with_flags(name, 0x800) }\n",
            )
            .with_dir("gpui/crates/mm-core/src")
            .with_dir("gpui/crates/mm-render/src");
        assert!(dll_loads(&repo).is_empty());

        repo.set_file(
            "gpui/crates/mm-core/src/bad.rs",
            "use libloading::Library;\nlet _ = Library::new(\"foo.dll\");\n",
        );
        let probs = dll_loads(&repo);
        assert_eq!(probs.len(), 1);
        assert_eq!(probs[0].file, "gpui/crates/mm-core/src/bad.rs");
    }

    #[test]
    fn release_profile_passes_and_catches_unstripped_or_debug() {
        let mut repo = MemRepo::new().with_file(
            "gpui/Cargo.toml",
            "[workspace]\n\n[profile.release]\nlto = \"thin\"\nstrip = true\n",
        );
        assert!(release_profile(&repo).is_empty());

        repo.set_file("gpui/Cargo.toml", "[workspace]\n\n[profile.release]\ndebug = true\n");
        assert_eq!(release_profile(&repo).len(), 2);
    }
}
