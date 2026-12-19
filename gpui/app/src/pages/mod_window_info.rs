//! The mod window's own state and the decisions it makes (renderer/views/catalog/mod-window.ts,
//! catalog/modal/sounds.ts, status.ts, creator-of.ts, views/catalog/install.ts, lists.ts).

use std::collections::HashSet;

use serde_json::Value;

use crate::data::{CatalogData, ModCard};
use crate::L;

/// sounds.ts SOUND_CATEGORIES: the catalog's categories whose mods are sounds.
pub const SOUND_CATEGORIES: [&str; 5] = ["hero-sounds", "sounds", "announcers", "mega-kill", "music"];

/// credits.ts CREDIT_ROLES: people, not addresses; their links are not buttons.
const CREDIT_ROLES: [&str; 3] = ["author", "modded", "sender"];

/// core/credits.ts CreditRole: in display order, author before modder before sender.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CreditRole {
    Author,
    Modded,
    Sender,
}

impl CreditRole {
    pub fn as_str(self) -> &'static str {
        match self {
            CreditRole::Author => "author",
            CreditRole::Modded => "modded",
            CreditRole::Sender => "sender",
        }
    }

    /// ui/credit-chips.ts opensInApp: authors and modders have a page in the app, senders do not.
    pub fn opens_in_app(self) -> bool {
        self != CreditRole::Sender
    }

    /// ui/credit-chips.ts ICON
    pub fn icon(self) -> &'static str {
        match self {
            CreditRole::Author => "person",
            CreditRole::Modded => "construction",
            CreditRole::Sender => "send",
        }
    }
}

/// core/credits.ts Credit: one credited person, with the curator's page link when present.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Credit {
    pub role: CreditRole,
    pub name: String,
    pub href: Option<String>,
}

fn host_of(url: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// core/credits.ts modCredits: everybody the catalog credits for this mod, with their page URL
/// from `constants.MOD_AUTHOR` / `MOD_SENDER` (or inline http(s) URL in links).
pub fn mod_credits(raw: Option<&Value>, card: &ModCard, catalog: &CatalogData) -> Vec<Credit> {
    let page_of = |name: &str| -> Option<String> {
        catalog.mod_authors.get(name).or_else(|| catalog.mod_senders.get(name)).cloned()
    };
    let mut out: Vec<Credit> = vec![];
    let mut seen: HashSet<(u8, String)> = HashSet::new();
    let mut add = |role: CreditRole, raw_val: &str, label: Option<&str>| {
        let url = raw_val.trim();
        if url.is_empty() {
            return;
        }
        let low = url.to_ascii_lowercase();
        let is_url = low.starts_with("http://") || low.starts_with("https://");
        let name = if is_url {
            label.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| host_of(url))
        } else {
            url.to_string()
        };
        let key = (role as u8, name.to_lowercase());
        if !seen.insert(key) {
            return;
        }
        let href = if is_url { Some(url.to_string()) } else { page_of(&name) };
        out.push(Credit { role, name, href });
    };

    if let Some(m) = raw {
        let links = m["links"].as_array();
        for role in [CreditRole::Author, CreditRole::Modded, CreditRole::Sender] {
            if role == CreditRole::Author
                && let Some(a) = m["author"].as_str()
            {
                add(role, a, None);
            }
            for l in links.into_iter().flatten().filter(|l| l["type"].as_str() == Some(role.as_str())) {
                if let Some(u) = l["url"].as_str() {
                    add(role, u, l["name"].as_str());
                }
            }
            if role == CreditRole::Sender
                && let Some(s) = m["sender"].as_str()
            {
                add(role, s, None);
            }
        }
    } else {
        // before catalog:load finishes for the raw JSON, show the authors already parsed on the card
        for a in &card.authors {
            add(CreditRole::Author, a, None);
        }
    }
    out
}

