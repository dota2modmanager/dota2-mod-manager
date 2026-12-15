//! What the pages show, read through mm-core or from the real app's files, read-only.

use std::path::PathBuf;

use gpui::SharedString;
use serde_json::Value;

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home() -> PathBuf {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE")).unwrap_or_default()
}

/// The Electron app's userData (its appData + productName): settings.json, manifest.json.
/// Only read, never written.
pub fn real_user_data() -> PathBuf {
    // MM_GPUI_USER_DATA=<dir>: another user data folder, such as the sandbox's (tools/sandbox.js)
    if let Some(dir) = env_dir("MM_GPUI_USER_DATA") {
        return dir;
    }
    let app_data = if cfg!(windows) {
        env_dir("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming"))
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
    };
    app_data.join("Dota 2 Mod Manager")
}

/// This window's own catalog and picture cache, apart from the real app's: a cache, so the
/// system may clear it, and the catalog comes back on the next start.
pub fn cache_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"))
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Caches")
    } else {
        env_dir("XDG_CACHE_HOME").unwrap_or_else(|| home().join(".cache"))
    };
    base.join("dota2-mod-manager-gpui")
}


/// One look of a mod the catalog offers in several (its `styles`).
#[derive(Clone)]
pub struct Style {
    pub label: String,
    pub color: Option<u32>,
    pub file: Option<String>,
    /// the picture's name as the catalog writes it, and its path in the picture store
    pub preview_name: Option<String>,
    pub preview: Option<String>,
}

#[derive(Clone)]
pub struct ModCard {
    /// the catalog group it is listed under, for the download counter's key
    pub group_id: Option<String>,
    /// its group's name: in Heroes, the hero
    pub group: Option<String>,
    pub name: SharedString,
    pub cat_id: String,
    pub cat_label: SharedString,
    /// what `mods:install` is handed: the archive and the picture as the catalog names them
    pub file: Option<String>,
    pub preview_name: Option<String>,
    pub styles: Vec<Style>,
    pub author: SharedString,
    /// catalog/filters.ts modAuthors: who made it, out of its credits (the toolbar's authors)
    pub authors: Vec<String>,
    pub tags: Vec<SharedString>,
    pub preview: Option<String>,
    pub date: f64,
}

pub struct Category {
    pub id: String,
    pub label: SharedString,
    pub desc: SharedString,
    pub preview: Option<String>,
    pub mods: Vec<ModCard>,
}

#[derive(Default)]
pub struct CatalogData {
    pub categories: Vec<Category>,
    pub recent: Vec<ModCard>,
    pub total: usize,
    /// `modsData.news`: the catalog's news, which also carry its wiki and Discord addresses
    pub news: Vec<Value>,
    /// `constants.GIF_CONFIG`: the mascots' pictures by theme
    pub gifs: Vec<(String, String)>,
    /// `constants.HEROES_LIST`
    pub heroes: Vec<String>,
}

/// core/social.ts: the mods liked, by the downloads' key, and how many liked each; `enabled`
/// only once the signed remote config names the service.
#[derive(Default)]
pub struct Likes {
    pub enabled: bool,
    counts: std::collections::HashMap<String, u64>,
    mine: std::collections::HashSet<String>,
}

impl Likes {
    pub fn from(v: &Value) -> Self {
        Likes {
            enabled: v["enabled"] == true,
            // the core writes the counts as JSON numbers the way JavaScript does: 2.0
            counts: v["counts"]["likes"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, n)| Some((k.clone(), n.as_f64().filter(|n| *n >= 1.)? as u64)))
                .collect(),
            mine: v["likes"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect(),
        }
    }

    /// The count and whether it is the user's own like.
    pub fn of(&self, m: &ModCard) -> (u64, bool) {
        if !self.enabled {
            return (0, false);
        }
        let key = m.count_key();
        (self.counts.get(&key).copied().unwrap_or(0), self.mine.contains(&key))
    }
}

impl ModCard {
    /// download-counts.ts countKey: category/group id/name, the empty parts left out
    pub fn count_key(&self) -> String {
        [Some(self.cat_id.as_str()), self.group_id.as_deref(), Some(self.name.as_ref())]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// core/adult.ts isAdult: shown only once the user said they are 18
    pub fn adult(&self) -> bool {
        self.tags.iter().any(|t| t.as_ref() == "adult")
    }
}

impl CatalogData {
    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// ui/help.ts newsUrl: the first news address with this in it
    pub fn news_url(&self, has: &str) -> Option<String> {
        self.news
            .iter()
            .filter_map(|n| n["url"].as_str())
            .find(|u| u.to_lowercase().contains(has))
            .map(str::to_string)
    }

