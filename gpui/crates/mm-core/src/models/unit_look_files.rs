//! A courier's or a ward's look as files alone, for the picks' pak without the item table. The
//! server knows the plain unit and names its model; under that model's path lies the picked one, in
//! its material set and at its size, with the effects the item hangs on the unit. The donkey has a
//! model for each team, on foot and flying, so an effect of one of them alone goes on that one.
//!
//! The same way go the looks of creeps, siege engines, Roshan and the Tormentor. Their item
//! names the units, not the models under them: those are in npc_units.txt.
//!
//! Not the towers and the Ancients: under the plain building's path the look stands still, in the pose
//! it was made in, whichever of its sequences is the first, the self-playing or the constant one
//! (filmed 2027-01-02). The game sets them in motion through its own table alone.

use indexmap::{IndexMap, IndexSet};

use crate::item_builder_assets::{compiled_asset_path, game_asset_entries, AssetCopy};
use crate::item_sounds::SoundSwap;
use crate::item_files::{modifiers, skin_of, truthy, worn_model, Fields};
use crate::vpk::{entry_at, Entry};

/// What a look is without the table: its files, and what of it they cannot carry.
#[derive(Debug, Clone, Default)]
pub struct LookFiles {
    pub entries: Vec<Entry>,
    pub left: Vec<String>,
}

fn field<'a>(f: &'a Fields, key: &str) -> &'a str {
    truthy(f.get(key)).map_or("", String::as_str)
}

fn is(f: &Fields, ty: &str) -> bool {
    field(f, "type").eq_ignore_ascii_case(ty)
}

/// The slots whose item gives each of the game's units a model by the unit's name.
const BY_UNIT: [&str; 6] = [
    "radiantcreeps",
    "direcreeps",
    "radiantsiegecreeps",
    "diresiegecreeps",
    "roshan",
    "tormentor",
];

/// What the game draws the map with when no item says otherwise (its name is in client.dll).
const MAP_SHADER: &str = "materials/dev/deferred_post_process.vmat";

/// Whether the slot's looks go in this way.
pub fn is_unit_slot(slot: &str) -> bool {
    matches!(slot, "courier" | "ward" | "map_effect" | "music" | "versus_screen" | "loading_screen")
        || BY_UNIT.contains(&slot)
}

/// Whether the slot has to have a free item that names the plain models.
pub fn has_plain_item(slot: &str) -> bool {
    matches!(slot, "courier" | "ward" | "music" | "versus_screen" | "loading_screen")
}

/// The sounds of the game the item plays as its own: a hit on the Tormentor, a music pack's tunes.
pub fn look_sounds(source: &[u8]) -> Result<Vec<SoundSwap>, String> {
    let own = modifiers(source).map_err(|e| e.to_string())?;
    let swaps = own.iter().filter(|f| is(f, "sound_clientside") || is(f, "sound"));
    Ok(swaps
        .map(|f| SoundSwap { sound: field(f, "asset").into(), as_: field(f, "modifier").into() })
        .filter(|s| !s.sound.is_empty() && !s.as_.is_empty())
        .collect())
}