/// One sound of the list (mod_sounds.rs Listed), with what a click found out about it.
pub struct SoundRow {
    pub path: String,
    pub game: bool,
    pub loading: bool,
    pub info: Option<SoundInfo>,
}

/// What catalog:modSound answered about one sound. There is no player in the port yet: the row
/// shows the length or the silence instead of playing (SoundList.tsx).
pub enum SoundInfo {
    Ready(f64),
    Silent,
    Failed(String),
}

/// SoundList.tsx List: the sounds asked for, coming, failed, or shown.
#[derive(Default)]
pub enum Sounds {
    #[default]
    Idle,
    Wait,
    Failed(String),
    Shown(Vec<SoundRow>),
}

/// One thing of the main menu (looks/menu_panels.rs Item).
pub struct PanelItem {
    pub key: String,
    pub kind: String,
    pub title: String,
}

/// MenuPanels.tsx: the game's list and the pick not yet applied.
pub struct Panels {
    pub items: Vec<PanelItem>,
    pub hidden: HashSet<String>,
    pub busy: bool,
}

/// install.ts Entry: one member a pack install puts in, with the look it goes in as.
#[derive(Clone)]
pub struct PackEntry {
    pub card: ModCard,
    pub style: usize,
}

/// install.ts installMany: the members left to put in, and the count for the one toast at the end.
pub struct PackRun {
    pub name: String,
    pub key: String,
    pub left: Vec<PackEntry>,
    pub ok: usize,
    pub skip: usize,
    pub fail: usize,
    pub reasons: Vec<String>,
}

/// Everything the mod window keeps beyond the card it shows, in one place (mod-window.ts ModWindow).
#[derive(Default)]
pub struct ModWindowInfo {
    /// the mod this state is of, "<category>|<name>"; an answer for another one is dropped
    pub key: String,
    /// the catalog's own JSON of the open mod: its links, and a pack's members
    pub raw: Option<Value>,
    pub sounds: Sounds,
    pub panels: Option<Panels>,
    /// a pack's members dropped for this install (mod-window.ts packExcluded)
    pub pack_excluded: HashSet<String>,
    pub pack_run: Option<PackRun>,
    /// what the signed config says is wrong with the mod (notice.ts modIssue)
    pub issue: Option<String>,
    /// folded inline guides expanded by the user (ui/guide.ts `.guide.open`)
    pub guides_open: HashSet<String>,
    /// a background's clip, played in the picture (pages/mod_movie.rs)
    pub movie: super::mod_movie::Movie,
}

impl ModWindowInfo {
    /// A new window starts afresh; the answers of the old one no longer fit it.
    pub fn reset(&mut self, key: String) {
        *self = ModWindowInfo { key, ..Default::default() };
    }

    /// Whether an answer that comes is still for the mod the window shows.
    pub fn current(&self, key: &str) -> bool {
        self.key == key
    }
}

/// favorites.ts favKey.
pub fn fav_key(cat: &str, name: &str) -> String {
    format!("{cat}|{name}")
}

/// mod-window.ts target: the archive an install downloads, or None for a link.
pub fn target_of(file: Option<&str>) -> Option<&str> {
    let f = file?;
    let low = f.to_lowercase();
    (low.ends_with(".vpk") || low.ends_with(".zip")).then_some(f)
}

/// sounds.ts modSounds: whether this mod's window has a sound list.
pub fn sounds_for(cat: &str, target: Option<&str>) -> bool {
    target.is_some() && SOUND_CATEGORIES.contains(&cat)
}

/// sounds.ts soundLabel: the file's name, and the folder under sounds/ it is in.
pub fn sound_label(path: &str) -> (String, String) {
    let stem = path.strip_suffix(".vsnd_c").or_else(|| path.strip_suffix(".VSND_C")).unwrap_or(path);
    let mut parts: Vec<&str> = stem.split('/').collect();
    let name = parts.pop().filter(|s| !s.is_empty()).unwrap_or(path).to_string();
    if parts.first() == Some(&"sounds") {
        parts.remove(0);
    }
    (name, parts.join("/"))
}