    /// ui/theme.ts mascotUrl: the catalog's own picture for a theme's hero, or the one by its name
    pub fn mascot(&self, hero: &str) -> String {
        self.gifs
            .iter()
            .find(|(t, _)| t == hero)
            .map(|(_, g)| g.clone())
            .unwrap_or_else(|| format!("assets/previews/hueta/{hero}.gif"))
    }
}

/// ui/theme-list.ts: the eight heroes the mascot goes round, and whose face the app's own themes borrow.
pub const THEME_HEROES: [&str; 8] = ["ursa", "brew", "fura", "storm", "invoker", "meepo", "bh", "axe"];

pub fn mascot_hero(theme: &str) -> &'static str {
    match theme {
        "sunset" => "axe",
        "abyss" => "storm",
        "neon" => "meepo",
        "rgb" => "invoker",
        "plasma" => "ursa",
        "toxic" => "fura",
        t => THEME_HEROES.iter().find(|h| **h == t).copied().unwrap_or("ursa"),
    }
}

/// encodeURIComponent, which is how the picture store names a catalog picture.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A catalog picture's path as `PreviewStore` takes it (preview_cache::pictures_in).
pub fn picture_rel(cat: &str, name: &str) -> Option<String> {
    let l = name.to_ascii_lowercase();
    if name.is_empty() || l.starts_with("http:") || l.starts_with("https:") {
        return None;
    }
    let rel = if name.starts_with("assets/previews/") { name.to_string() } else { format!("assets/previews/{cat}/{name}") };
    Some(rel.split('/').map(encode).collect::<Vec<_>>().join("/"))
}

/// views/hero-grid.ts heroOf: the first of the catalog's heroes whose name stands as whole
/// words in the mod's (`\bName\b`, case aside), or none.
pub fn hero_of<'a>(heroes: &'a [String], name: &str) -> Option<&'a str> {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let hay = name.to_lowercase();
    heroes.iter().map(String::as_str).find(|h| {
        let needle = h.to_lowercase();
        let (first, last) = (needle.chars().next(), needle.chars().last());
        hay.match_indices(&needle).any(|(at, _)| {
            let before = hay[..at].chars().last();
            let after = hay[at + needle.len()..].chars().next();
            (!word(first) || !word(before)) && (!word(last) || !word(after))
        })
    })
}

/// core/credits.ts modCredits less the senders: `author`, then the links an author or a reworker,
/// a bare address named by its host, each once.
pub fn mod_authors(m: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut add = |raw: &str, label: Option<&str>| {
        let url = raw.trim();
        if url.is_empty() {
            return;
        }
        let low = url.to_lowercase();
        let name = if low.starts_with("http://") || low.starts_with("https://") {
            label.map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).unwrap_or_else(|| {
                let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
                host.trim_start_matches("www.").to_string()
            })
        } else {
            url.to_string()
        };
        if !out.iter().any(|o| o.to_lowercase() == name.to_lowercase()) {
            out.push(name);
        }
    };
    let links = m["links"].as_array();
    for role in ["author", "modded"] {
        if role == "author" {
            if let Some(a) = m["author"].as_str() {
                add(a, None);
            }
        }
        for l in links.into_iter().flatten().filter(|l| l["type"] == role) {
            add(l["url"].as_str().unwrap_or(""), l["name"].as_str());
        }
    }
    out
}

