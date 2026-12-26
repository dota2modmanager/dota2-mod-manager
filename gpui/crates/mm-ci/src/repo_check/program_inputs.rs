//! Rules ported from `test/program-inputs.test.js`: every file built into `mm-gpui` or opened by
//! Rust tests is covered by the workflow cache keys and path triggers.

use std::collections::BTreeSet;

use super::{basename, dirname, join_rel, normalize_rel, Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "inputs/readable-includes",
            run: readable_includes,
        },
        Rule {
            id: "inputs/program-cache-keys",
            run: program_cache_keys,
        },
        Rule {
            id: "inputs/no-idle-patterns",
            run: no_idle_patterns,
        },
        Rule {
            id: "inputs/test-cache-keys",
            run: test_cache_keys,
        },
        Rule {
            id: "inputs/no-external-path-deps",
            run: no_external_path_deps,
        },
        Rule {
            id: "inputs/workflow-path-triggers",
            run: workflow_path_triggers,
        },
    ]
}

#[derive(Debug, Clone)]
struct CacheKey {
    where_at: String,
    name: String,
    patterns: Vec<String>,
}

#[derive(Debug, Clone)]
struct TakenFile {
    file: String,
    by: String,
    tests: bool,
}

#[derive(Debug, Default)]
struct TakenResult {
    found: Vec<TakenFile>,
    unread: Vec<String>,
}

fn covers(pattern: &str, file: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix("/**") {
        file.starts_with(&format!("{prefix}/"))
    } else {
        file == pattern
    }
}

fn uncovered(patterns: &[String], wanted: &[TakenFile]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in wanted {
        if !patterns.iter().any(|p| covers(p, &item.file)) {
            let label = format!("{} ({})", item.file, item.by);
            if seen.insert(label.clone()) {
                out.push(label);
            }
        }
    }
    out
}

fn parse_hash_keys(repo: &dyn Repo, rule: &'static str) -> Result<Vec<CacheKey>, Vec<Problem>> {
    let mut keys = Vec::new();
    let mut errs = Vec::new();
    for file in ["gpui.yml", "macos.yml", "rust.yml", "main-cache.yml"] {
        let rel = format!(".github/workflows/{file}");
        let text = match repo.read_lf(&rel) {
            Ok(s) => s,
            Err(e) => {
                errs.push(Problem::new(rule, rel, e));
                continue;
            }
        };
        for line in text.lines() {
            let Some(rest) = line.trim_start().strip_prefix("key: ") else {
                continue;
            };
            if line.len() == line.trim_start().len() {
                continue;
            }
            let Some((left, right)) = rest.split_once("${{ hashFiles(") else {
                continue;
            };
            let Some(args) = right.strip_suffix(") }}") else {
                continue;
            };
            if args.contains(')') {
                continue;
            }
            let Some(prefix) = left.strip_suffix('-') else {
                continue;
            };
            // Optional `-${{ matrix.arch }}-<digits>` suffix on the key prefix.
            let name = match prefix.split_once("-${{ matrix.arch }}-") {
                Some((head, digits)) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => head,
                Some(_) => continue,
                None => prefix,
            };
            if name.is_empty() || name.chars().any(char::is_whitespace) {
                continue;
            }
            let mut patterns = Vec::new();
            let mut pos = 0;
            while let Some(q1) = args[pos..].find('\'') {
                let s = pos + q1 + 1;
                let Some(q2) = args[s..].find('\'') else {
                    break;
                };
                patterns.push(args[s..s + q2].to_string());
                pos = s + q2 + 1;
            }
            keys.push(CacheKey {
                where_at: format!("{file} {name}"),
                name: name.to_string(),
                patterns,
            });
        }
    }
    if errs.is_empty() {
        Ok(keys)
    } else {
        Err(errs)
    }
}

fn strip_line_comments_preserving_offsets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive('\n') {
        let (line, nl) = match chunk.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (chunk, ""),
        };
        if line.trim_start().starts_with("//") {
            for _ in 0..line.len() {
                out.push(' ');
            }
        } else {
            out.push_str(line);
        }
        out.push_str(nl);
    }
    out
}

