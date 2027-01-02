//! What the pages show, read through mm-core or from the real app's files, read-only.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use gpui::SharedString;
use serde_json::Value;

use crate::L;

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home() -> PathBuf {
    env_dir("HOME").or_else(|| env_dir("USERPROFILE")).unwrap_or_default()
}

/// The data folder, the Electron app's (its appData + productName): settings.json, manifest.json.
/// A portable copy keeps its own beside itself (place.rs).
pub fn real_user_data() -> PathBuf {
    // MM_GPUI_USER_DATA=<dir>: another user data folder, such as the sandbox's (`mm-ci sandbox`)
    if let Some(dir) = env_dir("MM_GPUI_USER_DATA") {
        return dir;
    }
    if let Some(dir) = crate::place::portable_data() {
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
/// system may clear it, and the catalog comes back on the next start. A portable copy leaves nothing
/// on the computer, so its cache lies with its data.
pub fn cache_dir() -> PathBuf {
    if let Some(dir) = crate::place::portable_data() {
        return dir.join("window-cache");
    }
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

#[derive(Clone, Default)]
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
    /// one of the user's own packs (pages/custom_packs.rs)
    pub custom: bool,
    /// catalog/preview.ts playablePreview: the clip or sound the preview player opens, whole address
    pub playable: Option<String>,
    /// `type == "pack"` in mods.json (ModCard.tsx isPack)
    pub is_pack: bool,
    /// `type == "guide"` in mods.json (queueing.ts canQueue)
    pub is_guide: bool,
    /// `guideId` in mods.json (ToolMeta.tsx: "warning" paints red, any known guide adds "Гайд")
    pub guide_id: Option<String>,
    /// ToolMeta.tsx: links carry a `source-code` entry -> "Исходники"
    pub has_source_code: bool,
    /// ToolMeta.tsx: `guideId` points at an entry in `guides.json`
    pub has_guide: bool,
}

pub struct Category {
    pub id: String,
    pub label: SharedString,
    pub preview: Option<String>,
    /// catalog/mods.ts isGrouped: modsData[id] ships its mods under `groups`
    pub grouped: bool,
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
    /// `constants.MOD_AUTHOR` and `MOD_SENDER`: curator-added pages per credited name (core/credits.ts)
    pub mod_authors: HashMap<String, String>,
    pub mod_senders: HashMap<String, String>,
    /// `constants.TAG_CONFIGS[cat].map`: catalog-provided tag labels per category (catalog/tags.ts)
    pub tag_labels: HashMap<String, HashMap<String, String>>,
    /// `constants.addToCartRules`: categories hidden from and mods allowed in the install queue (catalog/queueing.ts)
    pub queue_hidden_cats: HashSet<String>,
    pub queue_allowed_mods: HashMap<String, Vec<String>>,
    /// `guides.json`: inline how-tos keyed by guideId (ui/guide.ts)
    pub guides: HashMap<String, Value>,
    /// `constants.categoryNotes`: what its maintainer says over a category
    pub notes: HashMap<String, String>,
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

    /// catalog/mods.ts canBeInstalled: has an archive of its own or on any look
    pub fn can_be_installed(&self) -> bool {
        let is_arc = |f: Option<&str>| f.is_some_and(|s| {
            let l = s.to_ascii_lowercase();
            l.ends_with(".vpk") || l.ends_with(".zip")
        });
        is_arc(self.file.as_deref()) || self.styles.iter().any(|s| is_arc(s.file.as_deref()))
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

/// ui/theme-list.ts: the eight heroes the mascot goes round.
pub const THEME_HEROES: [&str; 8] = ["ursa", "brew", "fura", "storm", "invoker", "meepo", "bh", "axe"];

/// The hero whose face a theme has; the app's own themes and the user's have none, and wear a wheel
/// of their colours (theme_menu.rs `wheel`).
pub fn mascot_hero(theme: &str) -> Option<&'static str> {
    THEME_HEROES.iter().find(|h| **h == theme).copied()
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

/// catalog/preview.ts playablePreview: the first preview link that is a clip or a sound, a path in
/// the catalog made a whole address (ui/media.ts resolveUrl).
fn playable_preview(m: &Value) -> Option<String> {
    let url = m["links"].as_array()?.iter().filter(|l| l["type"] == "preview").filter_map(|l| l["url"].as_str()).find(|u| crate::pages::is_clip(u))?;
    let low = url.to_ascii_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return Some(url.to_string());
    }
    Some(format!("{}/{}", mm_core::RAW_BASE, url.split('/').map(encode).collect::<Vec<_>>().join("/")))
}

pub const CLIP_PREFIX: &str = "clip:";

/// Video clip extension (`.mp4` or `.webm`), ignoring query/fragment. Audio is not a video clip.
pub fn video_ext(url: &str) -> Option<&'static str> {
    let clean = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    if clean.ends_with(".mp4") {
        Some("mp4")
    } else if clean.ends_with(".webm") {
        Some("webm")
    } else {
        None
    }
}

/// Strip the clip poster marker if this preview ref refers to a clip whose frame is extracted.
pub fn clip_poster_url(rel: &str) -> Option<&str> {
    rel.strip_prefix(CLIP_PREFIX)
}

fn full_preview_url(cat: &str, name: &str) -> String {
    let low = name.to_ascii_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return name.to_string();
    }
    let rel = if name.starts_with("assets/previews/") { name.to_string() } else { format!("assets/previews/{cat}/{name}") };
    format!("{}/{}", mm_core::RAW_BASE, rel.split('/').map(encode).collect::<Vec<_>>().join("/"))
}

/// First preview link that is a video clip (mp4/webm), resolved to a full URL.
fn video_preview(m: &Value) -> Option<String> {
    let url = m["links"]
        .as_array()?
        .iter()
        .filter(|l| l["type"] == "preview")
        .filter_map(|l| l["url"].as_str())
        .find(|u| video_ext(u).is_some())?;
    let low = url.to_ascii_lowercase();
    if low.starts_with("https://") || low.starts_with("http://") {
        return Some(url.to_string());
    }
    Some(format!("{}/{}", mm_core::RAW_BASE, url.split('/').map(encode).collect::<Vec<_>>().join("/")))
}

/// A catalog mod's or style's preview ref: a still picture path for `PreviewStore`, or a
/// `clip:<url>` poster ref when only a video clip (mp4/webm) is present.
pub fn card_preview(cat: &str, preview: Option<&str>, m: Option<&Value>) -> Option<String> {
    if let Some(p) = preview {
        if let Some(rel) = picture_rel(cat, p) {
            return Some(rel);
        }
        if video_ext(p).is_some() {
            return Some(format!("{CLIP_PREFIX}{}", full_preview_url(cat, p)));
        }
    }
    m.and_then(video_preview).map(|url| format!("{CLIP_PREFIX}{url}"))
}

/// A catalog picture's path as `PreviewStore` takes it (preview_cache::pictures_in).
pub fn picture_rel(cat: &str, name: &str) -> Option<String> {
    let l = name.to_ascii_lowercase();
    if name.is_empty() || l.starts_with("http:") || l.starts_with("https:") || l.starts_with(CLIP_PREFIX) || video_ext(name).is_some() {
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
        if needle.is_empty() {
            return false;
        }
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
        if role == "author"
            && let Some(a) = m["author"].as_str()
        {
            add(a, None);
        }
        for l in links.into_iter().flatten().filter(|l| l["type"] == role) {
            add(l["url"].as_str().unwrap_or(""), l["name"].as_str());
        }
    }
    out
}

/// core/catalog-translation.ts: a category's name out of the catalog's translations, keyed by the
/// language ({ "en": { "shaders": ... } }) or in the old flat map; the window's language first.
fn catalog_word<'a>(translations: &'a Value, id: &str, lang: &str) -> Option<&'a str> {
    let word = |v: &'a Value| v.as_str().filter(|w| !w.trim().is_empty());
    let base = lang.split('-').next().unwrap_or(lang);
    [lang, base, "en"].into_iter().find_map(|l| word(&translations[l][id])).or_else(|| word(&translations[id]))
}