pub fn parse_catalog(v: &Value) -> CatalogData {
    let tr = &v["constants"]["translations"];
    let heroes: Vec<String> =
        v["constants"]["HEROES_LIST"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)).collect();
    let label = |id: &str| -> SharedString { crate::words::cat_name(id, tr[id].as_str()).into() };
    let Some(data) = v["mods"]["modsData"].as_object() else { return CatalogData::default() };
    let meta: Vec<&Value> = v["constants"]["categories"].as_array().map(|a| a.iter().collect()).unwrap_or_default();

    let mut categories: Vec<Category> = data
        .iter()
        .filter(|(id, _)| id.as_str() != "news")
        .map(|(id, node)| {
            let lists: Vec<((Option<String>, Option<String>), &Value)> = match node {
                Value::Array(_) => vec![((None, None), node)],
                Value::Object(o) => match o.get("groups").and_then(Value::as_array) {
                    Some(groups) => groups
                        .iter()
                        .filter_map(|g| {
                            Some(((g["id"].as_str().map(str::to_string), g["name"].as_str().map(str::to_string)), g.get("mods")?))
                        })
                        .collect(),
                    None => o.get("mods").into_iter().map(|m| ((None, None), m)).collect(),
                },
                _ => vec![],
            };
            let cat_label = label(id);
            let mods = lists
                .into_iter()
                .filter_map(|(g, l)| Some(l.as_array()?.iter().map(move |m| (g.clone(), m))))
                .flatten()
                .filter(|(_, m)| m["name"].is_string())
                // constants.ts TOOLS_HIDDEN: tools this app does not offer
                .filter(|(_, m)| {
                    let n = m["name"].as_str().unwrap_or("").to_lowercase();
                    id != "tools" || !(n.contains("linux") || n == "dota 2 mod manager")
                })
                .map(|((group_id, group), m)| ModCard {
                    group_id,
                    // screens.ts: the one category the catalog leaves flat is grouped by hero here
                    group: if id == "heroes" { hero_of(&heroes, m["name"].as_str().unwrap_or("")).map(str::to_string) } else { group },
                    name: m["name"].as_str().unwrap_or_default().to_string().into(),
                    cat_id: id.clone(),
                    cat_label: cat_label.clone(),
                    file: m["file"].as_str().map(str::to_string),
                    preview_name: m["preview"].as_str().map(str::to_string),
                    styles: m["styles"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|st| Style {
                            label: st["label"].as_str().unwrap_or("").to_string(),
                            color: st["color"]
                                .as_str()
                                .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
                                .filter(|_| st["color"].as_str().is_some_and(|c| c.len() == 7)),
                            file: st["file"].as_str().map(str::to_string),
                            preview_name: st["preview"].as_str().map(str::to_string),
                            preview: st["preview"].as_str().and_then(|p| picture_rel(id, p)),
                        })
                        .collect(),
                    // ModCard.tsx: `m.author || m.sender`, as the catalog writes it
                    author: m["author"].as_str().or(m["sender"].as_str()).unwrap_or("").to_string().into(),
                    authors: mod_authors(m),
                    tags: m["tags"]
                        .as_object()
                        .map(|t| t.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone().into()).collect())
                        .unwrap_or_default(),
                    preview: m["preview"].as_str().and_then(|p| picture_rel(id, p)),
                    date: m["meta"]["date"].as_f64().unwrap_or(0.0),
                })
                .collect();
            let preview = meta
                .iter()
                .find(|c| c["id"] == id.as_str())
                .and_then(|c| c["preview"].as_str())
                .and_then(|p| picture_rel("categories", p));
            Category {
                id: id.clone(),
                label: cat_label.clone(),
                desc: tr[format!("{id}-desc")].as_str().unwrap_or("").to_string().into(),
                preview,
                mods,
            }
        })
        .filter(|c: &Category| !c.mods.is_empty())
        .collect();

    // the tiles in the catalog's own order, as constants.json lists them
    let order = |id: &str| meta.iter().position(|c| c["id"] == id).unwrap_or(usize::MAX);
    categories.sort_by_key(|c| order(&c.id));

    // the count Home gives is views/catalog/lists.ts modIndex: mods by name, across categories
    let total = categories
        .iter()
        .flat_map(|c| c.mods.iter().map(|m| m.name.to_lowercase()))
        .collect::<std::collections::HashSet<_>>()
        .len();
    // views/catalog/screens.ts recentMods: the catalog's own list of what was added, by name
    let mut recent: Vec<ModCard> = v["mods"]["recentlyAddedMods"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["name"].as_str())
        .filter_map(|name| {
            let name = name.to_lowercase();
            categories.iter().flat_map(|c| c.mods.iter()).find(|m| m.name.to_lowercase() == name).cloned()
        })
        .collect();
    if recent.is_empty() {
        recent = categories.iter().flat_map(|c| c.mods.iter().cloned()).collect();
        recent.sort_by(|a, b| b.date.total_cmp(&a.date));
        recent.truncate(14);
    }
    let news = v["mods"]["modsData"]["news"].as_array().cloned().unwrap_or_default();
    let cfg = &v["constants"]["GIF_CONFIG"];
    let gifs = cfg["themes"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(cfg["gifs"].as_array().into_iter().flatten())
        .filter_map(|(t, g)| Some((t.as_str()?.to_string(), g.as_str()?.to_string())))
        .collect();
    CatalogData { categories, recent, total, news, gifs, heroes }
}

