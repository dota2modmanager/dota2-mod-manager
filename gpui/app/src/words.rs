//! The catalog's words in the window's language: renderer/core/constants.ts (CAT_RU, CAT_ICON,
//! RAIL_SECTIONS) and renderer/catalog/tags.ts (TAG_WORD), Russian as the source.

fn catalog_language() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::Zh => "zh-CN",
        crate::i18n::Lang::Ru => "ru",
        crate::i18n::Lang::En => "en",
    }
}

pub fn catalog_name(name: &str) -> String {
    crate::catalog_i18n::name(name, catalog_language())
}

pub fn catalog_label(label: &str) -> String {
    crate::catalog_i18n::label(label, catalog_language())
}

pub const CAT_RU: &[(&str, &str)] = &[
    ("heroes", "Герои"), ("item-effects", "Эффекты предметов"), ("hero-items", "Предметы героев"),
    ("backgrounds", "Фоны меню"), ("cursors", "Курсоры"), ("mega-kill", "Мега-килл"), ("shaders", "Шейдеры"),
    ("couriers", "Курьеры"), ("terrains", "Ландшафты"), ("creeps", "Крипы"), ("trees", "Деревья"), ("river", "Река"),
    ("ti-bp-effects", "Паки эффектов"), ("emblems", "Эмблемы"), ("creep-deny", "Денай крипов"),
    ("music", "Музыка"), ("hero-sounds", "Звуки героев"), ("sounds", "Звуки"), ("ranged-attack", "Дальние атаки"),
    ("other", "Разное"), ("ranks", "Ранги"), ("item-icons", "Иконки предметов"), ("hero-icons", "Иконки героев"),
    ("neutral-creeps", "Нейтральные крипы"), ("versus-screens", "Экраны Versus"),
    ("announcers", "Анонсеры"), ("wards", "Варды"), ("pedestal", "Пьедесталы"), ("huds", "HUD"), ("parts", "Части"),
    ("herofx", "Эффекты героев"), ("pings", "Пинги"), ("packs", "Паки"), ("pack", "Паки"), ("optimization", "Оптимизация"),
    ("tormentor", "Торментор"), ("high-five", "High Five"), ("ancient", "Древние"), ("roshan", "Рошан"),
    ("towers", "Башни"), ("fonts", "Шрифты"), ("sites", "Сайты"), ("guides", "Гайды"), ("news", "Новости"),
    ("tools", "Инструменты"), ("imported", "Из файла"),
];

pub const CAT_ICON: &[(&str, &str)] = &[
    ("all", "apps"), ("heroes", "person"), ("hero-items", "swords"), ("herofx", "auto_fix_high"),
    ("hero-sounds", "record_voice_over"), ("terrains", "landscape"), ("trees", "forest"), ("river", "water"),
    ("creeps", "bug_report"), ("neutral-creeps", "pest_control"), ("towers", "cell_tower"), ("roshan", "skull"),
    ("ancient", "castle"), ("tormentor", "deployed_code"), ("wards", "visibility"), ("couriers", "pets"),
    ("pedestal", "podium"), ("creep-deny", "block"), ("shaders", "palette"), ("ti-bp-effects", "auto_awesome"),
    ("item-effects", "bolt"), ("ranged-attack", "my_location"), ("high-five", "waving_hand"),
    ("backgrounds", "wallpaper"), ("huds", "dashboard"), ("parts", "brick"), ("emblems", "military_tech"),
    ("versus-screens", "compare_arrows"), ("item-icons", "category"), ("hero-icons", "account_box"),
    ("ranks", "workspace_premium"), ("pings", "notifications_active"), ("cursors", "arrow_selector_tool"),
    ("fonts", "text_fields"), ("announcers", "mic"), ("mega-kill", "campaign"), ("music", "music_note"),
    ("sounds", "volume_up"), ("packs", "inventory_2"), ("pack", "inventory_2"), ("optimization", "speed"), ("other", "widgets"),
    ("guides", "menu_book"), ("sites", "language"), ("tools", "build"), ("news", "newspaper"),
];

/// The rail's sections, each with the categories under it; one the catalog adds later goes last.
pub const RAIL_SECTIONS: &[(&str, &[&str])] = &[
    ("Герои", &["heroes", "hero-items", "herofx", "hero-sounds"]),
    ("Мир", &["terrains", "trees", "river", "creeps", "neutral-creeps", "towers", "roshan", "ancient", "tormentor", "wards", "couriers", "pedestal", "creep-deny"]),
    ("Эффекты", &["shaders", "ti-bp-effects", "item-effects", "ranged-attack", "high-five"]),
    ("Интерфейс", &["backgrounds", "huds", "parts", "emblems", "versus-screens", "item-icons", "hero-icons", "ranks", "pings", "cursors", "fonts"]),
    ("Звук", &["announcers", "mega-kill", "music", "sounds"]),
    ("Прочее", &["packs", "optimization", "other", "tools", "guides", "sites"]),
];

