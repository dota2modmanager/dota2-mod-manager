//! Rules ported from `test/suite-integrity.test.ts`, plus the Rust floor for `repo-check` rules:
//! ensures every JS/TS test reaches an assertion, none is unconditionally skipped, no test file
//! is orphaned, and neither the JS test count nor the Rust rule count silently shrinks.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{all_rules, Problem, Repo, Rule};

/// Floor for remaining JavaScript tests in `test/`.
const MIN_JS_TESTS: usize = 120;
/// Floor for remaining JavaScript/TypeScript test files in `test/`.
const MIN_JS_TEST_FILES: usize = 12;
/// Floor for `mm-ci repo-check` rules so rules cannot quietly disappear.
const MIN_RUST_RULES: usize = 45;

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "suite/js-tests-assert",
            run: js_tests_assert,
        },
        Rule {
            id: "suite/no-unconditional-skip",
            run: no_unconditional_skip,
        },
        Rule {
            id: "suite/js-test-files",
            run: js_test_files,
        },
        Rule {
            id: "suite/rust-rule-floor",
            run: rust_rule_floor,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokKind {
    Ident(String),
    Str(String),
    Number,
    Regex,
    Punct(char),
    Arrow,
    IncDec,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: TokKind,
    line: usize,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn is_ident_cont(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn prev_allows_regex(prev: Option<&TokKind>) -> bool {
    match prev {
        None => true,
        Some(TokKind::Ident(w)) => matches!(
            w.as_str(),
            "return"
                | "case"
                | "throw"
                | "typeof"
                | "void"
                | "delete"
                | "in"
                | "of"
                | "instanceof"
                | "new"
                | "else"
                | "do"
                | "yield"
                | "await"
        ),
        Some(TokKind::Punct(c)) => !matches!(c, ')' | ']'),
        Some(TokKind::Arrow) => true,
        Some(TokKind::Number | TokKind::Str(_) | TokKind::Regex | TokKind::IncDec) => false,
    }
}

/// Tokenize JS/TS accurately enough to skip comments, strings, template literals (including `${}`),
/// and regex literals without being fooled by brackets or quotes inside them.
fn tokenize(src: &str) -> Vec<Tok> {
    let chars: Vec<char> = src.chars().collect();
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut tpl_brace_stack: Vec<usize> = Vec::new();
    let mut brace_depth = 0usize;

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Block comment
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        // String literal
        if c == '\'' || c == '"' {
            let start_line = line;
            let q = c;
            i += 1;
            let mut val = String::new();
            while i < chars.len() && chars[i] != q {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    if chars[i + 1] == '\n' {
                        line += 1;
                    } else {
                        val.push(chars[i + 1]);
                    }
                    i += 2;
                    continue;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                val.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Str(val),
                line: start_line,
            });
            continue;
        }
        // Template literal start or continuation after closing `}` of `${...}`
        if c == '`' || (c == '}' && tpl_brace_stack.last() == Some(&brace_depth)) {
            let start_line = line;
            let resuming = c == '}';
            if resuming {
                tpl_brace_stack.pop();
            }
            i += 1;
            let mut val = String::new();
            let mut had_sub = resuming;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    if chars[i + 1] == '\n' {
                        line += 1;
                    } else {
                        val.push(chars[i + 1]);
                    }
                    i += 2;
                    continue;
                }
                if chars[i] == '`' {
                    i += 1;
                    break;
                }
                if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                    had_sub = true;
                    tpl_brace_stack.push(brace_depth);
                    i += 2;
                    break;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                val.push(chars[i]);
                i += 1;
            }
            if !had_sub {
                out.push(Tok {
                    kind: TokKind::Str(val),
                    line: start_line,
                });
            } else if !resuming {
                out.push(Tok {
                    kind: TokKind::Punct(';'),
                    line: start_line,
                });
            }
            continue;
        }
        // Regex literal
        if c == '/' && prev_allows_regex(out.last().map(|t| &t.kind)) {
            let start_line = line;
            i += 1;
            let mut in_class = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if ch == '[' {
                    in_class = true;
                } else if ch == ']' {
                    in_class = false;
                } else if ch == '/' && !in_class {
                    i += 1;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    break;
                } else if ch == '\n' {
                    break;
                }
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Regex,
                line: start_line,
            });
            continue;
        }
        // Numbers
        if c.is_ascii_digit() {
            let start_line = line;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '.' | '_')) {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Number,
                line: start_line,
            });
            continue;
        }
        // Identifiers
        if is_ident_start(c) {
            let start_line = line;
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_cont(chars[i]) {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            out.push(Tok {
                kind: TokKind::Ident(ident),
                line: start_line,
            });
            continue;
        }
        // Multi-char operators relevant to grammar
        if c == '=' && chars.get(i + 1) == Some(&'>') {
            out.push(Tok {
                kind: TokKind::Arrow,
                line,
            });
            i += 2;
            continue;
        }
        if (c == '+' && chars.get(i + 1) == Some(&'+')) || (c == '-' && chars.get(i + 1) == Some(&'-')) {
            out.push(Tok {
                kind: TokKind::IncDec,
                line,
            });
            i += 2;
            continue;
        }
        if c == '{' {
            brace_depth += 1;
        } else if c == '}' {
            brace_depth = brace_depth.saturating_sub(1);
        }
        out.push(Tok {
            kind: TokKind::Punct(c),
            line,
        });
        i += 1;
    }
    out
}