fn find_first_cfg_test_mod(code: &str) -> Option<usize> {
    let mut pos = 0;
    while let Some(rel) = code[pos..].find("#[cfg(test)]") {
        let at = pos + rel;
        let rest = &code[at + "#[cfg(test)]".len()..];
        let trimmed = rest.trim_start();
        let after_vis = if let Some(after_pub) = trimmed.strip_prefix("pub") {
            if let Some(after_paren) = after_pub.strip_prefix('(') {
                if let Some(close) = after_paren.find(')') {
                    let vis = &after_paren[..close];
                    if !vis.is_empty() && vis.bytes().all(|b| b.is_ascii_lowercase()) {
                        after_paren[close + 1..].strip_prefix(' ')
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                after_pub.strip_prefix(' ')
            }
        } else {
            Some(trimmed)
        };
        if let Some(after_vis) = after_vis {
            if let Some(after_mod) = after_vis.strip_prefix("mod ") {
                let bytes = after_mod.as_bytes();
                let mut i = 0;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                if i > 0 && after_mod[i..].starts_with(" {") {
                    return Some(at);
                }
            }
        }
        pos = at + 1;
    }
    None
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn files_at(dir: &str, literal: &str, whole: bool, files: &[String], tracked: &BTreeSet<&str>) -> Vec<String> {
    let Some(at) = join_rel(dir, literal) else {
        return Vec::new();
    };
    if whole && tracked.contains(at.as_str()) {
        return vec![at];
    }
    let prefix = if whole {
        if at.is_empty() {
            String::new()
        } else {
            format!("{at}/")
        }
    } else {
        at
    };
    files.iter().filter(|f| f.starts_with(&prefix)).cloned().collect()
}

fn line_of(rel: &str, text: &str, at: usize) -> String {
    let n = text[..at].bytes().filter(|&b| b == b'\n').count() + 1;
    format!("{rel}:{n}")
}

fn taken(rel: &str, text: &str, files: &[String], tracked: &BTreeSet<&str>) -> TakenResult {
    let mut res = TakenResult::default();
    let dir = dirname(rel);
    let code = strip_line_comments_preserving_offsets(text);
    let first_tests = find_first_cfg_test_mod(&code);
    let in_tests = |at: usize| -> bool {
        rel.split('/').any(|s| s == "tests") || rel.ends_with("_tests.rs") || first_tests.is_some_and(|ft| at > ft)
    };
    let add = |res: &mut TakenResult, list: Vec<String>, at: usize| {
        if list.is_empty() {
            res.unread.push(format!(
                "{} takes in something that is not in the repository",
                line_of(rel, text, at)
            ));
        }
        let by = line_of(rel, text, at);
        let t = in_tests(at);
        for file in list {
            res.found.push(TakenFile {
                file,
                by: by.clone(),
                tests: t,
            });
        }
    };

    // 1. include{,_str,_bytes,_dir,_wgsl,_flate,_image}!(...)
    const SUFFIXES: [&str; 7] = ["_str", "_bytes", "_dir", "_wgsl", "_flate", "_image", ""];
    let bytes = code.as_bytes();
    let mut pos = 0;
    while let Some(rel_idx) = code[pos..].find("include") {
        let at = pos + rel_idx;
        pos = at + 7;
        if at > 0 && is_word_byte(bytes[at - 1]) {
            continue;
        }
        let after_inc = &code[at + 7..];
        let matched_suf = SUFFIXES.iter().find_map(|suf| {
            let rest = after_inc.strip_prefix(suf)?;
            let rest = rest.strip_prefix('!')?;
            Some((*suf, rest))
        });
        let Some((suf, rest)) = matched_suf else {
            continue;
        };
        let rest_trim = rest.trim_start();
        let Some(after_paren) = rest_trim.strip_prefix('(') else {
            continue;
        };
        let after_ws = after_paren.trim_start();
        let arg_end = after_ws.find([';', '\n']).unwrap_or(after_ws.len());
        let arg = &after_ws[..arg_end];
        if let Some(plain_rest) = arg.strip_prefix("r\"").or_else(|| arg.strip_prefix('"')) {
            if let Some(q2) = plain_rest.find('"') {
                if q2 > 0 {
                    add(&mut res, files_at(dir, &plain_rest[..q2], true, files, tracked), at);
                    continue;
                }
            }
        }
        if let Some(concat_rest) = arg.strip_prefix("concat!(") {
            let ct = concat_rest.trim_start();
            if let Some(s) = ct.strip_prefix('"') {
                if let Some(q2) = s.find('"') {
                    if q2 > 0 {
                        add(&mut res, files_at(dir, &s[..q2], false, files, tracked), at);
                        continue;
                    }
                }
            }
            if concat_rest.starts_with("env!(\"OUT_DIR\")") {
                continue;
            }
        }
        if basename(rel) != "build.rs" {
            let full_len = at + 7 + suf.len() + 1;
            let _ = full_len;
            res.unread
                .push(format!("{} include{suf}!({arg}", line_of(rel, text, at)));
        }
    }

    // 2. #[path = "..."]
    let mut pos = 0;
    while let Some(rel_idx) = code[pos..].find("#[path") {
        let at = pos + rel_idx;
        pos = at + 6;
        let rest = code[at + 6..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let Some(q2) = rest.find('"') else {
            continue;
        };
        if rest[q2 + 1..].starts_with(']') && q2 > 0 {
            add(&mut res, files_at(dir, &rest[..q2], true, files, tracked), at);
        }
    }

    // 3. Unhandled embed macros (split with concat! so self-scan never flags these string literals)
    const UNHANDLED: [&str; 3] = [
        concat!("Rust", "Embed"),
        concat!("include", "_dir::"),
        concat!("gl", "ob!("),
    ];
    for needle in UNHANDLED {
        let mut p = 0;
        while let Some(rel_idx) = code[p..].find(needle) {
            let at = p + rel_idx;
            p = at + needle.len();
            if needle == concat!("gl", "ob!(") && at > 0 && is_word_byte(bytes[at - 1]) {
                continue;
            }
            res.unread.push(format!("{} {needle}", line_of(rel, text, at)));
        }
    }
    let mut p = 0;
    let folder_attr = concat!("#[fol", "der");
    while let Some(rel_idx) = code[p..].find(folder_attr) {
        let at = p + rel_idx;
        p = at + folder_attr.len();
        if code[at + folder_attr.len()..].trim_start().starts_with('=') {
            res.unread.push(format!("{} {folder_attr} =", line_of(rel, text, at)));
        }
    }

    // 4. CARGO_MANIFEST_DIR")).join("../...") inside tests
    let mut p = 0;
    const CMD: &str = "CARGO_MANIFEST_DIR\"))";
    while let Some(rel_idx) = code[p..].find(CMD) {
        let at = p + rel_idx;
        p = at + CMD.len();
        if !in_tests(at) {
            continue;
        }
        let rest = code[at + CMD.len()..].trim_start();
        let Some(rest) = rest.strip_prefix(".join(\"") else {
            continue;
        };
        let Some(q2) = rest.find('"') else {
            continue;
        };
        let lit = &rest[..q2];
        if lit.starts_with("../") && rest[q2 + 1..].starts_with(')') {
            if let Some(crate_dir) = crate_root_of(rel) {
                let by = line_of(rel, text, at);
                for file in files_at(crate_dir, lit, true, files, tracked) {
                    res.found.push(TakenFile {
                        file,
                        by: by.clone(),
                        tests: true,
                    });
                }
            }
        }
    }

    // 5. build.rs: chains of .join("...") or quoted string literals naming tracked files
    if basename(rel) == "build.rs" {
        let mut i = 0;
        while i < code.len() {
            if code[i..].starts_with(".join(\"") {
                let start = i;
                let mut parts = Vec::new();
                while let Some(rest) = code[i..].strip_prefix(".join(\"") {
                    let Some(q2) = rest.find('"') else {
                        break;
                    };
                    if rest[q2 + 1..].starts_with(')') {
                        parts.push(&rest[..q2]);
                        i += ".join(\"".len() + q2 + 2;
                    } else {
                        break;
                    }
                }
                if !parts.is_empty() {
                    let joined = parts.join("/");
                    if let Some(at_path) = normalize_rel(&joined) {
                        if tracked.contains(at_path.as_str()) {
                            res.found.push(TakenFile {
                                file: at_path,
                                by: line_of(rel, text, start),
                                tests: false,
                            });
                        }
                    }
                    continue;
                }
            }
            if bytes[i] == b'"' {
                let start = i;
                let rest = &code[i + 1..];
                if let Some(end) = rest.find(['"', '\n']) {
                    if rest.as_bytes()[end] == b'"' {
                        let lit = &rest[..end];
                        if !lit.is_empty() {
                            if let Some(at_path) = normalize_rel(lit) {
                                if tracked.contains(at_path.as_str()) {
                                    res.found.push(TakenFile {
                                        file: at_path,
                                        by: line_of(rel, text, start),
                                        tests: false,
                                    });
                                }
                            }
                        }
                        i = i + 1 + end + 1;
                        continue;
                    }
                }
            }
            i += 1;
        }
    }

    res
}

fn crate_root_of(rel: &str) -> Option<&str> {
    if rel.starts_with("gpui/app/") {
        return Some("gpui/app");
    }
    let rest = rel.strip_prefix("gpui/crates/")?;
    let slash = rest.find('/')?;
    Some(&rel[.."gpui/crates/".len() + slash])
}

struct RustScan {
    files: Vec<String>,
    all: Vec<TakenFile>,
    unread: Vec<String>,
}

fn scan_rust(repo: &dyn Repo, rule: &'static str) -> Result<RustScan, Vec<Problem>> {
    let files = repo.tracked_files().map_err(|e| vec![Problem::new(rule, ".", e)])?;
    let tracked: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let mut all = Vec::new();
    let mut unread = Vec::new();
    let mut errs = Vec::new();
    for f in &files {
        if !(f.starts_with("gpui/app/") || f.starts_with("gpui/crates/")) || !f.ends_with(".rs") {
            continue;
        }
        match repo.read_lf(f) {
            Ok(text) => {
                let r = taken(f, &text, &files, &tracked);
                all.extend(r.found);
                unread.extend(r.unread);
            }
            Err(e) => errs.push(Problem::new(rule, f, e)),
        }
    }
    if errs.is_empty() {
        Ok(RustScan { files, all, unread })
    } else {
        Err(errs)
    }
}

fn readable_includes(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/readable-includes";
    let RustScan { all, unread, .. } = match scan_rust(repo, ID) {
        Ok(v) => v,
        Err(p) => return p,
    };
    let in_program: Vec<&TakenFile> = all.iter().filter(|t| !t.tests).collect();
    let mut out = Vec::new();
    for u in unread {
        out.push(Problem::new(
            ID,
            "gpui/crates/mm-ci/src/repo_check/program_inputs.rs",
            format!("unrecognized include form: {u}"),
        ));
    }
    for expected in [
        "package.json",
        "CHANGELOG.md",
        "CHANGELOG.ru.md",
        "build/icon.ico",
        "build/icon.png",
        "gpui/app/assets/themes.css",
    ] {
        if !in_program.iter().any(|t| t.file == expected) {
            out.push(Problem::new(
                ID,
                expected,
                format!("{expected} is built into the program, but the scanner did not see it"),
            ));
        }
    }
    let effects = in_program
        .iter()
        .filter(|t| t.file.starts_with("gpui/app/assets/effects/"))
        .count();
    if effects <= 10 {
        out.push(Problem::new(
            ID,
            "gpui/app/assets/effects/",
            format!("expected > 10 effect images built into the program, saw {effects}"),
        ));
    }
    out
}

fn program_cache_keys(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/program-cache-keys";
    let keys = match parse_hash_keys(repo, ID) {
        Ok(k) => k,
        Err(p) => return p,
    };
    let RustScan { files, all, .. } = match scan_rust(repo, ID) {
        Ok(v) => v,
        Err(p) => return p,
    };
    let program_keys: Vec<&CacheKey> = keys.iter().filter(|k| k.name.starts_with("mm-gpui-")).collect();
    let mut out = Vec::new();
    if program_keys.len() != 5 {
        out.push(Problem::new(
            ID,
            ".github/workflows/",
            format!(
                "expected 5 mm-gpui-* cache keys (Windows/Linux in gpui.yml and main-cache.yml, Macs in macos.yml), found {}",
                program_keys.len()
            ),
        ));
        if program_keys.is_empty() {
            return out;
        }
    }
    let named = |prefix: &str| -> Vec<&str> {
        program_keys
            .iter()
            .filter(|k| k.where_at.starts_with(prefix))
            .map(|k| k.name.as_str())
            .collect()
    };
    if named("main-cache.yml") != named("gpui.yml") {
        out.push(Problem::new(
            ID,
            ".github/workflows/main-cache.yml",
            format!(
                "mm-gpui key names {:?} differ from gpui.yml {:?}",
                named("main-cache.yml"),
                named("gpui.yml")
            ),
        ));
    }

    let mut wanted: Vec<TakenFile> = [
        "gpui/Cargo.toml",
        "gpui/Cargo.lock",
        "gpui/rust-toolchain.toml",
        "gpui/.cargo/config.toml",
        ".cargo/config.toml",
    ]
    .iter()
    .map(|f| TakenFile {
        file: (*f).into(),
        by: "cargo".into(),
        tests: false,
    })
    .collect();
    wanted.extend(
        files
            .iter()
            .filter(|f| f.starts_with("gpui/app/") || f.starts_with("gpui/crates/"))
            .map(|f| TakenFile {
                file: f.clone(),
                by: "the code".into(),
                tests: false,
            }),
    );
    wanted.extend(all.into_iter().filter(|t| !t.tests));

    let first_patterns = &program_keys[0].patterns;
    for k in &program_keys {
        let miss = uncovered(&k.patterns, &wanted);
        if !miss.is_empty() {
            out.push(Problem::new(
                ID,
                &k.where_at,
                format!("cache key misses inputs: {}", miss.join(", ")),
            ));
        }
        if &k.patterns != first_patterns {
            out.push(Problem::new(
                ID,
                &k.where_at,
                "cache key pattern list differs from the other mm-gpui keys",
            ));
        }
    }
    out
}

fn no_idle_patterns(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/no-idle-patterns";
    let keys = match parse_hash_keys(repo, ID) {
        Ok(k) => k,
        Err(p) => return p,
    };
    let files = match repo.tracked_files() {
        Ok(f) => f,
        Err(e) => return vec![Problem::new(ID, ".", e)],
    };
    let Some(prog) = keys.iter().find(|k| k.name.starts_with("mm-gpui-")) else {
        return vec![Problem::new(ID, ".github/workflows/", "no mm-gpui-* cache key found")];
    };
    let Some(test_k) = keys.iter().find(|k| k.name.starts_with("rust-")) else {
        return vec![Problem::new(ID, ".github/workflows/", "no rust-* cache key found")];
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for pat in prog.patterns.iter().chain(test_k.patterns.iter()) {
        if pat.contains(".cargo/") {
            continue;
        }
        if !files.iter().any(|f| covers(pat, f)) && seen.insert(pat.clone()) {
            out.push(Problem::new(
                ID,
                ".github/workflows/",
                format!("cache key pattern '{pat}' matches no tracked file"),
            ));
        }
    }
    out
}

fn test_cache_keys(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/test-cache-keys";
    let keys = match parse_hash_keys(repo, ID) {
        Ok(k) => k,
        Err(p) => return p,
    };
    let RustScan { all, .. } = match scan_rust(repo, ID) {
        Ok(v) => v,
        Err(p) => return p,
    };
    let prog_patterns = match keys.iter().find(|k| k.name.starts_with("mm-gpui-")) {
        Some(k) => &k.patterns,
        None => return vec![Problem::new(ID, ".github/workflows/", "no mm-gpui-* cache key found")],
    };
    let test_keys: Vec<&CacheKey> = keys.iter().filter(|k| k.name.starts_with("rust-")).collect();
    let mut out = Vec::new();
    let names: Vec<&str> = test_keys.iter().map(|k| k.name.as_str()).collect();
    let expected = [
        "rust-tests-linux-2",
        "rust-tests-windows-2",
        "rust-tests-macos-12",
        "rust-clippy-linux-2",
    ];
    if names != expected {
        out.push(Problem::new(
            ID,
            ".github/workflows/rust.yml",
            format!("expected rust-* cache keys {:?}, found {:?}", expected, names),
        ));
    }
    if !all.iter().any(|t| t.tests && t.file.starts_with("config/")) {
        out.push(Problem::new(
            ID,
            "gpui/crates/",
            "scanner did not see any Rust test reading config/",
        ));
    }
    for k in &test_keys {
        let miss = uncovered(&k.patterns, &all);
        if !miss.is_empty() {
            out.push(Problem::new(
                ID,
                &k.where_at,
                format!("test cache key misses inputs: {}", miss.join(", ")),
            ));
        }
        if k.patterns.len() < prog_patterns.len() || &k.patterns[..prog_patterns.len()] != prog_patterns.as_slice() {
            out.push(Problem::new(
                ID,
                &k.where_at,
                "test cache key does not start with the mm-gpui pattern list",
            ));
        }
    }
    out
}

fn no_external_path_deps(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/no-external-path-deps";
    let files = match repo.tracked_files() {
        Ok(f) => f,
        Err(e) => return vec![Problem::new(ID, ".", e)],
    };
    let mut out = Vec::new();
    for file in files {
        if !file.starts_with("gpui/") || !file.ends_with("Cargo.toml") || file.starts_with("gpui/fuzz/") {
            continue;
        }
        let text = match repo.read_lf(&file) {
            Ok(s) => s,
            Err(e) => {
                out.push(Problem::new(ID, file, e));
                continue;
            }
        };
        let bytes = text.as_bytes();
        let mut pos = 0;
        while let Some(rel) = text[pos..].find("path") {
            let at = pos + rel;
            pos = at + 4;
            if at > 0 && is_word_byte(bytes[at - 1]) {
                continue;
            }
            let rest = text[at + 4..].trim_start();
            let Some(rest) = rest.strip_prefix('=') else {
                continue;
            };
            let rest = rest.trim_start();
            let Some(rest) = rest.strip_prefix('"') else {
                continue;
            };
            let Some(q2) = rest.find('"') else {
                continue;
            };
            let target = &rest[..q2];
            let resolved = join_rel(dirname(&file), target).unwrap_or_default();
            let inside = resolved == "gpui/app"
                || resolved.starts_with("gpui/app/")
                || resolved == "gpui/crates"
                || resolved.starts_with("gpui/crates/");
            if !inside {
                out.push(Problem::new(
                    ID,
                    &file,
                    format!("path dependency \"{target}\" resolves to \"{resolved}\" outside gpui/app and gpui/crates"),
                ));
            }
        }
    }
    out
}

fn paths_blocks(text: &str) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i] == "    paths:" {
            let mut items = Vec::new();
            i += 1;
            while i < lines.len() && lines[i].starts_with("      - ") {
                let line = lines[i];
                let mut pos = 0;
                while let Some(q1) = line[pos..].find('\'') {
                    let s = pos + q1 + 1;
                    let Some(q2) = line[s..].find('\'') else {
                        break;
                    };
                    items.push(line[s..s + q2].to_string());
                    pos = s + q2 + 1;
                }
                i += 1;
            }
            if !items.is_empty() {
                blocks.push(items);
            }
            continue;
        }
        i += 1;
    }
    blocks
}

fn workflow_path_triggers(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "inputs/workflow-path-triggers";
    let keys = match parse_hash_keys(repo, ID) {
        Ok(k) => k,
        Err(p) => return p,
    };
    let Some(prog) = keys.iter().find(|k| k.name.starts_with("mm-gpui-")) else {
        return vec![Problem::new(ID, ".github/workflows/", "no mm-gpui-* cache key found")];
    };
    let Some(test_k) = keys.iter().find(|k| k.name.starts_with("rust-")) else {
        return vec![Problem::new(ID, ".github/workflows/", "no rust-* cache key found")];
    };
    let mut out = Vec::new();

    match repo.read_lf(".github/workflows/rust.yml") {
        Ok(rust_yml) => {
            let blocks = paths_blocks(&rust_yml);
            if blocks.len() != 1 {
                out.push(Problem::new(
                    ID,
                    ".github/workflows/rust.yml",
                    format!("expected 1 `paths:` block in rust.yml, found {}", blocks.len()),
                ));
            } else {
                for pat in &test_k.patterns {
                    if !blocks[0].contains(pat) {
                        out.push(Problem::new(
                            ID,
                            ".github/workflows/rust.yml",
                            format!("`paths:` trigger is missing test cache pattern '{pat}'"),
                        ));
                    }
                }
            }
        }
        Err(e) => out.push(Problem::new(ID, ".github/workflows/rust.yml", e)),
    }

    match repo.read_lf(".github/workflows/main-cache.yml") {
        Ok(main_yml) => {
            let blocks = paths_blocks(&main_yml);
            let Some(main_paths) = blocks.first() else {
                out.push(Problem::new(
                    ID,
                    ".github/workflows/main-cache.yml",
                    "missing `paths:` block in main-cache.yml",
                ));
                return out;
            };
            for pat in &prog.patterns {
                let probe = match pat.strip_suffix("**") {
                    Some(prefix) => format!("{prefix}x"),
                    None => pat.clone(),
                };
                if !main_paths.iter().any(|m| covers(m, &probe)) {
                    out.push(Problem::new(
                        ID,
                        ".github/workflows/main-cache.yml",
                        format!("`paths:` trigger does not cover program cache pattern '{pat}'"),
                    ));
                }
            }
        }
        Err(e) => out.push(Problem::new(ID, ".github/workflows/main-cache.yml", e)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn sample_files() -> Vec<String> {
        vec![
            "package.json".into(),
            "build/icon.png".into(),
            "gpui/app/src/x.rs".into(),
        ]
    }

    #[test]
    fn reader_handles_includes_comments_tests_and_rejects_unknown() {
        let files = sample_files();
        let tracked: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        let at = "gpui/app/src/x.rs";
        let names = |text: &str| -> Vec<String> {
            taken(at, text, &files, &tracked)
                .found
                .into_iter()
                .map(|t| format!("{}{}", t.file, if t.tests { " in tests" } else { "" }))
                .collect()
        };
        let inc_str = concat!("in", "clude_str!");
        let inc_bytes = concat!("in", "clude_bytes!");
        assert_eq!(
            names(&format!(r#"let a = {inc_str}("../../../package.json");"#)),
            vec!["package.json"]
        );
        assert_eq!(
            names(&format!("let a = {inc_bytes}(\n    \"../../../build/icon.png\"\n);")),
            vec!["build/icon.png"]
        );
        assert_eq!(
            names(&format!(r#"// {inc_str}("../../../package.json")"#)),
            Vec::<String>::new()
        );
        assert_eq!(
            names(&format!(
                "#[cfg(test)]\nmod tests {{\n  {inc_str}(\"../../../package.json\");\n}}"
            )),
            vec!["package.json in tests"]
        );
        assert_eq!(taken(at, &format!("{inc_str}(NAME)"), &files, &tracked).unread.len(), 1);
        assert_eq!(
            taken(at, concat!("#[derive(Rust", "Embed)]"), &files, &tracked)
                .unread
                .len(),
            1
        );
        assert_eq!(
            taken(at, &format!(r#"{inc_str}("../gone.txt")"#), &files, &tracked)
                .unread
                .len(),
            1
        );
    }

    #[test]
    fn uncovered_reports_removed_changelog() {
        let wanted = vec![TakenFile {
            file: "CHANGELOG.md".into(),
            by: "gpui/app/build.rs:12".into(),
            tests: false,
        }];
        let miss = uncovered(&["package.json".into()], &wanted);
        assert_eq!(miss, vec!["CHANGELOG.md (gpui/app/build.rs:12)"]);
    }

    #[test]
    fn no_external_path_deps_catches_escape() {
        let repo = MemRepo::new().with_file(
            "gpui/app/Cargo.toml",
            "[dependencies]\next = { path = \"../../outside\" }\n",
        );
        let probs = no_external_path_deps(&repo);
        assert_eq!(probs.len(), 1);
        assert!(probs[0].message.contains("outside"));
    }

    fn full_synthetic_repo() -> MemRepo {
        let prog_list = "'gpui/app/**', 'gpui/crates/**', 'gpui/Cargo.toml', 'gpui/Cargo.lock', 'gpui/rust-toolchain.toml', 'gpui/.cargo/config.toml', '.cargo/config.toml', 'package.json', 'CHANGELOG.md', 'CHANGELOG.ru.md', 'build/icon.ico', 'build/icon.png'";
        let test_list = format!("{prog_list}, 'config/**'");
        let mut r = MemRepo::new()
            .with_file("package.json", "{}")
            .with_file("CHANGELOG.md", "")
            .with_file("CHANGELOG.ru.md", "")
            .with_file("build/icon.ico", "")
            .with_file("build/icon.png", "")
            .with_file("config/app.json", "{}")
            .with_file("gpui/Cargo.toml", "[workspace]\n")
            .with_file("gpui/Cargo.lock", "")
            .with_file("gpui/rust-toolchain.toml", "")
            .with_file("gpui/app/assets/themes.css", "")
            .with_file(
                "gpui/app/build.rs",
                r#"const F: &[&str] = &["package.json", "CHANGELOG.md", "CHANGELOG.ru.md", "build/icon.ico", "build/icon.png"];"#,
            )
            .with_file(
                "gpui/app/src/a.rs",
                format!(
                    "let _ = {}(\"../assets/themes.css\");\nlet _ = {}(concat!(\"../assets/effects/\", \"x\"));\n",
                    concat!("in", "clude_str!"),
                    concat!("in", "clude_bytes!"),
                ),
            )
            .with_file(
                "gpui/crates/mm-core/tests/cfg.rs",
                format!(
                    "let _ = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join({:?});\n",
                    "../../../config/app.json",
                ),
            )
            .with_file(
                ".github/workflows/gpui.yml",
                format!(
                    "        key: mm-gpui-linux-${{{{ hashFiles({prog_list}) }}}}\n        key: mm-gpui-win-${{{{ hashFiles({prog_list}) }}}}\n"
                ),
            )
            .with_file(
                ".github/workflows/main-cache.yml",
                format!(
                    "on:\n  push:\n    paths:\n      - 'gpui/**'\n      - 'package.json'\n      - 'CHANGELOG.md'\n      - 'CHANGELOG.ru.md'\n      - 'build/**'\n      - '.cargo/**'\n        key: mm-gpui-linux-${{{{ hashFiles({prog_list}) }}}}\n        key: mm-gpui-win-${{{{ hashFiles({prog_list}) }}}}\n"
                ),
            )
            .with_file(
                ".github/workflows/macos.yml",
                format!(
                    "        key: mm-gpui-mac-${{{{ matrix.arch }}}}-1-${{{{ hashFiles({prog_list}) }}}}\n"
                ),
            )
            .with_file(
                ".github/workflows/rust.yml",
                format!(
                    "on:\n  pull_request:\n    paths:\n      - 'gpui/app/**'\n      - 'gpui/crates/**'\n      - 'gpui/Cargo.toml'\n      - 'gpui/Cargo.lock'\n      - 'gpui/rust-toolchain.toml'\n      - 'gpui/.cargo/config.toml'\n      - '.cargo/config.toml'\n      - 'package.json'\n      - 'CHANGELOG.md'\n      - 'CHANGELOG.ru.md'\n      - 'build/icon.ico'\n      - 'build/icon.png'\n      - 'config/**'\n        key: rust-tests-linux-2-${{{{ hashFiles({test_list}) }}}}\n        key: rust-tests-windows-2-${{{{ hashFiles({test_list}) }}}}\n        key: rust-tests-macos-12-${{{{ hashFiles({test_list}) }}}}\n        key: rust-clippy-linux-2-${{{{ hashFiles({test_list}) }}}}\n"
                ),
            );
        for i in 0..11 {
            r.set_file(&format!("gpui/app/assets/effects/e{i}.png"), "");
        }
        r
    }

    #[test]
    fn all_program_inputs_rules_pass_and_catch_breaks() {
        let mut repo = full_synthetic_repo();
        assert!(readable_includes(&repo).is_empty());
        assert!(program_cache_keys(&repo).is_empty());
        assert!(no_idle_patterns(&repo).is_empty());
        assert!(test_cache_keys(&repo).is_empty());
        assert!(workflow_path_triggers(&repo).is_empty());

        // Break readable_includes with unknown macro
        repo.set_file(
            "gpui/app/src/bad.rs",
            format!("let _ = {}(VAR);\n", concat!("in", "clude_str!")),
        );
        assert!(!readable_includes(&repo).is_empty());

        // Break program_cache_keys, no_idle_patterns, test_cache_keys, workflow_path_triggers
        let mut repo2 = full_synthetic_repo();
        let bad_yml = repo2
            .read_lf(".github/workflows/rust.yml")
            .unwrap()
            .replace("'config/**'", "'nonexistent/**'");
        repo2.set_file(".github/workflows/rust.yml", bad_yml);
        assert!(!no_idle_patterns(&repo2).is_empty());
        assert!(!test_cache_keys(&repo2).is_empty());
        assert!(workflow_path_triggers(&repo2).is_empty());

        let mut repo3 = full_synthetic_repo();
        let bad_main = repo3
            .read_lf(".github/workflows/main-cache.yml")
            .unwrap()
            .replace("      - 'CHANGELOG.md'\n", "");
        repo3.set_file(".github/workflows/main-cache.yml", bad_main);
        assert!(!workflow_path_triggers(&repo3).is_empty());

        let mut repo4 = full_synthetic_repo();
        let bad_gpui = repo4
            .read_lf(".github/workflows/gpui.yml")
            .unwrap()
            .replace(", 'CHANGELOG.md'", "");
        repo4.set_file(".github/workflows/gpui.yml", bad_gpui);
        assert!(!program_cache_keys(&repo4).is_empty());
    }
}
