//! The Workshop tools a catalog search leads with, by what people type.
//!
//! Players asked on Discord for weather about fourteen times while the app had it in "Своя карта":
//! they searched for the word, found no mod by that name and decided it did not exist.

/// A tile of the Workshop (studio.rs `studio_tiles`) and what finds it: beginnings of words, lower
/// case, "ё" as "е". A word ending in "." has to be the whole word: "ward." is not in "Arc Warden".
/// The menu background and the author's desk have lead cards of their own.
const WORDS: &[(&str, &[&str])] = &[
    ("map-make", &["погод", "дожд", "снег.", "снега.", "снегом.", "ливен", "своя карт", "своей карт", "свою карт", "лоу-поли", "лоуполи", "weather", "rain.", "snow.", "own map", "custom map", "low poly", "low-poly"]),
    ("decor", &["оптимизац", "фпс", "лаги.", "лагает", "тормозит", "optimiz", "optimis", "fps", "lag.", "lags."]),
    ("builder", &["конструктор", "собрать сет", "свой сет", "builder"]),
    ("paint", &["перекрас", "покрас", "свой цвет", "recolor", "recolour", "repaint"]),
    ("sounds", &["звук", "пинги.", "пинга.", "sound", "ping.", "pings."]),
    ("ability-icons", &["иконк", "icon.", "icons.", "значок предмет", "значки предмет"]),
    (
        "ability-texts",
        &["текст способност", "тексты способност", "описани", "тултип", "tooltip", "ability text", "локализац"],
    ),
    ("portraits", &["портрет", "portrait"]),
    ("match", &["стандартная космет", "у всех", "default cosmetic", "for everyone", "вард.", "варды.", "вардов.", "обзор вард", "ward.", "wards.", "дота плюс", "дота+", "dota plus", "dota+", "смайл", "эмодзи", "emoticon", "emoji"]),
    ("effects", &["редактор эффект", "размер эффект", "цвет эффект", "свои эффект", "effect editor", "effects editor"]),
    ("music", &["своя музык", "свою музык", "музык", "music", "песн", "песни.", "song"]),
    ("hud", &["редактор интерф", "свой интерф", "свой худ", "двигать", "hud editor", "миникарт", "minimap"]),
    ("rank", &["ранг", "медал", "уровень героя", "уровни геро", "тир.", "rank.", "ranks.", "medal", "hero level"]),
    ("cursor", &["курсор", "cursor"]),
    ("font", &["шрифт", "font.", "fonts."]),
    ("grids", &["сетк", "винрейт", "процент побед", "hero grid", "winrate", "win rate"]),
    ("import", &["vpk", "свой файл", "из файла", "импорт", "import"]),
    ("ai", &["нейросет", "с помощью ии", "искусственн", "ии.", "with ai", "chatgpt"]),
];

/// Whether `word` begins a word in `q`: "фон" in "свой фон", not in "телефон".
fn begins(q: &str, word: &str) -> bool {
    let (word, whole) = word.strip_suffix('.').map_or((word, false), |w| (w, true));
    q.match_indices(word).any(|(at, _)| {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        edge(q[..at].chars().next_back()) && (!whole || edge(q[at + word.len()..].chars().next()))
    })
}

/// The tiles a search for `query` leads with, in the Workshop's own words.
pub(super) fn tools_for(query: &str) -> Vec<&'static str> {
    let q = query.to_lowercase().replace('ё', "е");
    let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.chars().count() < 3 {
        return vec![];
    }
    WORDS.iter().filter(|(_, words)| words.iter().any(|w| begins(&q, w))).map(|(id, _)| *id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_that_names_a_tool_finds_it() {
        for (q, tool) in [
            ("погода", "map-make"),
            ("Дождь", "map-make"),
            ("снег на карте", "map-make"),
            ("тёмная карта с дождём", "map-make"),
            ("Weather", "map-make"),
            ("rain", "map-make"),
            ("поднять фпс", "decor"),
            ("конструктор", "builder"),
            ("перекрасить пуджа", "paint"),
            ("свой звук", "sounds"),
            ("иконки способностей", "ability-icons"),
            ("иконка дезолятора", "ability-icons"),
            ("тексты способностей", "ability-texts"),
            ("портреты", "portraits"),
            ("варды", "match"),
            ("Dota  Plus", "match"),
            ("музыка", "music"),
            ("миникарта", "hud"),
            ("ранг", "rank"),
            ("курсор", "cursor"),
            ("свой шрифт", "font"),
            ("Fonts", "font"),
            ("винрейт", "grids"),
            ("vpk", "import"),
            ("мод с помощью ии", "ai"),
        ] {
            assert!(tools_for(q).contains(&tool), "{q}: {:?}", tools_for(q));
        }
    }

    #[test]
    fn a_hero_a_mod_or_a_part_of_a_word_finds_no_tool() {
        for q in ["Arc Warden", "Pudge", "Rainbow", "Snowball", "Silencer", "Морфлинг", "сн", "", "Crystal Maiden", "Drow Ranger", "Marci"] {
            assert_eq!(tools_for(q), Vec::<&str>::new(), "{q}");
        }
    }
}