/// sounds.ts clock: 0:04, 3:27; nothing for a length nobody knows.
pub fn clock(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| s.is_finite() && *s > 0.) else { return String::new() };
    let s = s.round().max(1.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// install.ts packMemberName: a pack's entry is a name, or { name, style }.
pub fn pack_member_name(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Object(o) => o.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string(),
        _ => String::new(),
    }
}

/// mod-window.ts isPack.
pub fn is_pack(raw: Option<&Value>) -> bool {
    raw.is_some_and(|m| m["type"] == "pack")
}

/// The pack's members' names, as its `mods` list names them.
pub fn pack_names(raw: &Value) -> Vec<String> {
    raw["mods"].as_array().into_iter().flatten().map(pack_member_name).filter(|n| !n.is_empty()).collect()
}

/// mod-window.ts LINK_LABEL: what a link button is called.
pub fn link_label(kind: &str) -> String {
    match kind {
        "preview" => L!("Превью"),
        "source" => L!("Источник"),
        "author" => L!("Автор"),
        "bug" => L!("Баг"),
        "guide" => L!("Гайд"),
        "source-code" => L!("Исходники"),
        "" => L!("Ссылка"),
        other => other.to_string(),
    }
}

/// media.ts isMedia, the extensions the built-in player shows.
fn is_media(url: &str) -> bool {
    let low = url.to_lowercase();
    [".webm", ".mp4", ".png", ".webp", ".jpg", ".jpeg", ".gif"].iter().any(|e| low.ends_with(e))
}

/// mod-window.ts otherLinks: the catalog's links minus the people and the preview's own media.
/// Only whole http addresses are opened: resolveUrl's catalog-relative ones are not ported.
pub fn extra_links(raw: Option<&Value>) -> Vec<(String, String)> {
    let Some(links) = raw.and_then(|m| m["links"].as_array()) else { return vec![] };
    links
        .iter()
        .filter_map(|l| {
            let kind = l["type"].as_str().unwrap_or("");
            let url = l["url"].as_str()?;
            if CREDIT_ROLES.contains(&kind) || (kind == "preview" && is_media(url)) {
                return None;
            }
            (url.starts_with("http://") || url.starts_with("https://")).then(|| (url.to_string(), link_label(kind)))
        })
        .collect()
}

/// creator-of.ts creatorOf: the first author, how many mods the catalog credits them with in all
/// and in this category. Names match as the toolbar's author list matches them, case apart.
pub fn creator_of(card: &ModCard, catalog: &CatalogData) -> Option<(String, usize, usize)> {
    let name = card.authors.first()?.clone();
    let same = |a: &String| a.to_lowercase() == name.to_lowercase();
    let theirs = |m: &ModCard| m.authors.iter().any(&same);
    let mods = catalog.categories.iter().flat_map(|c| &c.mods).filter(|m| theirs(m)).count();
    let here = catalog.category(&card.cat_id).map(|c| c.mods.iter().filter(|m| theirs(m)).count()).unwrap_or(0);
    Some((name, mods.max(1), here.max(1)))
}

/// status.ts modStates: what the window says about the installed record, in the order to deal
/// with it. `covered` and `schema` come from the row's extras and tags (lib_data.rs, data.rs).
pub fn state_keys(enabled: bool, packed: bool, covered: bool, schema_off: bool, pre_patch: bool) -> Vec<&'static str> {
    let mut out = vec![];
    if !enabled {
        out.push("off");
        if packed {
            out.push("packed");
        }
        return out;
    }
    if packed {
        out.push("packed");
    }
    if covered {
        out.push("covered");
    }
    if schema_off {
        out.push("schema");
    }
    if pre_patch {
        out.push("prePatch");
    }
    out
}

