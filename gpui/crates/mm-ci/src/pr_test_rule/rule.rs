//! Pure pull-request test rule logic: a pull request that fixes something changes a test too,
//! or carries `No-Test-Because: <reason>`.

pub const FIX_LABELS: &[&str] = &["bug", "regression"];

#[derive(Debug, Clone, Default)]
pub struct JudgeInput {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub author: String,
    pub commits: Vec<String>,
    pub files: Vec<String>,
    pub rust_tests: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub ok: bool,
    pub reason: String,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

/// Matches `/\b(fix(es|ed)?|regression|broke|broken)\b/i`.
pub fn has_fix_word(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !is_word_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_word_byte(bytes[i]) {
            i += 1;
        }
        let word = &s[start..i];
        if word.eq_ignore_ascii_case("fix")
            || word.eq_ignore_ascii_case("fixes")
            || word.eq_ignore_ascii_case("fixed")
            || word.eq_ignore_ascii_case("regression")
            || word.eq_ignore_ascii_case("broke")
            || word.eq_ignore_ascii_case("broken")
        {
            return true;
        }
    }
    false
}

/// Matches `/^No-Test-Because:[ \t]*\S.*$/im` and returns the reason with the prefix and leading
/// whitespace removed.
pub fn find_trailer(text: &str) -> Option<String> {
    const PREFIX: &str = "no-test-because:";
    for line in text.split(['\n', '\r', '\u{2028}', '\u{2029}']) {
        let Some(head) = line.get(..PREFIX.len()) else {
            continue;
        };
        if !head.eq_ignore_ascii_case(PREFIX) {
            continue;
        }
        let after_colon = &line[PREFIX.len()..];
        let after_ht = after_colon.trim_start_matches([' ', '\t']);
        if let Some(first) = after_ht.chars().next() {
            if !is_js_space(first) {
                let reason = after_colon.trim_start_matches(is_js_space);
                return Some(reason.to_string());
            }
        }
    }
    None
}

/// Matches `/^gpui\/.*(\/tests\/|\/(\w+_)?tests?\.rs$)/`.
pub fn is_rust_test_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("gpui/") else {
        return false;
    };
    if rest.contains("/tests/") {
        return true;
    }
    let Some((_, name)) = rest.rsplit_once('/') else {
        return false;
    };
    if name == "test.rs" || name == "tests.rs" {
        return true;
    }
    if let Some(prefix) = name
        .strip_suffix("_test.rs")
        .or_else(|| name.strip_suffix("_tests.rs"))
    {
        return !prefix.is_empty() && prefix.bytes().all(is_word_byte);
    }
    false
}

/// The lines the new side of a `git diff -U0` adds or rewrites, numbered from 1.
pub fn changed_lines(diff: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for raw_line in diff.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some(rest) = line.strip_prefix("@@ -") else {
            continue;
        };
        let Some((old_part, after_old)) = rest.split_once(' ') else {
            continue;
        };
        if old_part.is_empty() || old_part.chars().any(is_js_space) {
            continue;
        }
        let Some(after_plus) = after_old.strip_prefix('+') else {
            continue;
        };
        let Some((new_part, _)) = after_plus.split_once(" @@") else {
            continue;
        };
        let (start_s, count_s) = match new_part.split_once(',') {
            Some((a, b)) => (a, Some(b)),
            None => (new_part, None),
        };
        if start_s.is_empty() || !start_s.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(start) = start_s.parse::<usize>() else {
            continue;
        };
        let count = match count_s {
            None => 1,
            Some(c) => {
                if c.is_empty() || !c.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let Ok(n) = c.parse::<usize>() else {
                    continue;
                };
                n
            }
        };
        for i in 0..count {
            out.push(start + i);
        }
    }
    out
}

fn cfg_test_indent(line: &str) -> Option<&str> {
    let trimmed = line.trim_start_matches(is_js_space);
    let indent = &line[..line.len() - trimmed.len()];
    if trimmed.starts_with("#[cfg(test)]") {
        return Some(indent);
    }
    if let Some(after) = trimmed.strip_prefix("#[cfg(all(test") {
        let boundary_ok = after.as_bytes().first().is_some_and(|&b| !is_word_byte(b));
        if boundary_ok && after.contains(")]") {
            return Some(indent);
        }
    }
    None
}

