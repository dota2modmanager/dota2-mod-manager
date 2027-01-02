//! settings.json in userData: the defaults, what the file adds over them, and the file written back
//! as the TypeScript writes it.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

use crate::atomic_file::write_file_atomic;
use crate::js;

/// Every setting and where it starts, in the order the file lists them.
pub fn defaults() -> Map<String, Value> {
    // Two literals, joined in order: every key a `json!` lists is a level of the macro, and one literal
    // for them all went past the compiler's default recursion limit.
    let first = json!({
        "dotaGamePath": null,
        "langSuffix": "russian",
        "langFolderLock": null,
        "uiLang": "en",
        "langPromptSeen": false,
        "russianVoiceSeen": false,
        "uiScale": 1,
        "theme": "ursa",
        "pumpkin": false,
        "secret": false,
        "pumpkinLit": false,
        "favorites": [],
        "modLabels": {},
        "panels": null,
        "account": null,
        "discordPresence": true,
        "restUnfocused": true,
        "runInBackground": true,
        "countDownloads": true,
        "telemetry": true,
        "telemetryNoticeSeen": false,
        "crashAutoSend": true,
        "autoPack": true,
        "modPreview3d": true,
        "schemaPatch": false,
        "cosmetics": {},
        "itemLooks": [],
        "shuffle": {},
        "shuffleOnClose": true,
        "modTurns": [],
        "schemaStamp": null,
        "lastPreset": null,
        "everyoneWearsMine": false,
        "replaceWorn": true,
        "wornStamp": null,
        "heroPortraitsStock": false,
        "everyoneExcluded": [],
        "everyoneLeftOut": [],
    });
    let second = json!({
        "stockLookOn": false,
        "stockLookExcluded": [],
        "stockLookLeftOut": [],
        "stockWards": false,
        "stockCouriers": false,
        "wardRings": false,
        "mapLineStyle": crate::map_line_style::default_json(),
        "forceDotaPlus": false,
        "allEmoticons": false,
        "matchMode": false,
        "matchNoticeSeen": false,
        "matchModeToken": null,
        "matchPort": null,
        "matchHero": null,
        "matchPlanHeroes": [],
        "matchBuilding": false,
        "matchPlanned": false,
        "matchPlanEnded": null,
        "matchPlanStockOthers": false,
        "matchNotify": false,
        "schemaPending": false,
        "toolsPromptSeen": false,
        "showAdult": null,
        "lastSeenVersion": null,
        "downloadProxy": "",
        "resourceCompilerPath": null,
        "winter": null,
    });
    let mut all = Map::new();
    for part in [first, second] {
        if let Value::Object(o) = part {
            all.extend(o);
        }
    }
    all
}

/// `{...DEFAULTS, ...parsed}`: a key the file has keeps its place among the defaults, a key it adds
/// goes after them. A file that is not an object spreads as JavaScript spreads one.
fn spread(onto: &mut Map<String, Value>, parsed: Value) {
    match parsed {
        Value::Object(o) => {
            for (k, v) in o {
                onto.insert(k, v);
            }
        }
        Value::Array(a) => {
            for (i, v) in a.into_iter().enumerate() {
                onto.insert(i.to_string(), v);
            }
        }
        Value::String(s) => {
            // a string spreads by UTF-16 unit; a whole char stands in for a pair
            for (i, c) in s.encode_utf16().enumerate() {
                let unit = String::from_utf16_lossy(&[c]);
                onto.insert(i.to_string(), Value::String(unit));
            }
        }
        _ => {}
    }
}

/// The settings store.
#[derive(Clone)]
pub struct Settings {
    pub file: PathBuf,
    pub data: Map<String, Value>,
}

impl Settings {
    pub fn new(user_data_dir: &Path) -> Settings {
        let mut s = Settings { file: user_data_dir.join("settings.json"), data: defaults() };
        s.load();
        s
    }

    /// Read the file over the defaults; a file that does not parse leaves the defaults alone.
    pub fn load(&mut self) {
        let Ok(bytes) = std::fs::read(&self.file) else { return };
        // a byte order mark in front is what Notepad and Windows PowerShell 5 write
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let mut data = defaults();
        match serde_json::from_str::<Value>(text) {
            Ok(parsed) => {
                spread(&mut data, parsed);
                migrate(&mut data);
                self.data = data;
            }
            Err(_) => self.data = defaults(),
        }
    }

    /// The file as JSON.stringify(data, null, 2) writes it.
    pub fn text(&self) -> String {
        js::stringify(&Value::Object(self.data.clone()), "  ")
    }

