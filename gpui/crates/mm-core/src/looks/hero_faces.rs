//! The heroes as the game's own grid shows them: the portrait and the movie under the pointer of
//! what each one wears. A persona has its own there (`icon_replacement_hero`, or the name of its
//! minimap icon); an arcana has not, and the hero stays as he is. A mod may bring files over any.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::hero_portrait_service::{movie_path, still_paths};
use crate::item_builder_styles::style_of;
use crate::kv::{self, KvError};
use crate::worn_mods::WornMods;

fn field(block: &[u8], body: kv::Bounds, key: &str) -> Result<Option<String>, KvError> {
    let found = kv::children(block, body)?.into_iter().find(|f| f.key.eq_ignore_ascii_case(key.as_bytes()));
    Ok(found.and_then(|f| f.value.map(|v| kv::latin1(v).to_lowercase())))
}

fn plain(name: &str) -> String {
    name.strip_prefix("npc_dota_hero_").unwrap_or(name).to_string()
}

/// The face a persona gives the hero in this style, as the game names its pictures after
/// npc_dota_hero_: "antimage_persona1".
fn face_of(visuals: &[u8], hero: &str, style: u64) -> Result<Option<String>, KvError> {
    let (mut own, mut minimap, mut persona) = (None, None, false);
    for c in kv::children(visuals, kv::block_bounds(visuals, 0)?)? {
        let Some(body) = c.body else { continue };
        if !c.key.to_ascii_lowercase().starts_with(b"asset_modifier") {
            continue;
        }
        let kind = field(visuals, body, "type")?.unwrap_or_default();
        persona |= kind == "persona";
        if !kind.starts_with("icon_replacement_hero")
            || field(visuals, body, "asset")?.is_none_or(|a| plain(&a) != hero)
            || field(visuals, body, "style")?.is_some_and(|s| s.parse() != Ok(style))
        {
            continue;
        }
        let face = field(visuals, body, "modifier")?.map(|m| plain(&m));
        if kind == "icon_replacement_hero" {
            own = own.or(face);
        } else {
            minimap = minimap.or(face);
        }
    }
    Ok(own.or(minimap).filter(|_| persona))
}

/// The heroes whose face is not their own, by what they wear: the picks, then what is worn in Dota
/// in the slots nothing is picked for.
pub fn faces(text: &[u8], picks: &[Value], worn: &[Value]) -> Result<BTreeMap<String, String>, KvError> {
    let mut out = BTreeMap::new();
    let ids = crate::schema_merge::items_by_id(text)?;
    let on = |r: &&Value| r["enabled"] != false && r["categoryId"] == "cosmetic";
    let picks: Vec<&Value> = picks.iter().filter(on).collect();
    let free = worn.iter().filter(|w| !picks.iter().any(|p| p["slot"] == w["slot"]));
    for r in picks.iter().copied().chain(free) {
        let hero = r["slot"].as_str().and_then(|s| s.strip_prefix("item:")?.split(':').next());
        let (Some(hero), Some(id)) = (hero, r["itemId"].as_str()) else { continue };
        if out.contains_key(hero) {
            continue;
        }
        let Some((start, _)) = ids.find(text, id)? else { continue };
        let Some(visuals) = crate::item_builder::item_visuals(text, start)? else { continue };
        if let Some(face) = face_of(&visuals, hero, style_of(r["effectId"].as_str().unwrap_or("")))? {
            out.insert(hero.to_string(), face);
        }
    }
    Ok(out)
}

/// A mod's movie as a file for the player, kept by its sum in `dir`.
fn kept(dir: &Path, movie: &[u8]) -> Option<String> {
    use sha1::Digest;
    let to = dir.join(format!("{}.webm", hex::encode(sha1::Sha1::digest(movie))));
    if !to.is_file() {
        std::fs::create_dir_all(dir).ok()?;
        crate::file_tx::write_into(movie, &to, None).ok()?;
    }
    Some(to.to_string_lossy().into_owned())
}