fn is_mod_open(line: &str) -> bool {
    let mut s = line.trim_start_matches(is_js_space);
    if let Some(after_pub) = s.strip_prefix("pub") {
        if let Some(rest) = after_pub.strip_prefix(' ') {
            s = rest;
        } else if let Some(after_lparen) = after_pub.strip_prefix('(') {
            let word_len = after_lparen
                .bytes()
                .take_while(|&b| is_word_byte(b))
                .count();
            if word_len > 0 {
                if let Some(rest) = after_lparen[word_len..].strip_prefix(") ") {
                    s = rest;
                }
            }
        }
    }
    let Some(after_mod) = s.strip_prefix("mod ") else {
        return false;
    };
    let name_len = after_mod.bytes().take_while(|&b| is_word_byte(b)).count();
    name_len > 0 && after_mod[name_len..].starts_with(" {")
}

/// Whether any of `lines` (1-indexed) is inside a `#[cfg(test)]` module, which ends at a brace
/// indented as the attribute is.
pub fn inside_rust_tests(source: &str, lines: &[usize]) -> bool {
    let text: Vec<&str> = source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut i = 0;
    while i < text.len() {
        let Some(indent) = cfg_test_indent(text[i]) else {
            i += 1;
            continue;
        };
        let mut head = i + 1;
        while head < text.len() && text[head].trim_start_matches(is_js_space).starts_with("#[") {
            head += 1;
        }
        if head >= text.len() || !is_mod_open(text[head]) {
            i += 1;
            continue;
        }
        let close = format!("{indent}}}");
        let mut end = head + 1;
        while end < text.len() && text[end] != close {
            end += 1;
        }
        if lines.iter().any(|&n| n > head + 1 && n <= end) {
            return true;
        }
        i = end + 1;
    }
    false
}

/// Decide whether a pull request obeys the fix-has-test rule.
pub fn judge(input: &JudgeInput) -> Verdict {
    if input.author == "dependabot" || input.author == "dependabot[bot]" {
        return Verdict {
            ok: true,
            reason: "a dependency update from Dependabot".into(),
        };
    }

    let labelled: Vec<&str> = input
        .labels
        .iter()
        .map(String::as_str)
        .filter(|l| FIX_LABELS.contains(l))
        .collect();
    let mut worded: Vec<&str> = Vec::new();
    if has_fix_word(&input.title) {
        worded.push(&input.title);
    }
    for msg in &input.commits {
        let subject = msg.split('\n').next().unwrap_or("");
        if has_fix_word(subject) {
            worded.push(subject);
        }
    }
    if labelled.is_empty() && worded.is_empty() {
        return Verdict {
            ok: true,
            reason: "not described as a fix".into(),
        };
    }

    let test_count = input
        .files
        .iter()
        .filter(|f| {
            f.starts_with("test/")
                || f.starts_with("site/test/")
                || is_rust_test_file(f)
                || input.rust_tests.iter().any(|r| r == *f)
        })
        .count();
    if test_count > 0 {
        let plural = if test_count == 1 { "" } else { "s" };
        return Verdict {
            ok: true,
            reason: format!("a fix, and it changes {test_count} test file{plural}"),
        };
    }

    if let Some(reason) = std::iter::once(input.body.as_str())
        .chain(input.commits.iter().map(String::as_str))
        .find_map(find_trailer)
    {
        return Verdict {
            ok: true,
            reason: format!("a fix with no test, and it says why: {reason}"),
        };
    }

    let why = if !labelled.is_empty() {
        format!("it is labelled {}", labelled.join(", "))
    } else {
        format!("\"{}\" describes a fix", worded[0])
    };
    Verdict {
        ok: false,
        reason: format!(
            "{why}, and nothing under test/ or site/test/ changed, nor any Rust test. Add the test that fails without this change, or put \"No-Test-Because: <reason>\" in a commit message or the pull request description."
        ),
    }
}