/// The plain models of the units of `models`, by the same keys.
fn plain_models(
    models: &IndexMap<String, String>,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> IndexMap<String, String> {
    let units = crate::item_builder_assets::unit_models(&read("scripts/npc/npc_units.txt").unwrap_or_default());
    let model = |key: &String| units.get(key.split('|').nth(1)?)?.clone().filter(|m| !m.is_empty());
    models.keys().filter_map(|key| Some((key.clone(), model(key)?))).collect()
}

/// The unit models a block names, by "type|asset": a courier's by team and flight, a ward's by unit.
fn unit_models(mods: &[Fields], slot: &str) -> IndexMap<String, String> {
    let mut out = IndexMap::new();
    for f in mods {
        let named = match slot {
            "courier" => is(f, "courier") || is(f, "courier_flying"),
            "ward" => is(f, "entity_model"),
            _ => is(f, "entity_clientside_model"),
        };
        if named && !field(f, "modifier").is_empty() {
            let key = format!("{}|{}", field(f, "type"), field(f, "asset")).to_lowercase();
            out.entry(key).or_insert_with(|| field(f, "modifier").to_string());
        }
    }
    out
}

/// Whether an effect the item makes shows on the courier model of this key.
fn shows_on(f: &Fields, key: &str) -> bool {
    let set = |k: &str| field(f, k) == "1";
    let (flying, dire) = (key.starts_with("courier_flying|"), key.ends_with("|dire"));
    !(set("spawn_in_loadout_only")
        || (set("flying_courier_only") && !flying)
        || (set("ground_courier_only") && flying)
        || (set("dire_only") && !dire)
        || (set("radiant_only") && dire))
}

/// The size the item gives its unit, 1 for its model's own. A size set for another unit (couriers
/// name Nature's Prophet's treant) is not this one's.
fn size_of(mods: &[Fields], slot: &str, key: &str) -> f64 {
    let own = |f: &&Fields| {
        let unit = field(f, "asset").to_lowercase();
        match has_plain_item(slot) {
            true => unit.is_empty() || unit.contains(slot),
            false => key.split('|').nth(1) == Some(&unit),
        }
    };
    let set = mods.iter().filter(|f| is(f, "entity_scale")).find(own);
    set.and_then(|f| field(f, "scale_size").parse::<f64>().ok()).filter(|s| *s > 0.0).unwrap_or(1.0)
}

/// A map effect is the material the whole map is drawn with, under the plain one's path.
fn map_effect(own: &[Fields], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> LookFiles {
    let mut out = LookFiles::default();
    for f in own.iter().filter(|f| is(f, "map_effect")) {
        let made = (field(f, "asset") == "map_shader").then(|| read(&compiled_asset_path(field(f, "modifier"))));
        match made.flatten() {
            Some(d) => out.entries.push(entry_at(&compiled_asset_path(MAP_SHADER), d.into())),
            None => out.left.push("one of its effects".into()),
        }
    }
    out
}

/// The compiled path of a layout an item names: "file://{resources}/layout/hud/versus/a.xml".
fn layout_path(named: &str) -> Option<String> {
    let at = named.to_lowercase().replace('\\', "/");
    Some(format!("panorama/{}.vxml_c", at.strip_prefix("file://{resources}/")?.strip_suffix(".xml")?))
}

/// The screen before a match, each side's layout under the plain one's path.
fn versus_screen(plain: &[Fields], own: &[Fields], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> LookFiles {
    let mut out = LookFiles::default();
    let layout = |mods: &[Fields], side: &str| {
        let of = mods.iter().filter(|f| is(f, "versus_screen"));
        of.filter(|f| field(f, "asset").eq_ignore_ascii_case(side)).find_map(|f| layout_path(field(f, "modifier")))
    };
    for side in ["versus_screen_radiant", "versus_screen_dire"] {
        let Some(to) = layout(plain, side) else { continue };
        match layout(own, side).and_then(|from| read(&from)) {
            Some(d) => out.entries.push(entry_at(&to, d.into())),
            None => out.left.push("one of its sides".into()),
        }
    }
    out
}

/// The screen Dota loads under, as Valve's own layout shows a screen of an item
/// (loading_screen_background_image.xml): the picture as high as the window, in the plain screen's place.
fn loading_screen(own: &[Fields], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<LookFiles, String> {
    const PLAIN: &str = "panorama/layout/loading_screen_default.vxml";
    let mut out = LookFiles::default();
    let named = own.iter().filter(|f| is(f, "loading_screen")).map(|f| field(f, "asset").to_lowercase().replace('\\', "/"));
    let picture = named
        .flat_map(|at| {
            let at = at.trim_end_matches(".vtex").to_string();
            ["", "_tga", "_png", "_jpg", "_psd"].map(|made_of| format!("panorama/images/{at}{made_of}.vtex"))
        })
        .find(|at| read(&format!("{at}_c")).is_some());
    let Some(picture) = picture else {
        out.left.push("its picture".into());
        return Ok(out);
    };
    // a background, not an Image: Dota had not loaded an Image's picture when the match began
    let xml = format!(
        r#"<root><Panel><Panel style="horizontal-align: center; width: height-percentage( 177.778% ); height: 100%; background-image: url('s2r://{picture}'); background-size: 100% 100%;" /></Panel></root>"#
    );
    let made = crate::own_compiler::layout(PLAIN, "dota", xml.as_bytes(), &[])?;
    out.entries.push(entry_at(&format!("{PLAIN}_c"), made.into()));
    Ok(out)
}

/// The look `source` (an item block in the style worn) puts on the unit `plain` dresses. Two units
/// with one model (the observer and the sentry ward) wear what the item gives the first of them.
pub fn look_files(
    slot: &str,
    plain: &[u8],
    source: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<LookFiles, String> {
    let own = modifiers(source).map_err(|e| e.to_string())?;
    if slot == "map_effect" {
        return Ok(map_effect(&own, read));
    }
    if slot == "loading_screen" {
        return loading_screen(&own, read);
    }
    if slot == "versus_screen" {
        return Ok(versus_screen(&modifiers(plain).map_err(|e| e.to_string())?, &own, read));
    }
    let models = unit_models(&own, slot);
    let under = match has_plain_item(slot) {
        true => unit_models(&modifiers(plain).map_err(|e| e.to_string())?, slot),
        false => plain_models(&models, read),
    };
    let skin = skin_of(source).map_err(|e| e.to_string())? as u64;
    let mut out = LookFiles::default();
    let mut left: IndexSet<&str> = IndexSet::new();
    let mut filled: IndexMap<String, &String> = IndexMap::new();
    for (key, to) in &under {
        let Some(from) = models.get(key) else { continue };
        let at = compiled_asset_path(to).to_lowercase();
        if let Some(first) = filled.get(&at) {
            if !first.eq_ignore_ascii_case(from) {
                left.insert(if slot == "ward" { "the sentry ward's own model" } else { "one of its models" });
            }
            continue;
        }
        filled.insert(at.clone(), from);
        let size = size_of(&own, slot, key);
        // the table names models the game has not got (the Capy courier)
        if read(&compiled_asset_path(from)).is_none() {
            left.insert("its model");
            continue;
        }
        let set = (skin != 0).then_some(skin);
        let unit = AssetCopy::Unit { from: from.clone(), to: to.clone(), unit: slot.into(), skin: set };
        let mut made = game_asset_entries(read, &[unit], &|_| false)?;
        if made.is_empty() && skin != 0 {
            // a material set its model has not got: in the first one it is still the picked courier
            let unit = AssetCopy::Unit { from: from.clone(), to: to.clone(), unit: slot.into(), skin: None };
            made = game_asset_entries(read, &[unit], &|_| false)?;
            if !made.is_empty() {
                left.insert("its colours");
            }
        }
        if made.is_empty() && slot == "ward" {
            // a ward stands still: one whose sequences cannot be numbered as the plain one's is worn as it is
            let copy = AssetCopy::Path { from: from.clone(), to: to.clone(), optional: None, skin: set, form: None };
            made = game_asset_entries(read, &[copy], &|_| false)?;
        }
        if made.is_empty() {
            left.insert("its model");
            continue;
        }
        let mut systems: Vec<&str> = Vec::new();
        for f in own.iter().filter(|f| is(f, "particle_create") && shows_on(f, key)) {
            let system = field(f, "modifier");
            if !system.is_empty() && !systems.contains(&system) {
                systems.push(system);
            }
        }
        for (path, data) in made {
            let mut data = data;
            if path.to_lowercase() == at {
                if size != 1.0 {
                    match crate::model_scale::scale_model(&data, size) {
                        Ok(d) => data = d,
                        Err(_) => drop(left.insert("its size")),
                    }
                }
                if !systems.is_empty() {
                    match worn_model(&data, 0.0, &systems, slot) {
                        Some(d) => data = d,
                        None => drop(left.insert("its effect")),
                    }
                }
            }
            out.entries.push(entry_at(&path, data.into()));
        }
    }
    // the effects of the game it swaps for its own: the eye over a ward
    let mut swapped: IndexSet<String> = IndexSet::new();
    for f in own.iter().filter(|f| is(f, "particle") || is(f, "particle_clientside")) {
        let (stock, new) = (compiled_asset_path(field(f, "asset")), compiled_asset_path(field(f, "modifier")));
        if stock.is_empty() || new.is_empty() || !swapped.insert(stock.to_lowercase()) || read(&stock).is_none() {
            continue;
        }
        match read(&new) {
            Some(d) => out.entries.push(entry_at(&stock, d.into())),
            None => drop(left.insert("its effect")),
        }
    }
    out.left = left.into_iter().map(String::from).collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use rayon::prelude::*;

    use crate::courier_models::{unit_look, UnitLook};

    fn particles(model: &[u8]) -> Vec<String> {
        crate::model_particles::model_particle_entries(Some(model)).into_iter().map(|l| l.path).collect()
    }

    /// On the game's own files: each music pack is heard from the plain pack's events.
    #[test]
    fn every_music_pack_plays_in_the_plain_ones_place() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01") else { return };
        let ix = crate::vpk_shared::shared_index(std::path::Path::new(&pak)).unwrap();
        let text = ix.read(crate::schema::SCHEMA_REL).unwrap().unwrap();
        let items = crate::schema::list_items(&text).unwrap();
        let packs: Vec<_> = items.iter().filter(|i| i.prefab == "music" && !i.baseitem).collect();
        assert!(packs.len() > 15);
        let home = "soundevents/music/valve_dota_001/soundevents_music.vsndevts_c";
        let tune = |file: &[u8], event: &str| {
            let kv = crate::kv3::read(crate::resource::data_block(file).unwrap()).unwrap();
            format!("{:?}", kv.root.get(event).and_then(|e| e.get("vsnd_files")))
        };
        let stock = ix.read(home).unwrap().unwrap();
        let mut silent = Vec::new();
        for i in packs {
            let look = UnitLook { slot: "music".into(), item_id: i.id.clone(), style: 0 };
            let swaps = crate::courier_models::unit_sounds(&text, &look).unwrap();
            let made = crate::item_sounds::sound_entries(&ix, &swaps, &[]);
            let own = made.iter().find(|(p, _)| p == home).map(|(_, d)| d);
            let differs = |e: &str| own.is_some_and(|d| tune(d, e) != tune(&stock, e));
            let heard = ["ui_main", "laning_01_layer_01", "battle_01", "roshan"]
                .iter()
                .filter(|e| differs(&format!("valve_dota_001.music.{e}")))
                .count();
            if heard < 4 {
                silent.push(format!("{} {} {heard}/4, {} swaps", i.id, i.name, swaps.len()));
            }
        }
        assert!(silent.is_empty(), "{silent:#?}");
    }

    /// Every courier and ward of the game goes in as files, and says what of it does not.
    #[test]
    fn every_courier_and_ward_goes_in_as_files() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01") else { return };
        let ix = crate::vpk_shared::shared_index(std::path::Path::new(&pak)).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let items = crate::schema::list_items(&text).unwrap();
        let look = |slot: &str, id: &str, style| {
            unit_look(&text, &read, &UnitLook { slot: slot.into(), item_id: id.into(), style }).unwrap()
        };
        let of: Vec<_> = items.iter().filter(|i| ["courier", "ward"].contains(&&*i.prefab) && !i.baseitem).collect();
        assert!(of.len() > 250);
        let said: Vec<String> = of
            .par_iter()
            .filter_map(|i| {
                let made = look(&i.prefab, &i.id, 0);
                let whole = made.left.is_empty() && made.entries.iter().any(|e| e.path().ends_with(".vmdl_c"));
                (!whole).then(|| {
                    format!("{} {} {}: {} files, left {:?}", i.prefab, i.id, i.name, made.entries.len(), made.left)
                })
            })
            .collect();
        eprintln!("{}", said.join("\n"));
        assert!(said.len() < 10, "{} looks left something behind", said.len());

        let of: Vec<_> = items.iter().filter(|i| super::BY_UNIT.contains(&&*i.prefab) && !i.baseitem).collect();
        assert!(of.len() > 20);
        let short = of.iter().filter(|i| !look(&i.prefab, &i.id, 0).left.is_empty()).count();
        assert!(short < 5, "{short} looks of creeps and bosses left something behind");
        let has = |id: &str, slot: &str, p: &str| look(slot, id, 0).entries.iter().any(|e| e.path() == p);
        assert!(has("34488", "roshan", "models/creeps/roshan/roshan.vmdl_c"));
        assert!(has("24892", "map_effect", "materials/dev/deferred_post_process.vmat_c"));
        let bells = UnitLook { slot: "tormentor".into(), item_id: "29588".into(), style: 0 };
        let bells = crate::courier_models::unit_sounds(&text, &bells).unwrap();
        assert!(bells.iter().any(|s| s.sound == "Miniboss.Tormenter.Reflect1" && s.as_ == "TormenterBells.1"));

        // a screen before a match takes the place of the plain one's two sides; the game has not got
        // the layout one of them names
        let plain = "panorama/layout/hud/versus/dota_hud_versus_scene_default";
        let screens: Vec<_> = items.iter().filter(|i| i.prefab == "versus_screen" && !i.baseitem).collect();
        let whole = screens.iter().filter(|i| {
            let paths: Vec<String> = look("versus_screen", &i.id, 0).entries.iter().map(|e| e.path()).collect();
            paths == [format!("{plain}.vxml_c"), format!("{plain}_dire.vxml_c")]
        });
        assert!(screens.len() > 8 && whole.count() + 1 >= screens.len());

        // and every loading screen shows its picture, but for the ones the app knows it cannot
        let screens: Vec<_> = items.iter().filter(|i| i.prefab == "loading_screen" && !i.baseitem).collect();
        let shown = |i: &crate::schema::SchemaItem| look("loading_screen", &i.id, 0).entries.len() == 1;
        let goes = |i: &crate::schema::SchemaItem| crate::schema::item_goes_as_files("loading_screen", &i.name);
        let wrong: Vec<&str> = screens.par_iter().filter(|i| shown(i) != goes(i)).map(|i| i.name.as_str()).collect();
        assert!(screens.len() > 2000 && wrong.len() < 3, "{} {:?}", wrong.len(), &wrong[..wrong.len().min(9)]);

        // Cluckles has an effect for the flight and one for both: the walking model has one of them
        let made = look("courier", "10147", 0);
        let on = |p: &str| particles(&made.entries.iter().find(|e| e.path().ends_with(p)).unwrap().data);
        assert_eq!(on("/donkey.vmdl_c").len(), 1);
        assert_eq!(on("/donkey_dire_wings.vmdl_c").len(), 2);
        // the portal ward brings its own eye over a ward
        let made = look("ward", "10310", 0);
        let path = |p: &str| made.entries.iter().any(|e| e.path() == p);
        assert!(
            path("models/props_gameplay/default_ward.vmdl_c") && path("particles/items2_fx/ward_true_sight.vpcf_c")
        );
    }
}
