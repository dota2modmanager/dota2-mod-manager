//! The window's language on the very first start, before the person has picked one: the
//! system's, where the app has it. Russian also covers the languages whose speakers usually read
//! it here; anything the app has no translation for stays English.

/// The languages a system names that get the Russian window. Ukrainian is not one of them any
/// more: it has a window of its own.
const RUSSIAN: [&str; 9] = ["ru", "be", "kk", "ky", "uz", "tg", "hy", "az", "ka"];

/// The app's language for a system's list of preferred ones ("ru-RU", "zh-Hans-CN", "pt-PT"),
/// first match wins.
pub fn ui_lang_for<S: AsRef<str>>(locales: &[S]) -> &'static str {
    for locale in locales {
        let low = locale.as_ref().to_lowercase();
        let base = low.split(['-', '_']).next().unwrap_or("");
        if RUSSIAN.contains(&base) {
            return "ru";
        }
        match base {
            "zh" => return "zh-CN",
            "en" => return "en",
            "uk" => return "uk",
            "es" => return "es",
            // the only Portuguese the app has; Portugal reads it without trouble
            "pt" => return "pt-BR",
            "pl" => return "pl",
            _ => {}
        }
    }
    "en"
}

#[cfg(test)]
mod tests {
    use super::ui_lang_for;

    #[test]
    fn a_system_language_the_app_has_is_the_window_language() {
        assert_eq!(ui_lang_for(&["uk-UA"]), "uk");
        assert_eq!(ui_lang_for(&["es-PE"]), "es");
        assert_eq!(ui_lang_for(&["pt-BR"]), "pt-BR");
        assert_eq!(ui_lang_for(&["pt_PT"]), "pt-BR");
        assert_eq!(ui_lang_for(&["pl-PL"]), "pl");
        assert_eq!(ui_lang_for(&["zh-Hans-CN"]), "zh-CN");
        assert_eq!(ui_lang_for(&["kk-KZ"]), "ru");
    }

    #[test]
    fn the_first_language_the_app_has_wins_and_the_rest_is_english() {
        assert_eq!(ui_lang_for(&["fr-FR", "pl-PL", "en-US"]), "pl");
        assert_eq!(ui_lang_for(&["fr-FR", "de-DE"]), "en");
        assert_eq!(ui_lang_for::<&str>(&[]), "en");
    }
}