const TAG_WORD: &[(&str, &str)] = &[
    ("effects", "Эффекты"), ("icons", "Иконки"), ("sounds", "Звуки"), ("anime", "Аниме"), ("adult", "18+"),
    ("video", "Видео"), ("image", "Картинка"), ("lowres", "Плохое качество"),
    ("meta", "Мета"), ("stats", "Статистика"), ("fun", "Развлечения"), ("source-code", "Исходный код"),
    ("weapon", "Оружие"), ("shoulders", "Наплечники"), ("head", "Голова"), ("arms", "Руки"), ("armor", "Броня"),
    ("back", "Спина"), ("mount", "Ездовое"), ("shield", "Щит"), ("totem", "Тотем"), ("hair", "Волосы"),
];

pub const SLOT_TAGS: &[&str] = &["weapon", "shoulders", "head", "arms", "arm", "armor", "back", "mount", "shield", "totem", "hair"];

fn find(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// core/categories.ts catName: the app's own word, or the catalog's translation, or the id.
pub fn cat_name(id: &str, catalog_word: Option<&str>) -> String {
    if id == "all" {
        return crate::i18n::tr("Все категории");
    }
    match find(CAT_RU, id) {
        Some(ru) => crate::i18n::tr(ru),
        None => catalog_word.unwrap_or(id).to_string(),
    }
}

pub fn cat_icon(id: &str) -> &'static str {
    find(CAT_ICON, id).unwrap_or("extension")
}

/// catalog/tags.ts tagLabel
pub fn tag_label(tag: &str) -> String {
    let tag = if tag == "arm" { "arms" } else { tag };
    match find(TAG_WORD, tag) {
        Some(ru) => crate::i18n::tr(ru),
        None => {
            let mut c = tag.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// core/constants.ts cosmeticMeta: a game slot's name (Russian, as the source) and glyph, for
/// what the builder leaves without them.
pub fn cosmetic_meta(slot: &str) -> (String, &'static str) {
    const SLOTS: &[(&str, &str, &str)] = &[
        ("weather", "Погода", "rainy"), ("items", "Предметы", "checkroom"), ("terrain", "Ландшафт", "terrain"),
        ("hud_skin", "Интерфейс игры", "dashboard"), ("loading_screen", "Экран загрузки", "image"),
        ("versus_screen", "Экран противостояния", "compare_arrows"), ("courier", "Курьер", "pets"),
        ("ward", "Варды", "visibility"), ("radiantcreeps", "Крипы Света", "groups"), ("direcreeps", "Крипы Тьмы", "groups"),
        ("radiantsiegecreeps", "Осадные Света", "shield"), ("diresiegecreeps", "Осадные Тьмы", "shield"),
        ("radianttowers", "Башни Света", "castle"), ("diretowers", "Башни Тьмы", "castle"), ("music", "Музыка", "music_note"),
        ("announcer", "Комментатор", "campaign"), ("mega_kills", "Мега-килл", "record_voice_over"),
        ("streak_effect", "Серия убийств", "local_fire_department"), ("multikill_banner", "Баннер мультикилла", "celebration"),
        ("tormentor", "Торментор", "deployed_code"), ("roshan", "Рошан", "skull"),
        ("ancient", "Древние", "castle"), ("map_effect", "Эффекты карты", "blur_on"),
        ("emblem", "Эмблемы", "military_tech"),
    ];
    if let Some((_, label, icon)) = SLOTS.iter().find(|(k, _, _)| *k == slot) {
        return (crate::i18n::tr(label), icon);
    }
    if slot.starts_with("item:") {
        let icon = match slot.rsplit(':').next().unwrap_or("") {
            "head" => "face",
            "hair" => "content_cut",
            "weapon" => "swords",
            "offhand" | "shield" => "shield",
            "armor" => "security",
            "shoulder" | "shoulders" => "accessibility_new",
            "arms" | "arm" => "front_hand",
            "wings" => "flutter_dash",
            "tail" => "gesture",
            "legs" => "directions_run",
            "mount" => "pets",
            "ambient" => "auto_awesome",
            _ => "checkroom",
        };
        return (crate::i18n::tr("Предметы"), icon);
    }
    (slot.replace('_', " "), "auto_awesome")
}