/// mod-window.ts NOTE: what the catalog says about a category's mods, as the window shows it.
pub fn category_note(cat: &str) -> Option<String> {
    Some(match cat {
        "fonts" => L!("Шрифт ставится в файлы игры (game\\dota\\panorama\\fonts) — параметр запуска не нужен. Оригиналы сохраняются автоматически."),
        "emblems" => L!("Эмблема рисуется на кольце под выбранным героем. Пока она включена, приложение само держит в autoexec.cfg команду r_draw_selected_ring 1. Если стоит Minify, выключи в нём Misc Optimization: она прячет это кольцо."),
        "cursors" => L!("Курсор ставится в game\\dota\\resource\\cursor — параметр запуска не нужен. Оригиналы сохраняются автоматически. Включать и выключать его можно в «Моих модах», но активным может быть только один курсор: новый выключит предыдущий."),
        _ => return None,
    })
}

/// notice.ts modIssue: the text of the config's issue for this catalog mod, in \`config:state\`.
pub fn issue_of(state: &Value, cat: &str, name: &str) -> Option<String> {
    state["issues"]
        .as_array()?
        .iter()
        .find(|i| i["cat"].as_str() == Some(cat) && i["mod"].as_str() == Some(name))
        .and_then(|i| i["text"].as_str())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// The year, month and day of a date in Unix seconds (days to a civil date, Howard Hinnant's way).
fn civil(unix: f64) -> Option<(i64, i64, i64)> {
    if !unix.is_finite() || unix <= 0. {
        return None;
    }
    let z = (unix / 86_400.).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    Some((yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1))
}

/// The day and the short month as the window's language writes them; empty for no date.
pub fn fmt_day(unix: f64) -> String {
    let Some((_, month, day)) = civil(unix) else { return String::new() };
    let m = (month - 1) as usize;
    match crate::i18n::lang() {
        crate::i18n::Lang::Ru => {
            const RU: [&str; 12] = ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."];
            format!("{day} {}", RU[m])
        }
        crate::i18n::Lang::Zh => format!("{month}月{day}日"),
        crate::i18n::Lang::En => {
            const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{} {day}", EN[m])
        }
    }
}

/// ui/format.ts fmtDate: toLocaleDateString(lang, { day, month: 'short', year }) as the window's
/// language writes it; empty for no date.
pub fn fmt_date(unix: f64) -> String {
    let Some((year, ..)) = civil(unix) else { return String::new() };
    let day = fmt_day(unix);
    match crate::i18n::lang() {
        crate::i18n::Lang::Ru => format!("{day} {year} г."),
        crate::i18n::Lang::Zh => format!("{year}年{day}"),
        crate::i18n::Lang::En => format!("{day}, {year}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_date_is_written_in_the_windows_language() {
        // the language is global to the test binary, so the three checks stay in one test
        crate::i18n::set_lang("ru");
        assert_eq!(fmt_date(1756537726.), "30 авг. 2025 г.");
        assert_eq!(fmt_day(1756537726.), "30 авг.");
        crate::i18n::set_lang("zh-CN");
        assert_eq!(fmt_date(1756537726.), "2025年8月30日");
        crate::i18n::set_lang("en");
        assert_eq!(fmt_date(1756537726.), "Aug 30, 2025");
        assert_eq!(fmt_date(951782400.), "Feb 29, 2000");
        assert_eq!(fmt_date(0.), "");
    }

    #[test]
    fn an_issue_is_found_by_category_and_name() {
        let st = json!({ "issues": [{ "cat": "heroes", "mod": "A", "text": "broken" }, { "cat": "heroes", "mod": "B", "text": "" }] });
        assert_eq!(issue_of(&st, "heroes", "A").as_deref(), Some("broken"));
        assert_eq!(issue_of(&st, "heroes", "B"), None);
        assert_eq!(issue_of(&st, "ui", "A"), None);
    }

    #[test]
    fn sound_rows_are_named_and_timed() {
        assert_eq!(sound_label("sounds/weapons/axe/attack.vsnd_c"), ("attack".into(), "weapons/axe".into()));
        assert_eq!(sound_label("sounds/blip.vsnd_c"), ("blip".into(), String::new()));
        assert_eq!(clock(Some(4.2)), "0:04");
        assert_eq!(clock(Some(207.)), "3:27");
        assert_eq!(clock(None), "");
        assert_eq!(clock(Some(0.)), "");
    }

    #[test]
    fn only_archives_are_install_targets() {
        assert_eq!(target_of(Some("a/b.VPK")), Some("a/b.VPK"));
        assert_eq!(target_of(Some("x.zip")), Some("x.zip"));
        assert_eq!(target_of(Some("https://example.com")), None);
        assert_eq!(target_of(None), None);
        assert!(sounds_for("music", Some("a.vpk")));
        assert!(!sounds_for("heroes", Some("a.vpk")));
        assert!(!sounds_for("music", None));
    }

    #[test]
    fn pack_entries_carry_names_both_ways() {
        let raw = json!({ "type": "pack", "mods": ["A", { "name": " B ", "style": "x" }, "", 3] });
        assert!(is_pack(Some(&raw)));
        assert_eq!(pack_names(&raw), vec!["A".to_string(), "B".to_string()]);
        assert!(!is_pack(None));
    }

    #[test]
    fn links_leave_people_and_media_out() {
        let raw = json!({ "links": [
            { "type": "author", "url": "https://x/author" },
            { "type": "preview", "url": "https://x/clip.webm" },
            { "type": "source", "url": "https://x/src" },
            { "type": "guide", "url": "wiki/guide" },
            { "type": "", "url": "https://x" },
        ] });
        let links = extra_links(Some(&raw));
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "https://x/src");
        assert_eq!(links[1].1, L!("Ссылка"));
    }

    #[test]
    fn credits_order_roles_deduplicate_and_attach_curator_links() {
        let mut catalog = CatalogData::default();
        catalog.mod_authors.insert("Darkness".into(), "https://t.me/Darkness_Logovo".into());
        catalog.mod_authors.insert("apathydxd".into(), "https://discord.com/users/1".into());
        catalog.mod_senders.insert("papa".into(), "https://example.org/papa".into());
        let raw = json!({
            "author": "Darkness",
            "links": [
                { "type": "modded", "url": "apathydxd" },
                { "type": "author", "url": "Darkness" },
                { "type": "sender", "url": "papa" },
                { "type": "sender", "url": "https://vk.com/x", "name": "VK" },
                { "type": "source", "url": "https://ignored.example" }
            ]
        });
        let got = mod_credits(Some(&raw), &ModCard::default(), &catalog);
        assert_eq!(got, vec![
            Credit { role: CreditRole::Author, name: "Darkness".into(), href: Some("https://t.me/Darkness_Logovo".into()) },
            Credit { role: CreditRole::Modded, name: "apathydxd".into(), href: Some("https://discord.com/users/1".into()) },
            Credit { role: CreditRole::Sender, name: "papa".into(), href: Some("https://example.org/papa".into()) },
            Credit { role: CreditRole::Sender, name: "VK".into(), href: Some("https://vk.com/x".into()) },
        ]);
        assert!(CreditRole::Author.opens_in_app());
        assert!(CreditRole::Modded.opens_in_app());
        assert!(!CreditRole::Sender.opens_in_app());
    }

    #[test]
    fn states_come_in_the_order_to_deal_with() {
        assert_eq!(state_keys(false, true, true, true, true), vec!["off", "packed"]);
        assert_eq!(state_keys(true, true, true, true, true), vec!["packed", "covered", "schema", "prePatch"]);
        assert_eq!(state_keys(true, false, false, false, false), Vec::<&str>::new());
    }
}
