//! The window's words: renderer/i18n.js. Russian is the source, as there, and the other languages
//! are keyed by the exact Russian text, `{0}`, `{1}` standing for values; a word with no
//! translation stays Russian, which is what the web window shows too. The tables are the web
//! renderer's own, written out by gpui/tools/i18n.mjs; what only this window says is in
//! assets/i18n-own.json.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;

use serde_json::Value;

struct Tables {
    en: HashMap<String, String>,
    en_plural: HashMap<String, (String, String)>,
    zh: HashMap<String, String>,
    zh_plural: HashMap<String, String>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let v: Value = serde_json::from_str(include_str!("../assets/i18n.json")).unwrap_or(Value::Null);
    let own: Value = serde_json::from_str(include_str!("../assets/i18n-own.json")).unwrap_or(Value::Null);
    let map = |k: &str| -> HashMap<String, String> {
        let words = [&v[k], &own[k]].into_iter().filter_map(Value::as_object).flatten();
        words.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
    };
    let en_plural = v["enPlural"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.clone(), (v[0].as_str()?.to_string(), v[1].as_str()?.to_string()))))
                .collect()
        })
        .unwrap_or_default();
    Tables { en: map("en"), en_plural, zh: map("zh"), zh_plural: map("zhPlural") }
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ru,
    En,
    Zh,
}

static LANG: AtomicU8 = AtomicU8::new(1);

/// The language settings.json keeps in `uiLang`; one the window does not know is English.
pub fn set_lang(code: &str) {
    LANG.store(
        match code {
            "ru" => 0,
            "zh-CN" => 2,
            _ => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        0 => Lang::Ru,
        2 => Lang::Zh,
        _ => Lang::En,
    }
}

/// `tr(s)`: the text in the window's language, or the Russian when it has none.
pub fn tr(ru: &str) -> String {
    let t = &*TABLES;
    match lang() {
        Lang::Ru => ru.to_string(),
        Lang::En => t.en.get(ru).cloned().unwrap_or_else(|| ru.to_string()),
        Lang::Zh => t.zh.get(ru).or_else(|| t.en.get(ru)).cloned().unwrap_or_else(|| ru.to_string()),
    }
}

/// Whether the table of a language ("en", "zh") has its own text for the Russian one.
#[cfg(test)]
pub fn table_has(lang: &str, ru: &str) -> bool {
    let t = &*TABLES;
    if lang == "zh" { t.zh.contains_key(ru) } else { t.en.contains_key(ru) }
}

/// `L`…${a}…``: the template with `{0}`… filled in after it is translated.
pub fn trf(ru: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = tr(ru);
    for (i, v) in values.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &v.to_string());
    }
    out
}

/// renderer/ui/format.ts `plural(n, one, few, many)`: Russian's three forms, English's two keyed
/// by the Russian "many", Chinese's one.
pub fn plural(n: i64, one: &str, few: &str, many: &str) -> String {
    let t = &*TABLES;
    match lang() {
        Lang::Zh => t.zh_plural.get(many).cloned().unwrap_or_else(|| many.to_string()),
        Lang::En => match t.en_plural.get(many) {
            Some((one, other)) => if n == 1 { one.clone() } else { other.clone() },
            None => many.to_string(),
        },
        Lang::Ru => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && m100 != 11 {
                one.to_string()
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                few.to_string()
            } else {
                many.to_string()
            }
        }
    }
}

/// A number as the window's language groups its digits: "2 812" in Russian, "2,812" in English.
pub fn number(n: i64) -> String {
    let digits = n.abs().to_string();
    let sep = if lang() == Lang::Ru { '\u{a0}' } else { ',' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `L!("Каталог")`, `L!("Пак «{0}» сохранён", name)`: the web renderer's L`…` tag.
#[macro_export]
macro_rules! L {
    ($s:expr) => { $crate::i18n::tr($s) };
    ($s:expr, $($v:expr),+ $(,)?) => { $crate::i18n::trf($s, &[$(&$v as &dyn std::fmt::Display),+]) };
}
