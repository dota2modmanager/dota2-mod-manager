//! Human-looking keyboard slips for Jean Claude's casual chat messages.
//!
//! Ported from `tools/jean-claude/typo.mjs`. One slip at most per message, only in plain Cyrillic
//! words (length >= 4), never in links, code, mentions or numbers.

use std::collections::HashMap;
use std::sync::OnceLock;

const ROWS: [&str; 3] = ["йцукенгшщзхъ", "фывапролджэ", "ячсмитьбю"];

fn near_map() -> &'static HashMap<char, Vec<char>> {
    static NEAR: OnceLock<HashMap<char, Vec<char>>> = OnceLock::new();
    NEAR.get_or_init(|| {
        let mut pos: Vec<(char, f64, f64)> = Vec::new();
        for (r, row) in ROWS.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                pos.push((ch, r as f64, c as f64 + r as f64 * 0.5));
            }
        }
        let mut near = HashMap::new();
        for &(a, ra, ca) in &pos {
            let neighbors: Vec<char> = pos
                .iter()
                .filter(|&&(b, rb, cb)| b != a && (ra - rb).abs() <= 1.0 && (ca - cb).abs() <= 1.0)
                .map(|&(b, _, _)| b)
                .collect();
            near.insert(a, neighbors);
        }
        near
    })
}

fn is_cyrillic_word_char(c: char) -> bool {
    matches!(c, 'а'..='я' | 'ё' | 'А'..='Я' | 'Ё')
}

fn is_blocked_before(c: char) -> bool {
    mm_core::js::is_word(c) || matches!(c, '@' | '<' | ':' | '/' | '.' | '#' | '-')
}

fn is_blocked_after(c: char) -> bool {
    mm_core::js::is_word(c) || matches!(c, '>' | '/' | '.' | '-')
}

/// Find `(byte_start, byte_end)` spans matching `/(?<![\w@<:/.#-])[а-яё]{4,}(?![\w>/.-])/gi`.
fn find_candidate_words(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_cyrillic_word_char(chars[i].1) {
            i += 1;
            continue;
        }
        let start_i = i;
        while i < chars.len() && is_cyrillic_word_char(chars[i].1) {
            i += 1;
        }
        let end_i = i;
        if end_i - start_i < 4 {
            continue;
        }
        if start_i > 0 && is_blocked_before(chars[start_i - 1].1) {
            continue;
        }
        if end_i < chars.len() && is_blocked_after(chars[end_i].1) {
            continue;
        }
        let byte_start = chars[start_i].0;
        let byte_end = if end_i < chars.len() {
            chars[end_i].0
        } else {
            text.len()
        };
        out.push((byte_start, byte_end));
    }
    out
}

fn pick_index(len: usize, rnd: &mut dyn FnMut() -> f64) -> usize {
    ((rnd() * len as f64).floor() as usize).min(len.saturating_sub(1))
}

fn mangle(word: &str, rnd: &mut dyn FnMut() -> f64) -> String {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 2 {
        return word.to_string();
    }
    // keep the first letter: people rarely miss it
    let i = 1 + pick_index(chars.len() - 1, rnd);
    let ch = chars[i].to_lowercase().next().unwrap_or(chars[i]);
    let kind = rnd();
    let near = near_map();
    let mut out = String::with_capacity(word.len() + 4);
    if kind < 0.55 {
        if let Some(list) = near.get(&ch).filter(|v| !v.is_empty()) {
            for &c in &chars[..i] {
                out.push(c);
            }
            out.push(list[pick_index(list.len(), rnd)]);
            for &c in &chars[i + 1..] {
                out.push(c);
            }
            return out;
        }
    }
    if kind < 0.75 && i < chars.len() - 1 {
        for &c in &chars[..i] {
            out.push(c);
        }
        out.push(chars[i + 1]);
        out.push(chars[i]);
        for &c in &chars[i + 2..] {
            out.push(c);
        }
        return out;
    }
    if kind < 0.9 {
        for &c in &chars[..i] {
            out.push(c);
        }
        for &c in &chars[i + 1..] {
            out.push(c);
        }
        return out;
    }
    for &c in &chars[..i] {
        out.push(c);
    }
    out.push(chars[i]);
    for &c in &chars[i..] {
        out.push(c);
    }
    out
}

/// Introduce at most one Russian keyboard typo with probability `rate`.
pub fn slip(text: &str, rate: f64, rnd: &mut dyn FnMut() -> f64) -> String {
    if rnd() >= rate {
        return text.to_string();
    }
    if text.contains('`') {
        return text.to_string();
    }
    let words = find_candidate_words(text);
    if words.is_empty() {
        return text.to_string();
    }
    let (start, end) = words[pick_index(words.len(), rnd)];
    format!("{}{}{}", &text[..start], mangle(&text[start..end], rnd), &text[end..])
}

/// Random float in `[0.0, 1.0)` backed by `getrandom`.
pub fn random_f64() -> f64 {
    let mut buf = [0u8; 8];
    let _ = getrandom::fill(&mut buf);
    let bits = u64::from_le_bytes(buf) >> 11;
    (bits as f64) * (1.0 / ((1u64 << 53) as f64))
}
