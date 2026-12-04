//! The core's own strings: Russian is the source, and every other language is keyed by the
//! exact Russian text, with {0}, {1}... for values. A string a language has no entry for shows in
//! English, and one English lacks shows in Russian, so nothing shows empty.

use serde_json::Value;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::data;
use crate::js;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Ru,
    ZhCn,
    Uk,
    Es,
    PtBr,
    Pl,
}

impl Lang {
    /// Every language the window can be in, in the order the variants are numbered.
    pub const ALL: [Lang; 7] = [Lang::En, Lang::Ru, Lang::ZhCn, Lang::Uk, Lang::Es, Lang::PtBr, Lang::Pl];

    /// A language's code as settings.json keeps it; anything unknown is English.
    pub fn parse(s: &str) -> Lang {
        Lang::ALL.into_iter().find(|l| l.code() == s).unwrap_or(Lang::En)
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::ZhCn => "zh-CN",
            Lang::Uk => "uk",
            Lang::Es => "es",
            Lang::PtBr => "pt-BR",
            Lang::Pl => "pl",
        }
    }
    /// The name Dota gives the same language in resource/localization/*_<name>.txt. Spanish is
    /// the Latin American text ("latam"), which is who plays Dota in Spanish.
    pub fn valve(self) -> &'static str {
        match self {
            Lang::En => "english",
            Lang::Ru => "russian",
            Lang::ZhCn => "schinese",
            Lang::Uk => "ukrainian",
            Lang::Es => "latam",
            Lang::PtBr => "brazilian",
            Lang::Pl => "polish",
        }
    }
    /// This language's own table of the core's strings; None for Russian (the source) and English.
    fn table(self) -> Option<&'static data::Table> {
        match self {
            Lang::En | Lang::Ru => None,
            Lang::ZhCn => Some(data::i18n_zh_cn()),
            Lang::Uk => Some(data::i18n_uk()),
            Lang::Es => Some(data::i18n_es()),
            Lang::PtBr => Some(data::i18n_pt_br()),
            Lang::Pl => Some(data::i18n_pl()),
        }
    }
}

/// The game's name for the language of the app's code `ui` ("zh-CN" -> "schinese"), English for
/// anything unknown.
pub fn valve_language(ui: &str) -> &'static str {
    Lang::parse(ui).valve()
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    Lang::ALL.get(CURRENT.load(Ordering::Relaxed) as usize).copied().unwrap_or(Lang::En)
}

/// `{n}` in a template filled with the nth value as JavaScript's String() writes it (null: empty).
pub fn fill(tmpl: &str, values: &[Value]) -> String {
    let mut out = String::with_capacity(tmpl.len());
    let mut rest = tmpl;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after.as_bytes().get(digits) == Some(&b'}') {
            let i: usize = after[..digits].parse().unwrap_or(usize::MAX);
            if let Some(v) = values.get(i).filter(|v| !v.is_null()) {
                out.push_str(&js::string(v));
            }
            rest = &after[digits + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The string in `lang`, filled with `values`.
pub fn t_in(lang: Lang, ru: &str, values: &[Value]) -> String {
    let translated = lang.table().and_then(|t| t.get(ru)).or_else(|| data::i18n_en().get(ru));
    let tmpl = match (lang, translated) {
        (Lang::Ru, _) | (_, None) => ru,
        (_, Some(s)) => s.as_str(),
    };
    if values.is_empty() {
        tmpl.to_string()
    } else {
        fill(tmpl, values)
    }
}

/// The string in the current language.
pub fn t(ru: &str, values: &[Value]) -> String {
    t_in(lang(), ru, values)
}

#[cfg(test)]
mod tests {
    use super::{t_in, valve_language, Lang};

    #[test]
    fn every_language_reads_back_from_its_own_code() {
        for lang in Lang::ALL {
            assert_eq!(Lang::parse(lang.code()), lang);
        }
        assert_eq!(Lang::parse("de"), Lang::En);
    }

    #[test]
    fn a_language_says_its_own_words_and_english_for_what_it_lacks() {
        let ru = "Свободных слотов pakNN не осталось (30-99 заняты)";
        for lang in [Lang::Uk, Lang::Es, Lang::PtBr, Lang::Pl] {
            let text = t_in(lang, ru, &[]);
            assert_ne!(text, ru, "{lang:?} shows Russian");
            assert_ne!(text, t_in(Lang::En, ru, &[]), "{lang:?} shows English");
        }
        assert_eq!(t_in(Lang::Pl, "a string nobody has", &[]), "a string nobody has");
    }

    #[test]
    fn the_game_text_for_each_language_is_the_one_dota_ships() {
        assert_eq!(valve_language("es"), "latam");
        assert_eq!(valve_language("pt-BR"), "brazilian");
        assert_eq!(valve_language("uk"), "ukrainian");
        assert_eq!(valve_language("pl"), "polish");
        assert_eq!(valve_language("zh-CN"), "schinese");
        assert_eq!(valve_language("??"), "english");
    }
}
