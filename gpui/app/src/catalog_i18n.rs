//! Catalog translations are display text. Names, style labels and guide ids kept in records
//! stay in the catalog's spelling so changing language cannot change an install or a favourite.

use std::collections::HashMap;
use std::sync::LazyLock;

type Table = HashMap<String, String>;

static NAMES: LazyLock<Table> = LazyLock::new(|| serde_json::from_str(include_str!("../assets/zh-CN-mod-names.json")).unwrap());
static GUIDES: LazyLock<Table> = LazyLock::new(|| serde_json::from_str(include_str!("../assets/zh-CN-guide-text.json")).unwrap());
static WORDS: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let mut words: Table = serde_json::from_str(include_str!("../assets/zh-CN-heroes.json")).unwrap();
    let extra: Table = serde_json::from_str(include_str!("../assets/zh-CN-catalog-words.json")).unwrap();
    words.extend(extra);
    let mut words: Vec<_> = words.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect();
    // A whole phrase wins over its words: Search Bar is a control, Black King Bar a weapon.
    words.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    words
});

/// Groups, styles, heroes and the known phrases of a newly added title. Unknown fragments stay
/// readable, and an author's name containing a known word is never split in the middle.
pub fn label(text: &str, lang: &str) -> String {
    if lang != "zh-CN" {
        return text.to_string();
    }
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        let phrase = before
            .filter(char::is_ascii_alphabetic)
            .is_none()
            .then(|| {
                WORDS.iter().find(|(word, _)| {
                    rest.get(..word.len()).is_some_and(|s| s.eq_ignore_ascii_case(word))
                        && rest[word.len()..].chars().next().is_none_or(|c| !c.is_ascii_alphabetic())
                })
            })
            .flatten();
        if let Some((word, chinese)) = phrase {
            out.push_str(chinese);
            at += word.len();
        } else if let Some((len, translated)) = edition(rest, before) {
            out.push_str(&translated);
            at += len;
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            at += c.len_utf8();
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// TI years and version labels from the previous window, after a word boundary.
fn edition(rest: &str, before: Option<char>) -> Option<(usize, String)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if before.is_some_and(word) {
        return None;
    }
    if rest.get(..2).is_some_and(|s| s.eq_ignore_ascii_case("TI")) {
        let tail = &rest[2..];
        let space = tail.len() - tail.trim_start().len();
        let digits = tail[space..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            return Some((2 + space + digits, format!("国际邀请赛 {}", &tail[space..space + digits])));
        }
        if rest.starts_with("TI") && tail.chars().next().is_none_or(|c| !word(c)) {
            return Some((2, "国际邀请赛".into()));
        }
    }
    if rest.starts_with(['v', 'V']) {
        let bytes = rest.as_bytes();
        let mut end = 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if end > 1 {
            while bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
                end += 1;
                while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                    end += 1;
                }
            }
            return Some((end, format!("第 {} 版", &rest[1..end])));
        }
    }
    None
}

/// Complete reviewed titles take priority over phrase matching.
pub fn name(text: &str, lang: &str) -> String {
    if lang == "zh-CN"
        && let Some(chinese) = NAMES.get(text)
    {
        return chinese.clone();
    }
    label(text, lang)
}

