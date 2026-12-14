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

/// renderer/core/constants.ts RAIL_SECTIONS, in English.
pub const RAIL_SECTIONS: &[(&str, &[&str])] = &[
    ("Heroes", &["heroes", "hero-items", "herofx", "hero-sounds"]),
    (
        "World",
        &[
            "terrains", "trees", "river", "creeps", "neutral-creeps", "towers", "roshan", "ancient", "tormentor", "wards",
            "couriers", "pedestal", "creep-deny",
        ],
    ),
    ("Effects", &["shaders", "ti-bp-effects", "item-effects", "ranged-attack", "high-five"]),
    (
        "Interface",
        &[
            "backgrounds", "huds", "parts", "emblems", "versus-screens", "item-icons", "hero-icons", "ranks", "pings",
            "cursors", "fonts",
        ],
    ),
    ("Sound", &["announcers", "mega-kill", "music", "sounds"]),
    ("Other", &["packs", "optimization", "other", "tools", "guides", "sites"]),
];

#[derive(Clone)]
pub struct ModCard {
    pub name: SharedString,
    pub cat_label: SharedString,
    pub author: SharedString,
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
}

impl CatalogData {
    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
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

pub fn parse_catalog(v: &Value) -> CatalogData {
    let tr = &v["constants"]["translations"];
    let label = |id: &str| -> SharedString { tr[id].as_str().unwrap_or(id).to_string().into() };
    let Some(data) = v["mods"]["modsData"].as_object() else { return CatalogData::default() };
    let meta: Vec<&Value> = v["constants"]["categories"].as_array().map(|a| a.iter().collect()).unwrap_or_default();

    let mut categories: Vec<Category> = data
        .iter()
        .filter(|(id, _)| id.as_str() != "news")
        .map(|(id, node)| {
            let lists: Vec<&Value> = match node {
                Value::Array(_) => vec![node],
                Value::Object(o) => match o.get("groups").and_then(Value::as_array) {
                    Some(groups) => groups.iter().filter_map(|g| g.get("mods")).collect(),
                    None => o.get("mods").into_iter().collect(),
                },
                _ => vec![],
            };
            let cat_label = label(id);
            let mods = lists
                .into_iter()
                .filter_map(Value::as_array)
                .flatten()
                .filter(|m| m["name"].is_string())
                .map(|m| ModCard {
                    name: m["name"].as_str().unwrap_or_default().to_string().into(),
                    cat_label: cat_label.clone(),
                    author: m["links"]
                        .as_array()
                        .and_then(|l| l.iter().find(|l| l["type"] == "author"))
                        .and_then(|l| l["url"].as_str())
                        .unwrap_or("")
                        .to_string()
                        .into(),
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

    let mut recent: Vec<ModCard> = categories.iter().flat_map(|c| c.mods.iter().cloned()).collect();
    let total = recent.len();
    recent.sort_by(|a, b| b.date.total_cmp(&a.date));
    recent.truncate(14);
    CatalogData { categories, recent, total }
}

/// One installed mod, as `mods:list` has it.
pub struct Installed {
    pub id: String,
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
    pub toggles: Vec<Toggle>,
}

pub fn settings_from(v: &Value) -> SettingsView {
    let s = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_string();
    let toggle = |key, label, hint| Toggle { key, label, hint, on: v[key].as_bool().unwrap_or(false) };
    SettingsView {
        game_path: v["dotaGamePath"].as_str().map(str::to_string),
        game_lang: s("langSuffix", "english"),
        ui_lang: s("uiLang", "en"),
        theme: s("theme", "default"),
        ui_scale: v["uiScale"].as_f64().unwrap_or(1.0),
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