fn find_matching(toks: &[Tok], open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(open_idx) {
        match t.kind {
            TokKind::Punct(c) if c == open => depth += 1,
            TokKind::Punct(c) if c == close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

/// Skip an optional TypeScript type annotation starting at `:` until `=>`, `{`, `=`, `,`, `;`, or `)`.
fn skip_ts_return_type(toks: &[Tok], mut i: usize) -> usize {
    if !matches!(toks.get(i).map(|t| &t.kind), Some(TokKind::Punct(':'))) {
        return i;
    }
    i += 1;
    let mut depth = 0usize;
    let mut angle = 0usize;
    while i < toks.len() {
        match toks[i].kind {
            TokKind::Punct('(' | '[' | '{') => depth += 1,
            TokKind::Punct(')' | ']' | '}') => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            TokKind::Punct('<') if depth == 0 => angle += 1,
            TokKind::Punct('>') if depth == 0 && angle > 0 => angle -= 1,
            TokKind::Arrow | TokKind::Punct('=' | ';' | ',') if depth == 0 && angle == 0 => break,
            _ => {}
        }
        // In `function f(): RetType {`, `{` starts the body when preceded by ident/]/`/`>`/`}`
        if depth == 0 && angle == 0 && matches!(toks.get(i + 1).map(|t| &t.kind), Some(TokKind::Punct('{'))) {
            let is_brace_type = matches!(toks[i].kind, TokKind::Punct(':' | '|' | '&'));
            if !is_brace_type {
                return i + 1;
            }
        }
        i += 1;
    }
    i
}

/// Skip optional TS generic `<...>` right before `(`.
fn skip_ts_generics(toks: &[Tok], i: usize) -> usize {
    if !matches!(toks.get(i).map(|t| &t.kind), Some(TokKind::Punct('<'))) {
        return i;
    }
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(i) {
        match t.kind {
            TokKind::Punct('<') => depth += 1,
            TokKind::Punct('>') => {
                depth -= 1;
                if depth == 0 {
                    return idx + 1;
                }
            }
            TokKind::Punct(';' | '{' | '}') => return i,
            _ => {}
        }
    }
    i
}

/// Range of an expression body (after `=>` when not a `{...}` block), stopping at top-level `;`, `,`, `)`, `]`, `}`.
fn expr_end(toks: &[Tok], start: usize) -> usize {
    let mut p = 0usize;
    let mut b = 0usize;
    let mut s = 0usize;
    let mut i = start;
    while i < toks.len() {
        match toks[i].kind {
            TokKind::Punct('(') => p += 1,
            TokKind::Punct(')') => {
                if p == 0 {
                    return i;
                }
                p -= 1;
            }
            TokKind::Punct('{') => b += 1,
            TokKind::Punct('}') => {
                if b == 0 {
                    return i;
                }
                b -= 1;
            }
            TokKind::Punct('[') => s += 1,
            TokKind::Punct(']') => {
                if s == 0 {
                    return i;
                }
                s -= 1;
            }
            TokKind::Punct(';' | ',') if p == 0 && b == 0 && s == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// Collect named functions (`function f(...) { ... }`, `const f = (...) => ...`, `const f = function(...) { ... }`).
fn named_functions(toks: &[Tok]) -> BTreeMap<String, (usize, usize)> {
    let mut out = BTreeMap::new();
    let mut i = 0;
    while i < toks.len() {
        // function name(...) { ... }
        if matches!(&toks[i].kind, TokKind::Ident(w) if w == "function")
            && !matches!(toks.get(i.wrapping_sub(1)).map(|t| &t.kind), Some(TokKind::Punct('.')))
        {
            let mut j = i + 1;
            if matches!(toks.get(j).map(|t| &t.kind), Some(TokKind::Punct('*'))) {
                j += 1;
            }
            if let Some(TokKind::Ident(name)) = toks.get(j).map(|t| &t.kind) {
                let p_open = skip_ts_generics(toks, j + 1);
                if matches!(toks.get(p_open).map(|t| &t.kind), Some(TokKind::Punct('('))) {
                    if let Some(p_close) = find_matching(toks, p_open, '(', ')') {
                        let b_open = skip_ts_return_type(toks, p_close + 1);
                        if matches!(toks.get(b_open).map(|t| &t.kind), Some(TokKind::Punct('{'))) {
                            if let Some(b_close) = find_matching(toks, b_open, '{', '}') {
                                out.insert(name.clone(), (b_open, b_close + 1));
                            }
                        }
                    }
                }
            }
        }

        // const/let/var name [: Type] = [async] (...) => body  |  [async] x => body  |  [async] function(...) { ... }
        if matches!(&toks[i].kind, TokKind::Ident(w) if matches!(w.as_str(), "const" | "let" | "var"))
            && !matches!(toks.get(i.wrapping_sub(1)).map(|t| &t.kind), Some(TokKind::Punct('.')))
        {
            if let Some(TokKind::Ident(name)) = toks.get(i + 1).map(|t| &t.kind) {
                let mut eq = skip_ts_return_type(toks, i + 2);
                if matches!(toks.get(eq).map(|t| &t.kind), Some(TokKind::Punct('='))) {
                    eq += 1;
                    if matches!(toks.get(eq).map(|t| &t.kind), Some(TokKind::Ident(w)) if w == "async") {
                        eq += 1;
                    }
                    let init_start = eq;
                    if matches!(toks.get(eq).map(|t| &t.kind), Some(TokKind::Ident(w)) if w == "function") {
                        let mut k = eq + 1;
                        if matches!(toks.get(k).map(|t| &t.kind), Some(TokKind::Punct('*'))) {
                            k += 1;
                        }
                        if matches!(toks.get(k).map(|t| &t.kind), Some(TokKind::Ident(_))) {
                            k += 1;
                        }
                        k = skip_ts_generics(toks, k);
                        if matches!(toks.get(k).map(|t| &t.kind), Some(TokKind::Punct('('))) {
                            if let Some(pc) = find_matching(toks, k, '(', ')') {
                                let bo = skip_ts_return_type(toks, pc + 1);
                                if matches!(toks.get(bo).map(|t| &t.kind), Some(TokKind::Punct('{'))) {
                                    if let Some(bc) = find_matching(toks, bo, '{', '}') {
                                        out.insert(name.clone(), (init_start, bc + 1));
                                    }
                                }
                            }
                        }
                    } else {
                        let k = skip_ts_generics(toks, eq);
                        let after_params = if matches!(toks.get(k).map(|t| &t.kind), Some(TokKind::Punct('('))) {
                            find_matching(toks, k, '(', ')').map(|pc| skip_ts_return_type(toks, pc + 1))
                        } else if matches!(toks.get(k).map(|t| &t.kind), Some(TokKind::Ident(_))) {
                            Some(k + 1)
                        } else {
                            None
                        };
                        if let Some(arrow) = after_params {
                            if matches!(toks.get(arrow).map(|t| &t.kind), Some(TokKind::Arrow)) {
                                let body_start = arrow + 1;
                                let body_end =
                                    if matches!(toks.get(body_start).map(|t| &t.kind), Some(TokKind::Punct('{'))) {
                                        find_matching(toks, body_start, '{', '}')
                                            .map(|bc| bc + 1)
                                            .unwrap_or(toks.len())
                                    } else {
                                        expr_end(toks, body_start)
                                    };
                                out.insert(name.clone(), (init_start, body_end));
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// Dotted identifier chain immediately ending before `(` at `paren_idx`.
fn callee_before(toks: &[Tok], paren_idx: usize) -> Option<(String, usize)> {
    if paren_idx == 0 {
        return None;
    }
    let mut start = paren_idx - 1;
    let TokKind::Ident(_) = &toks[start].kind else {
        return None;
    };
    while start >= 2
        && matches!(toks[start - 1].kind, TokKind::Punct('.'))
        && matches!(toks[start - 2].kind, TokKind::Ident(_))
    {
        start -= 2;
    }
    // Reject `function foo(` and `.foo(` after non-ident expression (e.g. `arr[0].foo(`)
    if start > 0 {
        if matches!(&toks[start - 1].kind, TokKind::Ident(w) if w == "function") {
            return None;
        }
        if matches!(toks[start - 1].kind, TokKind::Punct('.')) {
            return None;
        }
    }
    let mut name = String::new();
    for tok in &toks[start..paren_idx] {
        match &tok.kind {
            TokKind::Ident(w) => name.push_str(w),
            TokKind::Punct('.') => name.push('.'),
            _ => return None,
        }
    }
    Some((name, start))
}

fn is_assertion_callee(callee: &str) -> bool {
    let parts: Vec<&str> = callee.split('.').collect();
    if parts.len() == 2 && parts[1] == "plan" {
        return true;
    }
    parts.first().copied() == Some("assert") || parts.get(1).copied() == Some("assert")
}

fn is_left_out_callee(callee: &str) -> bool {
    matches!(
        callee,
        "test.skip"
            | "test.todo"
            | "test.only"
            | "it.skip"
            | "it.todo"
            | "it.only"
            | "describe.skip"
            | "describe.todo"
            | "describe.only"
            | "suite.skip"
            | "suite.todo"
            | "suite.only"
    )
}

fn reaches_assertion(toks: &[Tok], range: (usize, usize), asserting: &BTreeSet<String>) -> bool {
    for idx in range.0..range.1.min(toks.len()) {
        if !matches!(toks[idx].kind, TokKind::Punct('(')) {
            continue;
        }
        let Some((callee, _)) = callee_before(toks, idx) else {
            continue;
        };
        if is_assertion_callee(&callee) || (!callee.contains('.') && asserting.contains(&callee)) {
            return true;
        }
    }
    false
}

fn asserting_names(
    toks: &[Tok],
    functions: &BTreeMap<String, (usize, usize)>,
    known: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut asserting = known.clone();
    loop {
        let mut grew = false;
        for (name, &range) in functions {
            if !asserting.contains(name) && reaches_assertion(toks, range, &asserting) {
                asserting.insert(name.clone());
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    asserting
}

fn split_args(toks: &[Tok], open_paren: usize, close_paren: usize) -> Vec<(usize, usize)> {
    let mut args = Vec::new();
    let mut start = open_paren + 1;
    let (mut p, mut b, mut s) = (0usize, 0usize, 0usize);
    for (idx, tok) in toks.iter().enumerate().take(close_paren).skip(open_paren + 1) {
        match tok.kind {
            TokKind::Punct('(') => p += 1,
            TokKind::Punct(')') => p = p.saturating_sub(1),
            TokKind::Punct('{') => b += 1,
            TokKind::Punct('}') => b = b.saturating_sub(1),
            TokKind::Punct('[') => s += 1,
            TokKind::Punct(']') => s = s.saturating_sub(1),
            TokKind::Punct(',') if p == 0 && b == 0 && s == 0 => {
                if start < idx {
                    args.push((start, idx));
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < close_paren {
        args.push((start, close_paren));
    }
    args
}

fn is_object_literal(toks: &[Tok], range: (usize, usize)) -> bool {
    if range.0 >= range.1 {
        return false;
    }
    if !matches!(toks[range.0].kind, TokKind::Punct('{')) {
        return false;
    }
    find_matching(toks, range.0, '{', '}') == Some(range.1 - 1)
}

fn unconditional_skip_props(toks: &[Tok], obj: (usize, usize)) -> Vec<String> {
    let mut bad = Vec::new();
    let props = split_args(toks, obj.0, obj.1 - 1);
    for (s, e) in props {
        if e - s < 3 {
            continue;
        }
        let TokKind::Ident(key) = &toks[s].kind else {
            continue;
        };
        if !matches!(key.as_str(), "skip" | "todo" | "only") {
            continue;
        }
        if !matches!(toks[s + 1].kind, TokKind::Punct(':')) {
            continue;
        }
        if e - s == 3 {
            match &toks[s + 2].kind {
                TokKind::Ident(v) if v == "true" => bad.push(format!("{key}: true")),
                TokKind::Str(v) => bad.push(format!("{key}: '{v}'")),
                _ => {}
            }
        }
    }
    bad
}

#[derive(Debug, Default)]
struct Finding {
    tests: usize,
    silent: Vec<String>,
    left_out: Vec<String>,
}

fn examine(rel: &str, src: &str, from_helpers: &BTreeSet<String>) -> Finding {
    let toks = tokenize(src);
    let funcs = named_functions(&toks);
    let asserting = asserting_names(&toks, &funcs, from_helpers);
    let mut out = Finding::default();

    for idx in 0..toks.len() {
        if !matches!(toks[idx].kind, TokKind::Punct('(')) {
            continue;
        }
        let Some((callee, callee_start)) = callee_before(&toks, idx) else {
            continue;
        };
        let where_at = format!("{rel}:{}", toks[callee_start].line);
        if is_left_out_callee(&callee) {
            out.left_out.push(format!("{where_at} {callee}"));
            continue;
        }
        if callee != "test" && callee != "it" {
            continue;
        }
        // Skip method definitions or `import test` calls? Only real calls reach `(`.
        let Some(close) = find_matching(&toks, idx, '(', ')') else {
            continue;
        };
        out.tests += 1;
        let args = split_args(&toks, idx, close);
        let name = args
            .first()
            .map(|&(s, _)| match &toks[s].kind {
                TokKind::Str(v) => v.clone(),
                TokKind::Ident(v) => v.clone(),
                _ => String::new(),
            })
            .unwrap_or_default();
        let rest = args.get(1..).unwrap_or(&[]);
        for &arg in rest {
            if is_object_literal(&toks, arg) {
                for prop in unconditional_skip_props(&toks, arg) {
                    out.left_out.push(format!("{where_at} {name}: {prop}"));
                }
            }
        }
        let body = rest.iter().copied().find(|&a| !is_object_literal(&toks, a));
        match body {
            Some(b) if reaches_assertion(&toks, b, &asserting) => {}
            _ => out.silent.push(format!("{where_at} {name}")),
        }
    }
    out
}

type FuncMap = BTreeMap<String, (usize, usize)>;

fn helper_assertions(repo: &dyn Repo, rule: &'static str) -> Result<BTreeSet<String>, Vec<Problem>> {
    if !repo.exists("test/helpers") {
        return Ok(BTreeSet::new());
    }
    let entries = repo
        .list_dir("test/helpers")
        .map_err(|e| vec![Problem::new(rule, "test/helpers", e)])?;
    let mut known = BTreeSet::new();
    let mut errs = Vec::new();
    let mut parsed: Vec<(Vec<Tok>, FuncMap)> = Vec::new();
    for e in entries {
        if e.is_dir || !(e.name.ends_with(".js") || e.name.ends_with(".ts")) {
            continue;
        }
        let rel = format!("test/helpers/{}", e.name);
        match repo.read_lf(&rel) {
            Ok(src) => {
                let toks = tokenize(&src);
                let funcs = named_functions(&toks);
                parsed.push((toks, funcs));
            }
            Err(err) => errs.push(Problem::new(rule, rel, err)),
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    // Fixed point across all helper files.
    loop {
        let before = known.len();
        for (toks, funcs) in &parsed {
            known = asserting_names(toks, funcs, &known);
        }
        if known.len() == before {
            break;
        }
    }
    Ok(known)
}

fn test_tree(repo: &dyn Repo, rule: &'static str) -> Result<Vec<String>, Problem> {
    let all = repo
        .walk("test", &["helpers", "fixtures"])
        .map_err(|e| Problem::new(rule, "test", e))?;
    Ok(all.into_iter().filter(|p| !p.ends_with('/')).collect())
}

fn is_test_filename(rel: &str) -> bool {
    let name = super::basename(rel);
    if let Some((_, ext)) = name.rsplit_once(".test.") {
        !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    } else {
        false
    }
}

fn js_tests_assert(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "suite/js-tests-assert";
    let helpers = match helper_assertions(repo, ID) {
        Ok(h) => h,
        Err(p) => return p,
    };
    let tree = match test_tree(repo, ID) {
        Ok(t) => t,
        Err(p) => return vec![p],
    };
    let mut tests = 0usize;
    let mut out = Vec::new();
    for file in tree.into_iter().filter(|f| is_test_filename(f)) {
        match repo.read_lf(&file) {
            Ok(src) => {
                let found = examine(&file, &src, &helpers);
                tests += found.tests;
                for s in found.silent {
                    out.push(Problem::new(ID, &file, format!("test reaches no assertion: {s}")));
                }
            }
            Err(e) => out.push(Problem::new(ID, file, e)),
        }
    }
    if tests <= MIN_JS_TESTS {
        out.push(Problem::new(
            ID,
            "test/",
            format!("found only {tests} JS tests (floor is > {MIN_JS_TESTS})"),
        ));
    }
    out
}

fn no_unconditional_skip(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "suite/no-unconditional-skip";
    let helpers = match helper_assertions(repo, ID) {
        Ok(h) => h,
        Err(p) => return p,
    };
    let tree = match test_tree(repo, ID) {
        Ok(t) => t,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for file in tree.into_iter().filter(|f| is_test_filename(f)) {
        match repo.read_lf(&file) {
            Ok(src) => {
                for l in examine(&file, &src, &helpers).left_out {
                    out.push(Problem::new(ID, &file, format!("unconditional skip/todo/only: {l}")));
                }
            }
            Err(e) => out.push(Problem::new(ID, file, e)),
        }
    }
    out
}

fn js_test_files(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "suite/js-test-files";
    let mut out = Vec::new();
    match repo.read_text("package.json") {
        Ok(raw) => match serde_json::from_str::<Value>(&raw) {
            Ok(pkg) => {
                let script = pkg
                    .get("scripts")
                    .and_then(|s| s.get("test"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !script.contains("\"test/**/*.test.js\"") {
                    out.push(Problem::new(
                        ID,
                        "package.json",
                        "`scripts.test` must include \"test/**/*.test.js\"",
                    ));
                }
                if !script.contains("\"test/**/*.test.ts\"") {
                    out.push(Problem::new(
                        ID,
                        "package.json",
                        "`scripts.test` must include \"test/**/*.test.ts\"",
                    ));
                }
            }
            Err(e) => out.push(Problem::new(ID, "package.json", format!("invalid JSON: {e}"))),
        },
        Err(e) => out.push(Problem::new(ID, "package.json", e)),
    }

    let helpers = match helper_assertions(repo, ID) {
        Ok(h) => h,
        Err(p) => {
            out.extend(p);
            return out;
        }
    };
    let tree = match test_tree(repo, ID) {
        Ok(t) => t,
        Err(p) => {
            out.push(p);
            return out;
        }
    };

    let test_files: Vec<&String> = tree.iter().filter(|f| is_test_filename(f)).collect();
    for f in &test_files {
        if !(f.ends_with(".test.js") || f.ends_with(".test.ts")) {
            out.push(Problem::new(
                ID,
                *f,
                "npm test runs *.test.js and *.test.ts only; this file would never run",
            ));
        }
    }
    for f in &tree {
        let code_ext = [".js", ".ts", ".mjs", ".cjs", ".tsx"]
            .iter()
            .any(|ext| f.ends_with(ext));
        if code_ext && !is_test_filename(f) && !f.contains("tsconfig") {
            out.push(Problem::new(
                ID,
                f,
                "stray file in test/ that is not *.test.* and not under helpers/ or fixtures/",
            ));
        }
    }
    for f in &test_files {
        match repo.read_lf(f) {
            Ok(src) => {
                if examine(f, &src, &helpers).tests == 0 {
                    out.push(Problem::new(ID, *f, "test file has no test() calls in it"));
                }
            }
            Err(e) => out.push(Problem::new(ID, *f, e)),
        }
    }
    if test_files.len() <= MIN_JS_TEST_FILES {
        out.push(Problem::new(
            ID,
            "test/",
            format!(
                "found only {} JS test files (floor is > {MIN_JS_TEST_FILES})",
                test_files.len()
            ),
        ));
    }
    out
}

fn rust_rule_floor(_repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "suite/rust-rule-floor";
    let rules = all_rules();
    let mut out = Vec::new();
    if rules.len() < MIN_RUST_RULES {
        out.push(Problem::new(
            ID,
            "gpui/crates/mm-ci/src/repo_check/mod.rs",
            format!(
                "only {} repo-check rules registered (floor is >= {MIN_RUST_RULES})",
                rules.len()
            ),
        ));
    }
    let mut seen = BTreeSet::new();
    for r in rules {
        if !seen.insert(r.id) {
            out.push(Problem::new(
                ID,
                "gpui/crates/mm-ci/src/repo_check/mod.rs",
                format!("duplicate repo-check rule id \"{}\"", r.id),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    #[test]
    fn scanner_catches_every_synthetic_case_from_original_ts_test() {
        let helpers: BTreeSet<String> = ["fromHelper".to_string()].into_iter().collect();
        let look = |text: &str| examine("test/synthetic.test.ts", text, &helpers);

        assert_eq!(look("test('a', () => { const x = 1; void x; });").silent.len(), 1);
        assert_eq!(
            look("const helper = () => 1;\ntest('a', () => { helper(); });")
                .silent
                .len(),
            1
        );
        assert!(
            look("function deep() { assert.ok(1); }\nconst helper = () => deep();\ntest('a', () => helper());")
                .silent
                .is_empty()
        );
        assert!(look("test('a', withJail(async () => { assert.equal(1, 1); }));")
            .silent
            .is_empty());
        assert!(look("test('a', () => fromHelper());").silent.is_empty());
        assert!(look("test('a', (t) => { t.assert.ok(true); });").silent.is_empty());
        assert!(look("test('a', () => fc.assert(fc.property(fc.nat(), () => true)));")
            .silent
            .is_empty());
        assert!(
            look(r#"test('a /(x)"', () => { const r = /[)'"]/; assert.match('x', r); });"#)
                .silent
                .is_empty()
        );
        assert_eq!(look("test.skip('a', () => assert.ok(1));").left_out.len(), 1);
        assert_eq!(look("test('a', { skip: true }, () => assert.ok(1));").left_out.len(), 1);
        assert_eq!(
            look("test('a', { skip: 'later' }, () => assert.ok(1));").left_out.len(),
            1
        );
        assert_eq!(
            look("test('a', { skip: process.platform === 'win32' }, () => assert.ok(1));")
                .left_out
                .len(),
            0
        );
        assert_eq!(look("test.only('a', () => assert.ok(1));").left_out.len(), 1);
    }

    #[test]
    fn suite_rules_catch_silent_test_skip_stray_and_floor() {
        let repo = MemRepo::new()
            .with_file(
                "package.json",
                r#"{"scripts":{"test":"node --test \"test/**/*.test.js\" \"test/**/*.test.ts\""}}"#,
            )
            .with_file("test/a.test.js", "test('silent', () => { 1 + 1; });\n")
            .with_file("test/b.test.js", "test.skip('left', () => assert.ok(1));\n")
            .with_file("test/stray.mjs", "export const x = 1;\n")
            .with_file("test/empty.test.ts", "export const y = 2;\n");

        assert!(js_tests_assert(&repo).len() >= 2); // silent + below floor
        assert_eq!(no_unconditional_skip(&repo).len(), 1);
        assert!(js_test_files(&repo).len() >= 3); // stray + empty + below floor
        assert!(rust_rule_floor(&repo).is_empty());
    }
}