/// One installed mod, as `mods:list` has it.
pub struct Installed {
    pub id: String,
    /// what tells a catalog mod is this one: its category, its catalog name and its style
    pub category_id: String,
    pub catalog_name: String,
    pub style_label: Option<String>,
    pub name: SharedString,
    pub sub: SharedString,
    pub pak: SharedString,
    pub preview: Option<String>,
    pub enabled: bool,
    pub picked: bool,
}

/// The installed mods out of `mods:list`'s answer, and its "N of M slots".
pub fn installed_from(list: &Value, catalog: &CatalogData) -> (Vec<Installed>, Option<(u64, u64)>) {
    let mods = list["installed"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let cat = m["categoryId"].as_str().unwrap_or("");
            let sub = match (cat, m["slot"].as_str().map(|s| s.split(':').collect::<Vec<_>>())) {
                ("cosmetic", Some(parts)) if parts.len() == 3 && parts[0] == "item" => {
                    format!("{} · {}", mm_core::hero_names::display_name(parts[1]), parts[2])
                }
                _ => catalog.category(cat).map(|c| c.label.to_string()).unwrap_or_else(|| cat.replace('-', " ")),
            };
            Installed {
                id: m["id"].as_str().unwrap_or("").to_string(),
                category_id: cat.to_string(),
                catalog_name: m["name"].as_str().unwrap_or("").to_string(),
                style_label: m["styleLabel"].as_str().map(str::to_string),
                name: m["name"].as_str().unwrap_or("?").to_string().into(),
                sub: sub.into(),
                pak: m["files"][0]["relPath"].as_str().unwrap_or("").to_string().into(),
                preview: m["preview"].as_str().and_then(|p| picture_rel(cat, p)),
                enabled: m["enabled"].as_bool().unwrap_or(true),
                picked: false,
            }
        })
        .collect();
    let slots = list["slots"].as_u64().zip(list["slotCeil"].as_u64());
    (mods, slots)
}

/// A switch on the Settings page: the settings key it sets, and its words.
pub struct Toggle {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub on: bool,
}

/// The settings the Settings page shows, out of `settings:get`. Tokens and keys stay out of it.
#[derive(Default)]
pub struct SettingsView {
    pub game_path: Option<String>,
    pub game_lang: String,
    pub ui_lang: String,
    pub theme: String,
    pub ui_scale: f64,
    /// the item table may be patched (`schemaPatch`)
    pub schema_patch: bool,
    /// adult mods are shown (`showAdult`)
    pub show_adult: bool,
    /// starred mods, "<category>|<name>" (`favorites`)
    pub favorites: std::collections::HashSet<String>,
    pub toggles: Vec<Toggle>,
}

