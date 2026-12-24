//! The window's words. Russian is the source, written in the code as `L!("…")`, and the other
//! languages are keyed by the exact Russian text, `{0}`, `{1}` standing for values; a word with no
//! Chinese is shown in English, and with no English in Russian.
//!
//! The tables are edited by hand: `en` and `zh`, one line a text, and `enPlural`, `zhPlural` for
//! `plural`, keyed by its last form. Both files hold the same kind of lines. assets/i18n.json came
//! with the app's first window; a new text goes into assets/i18n-own.json, which wins where both
//! have it. Changing a Russian text in the code means changing its key too: the test below reads
//! the code and names every text a table lacks.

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
    #[cfg(feature = "ui-live")]
    if let Some(now) = crate::ui_live::word(ru) {
        return now;
    }
    let t = &*TABLES;
    match lang() {
        Lang::Ru => ru.to_string(),
        Lang::En => t.en.get(ru).cloned().unwrap_or_else(|| ru.to_string()),
        Lang::Zh => t.zh.get(ru).or_else(|| t.en.get(ru)).cloned().unwrap_or_else(|| ru.to_string()),
    }
}

/// The Russian a text of the window's language was made from: what is kept and drawn later, as a
/// field's hint is, follows a change of the language by it.
pub fn source(text: &str) -> Option<String> {
    let t = &*TABLES;
    let table = match lang() {
        Lang::Ru => return Some(text.to_string()),
        Lang::En => &t.en,
        Lang::Zh => &t.zh,
    };
    table.iter().find(|(_, said)| *said == text).map(|(ru, _)| ru.to_string())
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

/// `plural(n, one, few, many)`: Russian's three forms, English's two keyed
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

/// `L!("Каталог")`, `L!("Пак «{0}» сохранён", name)`: the text in the window's language.
#[macro_export]
macro_rules! L {
    ($s:expr) => { $crate::i18n::tr($s) };
    ($s:expr, $($v:expr),+ $(,)?) => { $crate::i18n::trf($s, &[$(&$v as &dyn std::fmt::Display),+]) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The string literal `code` starts with, and what follows it.
    fn literal(code: &str) -> Option<(String, &str)> {
        let body = code.trim_start().strip_prefix('"')?;
        let mut text = String::new();
        let mut chars = body.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '"' => return Some((text, &body[at + 1..])),
                '\\' => match chars.next()?.1 {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    // a line broken in the code: the next one's indent is not part of the text
                    '\n' => {
                        let rest = chars.as_str();
                        for _ in 0..rest.len() - rest.trim_start().len() {
                            chars.next();
                        }
                    }
                    'u' => {
                        let hex: String =
                            chars.by_ref().map(|(_, c)| c).take_while(|c| *c != '}').filter(|c| *c != '{').collect();
                        text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    other => text.push(other),
                },
                _ => text.push(c),
            }
        }
        None
    }

    /// The code with its comments left out: an example in one is not a text of the window.
    fn code(path: &Path) -> String {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
    }

    /// The file a text stands in, and the text.
    type Said = Vec<(String, String)>;

    /// Every text given to `L!`, `tr` or `trf` as it stands in the code, and every last form of a `plural`.
    fn said() -> (Said, Said) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&root, &mut files);
        let (mut texts, mut plurals) = (Vec::new(), Vec::new());
        // this file says nothing itself, and these very lines would read as calls
        for file in files.into_iter().filter(|f| !f.ends_with("i18n.rs")) {
            let code = code(&file);
            let name = file.strip_prefix(&root).unwrap().display().to_string();
            for call in ["L!(", "tr(", "trf("] {
                for (at, _) in code.match_indices(call) {
                    let whole = !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                    if let Some((text, _)) = literal(&code[at + call.len()..]).filter(|_| whole) {
                        texts.push((name.clone(), text));
                    }
                }
            }
            for (at, _) in code.match_indices("plural(") {
                // the forms are the three literals in a row, after the number
                let rest = &code[at..];
                let Some(first) = rest.find('"').filter(|q| !rest[..*q].contains([';', '{'])) else { continue };
                let forms = literal(&rest[first..])
                    .and_then(|(_, rest)| literal(rest.trim_start().strip_prefix(',')?))
                    .and_then(|(_, rest)| literal(rest.trim_start().strip_prefix(',')?));
                if let Some((many, _)) = forms {
                    plurals.push((name.clone(), many));
                }
            }
        }
        (texts, plurals)
    }

    #[test]
    fn every_text_in_the_code_has_its_english_and_chinese() {
        let t = &*TABLES;
        let (texts, plurals) = said();
        // the reading of the code still finds them
        assert!(texts.len() > 2000 && plurals.len() > 10, "{} texts, {} plurals", texts.len(), plurals.len());
        let mut missing = std::collections::BTreeSet::new();
        for (file, ru) in &texts {
            for lang in ["en", "zh"] {
                if !table_has(lang, ru) {
                    missing.insert(format!("{lang} {file}: {ru}"));
                }
            }
        }
        for (file, many) in &plurals {
            if !t.en_plural.contains_key(many) {
                missing.insert(format!("enPlural {file}: {many}"));
            }
            if !t.zh_plural.contains_key(many) {
                missing.insert(format!("zhPlural {file}: {many}"));
            }
        }
        let missing: Vec<_> = missing.into_iter().collect();
        assert!(missing.is_empty(), "add to app/assets/i18n-own.json:\n{}", missing.join("\n"));
    }

    #[test]
    fn a_translation_takes_the_values_its_russian_does() {
        let t = &*TABLES;
        let values = |s: &str| (0..10).filter(|i| s.contains(&format!("{{{i}}}"))).collect::<Vec<_>>();
        for (ru, said) in t.en.iter().chain(&t.zh) {
            assert_eq!(values(ru), values(said), "{ru} => {said}");
        }
    }
}
