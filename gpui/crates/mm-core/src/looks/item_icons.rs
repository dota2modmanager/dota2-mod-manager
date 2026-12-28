//! The icons of the game's items (the shop, the inventory, the scoreboard) of the user's own: a
//! picture of theirs, or the icon of another item. One record in My mods for all of them; each
//! pick can be put back on its own, and putting back the last takes the record with it.
//!
//! Nothing is compiled. The user's PNG goes after the header of a picture the game keeps as a PNG
//! (vtex.rs), as a hero's portrait does. Nearly every item icon is block-compressed, so the header
//! is that of a PNG picture in the same folder, and the window cuts the picture to its size.
//!
//! The pictures are kept in userData/item-icons by their sha1, so the record can be built again
//! with nothing asked of the user. Another item's icon is a copy of the game's file, so a Dota
//! update that reached it builds the record again (`rebuild`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::i18n::t;
use crate::installer::Installer;
use crate::library::Library;
use crate::safe_zip::sha1_hex;
use crate::vpk::{Entry, Index};

/// The most one picture may weigh; one of the icon's size is a few kilobytes.
pub const MAX_PICTURE: usize = 512 * 1024;
/// The size most item icons have; a header of this size is looked for first.
const USUAL: (u16, u16) = (88, 64);
const FOLDER: &str = "panorama/images/items/";

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// An item's name as the game's scripts have it after `item_`.
pub fn item_ok(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[a-z0-9_]{1,80}$").expect("a fixed pattern")).is_match(s)
}

/// The picture the interface draws for an item.
pub fn icon_file(item: &str) -> String {
    format!("{FOLDER}{item}_png.vtex_c")
}

/// Where an item's icon comes from, as the record and the window write it: `item:<name>`, another
/// item's, or `own:<sha1>`, the user's picture.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Item(String),
    Own(String),
}

impl Source {
    pub fn parse(s: &str) -> Option<Self> {
        match s.split_once(':')? {
            ("item", name) if item_ok(name) => Some(Source::Item(name.into())),
            ("own", sha) if sha.len() == 40 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) => {
                Some(Source::Own(sha.into()))
            }
            _ => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Source::Item(n) => format!("item:{n}"),
            Source::Own(s) => format!("own:{s}"),
        }
    }
}

pub type Picks = IndexMap<String, Source>;