    pub fn save(&self) -> std::io::Result<()> {
        write_file_atomic(&self.file, self.text().as_bytes())
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    pub fn set(&mut self, key: &str, value: Value) -> std::io::Result<()> {
        self.data.insert(key.to_string(), value);
        self.save()
    }

    /// Every setting, a copy.
    pub fn all(&self) -> Map<String, Value> {
        self.data.clone()
    }
}

/// Migrate a saved single-hero plan (`matchPlanned: true`, `matchHero: "luna"`, empty
/// `matchPlanHeroes`) into `matchPlanHeroes`. Restart & play's single `matchHero` stays as is.
fn migrate(data: &mut Map<String, Value>) {
    let planned = data.get("matchPlanned").is_some_and(js::truthy);
    let empty_list = data.get("matchPlanHeroes").and_then(Value::as_array).is_none_or(Vec::is_empty);
    if planned && empty_list {
        if let Some(hero) = data
            .get("matchHero")
            .and_then(Value::as_str)
            .map(|h| h.trim().strip_prefix("npc_dota_hero_").unwrap_or(h.trim()))
            .filter(|h| !h.is_empty())
            .map(String::from)
        {
            data.insert("matchPlanHeroes".into(), json!([hero]));
            data.insert("matchHero".into(), Value::Null);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_from(raw: Value) -> Settings {
        let dir = std::env::temp_dir().join(format!("mm-settings-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), raw.to_string()).unwrap();
        let s = Settings::new(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        s
    }

    #[test]
    fn saved_single_hero_plan_migrates_to_one_hero_list() {
        let s = load_from(json!({ "matchMode": true, "matchHero": "npc_dota_hero_luna", "matchPlanned": true }));
        assert_eq!(s.get("matchPlanHeroes"), Some(&json!(["luna"])));
        assert_eq!(s.get("matchHero"), Some(&Value::Null));
        assert_eq!(s.get("matchPlanned"), Some(&json!(true)));
    }

    #[test]
    fn restart_and_play_single_match_hero_is_not_migrated_to_plan_list() {
        let s = load_from(json!({ "matchMode": true, "matchHero": "luna", "matchPlanned": false }));
        assert_eq!(s.get("matchHero"), Some(&json!("luna")));
        assert_eq!(s.get("matchPlanHeroes"), Some(&json!([])));
    }

    #[test]
    fn existing_multi_hero_plan_is_kept_as_is() {
        let s = load_from(json!({
            "matchMode": true,
            "matchPlanHeroes": ["luna", "axe", "lina"],
            "matchHero": "pudge",
            "matchPlanned": true
        }));
        assert_eq!(s.get("matchPlanHeroes"), Some(&json!(["luna", "axe", "lina"])));
    }

    #[test]
    fn a_file_an_older_copy_wrote_keeps_its_values_and_gains_the_new_defaults() {
        let s = load_from(json!({
            "dotaGamePath": "D:\\Steam\\steamapps\\common\\dota 2 beta\\game",
            "langSuffix": "koreana",
            "uiLang": "ru",
            "schemaPatch": true,
            "countDownloads": false,
            "uiScale": 0,
            "favorites": ["river|Blue River"],
            "account": { "id": "1", "username": "me" },
            "keyOfAnotherVersion": { "kept": true }
        }));
        assert_eq!(s.get("dotaGamePath"), Some(&json!("D:\\Steam\\steamapps\\common\\dota 2 beta\\game")));
        assert_eq!(s.get("langSuffix"), Some(&json!("koreana")));
        assert_eq!(s.get("schemaPatch"), Some(&json!(true)));
        assert_eq!(s.get("countDownloads"), Some(&json!(false)), "a stored false is not a missing value");
        assert_eq!(s.get("uiScale"), Some(&json!(0)));
        assert_eq!(s.get("favorites"), Some(&json!(["river|Blue River"])));
        assert_eq!(s.get("telemetry"), Some(&json!(true)), "a key the file never had");
        let back: Value = serde_json::from_str(&s.text()).unwrap();
        assert_eq!(back["keyOfAnotherVersion"]["kept"], true, "written back, not dropped");
    }

    #[test]
    fn a_fresh_install_leaves_the_game_alone_until_the_user_agrees() {
        let dir = std::env::temp_dir().join(format!("mm-settings-{}", uuid::Uuid::new_v4().simple()));
        let s = Settings::new(&dir);
        assert_eq!(s.get("schemaPatch"), Some(&json!(false)));
        assert_eq!(s.get("dotaGamePath"), Some(&Value::Null));
        assert_eq!(s.get("showAdult"), Some(&Value::Null));
        assert!(!dir.join("settings.json").exists(), "nothing is written until something is set");
    }

    #[test]
    fn a_byte_order_mark_is_read_past_and_a_damaged_file_means_the_defaults() {
        let dir = std::env::temp_dir().join(format!("mm-settings-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, "\u{feff}{\"uiLang\":\"ru\"}").unwrap();
        assert_eq!(Settings::new(&dir).get("uiLang"), Some(&json!("ru")));
        for bad in ["{\"uiLang\":", "null", "7", ""] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(Settings::new(&dir).all(), defaults(), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
