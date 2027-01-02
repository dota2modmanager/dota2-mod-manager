//! The terrain blends (materials/blends/...) a map draws its ground with, and the colour layers of one.
//! Every map's blends are in pak01; the maps themselves only name them.

use regex::bytes::Regex as BytesRegex;

use crate::vpk::Index;

/// The terrain blends a map names, without the `.vmat_c` of the compiled file.
pub fn blends_of(map: &Index) -> Vec<String> {
    let re = BytesRegex::new(r"(?-u)materials/blends/[A-Za-z0-9_/]+?\.vmat").expect("a fixed pattern");
    let mut out: Vec<String> = Vec::new();
    for p in map.paths().map(str::to_string).collect::<Vec<_>>() {
        let Some(data) = map.read(&p).ok().flatten() else { continue };
        for m in re.find_iter(&data) {
            let s = String::from_utf8_lossy(m.as_bytes()).to_lowercase();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out.sort();
    out
}

/// A terrain blend's colour layers out of its compiled material (loadout_material.rs reads it):
/// each layer's texture as the material names it, its tint as a linear factor and its UV scale,
/// as the light copy of the map writes them for its own grounds (map_scene.rs blend_layers).
pub fn layers_of(m: &crate::loadout_material::NativeMaterial) -> Vec<(String, [f64; 3], f64)> {
    let lin = |x: f64| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
    let mut out = Vec::new();
    for k in 0..4 {
        let Some(tex) = m.textures.get(&format!("g_tColor{k}")) else { break };
        let tint = m
            .vectors
            .get(&format!("g_vColorTint{k}"))
            .filter(|v| v.len() >= 3)
            .map_or([1.0; 3], |v| [lin(v[0]), lin(v[1]), lin(v[2])]);
        let scale = m.floats.get(&format!("g_flTexCoordScale{k}")).copied().unwrap_or(1.0);
        out.push((tex.to_lowercase(), tint, scale));
    }
    out
}

/// The game's terrain items (prefab "terrain": Winter Terrain, Immortal Gardens...), each with the
/// map it puts in place of the default one (its map_override names maps/dota_<word>.vmap): what
/// the Optimization window offers as the map, as Dota Effect Studio does. The default terrain has
/// no map of its own and is left out.
pub fn terrain_items(text: &[u8]) -> Vec<(String, String, String)> {
    let Ok(items) = crate::schema::items_of(text) else { return vec![] };
    let map = BytesRegex::new(r"(?-u)maps/dota_([a-z0-9]+)\.vmap").expect("a fixed pattern");
    items
        .iter()
        .filter(|i| i.prefab == "terrain")
        .filter_map(|i| {
            let block = text.get(i.start..i.end)?;
            let word = map.captures(block).map(|c| String::from_utf8_lossy(&c[1]).into_owned())?;
            Some((i.id.clone(), i.name.clone(), word))
        })
        .collect()
}

/// The weather items of the game by id, and which weather each is (map_decor.rs WEATHER_KEYS).
const WEATHER_IDS: [(&str, &str); 9] = [
    ("10704", "snow"),
    ("10706", "rain"),
    ("10707", "moonbeam"),
    ("11083", "pestilence"),
    ("11414", "sirocco"),
    ("11454", "harvest"),
    ("11549", "ash"),
    ("11550", "aurora"),
    ("11551", "spring"),
];

/// The game's weather items (Rain, Snow, Ash, Moonbeam...) as Dota Effect Studio offers them: id,
/// name and the weather's key (map_decor.rs WEATHER_KEYS), by the particle the item draws; the one
/// whose name says "Default" is the game as it is, said apart.
/// The weather items (id, name, key) and the default one (id, name).
pub type WeatherItems = (Vec<(String, String, String)>, Option<(String, String)>);

pub fn weather_items(text: &[u8]) -> WeatherItems {
    let Ok(items) = crate::schema::items_of(text) else { return (vec![], None) };
    let particle = BytesRegex::new(r"(?-u)particles/rain_fx/[a-z_]+.vpcf").expect("a fixed pattern");
    let mut out = Vec::new();
    let mut default = None;
    // the default one is prefab "weather", the rest wear the slot alone
    for i in items.iter().filter(|i| i.prefab == "weather" || i.slot == "weather") {
        if i.name.to_lowercase().contains("default") {
            default.get_or_insert((i.id.clone(), i.name.clone()));
        } else {
            // the items name no particle: the weather is the item's, by its id (as Dota Effect Studio knows them)
            let block = text.get(i.start..i.end).unwrap_or_default();
            let key = WEATHER_IDS.iter().find(|(id, _)| *id == i.id).map(|(_, k)| (*k).to_string()).or_else(|| {
                particle
                    .find_iter(block)
                    .filter_map(|m| crate::map_build::WEATHERS.iter().position(|w| w.as_bytes() == m.as_bytes()))
                    .next()
                    .map(|k| crate::map_decor::WEATHER_KEYS[k].to_string())
            });
            if let Some(key) = key {
                out.push((i.id.clone(), i.name.clone(), key));
            }
        }
    }
    (out, default)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Своя карта" offers every terrain of the game: each has its map, with its world
    /// where the 3D map looks for it.
    #[test]
    fn every_terrain_of_the_game_has_a_map_of_its_own() {
        let Some(game) = std::env::var_os("MM_TEST_GAME").map(std::path::PathBuf::from) else { return };
        let (text, _) = crate::schema::read_game_schema(&game).unwrap();
        let named = terrain_items(&text);
        let all = crate::schema::items_of(&text).unwrap();
        let worn = all.iter().filter(|i| i.prefab == "terrain" && !i.baseitem).count();
        assert!(worn > 8 && named.len() >= worn, "{} of {worn}", named.len());
        for (_, name, word) in &named {
            let at = crate::map_base::base_file(&game, &game, Some(&crate::map_base::Base::Game(word.clone())));
            let map = Index::open(&at.unwrap_or_else(|| panic!("no map for {name} ({word})"))).unwrap();
            assert!(map.has(crate::map_scene::WORLD_NODE), "{name}");
        }
    }
}
