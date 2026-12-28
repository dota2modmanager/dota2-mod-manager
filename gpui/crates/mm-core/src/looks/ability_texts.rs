//! The words of a hero's abilities in the player's own: the name, the description, the notes, the
//! lore, what the Scepter and the Shard add. One record in My mods for all of them.
//!
//! The game reads them from resource/localization/abilities_<language>.txt, one table with every
//! ability in it, and a pak that carries the file replaces the whole of it. So the pak holds the
//! table that is in force (a mod's, where one brings it, else the game's) with the player's lines
//! in place of its own, and it is built again after every Dota update: left as it was, it would
//! show last patch's text for everything else.
//!
//! The edits are kept by language. The game shows one at a time, and a player who changes it finds
//! the texts of the other where they left them.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::generated_pak::{file_in_force, files_json, swap_pak, write_pak};
use crate::i18n::t;
use crate::installer::Installer;
use crate::library::Library;
use crate::vpk::Index;

/// The longest text kept, in characters; the game's longest descriptions are under 2000.
pub const MAX_TEXT: usize = 4000;

/// language -> token (lower case) -> the player's text, as they typed it
pub type Edits = IndexMap<String, IndexMap<String, String>>;

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn hero_ok(h: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[a-z0-9_]{2,40}$").expect("a fixed pattern")).is_match(h)
}

fn language_ok(l: &str) -> bool {
    (2..=20).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())
}

fn token_ok(k: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^dota_tooltip_ability_[a-z0-9_]{2,160}$").expect("a fixed pattern")).is_match(k)
}

pub fn table_file(language: &str) -> String {
    format!("resource/localization/abilities_{language}.txt")
}

/// What a token of an ability says, by what follows the ability's name in it; None for the labels
/// of its numbers, which are not prose.
fn part_of(rest: &str) -> Option<&'static str> {
    match rest {
        "" => Some("name"),
        "_description" => Some("description"),
        "_lore" => Some("lore"),
        "_scepter_description" => Some("scepter"),
        "_shard_description" => Some("shard"),
        _ => rest.strip_prefix("_note").filter(|n| n.parse::<u8>().is_ok()).map(|_| "note"),
    }
}

/// The names the game puts its numbers in place of: %corruption_armor%.
pub fn placeholders(text: &str) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| Regex::new(r"%[A-Za-z0-9_]+%").expect("a fixed pattern"));
    let mut out: Vec<String> = Vec::new();
    for m in re.find_iter(text) {
        if !out.iter().any(|o| o == m.as_str()) {
            out.push(m.as_str().to_string());
        }
    }
    out
}

/// A text as the table writes it between quotes.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A localization file as text, and as bytes again in the encoding it came in.
fn text_of(data: &[u8]) -> (String, bool) {
    if let Some(wide) = data.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = wide.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return (String::from_utf16_lossy(&units), true);
    }
    (String::from_utf8_lossy(data).into_owned(), false)
}