/// Exact matching leaves changed instructions in English until their translation is reviewed.
pub fn guide(text: &str, lang: &str) -> String {
    if lang == "zh-CN"
        && let Some(chinese) = GUIDES.get(text)
    {
        return chinese.clone();
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_phrases_keep_controls_distinct_from_weapons_and_authors() {
        for (source, chinese) in [
            ("Tcoaal Search Bar", "Tcoaal 搜索栏"),
            ("Noir Rose Top Bar", "Noir 玫瑰 顶部栏"),
            ("Rose Overcast Search Bar", "玫瑰 Overcast 搜索栏"),
            ("Black King Bar", "黑皇杖"),
            ("Monkey King Bar", "金箍棒"),
            ("Axe", "斧王"),
            ("Anti Mage Custom Wei", "敌法师 自定义芛"),
        ] {
            assert_eq!(name(source, "zh-CN"), chinese, "{source}");
            assert_eq!(name(source, "en"), source);
            assert_eq!(name(source, "ru"), source);
        }
        assert_eq!(label("AxeAuthor Unseen Wei", "zh-CN"), "AxeAuthor Unseen Wei");
        assert_eq!(label("No Homo Largo", "zh-CN"), "No Homo 朗戈");
        assert_eq!(label("搜索栏 Black King Bar v2.1 TI12", "zh-CN"), "搜索栏 黑皇杖 第 2.1 版 国际邀请赛 12");
    }

    #[test]
    fn official_names_match_the_hero_as_well_as_the_english_title() {
        for (source, chinese) in [
            ("Brewmaster Loaded Prospects", "酒仙 烂醉之途"),
            ("Gyrocopter Big Top Bombardier", "矮人直升机 马戏团轰炸机"),
            ("Tinker Ardalan Atomics", "修补匠 亚达兰原子"),
            ("Windranger Hawkeye Harlequin", "风行者 鹰眼花衣"),
            ("Transparent Hud", "透明界面皮肤"),
            ("Light-Grey Hud", "浅灰色界面皮肤"),
            ("Sora V2 Hud", "Sora 第 2 版界面皮肤"),
            ("Bex Bogg", "贝格至友"),
            ("Bex & Bogg", "贝格至友"),
            ("Bexbogg Where Is", "贝格至友 Where Is"),
            ("Spectre Crescent Huntress", "幽鬼 新月猎手"),
        ] {
            assert_eq!(name(source, "zh-CN"), chinese);
        }
        // Those English names also belong to Valve items, but for Necrophos and Night Stalker.
        assert_ne!(name("Sven Soul Reaper", "zh-CN"), "斯温 灵魂收割镰刀");
        assert_ne!(name("Bane Endless Nightmare", "zh-CN"), "祸乱之源 无休噩梦");
        assert_ne!(name("Sven Crescent Huntress", "zh-CN"), "斯温 新月猎手");
    }

    #[test]
    fn complete_names_and_text_labels_win_over_their_ambiguous_parts() {
        for (source, chinese) in [
            ("Mei Misaki", "见崎鸣"),
            ("Kurumi Tokisaki", "时崎狂三"),
            ("Muerta Kurumi Tokisaki", "琼英碧灵 时崎狂三"),
            ("Shokuhou Misaki", "食蜂操祈"),
            ("Mega-Kill Text", "连杀提示文字"),
            ("Mega-Kill", "连杀配音"),
        ] {
            assert_eq!(label(source, "zh-CN"), chinese, "{source}");
            assert_eq!(name(source, "zh-CN"), chinese, "{source}");
            assert_eq!(name(source, "en"), source);
            assert_eq!(name(source, "ru"), source);
        }
        assert_eq!(name("Lich Shokuhou Misaki", "zh-CN"), "巫妖 食蜂操祈");
        assert_eq!(label("Misaki MisakiAuthor", "zh-CN"), "Misaki MisakiAuthor");
    }

    #[test]
    fn guides_use_exact_source_and_leave_links_markup_and_commands_intact() {
        assert!(GUIDES.len() > 100);
        for (source, chinese) in GUIDES.iter() {
            assert_eq!(guide(source, "zh-CN"), *chinese);
            assert_eq!(guide(source, "en"), *source);
            assert_eq!(guide(source, "ru"), *source);
            assert_eq!(guide(&format!("{source} changed"), "zh-CN"), format!("{source} changed"));
            let parts = |text: &str, open: &str, close: &str| {
                let mut out = Vec::new();
                let mut rest = text;
                while let Some(start) = rest.find(open) {
                    rest = &rest[start + open.len()..];
                    let Some(end) = rest.find(close) else { break };
                    out.push(rest[..end].to_string());
                    rest = &rest[end + close.len()..];
                }
                out.sort();
                out
            };
            for (open, close) in [("<code>", "</code>"), ("href=\"", "\"")] {
                // The feed also puts human item names inside <code>; those need translation.
                let technical = |s: &String| open != "<code>" || s.contains(['/', '\\', '_', '=', ';', '.']) || s.starts_with('-');
                let source: Vec<_> = parts(source, open, close).into_iter().filter(technical).collect();
                let target: Vec<_> = parts(chinese, open, close).into_iter().filter(technical).collect();
                assert_eq!(source, target);
            }
        }
        let command = "<code>dota_minimap_rune_size 500;</code>";
        assert_eq!(guide(command, "zh-CN"), command);
    }
}