/// catalog/category-note.ts: the catalog maintainer's notes, HTML by category, those switched on.
fn category_notes(v: &Value) -> HashMap<String, String> {
    let on = |n: &Value| n["enabled"] != false && n["text"].as_str().is_some_and(|t| !t.trim().is_empty());
    v.as_object().into_iter().flatten().filter(|(_, n)| on(n)).map(|(id, n)| (id.clone(), n["text"].as_str().unwrap_or("").to_string())).collect()
}

pub fn parse_catalog(v: &Value) -> CatalogData {
    let tr = &v["constants"]["translations"];
    let ui_lang = match crate::i18n::lang() {
        crate::i18n::Lang::Ru => "ru",
        crate::i18n::Lang::En => "en",
        crate::i18n::Lang::Zh => "zh-CN",
    };
    let guides = v["guides"].as_object();
    let heroes: Vec<String> =
        v["constants"]["HEROES_LIST"].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)).collect();
    let str_map = |val: &Value| -> HashMap<String, String> {
        val.as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect()
    };
    let author_pages = str_map(&v["constants"]["MOD_AUTHOR"]);
    let sender_pages = str_map(&v["constants"]["MOD_SENDER"]);
    let tag_labels: HashMap<String, HashMap<String, String>> = v["constants"]["TAG_CONFIGS"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(cat, cfg)| (cat.clone(), str_map(&cfg["map"])))
        .collect();
    let rules = &v["constants"]["addToCartRules"];
    let queue_hidden_cats: HashSet<String> = rules["hiddenCategories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(str::to_string))
        .collect();
    let queue_allowed_mods: HashMap<String, Vec<String>> = rules["allowedMods"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(cat, list)| {
            let names = list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect();
            (cat.clone(), names)
        })
        .collect();
    let guides_map: HashMap<String, Value> = guides
        .into_iter()
        .flatten()
        .map(|(k, val)| (k.clone(), val.clone()))
        .collect();
    let label = |id: &str| -> SharedString { crate::words::cat_name(id, catalog_word(tr, id, ui_lang)).into() };
    let Some(data) = v["mods"]["modsData"].as_object() else { return CatalogData::default() };
    let meta: Vec<&Value> = v["constants"]["categories"].as_array().map(|a| a.iter().collect()).unwrap_or_default();

    let mut categories: Vec<Category> = data
        .iter()
        .filter(|(id, _)| id.as_str() != "news")
        .map(|(id, node)| {
            type GroupList<'a> = ((Option<String>, Option<String>), &'a Value);
            let grouped = matches!(node, Value::Object(o) if o.get("groups").and_then(Value::as_array).is_some());
            let lists: Vec<GroupList<'_>> = match node {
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
                            preview: card_preview(id, st["preview"].as_str(), None),
                        })
                        .collect(),
                    // ModCard.tsx: `m.author || m.sender`, as the catalog writes it
                    author: m["author"].as_str().or(m["sender"].as_str()).unwrap_or("").to_string().into(),
                    authors: mod_authors(m),
                    tags: m["tags"]
                        .as_object()
                        .map(|t| t.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone().into()).collect())
                        .unwrap_or_default(),
                    preview: card_preview(id, m["preview"].as_str(), Some(m)),
                    date: m["meta"]["date"].as_f64().unwrap_or(0.0),
                    custom: false,
                    is_pack: m["type"] == "pack",
                    playable: playable_preview(m),
                    is_guide: m["type"] == "guide",
                    guide_id: m["guideId"].as_str().map(str::to_string),
                    has_source_code: m["links"].as_array().into_iter().flatten().any(|l| l["type"] == "source-code"),
                    has_guide: m["guideId"].as_str().is_some_and(|g| guides.is_some_and(|all| all.contains_key(g))),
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
                preview,
                grouped,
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
    // views/catalog/screens.ts recentMods: the catalog's own list of what was added, by name. A mod
    // put in twice is named twice there, and is one card here
    let mut named = std::collections::HashSet::new();
    let mut recent: Vec<ModCard> = v["mods"]["recentlyAddedMods"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["name"].as_str())
        .map(str::to_lowercase)
        .filter(|name| named.insert(name.clone()))
        .filter_map(|name| {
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
    CatalogData {
        categories,
        recent,
        total,
        news,
        gifs,
        heroes,
        mod_authors: author_pages,
        mod_senders: sender_pages,
        tag_labels,
        queue_hidden_cats,
        queue_allowed_mods,
        guides: guides_map,
        notes: category_notes(&v["constants"]["categoryNotes"]),
    }
}

/// One installed mod, as `mods:list` has it (renderer/library/types.ts LibRecord).
pub struct Installed {
    pub id: String,
    /// what tells a catalog mod is this one: its category, its catalog name and its style
    pub category_id: String,
    pub catalog_name: String,
    pub style_label: Option<String>,
    pub name: SharedString,
    /// what kind of mod it is, as the row's meta line says it
    pub sub: SharedString,
    #[allow(dead_code)]
    pub pak: SharedString,
    pub preview: Option<String>,
    pub enabled: bool,
    /// a pack of several mods in one pak, and its members
    pub pack: bool,
    pub members: Vec<Member>,
    /// library/order.ts pakOf: the number of its pakNN_dir.vpk, the load order's key
    pub pak_no: Option<u32>,
    /// pakFileName: the file as the mods folder names it, `.off` when it is switched off
    pub pak_file: Option<String>,
    pub cosmetic: bool,
    pub font: bool,
    pub cursor: bool,
    /// isPackableRec: a pak of its own that can go into a pack
    pub packable: bool,
    /// recognised as a catalog mod by its files (rec.match)
    pub matched: bool,
    /// the app built it here (record.generated)
    pub made: bool,
    /// the one file with every look of the item builder (generated.itemFiles)
    pub looks_pak: bool,
    /// that file while its looks stand in the list themselves: it comes and goes with them, so it
    /// has no row and no count of its own
    pub behind_looks: bool,
    /// event:<id> for an event reward
    pub source: Option<String>,
    pub tags: Vec<Tag>,
    /// slot_zones.rs: the part of the load order the mod keeps to (mods:list "zone")
    pub zone_priority: bool,
    /// when it was put in, ms (record.installedAt)
    pub installed_at: u64,
    /// the author published a newer version (mods:list updateAvailable)
    pub update_available: bool,
    /// the mods this one takes turns with (mods:list "turns")
    pub turns: Vec<String>,
    /// a patch changed or removed the mod's files (mods:list prePatch)
    pub pre_patch: bool,
    /// heroes in one file (record.subjects)
    pub subjects: u64,
    /// the item pictures were taken out for good (record.noItemIcons)
    pub no_item_icons: bool,
    /// the core's verdict on publishing it to the catalog: "ok", or what it lacks, or empty
    pub publish: String,
    /// a lang *_dir.vpk: export, unpack and the item icons apply (record-actions.ts langDir)
    pub lang_dir: bool,
    /// the heroes whose recolour is on in it, each with what changes when it is built again
    pub paints: Vec<(String, String)>,
}

/// `Installed::paints` of a record of the library.
fn paints_of(m: &Value) -> Vec<(String, String)> {
    let on = |r: &&Value| r["enabled"].as_bool().unwrap_or(true);
    let all = std::iter::once(m).filter(on).flat_map(|m| std::iter::once(m).chain(m["members"].as_array().into_iter().flatten()));
    let paint = |r: &Value| Some((r["generated"]["paint"].as_str()?.to_string(), format!("{} {} {}", r["id"], r["files"], r["updatedAt"])));
    all.filter(on).filter_map(paint).collect()
}

/// A pack's member (types.ts Member).
#[derive(Clone)]
pub struct Member {
    pub id: String,
    pub category_id: String,
    pub name: String,
    pub style_label: Option<String>,
    pub enabled: bool,
    pub meta: String,
    #[allow(dead_code)]
    pub preview: Option<String>,
}

/// A pill after a row's name (library/model.ts Tag), dressed by its kind.
#[derive(Clone)]
pub struct Tag {
    pub kind: TagKind,
    pub icon: Option<&'static str>,
    pub text: String,
    pub title: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum TagKind {
    Plain,
    Match,
    Schema,
    Warn,
    Covered,
    Dup,
}

/// A file somebody put into the mods folder by hand (types.ts ExternalFile).
pub struct External {
    pub key: String,
    pub name: String,
    pub file_name: Option<String>,
    pub size: Option<String>,
    pub sub: String,
    pub enabled: bool,
    pub dup: bool,
    pub own: bool,
    /// a cursor or font set: adopted whole, never switched
    pub simple: bool,
    pub tags: Vec<Tag>,
    pub adopt: Option<String>,
    pub splittable: bool,
    pub icon: &'static str,
}

fn lang_pak(m: &Value) -> Option<&str> {
    m["files"].as_array()?.iter().find_map(|f| {
        let rel = f["relPath"].as_str()?;
        let low = rel.to_lowercase();
        (f["root"] == "lang" && low.starts_with("pak") && low.ends_with("_dir.vpk") && low[3..low.len() - 8].chars().all(|c| c.is_ascii_digit()))
            .then_some(rel)
    })
}

/// core/installed.ts matchLabel: the catalog mods a file turned out to be, best first.
fn match_label(m: &Value) -> Option<String> {
    let list = m["match"].as_array().filter(|a| !a.is_empty())?;
    Some(
        list.iter()
            .map(|x| {
                let n = x["name"].as_str().unwrap_or("").to_string();
                match x["styleLabel"].as_str() {
                    Some(s) if !s.is_empty() => format!("{n} · {s}"),
                    _ => n,
                }
            })
            .collect::<Vec<_>>()
            .join(" / "),
    )
}

/// views/library/rows.ts coveredTag: switched on, and another mod loaded earlier wins its files.
fn covered_tag(m: &Value, enabled: bool) -> Option<Tag> {
    let by = m["coveredBy"].as_array().filter(|a| !a.is_empty() && enabled)?;
    let total: u64 = by.iter().map(|c| c["files"].as_u64().unwrap_or(0)).sum();
    let who = by
        .iter()
        .map(|c| format!("«{}» ({})", c["name"].as_str().unwrap_or(""), c["files"].as_u64().unwrap_or(0)))
        .collect::<Vec<_>>()
        .join(", ");
    Some(Tag {
        kind: TagKind::Covered,
        icon: Some("layers"),
        text: L!("перекрыт"),
        title: L!(
            "Файлов перекрыто: {0} — {1}. Побеждает мод, который загружается раньше; порядок меняется правой кнопкой.",
            total,
            who
        ),
    })
}

fn record_tags(m: &Value, enabled: bool) -> Vec<Tag> {
    let mut out = vec![];
    if let Some(label) = match_label(m) {
        out.push(Tag { kind: TagKind::Match, icon: None, text: label, title: String::new() });
    } else if let Some(info) = m["info"].as_str().filter(|s| !s.is_empty()) {
        out.push(Tag { kind: TagKind::Plain, icon: None, text: info.to_string(), title: String::new() });
    }
    if !m["generated"].is_null() && m["generated"] != false {
        let name = m["name"].as_str().unwrap_or("");
        out.push(Tag {
            kind: TagKind::Plain,
            icon: Some("lock"),
            text: L!("файл менеджера"),
            title: L!("Этот файл собрало приложение для «{0}». Не удаляй его вручную: мод убирается здесь, а пропавший файл приложение соберёт заново при запуске.", name),
        });
    }
    if m["schemaCount"].as_u64().unwrap_or(0) > 0 {
        out.push(if m["schemaLive"] == true {
            Tag { kind: TagKind::Schema, icon: Some("auto_awesome"), text: L!("эффекты"), title: L!("Мод меняет схему предметов: его эффекты и иконки собраны в общую таблицу") }
        } else {
            Tag {
                kind: TagKind::Warn,
                icon: Some("error"),
                text: L!("нужны правки"),
                title: L!("Мод меняет схему предметов. Без правок схемы встанет только модель — эффекты и иконки работать не будут."),
            }
        });
    }
    out.extend(covered_tag(m, enabled));
    if m["staleMap"] == true {
        out.push(Tag { kind: TagKind::Warn, icon: Some("history"), text: L!("старая карта"), title: String::new() });
    }
    let pp = &m["prePatch"];
    if pp["changed"].as_u64().unwrap_or(0) > 0 || pp["removed"].as_u64().unwrap_or(0) > 0 {
        out.push(Tag { kind: TagKind::Warn, icon: Some("history"), text: L!("до патча"), title: String::new() });
    }
    if m["updateAvailable"] == true {
        out.push(Tag {
            kind: TagKind::Schema,
            icon: Some("upgrade"),
            text: L!("новая версия"),
            title: L!("Автор выложил новую версию мода. Обнови его правой кнопкой: файл скачается заново, а место в порядке загрузки и включённость останутся."),
        });
    }
    out
}

/// The installed mods out of `mods:list`'s answer, the files nobody installed, and "N of M slots".
pub fn installed_from(list: &Value, catalog: &CatalogData) -> (Vec<Installed>, Vec<External>, Option<(u64, u64)>) {
    let kind_of = |cat: &str, m: &Value| -> String {
        match (cat, m["slot"].as_str().map(|s| s.split(':').collect::<Vec<_>>())) {
            ("cosmetic", Some(parts)) if parts.len() == 3 && parts[0] == "item" => {
                format!("{} · {}", mm_core::hero_names::display_name(parts[1]), crate::pages::slot_label(parts[2]))
            }
            // the file the app itself built out of the game's items
            ("imported", _) if m["generated"].is_object() => L!("Собрано приложением"),
            _ => catalog.category(cat).map(|c| c.label.to_string()).unwrap_or_else(|| crate::words::cat_name(cat, None)),
        }
    };
    let records = || list["installed"].as_array().into_iter().flatten();
    let looks_on = records().any(|m| m["categoryId"] == "cosmetic" && m["enabled"] != false);
    let mods = records()
        .map(|m| {
            let cat = m["categoryId"].as_str().unwrap_or("");
            let enabled = m["enabled"].as_bool().unwrap_or(true);
            let roots: Vec<&str> = m["files"].as_array().into_iter().flatten().filter_map(|f| f["root"].as_str()).collect();
            let pak = lang_pak(m);
            let pack = m["kind"] == "pack";
            Installed {
                id: m["id"].as_str().unwrap_or("").to_string(),
                paints: paints_of(m),
                category_id: cat.to_string(),
                catalog_name: m["name"].as_str().unwrap_or("").to_string(),
                style_label: m["styleLabel"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                // written in the language of that day: said again in today's
                name: match m["generated"]["picks"].as_u64() {
                    Some(0) if m["generated"]["itemFiles"] == true => L!("Стандартная косметика у всех").into(),
                    Some(n) if m["generated"]["itemFiles"] == true => L!("Предметы героев: {0}", n).into(),
                    _ => m["name"].as_str().unwrap_or("?").to_string().into(),
                },
                sub: kind_of(cat, m).into(),
                pak: m["files"][0]["relPath"].as_str().unwrap_or("").to_string().into(),
                preview: m["preview"].as_str().and_then(|p| picture_rel(cat, p)),
                enabled,
                pack,
                members: m["members"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| {
                        let mc = x["categoryId"].as_str().unwrap_or("");
                        Member {
                            id: x["id"].as_str().unwrap_or("").to_string(),
                            category_id: mc.to_string(),
                            name: x["name"].as_str().unwrap_or("?").to_string(),
                            style_label: x["styleLabel"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
                            enabled: x["enabled"].as_bool().unwrap_or(true),
                            meta: x["info"].as_str().map(str::to_string).unwrap_or_else(|| kind_of(mc, x)),
                            preview: x["preview"].as_str().and_then(|p| picture_rel(mc, p)),
                        }
                    })
                    .collect(),
                pak_no: pak.and_then(|p| p[3..p.find('_').unwrap_or(3)].parse().ok()),
                pak_file: pak.map(|p| if enabled { p.to_string() } else { format!("{p}.off") }),
                cosmetic: cat == "cosmetic",
                font: roots.contains(&"fonts"),
                cursor: roots.contains(&"cursor"),
                packable: !pack && !["fonts", "cursors"].contains(&cat) && pak.is_some(),
                matched: m["match"].as_array().is_some_and(|a| !a.is_empty()),
                made: m["generated"].is_object(),
                looks_pak: m["generated"]["itemFiles"] == true,
                behind_looks: m["generated"]["itemFiles"] == true && enabled && looks_on,
                source: m["source"].as_str().map(str::to_string),
                tags: record_tags(m, enabled),
                zone_priority: m["zone"] == "priority",
                installed_at: m["installedAt"].as_f64().unwrap_or(0.) as u64,
                update_available: m["updateAvailable"] == true,
                turns: m["turns"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                pre_patch: m["prePatch"].is_object(),
                subjects: m["subjects"].as_u64().unwrap_or(0),
                no_item_icons: m["noItemIcons"] == true,
                publish: m["publish"].as_str().unwrap_or("").to_string(),
                lang_dir: m["files"].as_array().into_iter().flatten().any(|f| {
                    f["root"] == "lang" && f["relPath"].as_str().is_some_and(|p| p.to_lowercase().ends_with("_dir.vpk"))
                }),
            }
        })
        .collect();
    let external = list["external"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let kind = f["kind"].as_str().unwrap_or("");
            let simple = kind == "cursor" || kind == "font";
            let own = f["own"] == true;
            let dup = f["duplicateOf"].as_str().map(str::to_string);
            let matched = match_label(f);
            let info = f["info"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
            let file_name = f["fileName"].as_str().map(str::to_string);
            let name = if kind == "cursor" { L!("Курсор в игре") } else { f["name"].as_str().unwrap_or("?").to_string() };
            let mut tags = vec![];
            if own {
                tags.push(Tag {
                    kind: TagKind::Plain,
                    icon: Some("lock"),
                    text: L!("файл менеджера"),
                    title: L!("Этот файл собрало приложение, он нужен модам. Не удаляй его вручную: пропавший файл приложение соберёт заново при запуске."),
                });
            } else if let Some(d) = &dup {
                tags.push(Tag { kind: TagKind::Dup, icon: Some("content_copy"), text: L!("копия"), title: L!("Тот же файл уже стоит как «{0}» — эта копия лишняя", d) });
            } else if let Some(mt) = &matched {
                tags.push(Tag { kind: TagKind::Match, icon: None, text: mt.clone(), title: String::new() });
            } else if let Some(i) = &info {
                tags.push(Tag { kind: TagKind::Plain, icon: None, text: i.clone(), title: String::new() });
            }
            let enabled = f["enabled"].as_bool().unwrap_or(true);
            tags.extend(covered_tag(f, enabled));
            let what = match () {
                _ if kind == "cursor" => "resource/cursor".to_string(),
                _ if kind == "font" => L!("шрифт · panorama/fonts"),
                _ if own => L!("собран приложением, не удалять"),
                _ if dup.is_some() => L!("копия «{0}»", dup.clone().unwrap_or_default()),
                _ if matched.is_some() => L!("мод из каталога"),
                _ if info.is_some() => L!("опознан по содержимому"),
                _ => L!("внешний файл"),
            };
            External {
                key: f["key"].as_str().unwrap_or("").to_string(),
                file_name: file_name.filter(|n| !simple && *n != name),
                size: (!simple).then(|| format!("{:.1} MB", f["size"].as_f64().unwrap_or(0.) / 1_048_576.)),
                sub: what,
                enabled,
                dup: dup.is_some(),
                own,
                simple,
                tags,
                adopt: (dup.is_none() && !own).then(|| {
                    if matched.is_some() { L!("Привязать к каталогу и управлять как обычным модом") } else { L!("Взять файл к себе — дальше как у обычного мода") }
                }),
                splittable: f["subjects"].as_u64().unwrap_or(0) >= 2,
                icon: match kind {
                    "cursor" => "arrow_selector_tool",
                    "font" => "text_fields",
                    _ => "folder_zip",
                },
                name,
            }
        })
        .collect();
    let slots = list["slots"].as_u64().zip(list["slotCeil"].as_u64());
    (mods, external, slots)
}

/// A switch on the Settings page: the settings key it sets, and its value.
pub struct Toggle {
    pub key: &'static str,
    pub on: bool,
}

impl SettingsView {
    /// Until the core has answered `settings:get`. The game counts as found: Install pressed in the first
    /// second said to name the folder of a game that was named long ago. The core looks for itself
    /// before it writes, so a folder that is not there is still refused.
    pub fn unread() -> SettingsView {
        SettingsView { dota_path_valid: true, ..SettingsView::default() }
    }
}

/// The settings the Settings page shows, out of `settings:get`. Tokens and keys stay out of it.
#[derive(Default)]
pub struct SettingsView {
    pub game_path: Option<String>,
    pub dota_path_valid: bool,
    pub game_lang: String,
    pub ui_lang: String,
    pub theme: String,
    /// the item table may be patched (`schemaPatch`)
    pub schema_patch: bool,
    /// adult mods are shown (`showAdult`)
    pub show_adult: bool,
    /// starred mods, "<category>|<name>" (`favorites`)
    pub favorites: std::collections::HashSet<String>,
    pub toggles: Vec<Toggle>,
    /// each hero's own pedestal, hero id to model (`heroPedestals`)
    pub pedestals: HashMap<String, String>,
    /// each hero's pedestal moved up or down, in the game's units (`heroPedestalHeights`)
    pub pedestal_heights: HashMap<String, i64>,
    /// where the 3D view opens (`preview3d`, pages/pref3d.rs)
    pub preview3d: crate::pages::pref3d::Prefs3d,
    /// the keys given to the window's actions (`hotkeys`)
    pub hotkeys: crate::hotkeys::Hotkeys,
}

impl SettingsView {
    /// One of the pedestal's two settings as it is now kept.
    pub fn note_pedestal(&mut self, key: &str, v: &Value) {
        let entries = || v.as_object().into_iter().flatten();
        match key {
            "heroPedestals" => {
                self.pedestals = entries().filter_map(|(h, m)| Some((h.clone(), m.as_str()?.to_string()))).collect();
            }
            "heroPedestalHeights" => {
                let heights = entries().filter_map(|(h, n)| Some((h.clone(), n.as_f64()?.round() as i64)));
                self.pedestal_heights = heights.collect();
            }
            _ => {}
        }
    }
}

pub fn settings_from(v: &Value) -> SettingsView {
    let s = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_string();
    let toggle = |key| Toggle { key, on: v[key].as_bool().unwrap_or(false) };
    let mut view = SettingsView {
        game_path: v["dotaGamePath"].as_str().map(str::to_string),
        dota_path_valid: v["dotaPathValid"].as_bool().unwrap_or(false),
        game_lang: s("langSuffix", "english"),
        ui_lang: s("uiLang", "en"),
        theme: s("theme", "ursa"),
        schema_patch: v["schemaPatch"].as_bool().unwrap_or(false),
        show_adult: v["showAdult"].as_bool() == Some(true),
        preview3d: crate::pages::pref3d::Prefs3d::from_settings(v),
        hotkeys: crate::hotkeys::Hotkeys::from_settings(v),
        favorites: v["favorites"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect(),
        toggles: vec![
            toggle("runInBackground"),
            toggle("discordPresence"),
            toggle("restUnfocused"),
            toggle("autoPack"),
            toggle("modPreview3d"),
            toggle("countDownloads"),
            toggle("crashAutoSend"),
        ],
        ..Default::default()
    };
    for key in ["heroPedestals", "heroPedestalHeights"] {
        view.note_pedestal(key, &v[key]);
    }
    view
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
        .filter(|m| matches(query, &format!("{} {} {} {}", m.name, crate::words::catalog_name(&m.name), m.cat_label, m.author)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_is_missing_only_once_the_settings_say_so() {
        assert!(SettingsView::unread().dota_path_valid);
        assert!(!settings_from(&serde_json::json!({ "dotaPathValid": false })).dota_path_valid);
    }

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
    fn the_library_reads_records_packs_and_foreign_files_from_mods_list() {
        let list = serde_json::json!({
            "installed": [
                { "id": "a", "name": "Vizor Hud", "categoryId": "hud", "enabled": false,
                  "files": [{ "root": "lang", "relPath": "pak31_dir.vpk" }] },
                { "id": "p", "name": "Set", "kind": "pack", "categoryId": "heroes", "enabled": true,
                  "files": [{ "root": "lang", "relPath": "pak40_dir.vpk" }],
                  "members": [{ "id": "m1", "name": "Bare Axe", "categoryId": "heroes", "enabled": false }] }
            ],
            "external": [
                { "key": "k1", "kind": "vpk", "name": "pak77_dir.vpk", "fileName": "pak77_dir.vpk", "size": 2097152,
                  "own": false, "duplicateOf": "Vizor Hud", "subjects": 3 }
            ],
            "slots": 2, "slotCeil": 98
        });
        let (mods, external, slots) = installed_from(&list, &CatalogData::default());
        assert_eq!(slots, Some((2, 98)));
        // a switched-off mod's file carries the .off the core renames it to
        assert_eq!(mods[0].pak_no, Some(31));
        assert_eq!(mods[0].pak_file.as_deref(), Some("pak31_dir.vpk.off"));
        assert!(mods[0].packable && !mods[1].packable);
        assert!(mods[1].pack && mods[1].members.len() == 1 && !mods[1].members[0].enabled);
        let f = &external[0];
        assert!(f.dup && f.splittable && f.adopt.is_none());
        assert_eq!(f.size.as_deref(), Some("2.0 MB"));
        assert!(f.tags.iter().any(|t| matches!(t.kind, TagKind::Dup)));
    }

    #[test]
    fn the_file_built_of_the_looks_has_no_row_beside_them() {
        let behind = |look_on: bool, file_on: bool| {
            let list = serde_json::json!({ "installed": [
                { "id": "l", "name": "Bladeform Legacy", "categoryId": "cosmetic", "enabled": look_on, "slot": "item:juggernaut:hero_base", "itemId": "9059" },
                { "id": "f", "name": "x", "categoryId": "imported", "enabled": file_on, "generated": { "itemFiles": true, "picks": 1 },
                  "files": [{ "root": "lang", "relPath": "pak02_dir.vpk" }] }
            ] });
            let mods = installed_from(&list, &CatalogData::default()).0;
            assert!(!mods[0].behind_looks);
            mods[1].behind_looks
        };
        assert!(behind(true, true));
        assert!(!behind(true, false), "switched off, it needs a row to be switched on");
        assert!(!behind(false, true), "with no look on, it holds the default cosmetics alone");
    }

    #[test]
    fn a_category_is_named_from_either_shape_of_the_translations() {
        let flat = serde_json::json!({ "shaders": "Shaders" });
        assert_eq!(catalog_word(&flat, "shaders", "ru"), Some("Shaders"));
        let keyed = serde_json::json!({ "en": { "shaders": "Shaders", "new": "New" }, "ru": { "shaders": "Шейдеры" }, "zh": { "shaders": "着色器" } });
        assert_eq!(catalog_word(&keyed, "shaders", "ru"), Some("Шейдеры"));
        assert_eq!(catalog_word(&keyed, "shaders", "zh-CN"), Some("着色器"));
        assert_eq!(catalog_word(&keyed, "new", "ru"), Some("New"));
        assert_eq!(catalog_word(&keyed, "none", "ru"), None);
    }

    #[test]
    fn a_clip_in_the_catalog_gets_its_whole_address_and_a_video_site_is_no_clip() {
        let of = |url: &str| playable_preview(&serde_json::json!({ "links": [{ "type": "author", "url": "a.mp4" }, { "type": "preview", "url": url }] }));
        assert_eq!(of("assets/previews/huds/My HUD.mp4"), Some(format!("{}/assets/previews/huds/My%20HUD.mp4", mm_core::RAW_BASE)));
        assert_eq!(of("https://x.dev/a.webm").as_deref(), Some("https://x.dev/a.webm"));
        assert_eq!(of("https://youtu.be/abc"), None);
        assert_eq!(playable_preview(&serde_json::json!({})), None);
    }

    #[test]
    fn only_a_note_switched_on_and_not_empty_is_shown() {
        let notes = category_notes(&serde_json::json!({
            "emblems": { "text": "Type <code>x</code>" },
            "parts": { "enabled": false, "text": "off" },
            "huds": { "enabled": true, "text": "  " }
        }));
        assert_eq!(notes.len(), 1);
        assert!(notes.contains_key("emblems"));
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
        assert_eq!(picture_rel("terrains", "Simple Dark Terrain Minify.mp4"), None);
    }

    #[test]
    fn a_mod_with_only_a_clip_asks_for_a_poster_and_one_with_a_picture_does_not() {
        let catalog = parse_catalog(&serde_json::json!({
            "constants": { "categories": [{ "id": "terrains" }] },
            "mods": {
                "modsData": {
                    "terrains": {
                        "mods": [
                            {
                                "name": "Simple Dark Terrain Minify",
                                "links": [{ "type": "preview", "url": "assets/previews/terrains/Simple Dark Terrain Minify.mp4" }]
                            },
                            {
                                "name": "Clip In Preview Field",
                                "preview": "Demo Clip.webm"
                            },
                            {
                                "name": "Has Still Picture",
                                "preview": "Still.webp",
                                "links": [{ "type": "preview", "url": "assets/previews/terrains/Still.mp4" }]
                            },
                            {
                                "name": "Audio Only",
                                "links": [{ "type": "preview", "url": "assets/previews/sounds/hit.mp3" }]
                            }
                        ]
                    }
                }
            }
        }));
        let by = |name: &str| catalog.categories[0].mods.iter().find(|m| m.name == name).unwrap();

        let mp4 = by("Simple Dark Terrain Minify");
        assert_eq!(
            mp4.preview.as_deref().and_then(clip_poster_url),
            Some(format!("{}/assets/previews/terrains/Simple%20Dark%20Terrain%20Minify.mp4", mm_core::RAW_BASE).as_str())
        );

        let webm = by("Clip In Preview Field");
        assert_eq!(
            webm.preview.as_deref().and_then(clip_poster_url),
            Some(format!("{}/assets/previews/terrains/Demo%20Clip.webm", mm_core::RAW_BASE).as_str())
        );

        let still = by("Has Still Picture");
        assert_eq!(still.preview.as_deref(), Some("assets/previews/terrains/Still.webp"));
        assert_eq!(still.preview.as_deref().and_then(clip_poster_url), None);

        let audio = by("Audio Only");
        assert_eq!(audio.preview, None);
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