fn bytes_from(text: &str, wide: bool) -> Vec<u8> {
    if !wide {
        return text.as_bytes().to_vec();
    }
    [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

/// The table with the player's texts in it; None when it has no Tokens block.
pub fn with_texts(table: &[u8], texts: &IndexMap<String, String>) -> Option<Vec<u8>> {
    let (text, wide) = text_of(table);
    // the same lines out and in: keys are matched without case, as the game matches them
    let texts = texts.iter().filter(|(k, _)| token_ok(k)).map(|(k, v)| (k.clone(), escaped(v))).collect();
    crate::notice_text::with_tokens(&text, &texts).map(|s| bytes_from(&s, wide))
}

fn record_of(lib: &Library) -> Option<Value> {
    let of = |r: &&Value| r.get("generated").and_then(|g| g.get("abilityTexts")).is_some_and(Value::is_object);
    lib.list().iter().find(of).cloned()
}

fn edits_in(rec: &Value) -> Edits {
    let of_language = |v: &Value| -> IndexMap<String, String> {
        v.as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| token_ok(k))
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect()
    };
    rec["generated"]["abilityTexts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(l, _)| language_ok(l))
        .map(|(l, v)| (l.clone(), of_language(v)))
        .collect()
}

fn edits_json(e: &Edits) -> Value {
    json!(e)
}

/// Which of the game's tables a pak was made over: the CRC of each language's, null for none.
fn tables_of<'a>(ix: &Index, languages: impl Iterator<Item = &'a String>) -> Value {
    Value::Object(languages.map(|l| (l.clone(), json!(ix.crc(&table_file(l))))).collect())
}

/// The record, when the game's tables are not the ones its pak was made over. The note a patch is
/// checked against (game/update_impact.rs) learns of a mod only at the next check, so texts typed
/// since the app started, and a patch right after them, would leave the old table in the game.
pub fn outdated(game: &std::path::Path, lib: &Library) -> Option<String> {
    let rec = record_of(lib)?;
    let ix = crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok()?;
    let now = tables_of(&ix, edits_in(&rec).keys());
    (rec["generated"]["tables"] != now).then(|| crate::js::string(&rec["id"]))
}

/// The service the abilitytexts:* channels call.
pub struct AbilityTexts {
    game: Option<PathBuf>,
}

impl AbilityTexts {
    pub fn new(game: Option<PathBuf>) -> Self {
        AbilityTexts { game }
    }

    fn game(&self) -> Result<&PathBuf, String> {
        self.game.as_ref().filter(|g| !g.as_os_str().is_empty()).ok_or_else(|| t("Не указана папка игры", &[]))
    }

    fn pak01(&self) -> Result<Arc<Index>, String> {
        crate::vpk_shared::shared_index(&self.game()?.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())
    }

    /// The language the game shows its text in, English where it has no table of that one.
    fn language(&self, ix: &Index) -> Result<String, String> {
        let l = crate::notice_text::ui_language(self.game()?);
        Ok(if language_ok(&l) && ix.has(&table_file(&l)) { l } else { "english".into() })
    }

    fn abilities(ix: &Index, hero: &str) -> Result<Vec<String>, String> {
        let no_hero = || t("Нет такого героя: {0}", &[json!(hero)]);
        if !hero_ok(hero) {
            return Err(no_hero());
        }
        let script =
            ix.read(&format!("scripts/npc/heroes/npc_dota_hero_{hero}.txt")).ok().flatten().ok_or_else(no_hero)?;
        Ok(crate::recolor_layers::hero_abilities(&String::from_utf8_lossy(&script)))
    }

    /// The table without the player's own texts: a mod's when one brings it, else the game's.
    fn table(&self, inst: &Installer, lib: &Library, language: &str) -> Result<Vec<u8>, String> {
        let own = record_of(lib).map(|r| crate::js::string(&r["id"]));
        let usable = |b: &[u8]| with_texts(b, &IndexMap::new()).is_some();
        let game = self.game()?;
        let file = table_file(language);
        let found = file_in_force(game, &inst.lang_folder()?, lib.list(), own.as_deref(), &file, &usable, &mut |_| {})?;
        found.map(|f| f.0).ok_or_else(|| t("В игре нет текстов способностей на этом языке", &[]))
    }

    /// Every hero with his name, and which of them have texts of the player's in the language on now.
    pub fn heroes(&self, lib: &Library) -> Result<Value, String> {
        let ix = self.pak01()?;
        let language = self.language(&ix)?;
        let edits = record_of(lib).as_ref().map(edits_in).unwrap_or_default();
        let here = edits.get(&language);
        let heroes: Vec<Value> = crate::hero_portrait_service::heroes(&ix)
            .into_iter()
            .map(|h| {
                let changed = here.is_some_and(|e| {
                    !e.is_empty()
                        && Self::abilities(&ix, &h).unwrap_or_default().iter().any(|a| {
                            let head = format!("dota_tooltip_ability_{}", a.to_lowercase());
                            e.keys().any(|k| k.strip_prefix(&head).is_some_and(|r| part_of(r).is_some()))
                        })
                });
                json!({ "hero": h, "name": crate::hero_names::display_name(&h), "changed": changed })
            })
            .collect();
        Ok(json!({ "heroes": heroes, "language": language }))
    }

    /// A hero's abilities and their texts: the game's, and the player's where there is one.
    pub fn hero(&self, inst: &Installer, lib: &Library, hero: &str) -> Result<Value, String> {
        let ix = self.pak01()?;
        let language = self.language(&ix)?;
        let tokens = crate::cosmetic_names::localization_tokens(&self.table(inst, lib, &language)?);
        let edits = record_of(lib).as_ref().map(edits_in).unwrap_or_default();
        let mine = edits.get(&language);
        let mut abilities = Vec::new();
        for a in Self::abilities(&ix, hero)? {
            let head = format!("dota_tooltip_ability_{}", a.to_lowercase());
            let mut texts: Vec<(usize, Value)> = Vec::new();
            for (token, text) in &tokens {
                let Some(part) = token.strip_prefix(&head).and_then(part_of) else {
                    continue;
                };
                if text.trim().is_empty() || !token_ok(token) {
                    continue;
                }
                let order = ["name", "description", "scepter", "shard", "note", "lore"];
                let own = mine.and_then(|m| m.get(token));
                let row =
                    json!({ "token": token, "part": part, "game": text, "own": own, "numbers": placeholders(text) });
                texts.push((order.iter().position(|p| *p == part).unwrap_or(order.len()), row));
            }
            // an ability the game never shows has no name to go by
            let Some(name) = tokens.get(&head).filter(|n| !n.trim().is_empty()) else {
                continue;
            };
            texts.sort_by_key(|t| t.0);
            let texts: Vec<Value> = texts.into_iter().map(|t| t.1).collect();
            abilities.push(json!({ "ability": a, "name": name, "texts": texts }));
        }
        Ok(json!({ "hero": hero, "language": language, "abilities": abilities }))
    }

    /// The pak built with `edits`: in the record's slot, a new record, or none with nothing edited.
    fn apply(
        &self,
        inst: &Installer,
        lib: &mut Library,
        mut edits: Edits,
        keep_off: bool,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        edits.retain(|_, e| !e.is_empty());
        let old = record_of(lib);
        if edits.is_empty() {
            if let Some(old) = old {
                inst.remove(&crate::overlays::files_of(&old["files"]), Some(&crate::js::string(&old["id"])), true)?;
                lib.remove_record(&old["id"], None).map_err(io)?;
            }
            return Ok(Value::Null);
        }
        let (mut list, mut paths) = (Vec::new(), Vec::new());
        for (language, texts) in &edits {
            let made = self.table(inst, lib, language).map(|table| with_texts(&table, texts));
            let Ok(Some(bytes)) = made else {
                log(format!("ability texts: no table in {language} to write into"));
                continue;
            };
            paths.push(table_file(language));
            list.push(crate::vpk::entry_at(&table_file(language), bytes.into()));
        }
        if list.is_empty() {
            return Err(t("В игре нет текстов способностей на этом языке", &[]));
        }
        let vpk = crate::vpk::build(&list);
        let ix = self.pak01()?;
        let generated = json!({ "abilityTexts": edits_json(&edits), "tables": tables_of(&ix, edits.keys()) });
        let name = t("Тексты способностей", &[]);
        log(format!("ability texts: {} text(s)", edits.values().map(IndexMap::len).sum::<usize>()));
        let rec = if let Some(old) = old {
            let off = keep_off && old.get("enabled") == Some(&Value::Bool(false));
            let files = swap_pak(inst, &old, &vpk, off)?;
            let fields = json!({
                "name": name, "files": files_json(&files), "generated": generated, "enabled": !off,
                "updatedAt": crate::js::json_number(crate::library::now()),
            });
            lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null)
        } else {
            let files = write_pak(inst, &vpk)?;
            let new = json!({
                "name": name, "categoryId": "hero-items", "styleLabel": null, "fileRef": null, "preview": null,
                "files": files_json(&files),
            });
            let made = lib.add(&new, None).map_err(io)?;
            lib.update(&made["id"], &json!({ "generated": generated }), None).map_err(io)?.unwrap_or(Value::Null)
        };
        // the table was made over a mod's, so it has to be read before that mod's
        crate::ability_icons_service::AbilityIconsService::move_ahead(inst, lib, rec, &paths, &|_| true, log)
    }

    /// The player's texts of one hero, by token; None, or the game's own words, puts one back.
    pub fn set(
        &self,
        inst: &Installer,
        lib: &mut Library,
        hero: &str,
        texts: &Map<String, Value>,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let now = self.hero(inst, lib, hero)?;
        let language = crate::js::string(&now["language"]);
        let mut edits = record_of(lib).as_ref().map(edits_in).unwrap_or_default();
        let here = edits.entry(language).or_default();
        let offered: IndexMap<&str, &str> = now["abilities"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|a| a["texts"].as_array().into_iter().flatten())
            .filter_map(|x| Some((x["token"].as_str()?, x["game"].as_str()?)))
            .collect();
        for (token, text) in texts {
            let game = offered.get(token.as_str()).ok_or_else(|| t("У героя нет такой способности", &[]))?;
            match text.as_str().map(|s| s.replace("\r\n", "\n")) {
                Some(s) if s.chars().count() > MAX_TEXT => {
                    return Err(t("Текст длиннее {0} символов", &[json!(MAX_TEXT)]));
                }
                Some(s) if !s.trim().is_empty() && s != *game => {
                    here.insert(token.clone(), s);
                }
                _ => {
                    here.shift_remove(token);
                }
            }
        }
        self.apply(inst, lib, edits, false, log)
    }

    /// The record, when it is among `ids` and has to be built again after a Dota update.
    pub fn due(lib: &Library, ids: &[String]) -> Option<String> {
        record_of(lib).map(|r| crate::js::string(&r["id"])).filter(|id| ids.contains(id))
    }

    /// The record built again over the game's new table; whether it was.
    pub fn rebuild(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> bool {
        let Some(edits) = record_of(lib).as_ref().map(edits_in) else {
            return false;
        };
        match self.apply(inst, lib, edits, true, log) {
            Ok(_) => true,
            Err(e) => {
                log(format!("ability texts: could not build again after the update: {e}"));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\u{feff}\"lang\"\r\n{\r\n\t\"Language\" \"English\"\r\n\t\"Tokens\"\r\n\t{\r\n\t\t\"DOTA_Tooltip_ability_axe_call\"\t\"Call\"\r\n\t\t\"DOTA_Tooltip_Ability_axe_call_Description\"\t\"Taunts for %duration%.\\n\\n%duration% %armor%\"\r\n\t\t\"other\"\t\"stays\"\r\n\t}\r\n}\r\n";

    #[test]
    fn a_text_goes_in_and_reads_back_as_typed_and_the_rest_stays() {
        let typed = "He said \"hi\" \\o/\nsecond %duration%";
        let edits: IndexMap<String, String> =
            [("dota_tooltip_ability_axe_call_description".to_string(), typed.to_string())].into();
        for wide in [false, true] {
            let table = if wide { bytes_from(TABLE, true) } else { TABLE.as_bytes().to_vec() };
            let out = with_texts(&table, &edits).unwrap();
            assert_eq!(out.starts_with(&[0xff, 0xfe]), wide);
            let tokens = crate::cosmetic_names::localization_tokens(&out);
            assert_eq!(tokens["dota_tooltip_ability_axe_call_description"], typed);
            assert_eq!((tokens["dota_tooltip_ability_axe_call"].as_str(), tokens["other"].as_str()), ("Call", "stays"));
            assert_eq!(tokens.len(), 3, "the old line went, whatever its case");
        }
    }

    #[test]
    fn a_text_cannot_close_its_quotes_or_name_a_token_of_its_own() {
        let edits: IndexMap<String, String> = [
            ("dota_tooltip_ability_axe_call".to_string(), "x\" \"other\" \"taken".to_string()),
            ("other\" \"x".to_string(), "y".to_string()),
        ]
        .into();
        let tokens = crate::cosmetic_names::localization_tokens(&with_texts(TABLE.as_bytes(), &edits).unwrap());
        assert_eq!(tokens["other"], "stays");
        assert_eq!(tokens["dota_tooltip_ability_axe_call"], "x\" \"other\" \"taken");
        assert_eq!(tokens.len(), 3);
    }

    #[test]
    fn prose_is_offered_and_the_labels_of_numbers_are_not() {
        assert_eq!(part_of(""), Some("name"));
        assert_eq!(part_of("_description"), Some("description"));
        assert_eq!(part_of("_note12"), Some("note"));
        assert_eq!(part_of("_radius"), None);
        assert_eq!(part_of("_notes"), None);
        assert_eq!(placeholders("%a% b %a% 5%% %c_d%"), ["%a%", "%c_d%"]);
    }

    #[test]
    fn the_games_tables_take_a_text_when_pak01_is_given() {
        let Ok(p) = std::env::var("MM_TEST_PAK01") else {
            return;
        };
        let ix = Index::open(std::path::Path::new(&p)).unwrap();
        let key = "dota_tooltip_ability_axe_berserkers_call_description";
        let edits: IndexMap<String, String> = [(key.to_string(), "mine".to_string())].into();
        for l in ["russian", "english", "schinese"] {
            let table = ix.read(&table_file(l)).unwrap().unwrap();
            let before = crate::cosmetic_names::localization_tokens(&table);
            let after = crate::cosmetic_names::localization_tokens(&with_texts(&table, &edits).unwrap());
            assert_eq!((after[key].as_str(), after.len()), ("mine", before.len()), "{l}");
            let changed = before.iter().filter(|(k, v)| after.get(*k) != Some(v)).count();
            assert_eq!(changed, 1, "{l}");
        }
    }
}