/// Takes out of `dir` the movies no hero has now: the ones of mods taken off stayed there for good.
/// One the player still holds stays till the next time.
fn drop_old(dir: &Path, out: &Value) {
    let used: std::collections::HashSet<&Path> =
        out.as_object().into_iter().flat_map(|o| o.values()).filter_map(|h| h["movie"].as_str()).map(Path::new).collect();
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        if file.extension().is_some_and(|e| e == "webm") && !used.contains(file.as_path()) {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// For each hero (all of them) the picture that is not his stock one, and the movie to play over it.
pub fn shown(
    game: &Path,
    heroes: &[String],
    faces: &BTreeMap<String, String>,
    mods: &WornMods,
    dir: &Path,
    game_still: &dyn Fn(&[String]) -> BTreeMap<String, String>,
) -> Value {
    let worn: Vec<String> = faces.values().cloned().collect();
    let stills = game_still(&worn);
    let one = |hero: &String| {
        let face = faces.get(hero).unwrap_or(hero);
        let mut out = json!({});
        let own = still_paths(face).iter().find_map(|p| crate::vtex::picture_from_vtex(&mods.read(p)?));
        let still = own.map(|png| crate::vtex::data_url(&png));
        if let Some(still) = still.or_else(|| stills.get(face).filter(|_| face != hero).cloned()) {
            out["still"] = json!(still);
        }
        let movie = |face: &str| {
            let path = movie_path(face);
            let own = mods.read(&path).and_then(|b| kept(dir, &b));
            let loose = || Some(game.join("dota").join(&path)).filter(|p| p.is_file());
            own.or_else(|| loose().map(|p| p.to_string_lossy().into_owned()))
        };
        if let Some(movie) = movie(face).or_else(|| movie(hero)) {
            out["movie"] = json!(movie);
        }
        (hero.clone(), out)
    };
    let out = Value::Object(heroes.iter().map(one).collect());
    drop_old(dir, &out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modifier(kind: &str, to: &str, style: &str) -> String {
        let style = if style.is_empty() { String::new() } else { format!("\"style\" \"{style}\"") };
        format!("\"asset_modifier\" {{ \"type\" \"{kind}\" \"asset\" \"npc_dota_hero_pudge\" \"modifier\" \"npc_dota_hero_{to}\" {style} }}\n")
    }

    fn table() -> Vec<u8> {
        let item = |id: &str, mods: String| format!("\"{id}\" {{ \"name\" \"x\" \"visuals\" {{ {mods} }} }}\n");
        let arcana = modifier("icon_replacement_hero", "pudge_alt1", "0") + &modifier("icon_replacement_hero", "pudge_alt2", "1");
        let of = |n: &str, style: &str| modifier("icon_replacement_hero", n, style);
        let styled = "\"asset_modifier\" { \"type\" \"persona\" }\n".to_string() + &of("pudge_persona1", "0") + &of("pudge_persona2", "1");
        let persona = "\"asset_modifier\" { \"type\" \"persona\" \"asset\" \"1\" }\n".to_string()
            + &modifier("icon_replacement_hero_minimap", "pudge_persona1", "");
        let hook = modifier("icon_replacement_hero_minimap", "pudge_other", "");
        format!("\"items_game\" {{ \"items\" {{ {}{}{}{} }} }}", item("1", arcana), item("2", persona), item("3", hook), item("4", styled)).into_bytes()
    }

    #[test]
    fn a_hero_has_the_face_of_what_he_wears() {
        let text = table();
        let pick = |slot: &str, id: &str, fx: &str| json!({ "categoryId": "cosmetic", "slot": format!("item:pudge:{slot}"), "itemId": id, "effectId": fx });
        let face = |picks: &[Value], worn: &[Value]| faces(&text, picks, worn).unwrap().remove("pudge");
        assert_eq!(face(&[pick("back", "1", "")], &[]), None, "the game's grid does not show an arcana");
        assert_eq!(face(&[pick("back", "1", "style-1")], &[]), None);
        assert_eq!(face(&[pick("persona_selector", "4", "style-1")], &[]).as_deref(), Some("pudge_persona2"));
        assert_eq!(face(&[pick("persona_selector", "2", "")], &[]).as_deref(), Some("pudge_persona1"));
        assert_eq!(face(&[pick("weapon", "3", "")], &[]), None, "a minimap icon alone is no portrait");
        assert_eq!(face(&[], &[pick("persona_selector", "2", "")]).as_deref(), Some("pudge_persona1"), "worn in Dota");
        assert_eq!(face(&[pick("persona_selector", "3", "")], &[pick("persona_selector", "2", "")]), None, "the pick is in its place");
        let mut off = pick("persona_selector", "2", "");
        off["enabled"] = json!(false);
        assert_eq!(face(&[off], &[]), None);
    }

    #[test]
    fn a_mods_movie_goes_before_the_games_and_a_face_without_one_moves_as_the_plain_hero() {
        let dir = std::env::temp_dir().join(format!("mm-faces-{}", uuid::Uuid::new_v4().simple()));
        let loose = |hero: &str| dir.join("dota").join(movie_path(hero));
        std::fs::create_dir_all(loose("axe").parent().unwrap()).unwrap();
        for hero in ["axe", "lina", "pudge"] {
            std::fs::write(loose(hero), hero).unwrap();
        }
        let pak = dir.join("pak20_dir.vpk");
        let own = crate::vpk::entry_at(&movie_path("axe"), b"own".to_vec().into());
        std::fs::write(&pak, crate::vpk::build(&[own])).unwrap();
        let mods = WornMods::open(&[pak], &|m| panic!("{m}"));
        let faces = BTreeMap::from([("pudge".to_string(), "pudge_persona2".to_string())]);
        let stills = |ids: &[String]| ids.iter().map(|i| (i.clone(), format!("still of {i}"))).collect();
        let heroes = ["axe", "lina", "pudge"].map(str::to_string);
        // a movie of a mod that is gone, and a file that is not ours to take
        std::fs::create_dir_all(dir.join("kept")).unwrap();
        for f in ["old.webm", "note.txt"] {
            std::fs::write(dir.join("kept").join(f), f).unwrap();
        }
        let out = shown(&dir, &heroes, &faces, &mods, &dir.join("kept"), &stills);
        assert!(!dir.join("kept/old.webm").exists() && dir.join("kept/note.txt").exists());
        let movie = |h: &str| out[h]["movie"].as_str().map(|p| std::fs::read(p).unwrap());
        assert_eq!(movie("axe").unwrap(), b"own");
        assert_eq!(movie("lina").unwrap(), b"lina");
        assert_eq!(movie("pudge").unwrap(), b"pudge");
        assert_eq!(out["pudge"]["still"], "still of pudge_persona2");
        assert!(out["lina"]["still"].is_null(), "the stock picture is not sent");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