pub fn settings_from(v: &Value) -> SettingsView {
    let s = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_string();
    let toggle = |key, label, hint| Toggle { key, label, hint, on: v[key].as_bool().unwrap_or(false) };
    SettingsView {
        game_path: v["dotaGamePath"].as_str().map(str::to_string),
        game_lang: s("langSuffix", "english"),
        ui_lang: s("uiLang", "en"),
        theme: s("theme", "ursa"),
        ui_scale: v["uiScale"].as_f64().unwrap_or(1.0),
        schema_patch: v["schemaPatch"].as_bool().unwrap_or(false),
        show_adult: v["showAdult"].as_bool() == Some(true),
        favorites: v["favorites"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect(),
        toggles: vec![
            toggle("runInBackground", "Keep running in the tray", "When the window is closed, the app stays in the tray"),
            toggle("discordPresence", "Discord status", "Show what you are modding in your Discord profile"),
            toggle("autoPack", "Pack mods together", "Fewer VPK slots: mods share one pak where they can"),
            toggle("modPreview3d", "3D preview in the mod window", "Turn the hero around before installing"),
            toggle("countDownloads", "Count downloads", "Tell the catalog a mod was installed, for its counter"),
            toggle("crashAutoSend", "Send crash reports", "Without asking, after the app recovers from one"),
        ],
    }
}

/// Whether every word of the query is in the text, whatever the case.
pub fn matches(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query.split_whitespace().all(|w| text.contains(&w.to_lowercase()))
}

/// The catalog's mods whose name, category or author has every word of the query, in the
/// catalog's own order. An empty query finds nothing: the window shows its pages then.
pub fn search(catalog: &CatalogData, query: &str) -> Vec<ModCard> {
    if query.trim().is_empty() {
        return vec![];
    }
    catalog
        .categories
        .iter()
        .flat_map(|c| c.mods.iter())
        .filter(|m| matches(query, &format!("{} {} {}", m.name, m.cat_label, m.author)))
        .cloned()
        .collect()
}

/// "Aug 30, 2025" for a catalog date in Unix seconds (days to a civil date, Howard Hinnant's way).
pub fn short_date(unix: f64) -> Option<String> {
    if unix <= 0. {
        return None;
    }
    let z = (unix / 86_400.).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    Some(format!("{} {day}, {year}", MONTHS[(month - 1) as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heroes_mod_is_grouped_under_the_hero_its_name_holds() {
        let heroes: Vec<String> = ["Axe", "Lina", "Nature's Prophet", "Io"].iter().map(|s| s.to_string()).collect();
        assert_eq!(hero_of(&heroes, "Bare Axe"), Some("Axe"));
        assert_eq!(hero_of(&heroes, "lina arcana"), Some("Lina"));
        assert_eq!(hero_of(&heroes, "Nature's Prophet Tree"), Some("Nature's Prophet"));
        // whole words only: "Axel" is nobody, nor is the "io" in "Violet"
        assert_eq!(hero_of(&heroes, "Axel Violet"), None);
    }

    #[test]
    fn a_catalog_date_reads_as_the_4x_window_wrote_it() {
        // Bare Brewmaster's meta.date, shown as "Aug 30, 2025" in the 4.x mod window
        assert_eq!(short_date(1756537726.).as_deref(), Some("Aug 30, 2025"));
        assert_eq!(short_date(951782400.).as_deref(), Some("Feb 29, 2000"));
        assert_eq!(short_date(0.), None);
    }

    #[test]
    fn a_search_wants_every_word_in_any_case_and_order() {
        assert!(matches("night remilia", "Night Stalker Remilia Heroes hrdq"));
        assert!(matches("REMILIA night", "Night Stalker Remilia"));
        assert!(!matches("night zeus", "Night Stalker Remilia"));
        assert!(matches("  ", "anything"));
    }

    #[test]
    fn a_picture_name_is_encoded_as_the_store_keys_it() {
        assert_eq!(
            picture_rel("heroes", "Bare Brewmaster.webp").as_deref(),
            Some("assets/previews/heroes/Bare%20Brewmaster.webp")
        );
        assert_eq!(picture_rel("heroes", "https://example.com/a.webp"), None);
    }
}

/// core/download-counts.ts: how many times each mod was installed, keyed category/group/name and
/// per look under that, a look's hits counting towards the mod's.
#[derive(Default)]
pub struct Downloads {
    counts: std::collections::HashMap<String, u64>,
    sums: std::collections::HashMap<String, u64>,
}

impl Downloads {
    pub fn from(v: &Value) -> Self {
        let mut d = Downloads::default();
        for (k, n) in v.as_object().into_iter().flatten() {
            let Some(n) = n.as_f64().filter(|n| *n >= 0.).map(|n| n as u64) else { continue };
            d.counts.insert(k.clone(), n);
            if let Some(at) = k.rfind('/') {
                *d.sums.entry(k[..at].to_string()).or_default() += n;
            }
        }
        d
    }

    pub fn of(&self, m: &ModCard) -> u64 {
        let key = m.count_key();
        self.counts.get(&key).copied().unwrap_or(0).max(self.sums.get(&key).copied().unwrap_or(0))
    }
}

/// formatCount: 950, 1.2k, 45k, 3.4M
pub fn format_count(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..10_000 => format!("{}k", (n / 100) as f64 / 10.),
        10_000..1_000_000 => format!("{}k", n / 1_000),
        1_000_000..10_000_000 => format!("{}M", (n / 100_000) as f64 / 10.),
        _ => format!("{}M", n / 1_000_000),
    }
}