/// The items of scripts/npc/items.txt in its order, without the recipes (they share one picture)
/// and what the game marks as gone.
pub fn items_of(script: &str) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    static GONE: OnceLock<Regex> = OnceLock::new();
    let head = R.get_or_init(|| Regex::new(r#"(?m)^\t"item_([a-z0-9_]+)"[ \t]*\r?\n\t\{"#).expect("a fixed pattern"));
    let gone = GONE.get_or_init(|| Regex::new(r#""IsObsolete"\s+"1""#).expect("a fixed pattern"));
    let at: Vec<(usize, &str)> = head
        .captures_iter(script)
        .map(|c| (c.get(0).map_or(0, |m| m.end()), c.get(1).map_or("", |m| m.as_str())))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for (i, (from, name)) in at.iter().enumerate() {
        let to = at.get(i + 1).map_or(script.len(), |n| n.0);
        if name.starts_with("recipe_") || gone.is_match(&script[*from..to]) || out.iter().any(|o| o == name) {
            continue;
        }
        out.push((*name).to_string());
    }
    out
}

/// What a PNG goes after to be an item icon, and the size it has to be: the header of a PNG
/// picture in the items' folder, of the usual icon's size when there is one.
pub fn header(ix: &Index) -> Option<(Vec<u8>, u16, u16)> {
    let mut any = None;
    for p in ix.paths().filter(|p| p.starts_with(FOLDER) && !p[FOLDER.len()..].contains('/') && p.ends_with(".vtex_c"))
    {
        let Some(file) = ix.read(p).ok().flatten() else {
            continue;
        };
        let Some(png) = crate::vtex::png_from_vtex(&file) else {
            continue;
        };
        let Ok(size) = crate::panorama_files::texture_size(&file) else {
            continue;
        };
        let found = Some((file[..file.len() - png.len()].to_vec(), size.0, size.1));
        if size == USUAL {
            return found;
        }
        any = any.or(found);
    }
    any
}

/// The files of the pak, and the items whose pick there is nothing to make of any more.
pub fn entries(
    picks: &Picks,
    header: &[u8],
    game: &dyn Fn(&str) -> Option<Vec<u8>>,
    kept: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (Vec<Entry>, Vec<String>) {
    let (mut out, mut gone) = (Vec::new(), Vec::new());
    for (item, from) in picks {
        let file = match from {
            Source::Item(other) => game(&icon_file(other)),
            Source::Own(sha) => kept(sha).map(|png| [header, &png].concat()),
        };
        match file {
            Some(f) => out.push(crate::vpk::entry_at(&icon_file(item), f.into())),
            None => gone.push(item.clone()),
        }
    }
    (out, gone)
}

fn record_of(lib: &Library) -> Option<Value> {
    lib.list()
        .iter()
        .find(|r| r.get("generated").and_then(|g| g.get("itemIcons")).is_some_and(Value::is_object))
        .cloned()
}

fn picks_in(rec: &Value) -> Picks {
    rec["generated"]["itemIcons"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(item, _)| item_ok(item))
        .filter_map(|(item, s)| Some((item.clone(), Source::parse(s.as_str()?)?)))
        .collect()
}

fn picks_json(p: &Picks) -> Value {
    Value::Object(p.iter().map(|(k, v)| (k.clone(), json!(v.text()))).collect::<Map<_, _>>())
}

/// The service the itemicons:* channels call.
pub struct ItemIcons {
    store: PathBuf,
    game: Option<PathBuf>,
}

impl ItemIcons {
    pub fn new(user_data: &Path, game: Option<PathBuf>) -> Self {
        ItemIcons { store: user_data.join("item-icons"), game }
    }

    fn pak01(&self) -> Result<Arc<Index>, String> {
        let g = self.game.as_ref().ok_or_else(|| t("Не указана папка игры", &[]))?;
        crate::vpk_shared::shared_index(&g.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())
    }

    fn kept(&self, sha: &str) -> Option<Vec<u8>> {
        std::fs::read(self.store.join(format!("{sha}.png"))).ok()
    }

    /// The items with a picture in the game, by name in the app's language, English for what it lacks.
    fn items(ix: &Index, lang: &str) -> Vec<(String, String)> {
        let script = ix.read("scripts/npc/items.txt").ok().flatten().unwrap_or_default();
        let first = crate::i18n::valve_language(lang);
        let words: Vec<_> = [first, "english"]
            .iter()
            .filter_map(|l| ix.read(&format!("resource/localization/abilities_{l}.txt")).ok().flatten())
            .map(|d| crate::cosmetic_names::localization_tokens(&d))
            .collect();
        let mut out: Vec<(String, String)> = items_of(&String::from_utf8_lossy(&script))
            .into_iter()
            .filter(|i| ix.has(&icon_file(i)))
            .filter_map(|i| {
                let key = format!("dota_tooltip_ability_item_{i}");
                let name = words.iter().find_map(|w| w.get(&key).filter(|n| !n.trim().is_empty()))?.clone();
                Some((i, name))
            })
            .collect();
        out.sort_by(|a, b| crate::js::locale_compare(&a.1, &b.1));
        out
    }

    /// What the window draws: every item with its name, the size a picture is cut to (null when the
    /// game has nothing to put one after), the picks, and the user's pictures among them.
    pub fn state(&self, lib: &Library, lang: &str) -> Result<Value, String> {
        use base64::Engine;
        let ix = self.pak01()?;
        let rec = record_of(lib);
        let picks = rec.as_ref().map(picks_in).unwrap_or_default();
        let mut own = Map::new();
        for s in picks.values() {
            if let Source::Own(sha) = s {
                if let Some(b) = self.kept(sha) {
                    let data = base64::engine::general_purpose::STANDARD.encode(b);
                    own.insert(sha.clone(), json!(format!("data:image/png;base64,{data}")));
                }
            }
        }
        let items: Vec<Value> =
            Self::items(&ix, lang).into_iter().map(|(item, name)| json!({ "item": item, "name": name })).collect();
        Ok(json!({
            "items": items, "size": header(&ix).map(|h| [h.1, h.2]), "picks": picks_json(&picks), "own": own,
        }))
    }

    /// The pak built with `picks`: in the record's slot, a new record, or none with nothing picked.
    fn apply(
        &self,
        inst: &Installer,
        lib: &mut Library,
        mut picks: Picks,
        keep_off: bool,
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let old = record_of(lib);
        let ix = self.pak01()?;
        let head = header(&ix).map(|h| h.0);
        let kept = |sha: &str| head.as_ref().and_then(|_| self.kept(sha));
        let game = |p: &str| ix.read(p).ok().flatten();
        let (list, gone) = entries(&picks, head.as_deref().unwrap_or_default(), &game, &kept);
        for item in &gone {
            log(format!("item icons: nothing to make {item}'s icon of any more"));
            picks.shift_remove(item);
        }
        if list.is_empty() {
            if let Some(old) = old {
                inst.remove(&crate::overlays::files_of(&old["files"]), Some(&crate::js::string(&old["id"])), true)?;
                lib.remove_record(&old["id"], None).map_err(io)?;
            }
            return Ok(Value::Null);
        }
        let paths: Vec<String> = picks.keys().map(|i| icon_file(i)).collect();
        let vpk = crate::vpk::build(&list);
        let generated = json!({ "itemIcons": picks_json(&picks) });
        let name = t("Иконки предметов", &[]);
        log(format!("item icons: {} icon(s)", list.len()));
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
        // a mod that draws the same item from a lower slot would hide the pick
        crate::ability_icons_service::AbilityIconsService::move_ahead(inst, lib, rec, &paths, &|_| true, log)
    }

    /// `from` on the item: `item:<name>`, or `own` with the user's picture in `png`; None puts the
    /// game's icon back.
    pub fn set(
        &self,
        inst: &Installer,
        lib: &mut Library,
        (item, from, png): (&str, Option<&str>, Option<&[u8]>),
        log: &mut dyn FnMut(String),
    ) -> Result<Value, String> {
        let ix = self.pak01()?;
        if !item_ok(item) || !ix.has(&icon_file(item)) {
            return Err(t("Такого предмета в игре нет", &[]));
        }
        let mut picks = record_of(lib).as_ref().map(picks_in).unwrap_or_default();
        let source = match (from, png) {
            (None, _) => None,
            (Some("own"), Some(png)) => {
                let (_, w, h) = header(&ix)
                    .ok_or_else(|| t("Свою картинку поставить не на что: в игре нет подходящей иконки", &[]))?;
                let shape = crate::png_strip::decode_png(png).map(|p| (p.width, p.height));
                if png.len() > MAX_PICTURE || shape != Some((u32::from(w), u32::from(h))) {
                    return Err(t("Картинка не того размера: нужно {0}x{1}", &[json!(w), json!(h)]));
                }
                let sha = sha1_hex(png);
                std::fs::create_dir_all(&self.store).map_err(io)?;
                let to = self.store.join(format!("{sha}.png"));
                if !to.exists() {
                    crate::file_tx::write_into(png, &to, None).map_err(io)?;
                }
                Some(Source::Own(sha))
            }
            (Some(s), _) => match Source::parse(s) {
                Some(Source::Item(other)) if ix.has(&icon_file(&other)) => Some(Source::Item(other)),
                _ => return Err(t("Такой иконки в игре нет", &[])),
            },
        };
        match source {
            None => {
                picks.shift_remove(item);
            }
            Some(Source::Item(other)) if other == item => {
                picks.shift_remove(item);
            }
            Some(s) => {
                picks.insert(item.to_string(), s);
            }
        }
        self.apply(inst, lib, picks, false, log)
    }

    /// Every icon back to the game's, and the record gone.
    pub fn clear(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> Result<Value, String> {
        self.apply(inst, lib, Picks::new(), false, log)
    }

    /// The record, when it is among `ids` and has to be built again after a Dota update.
    pub fn due(lib: &Library, ids: &[String]) -> Option<String> {
        record_of(lib).map(|r| crate::js::string(&r["id"])).filter(|id| ids.contains(id))
    }

    /// The record built again from the game's new files; whether it was.
    pub fn rebuild(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> bool {
        let Some(picks) = record_of(lib).as_ref().map(picks_in) else {
            return false;
        };
        match self.apply(inst, lib, picks, true, log) {
            Ok(_) => true,
            Err(e) => {
                log(format!("item icons: could not build again after the update: {e}"));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_read_without_recipes_and_what_is_gone() {
        let s = "\"DOTAAbilities\"\r\n{\r\n\t\"item_blink\"\r\n\t{\r\n\t\t\"ItemCost\" \"2250\"\r\n\t}\r\n\t\"item_recipe_blink\"\r\n\t{\r\n\t}\r\n\t\"item_old\"\r\n\t{\r\n\t\t\"IsObsolete\"\t\"1\"\r\n\t}\r\n\t\"item_desolator\"\r\n\t{\r\n\t\t\"item_desolator\"\r\n\t}\r\n}";
        assert_eq!(items_of(s), ["blink", "desolator"]);
    }

    #[test]
    fn a_source_is_an_item_or_a_kept_picture_and_nothing_else() {
        let sha = "a".repeat(40);
        assert_eq!(Source::parse("item:blink"), Some(Source::Item("blink".into())));
        assert_eq!(Source::parse(&format!("own:{sha}")), Some(Source::Own(sha)));
        for bad in ["blink", "item:../x", "own:abc", "own:../../x", "url:x", ""] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pick_with_nothing_behind_it_is_left_out() {
        let sha = "b".repeat(40);
        let picks: Picks = [
            ("blink".to_string(), Source::Item("desolator".into())),
            ("tango".to_string(), Source::Item("gone".into())),
            ("clarity".to_string(), Source::Own(sha.clone())),
        ]
        .into_iter()
        .collect();
        let game = |p: &str| (p == icon_file("desolator")).then(|| b"deso".to_vec());
        let kept = |s: &str| (s == sha).then(|| b"PNG".to_vec());
        let (list, gone) = entries(&picks, b"HEAD", &game, &kept);
        assert_eq!(gone, ["tango"]);
        let dir = std::env::temp_dir().join(format!("mm-item-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a_dir.vpk");
        std::fs::write(&file, crate::vpk::build(&list)).unwrap();
        let ix = Index::open(&file).unwrap();
        assert_eq!(ix.read(&icon_file("blink")).unwrap().unwrap(), b"deso");
        assert_eq!(ix.read(&icon_file("clarity")).unwrap().unwrap(), b"HEADPNG");
        drop(ix);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_game_has_its_items_and_a_header_when_pak01_is_given() {
        let Ok(p) = std::env::var("MM_TEST_PAK01") else {
            return;
        };
        let ix = Index::open(Path::new(&p)).unwrap();
        let items = ItemIcons::items(&ix, "en");
        assert!(items.len() > 200, "{}", items.len());
        assert!(items.contains(&("desolator".into(), "Desolator".into())));
        let (_, w, h) = header(&ix).unwrap();
        assert_eq!((w, h), USUAL);
    }
}
