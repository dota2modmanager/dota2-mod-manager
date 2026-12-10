//! What the Optimization window can take out of the game, group by group (map_decor.rs builds and
//! keeps the record). Each group is a list of the game's compiled files and what goes in place of
//! each:
//!
//! - a material becomes the game's dev/transparent, which draws nothing and casts no shadow;
//! - a particle becomes one silent particle, built here from a particle of the game with every
//!   renderer, emitter, operator and child taken out, so it starts, shows nothing and ends;
//! - a ground material (the map's terrain blends) keeps its pictures with its colour tints made
//!   darker: dusk, or dark, a map that reads as night without being one;
//! - a tree becomes a lighter tree: the lightest of its own kind (treesSimple), or the lightest
//!   tree of the whole map (trees), the one whose compiled model is the smallest.
//!
//! The window sets each kind of thing by a slider of steps, and each step is a group of its own, so
//! grass can stay while the trees go simple: plants are critters (flowers, creatures) and grass
//! (grass, flowers, plants and Radiant/Dire bushes), debris is stains, smallRocks (small props,
//! team war banners, camp torches and dead fish, bones and magic vapours; every rock stays) and
//! rocks (rocks and non-pit cliffs), water is waterfalls and the river, light is rays and fires.
//! The groups the app wrote before the steps (plants, debris, water, lights, or rocks before it
//! split) still open into all of theirs.
//!
//! Both Roshan pits stay untouched on every step, including `rocks`. Measured on stock
//! `maps/dota.vpk` (`n0.vwnod_c` + `dota.gnv` + `default_ents.vents`):
//! - Pit exclusions (always `None`): `props_nature/cliff_wall003*` (259 total: 13 Top + 14 Bot pit
//!   walls/rim rocks, 247/259 = 95% blocked, single aggregate model in `dota.vpk`),
//!   `props_rock/crystal_01*` (5/5 = 100% Bot pit crystals, 4/5 blocked),
//!   `props_debris/neutral_creep_camp*` (186 total: 3 Top + 3 Bot pit ruins),
//!   `props_debris/bad_sticks001*` (3/3 blocked: 1 Top + 1 Bot pit rim). Pit structures
//!   (`temple_stairs001`, `torch001`, `universal_vines001`, `waterfall_bridge_statue002_tintable`)
//!   are already `None`.
//! - Added clutter: `props_tree/tree_oak_leaves_08.vmat` -> `grass` (1,055 Dire/riverbank bush
//!   instances, 0 trees); Radiant bushes (`n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl`, 1,319
//!   instances) share `props_tree/tree_oak_leaves_05.vmat` with 97 cuttable oak trees
//!   (`tree_oak_01`/`01b`, skin 5 across all entity lumps; 77 in `default_ents`), so the material
//!   stays `None` and `plan` instead retargets the world-node bush aggregate (and any non-tree
//!   `props_nature/` world-node bush model carrying it) to `materials/dev/transparent.vmat` in
//!   `grass` via `Fill::Bytes`, keeping all 4 aggregate draw calls (`0..3`) and every cuttable tree
//!   intact; `props_nature/grass_clump_cliffedge_green.vmat` -> `grass` (was caught by `cliff` in
//!   `is_nature_rock`); `props_teams/{bannerbase_*,team_banner_*,team_diretide_banner_*}` and
//!   `promotional/team_banner*` -> `smallRocks` (43 war banners: 18 Dire + 25 Radiant, 8/43 = 19%
//!   blocked); `props_structures/dead_fish.vmat` -> `smallRocks` (26 water-camp pot/trap instances,
//!   5/26 = 19% blocked, previously left floating when pots/traps hid); water-camp braziers/torches
//!   (`props_debris/water_creep_camp/water_creep_camp_torch{,_dire}.vmat`, 7 + 9 = 16 instances)
//!   are already in `smallRocks` while their `lamp_flame_tintable.vpcf` flames go with `fires`.
//!
//! The map's groups are read off the map in force each time (materials, particles and models it
//! names); the others off pak01 by their folders. Nothing is added: every path is one the game has.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use regex::bytes::Regex as BytesRegex;
use regex::Regex;

use crate::kv3;
use crate::resource;
use crate::vpk::Index;

/// Every group, in the order the window lists them; the trees' two last, the whole map's winning.
pub const GROUPS: [&str; 18] = [
    "critters",
    "grass",
    "stains",
    "smallRocks",
    "rocks",
    "waterfalls",
    "river",
    "mapFx",
    "rays",
    "fires",
    "towerFx",
    "courierFx",
    "eventFx",
    "weather",
    "treesSimple",
    "trees",
    "dusk",
    "dark",
];

/// How much of its colour a ground keeps in the dusk and in the dark.
pub const DUSK: f64 = 0.65;
pub const DARK: f64 = 0.4;

/// The groups before the steps (or before rocks split into small debris and rocks), each the steps
/// it covers.
pub const ALIASES: [(&str, &[&str]); 5] = [
    ("plants", &["critters", "grass"]),
    ("debris", &["stains", "smallRocks", "rocks"]),
    // records saved before smallRocks existed named "rocks" for the whole last step
    ("rocks", &["smallRocks", "rocks"]),
    ("water", &["waterfalls", "river"]),
    ("lights", &["rays", "fires"]),
];

/// Group names as the window or an older record sent them: each known group once, aliases opened
/// out, in GROUPS' order.
pub fn expand<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut want: BTreeSet<&'static str> = BTreeSet::new();
    for n in names {
        if let Some((_, parts)) = ALIASES.iter().find(|(a, _)| *a == n) {
            want.extend(parts.iter().copied());
        } else if let Some(g) = GROUPS.iter().find(|g| **g == n) {
            want.insert(g);
        }
    }
    GROUPS.iter().copied().filter(|g| want.contains(g)).collect()
}

/// What goes in place of a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    /// the game's dev/transparent
    Material,
    /// the silent particle
    Particle,
    /// another compiled model of the game, by its path
    Model(String),
    /// the material itself with its colour tints times this
    Darken(f64),
    /// compiled bytes built from a file of the map/game (used to hide world-node bush models whose
    /// material is shared with cuttable trees without touching the material or any tree model)
    Bytes(std::sync::Arc<[u8]>),
}

/// A material with every g_vColorTint (g_vColorTint0..3 of a terrain blend) times `k`, the alpha
/// left; the rest of the file as it was.
pub fn darken_material(file: &[u8], k: f64) -> Result<Vec<u8>, String> {
    tint_material(file, [k, k, k])
}

/// The same, each channel by its own factor: the ground in a colour of the user's (ground_facets.rs).
pub fn tint_material(file: &[u8], k: [f64; 3]) -> Result<Vec<u8>, String> {
    // an older material is a C struct: its tints are float32s at the offsets its NTRO block gives
    if resource::blocks(file).map_err(|e| e.to_string())?.iter().any(|b| b.name == "NTRO") {
        let mut data = resource::data(file, "DATA", 0).map_err(|e| e.to_string())?.to_vec();
        let mut any = false;
        for (name, at) in crate::loadout_material::ntro_vectors(file)? {
            if !name.starts_with("g_vColorTint") {
                continue;
            }
            for (c, kc) in k.iter().enumerate() {
                let p = at + c * 4;
                let Some(b) = data.get(p..p + 4) else { continue };
                let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * *kc as f32;
                data[p..p + 4].copy_from_slice(&v.to_le_bytes());
                any = true;
            }
        }
        if !any {
            return Err("no colour tint to darken".into());
        }
        return resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string());
    }
    let mut kv = kv3::read(resource::data(file, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut root = std::mem::replace(&mut kv.root, kv3::Node::new(kv3::Value::Other { ty: 1, value: None }));
    let mut any = false;
    if let Some(kv3::Value::Array { items, .. }) = root.get_mut("m_vectorParams").map(|n| &mut n.value) {
        for p in items.iter_mut() {
            let tint = p.get("m_name").and_then(kv3::Node::as_str).is_some_and(|n| n.starts_with("g_vColorTint"));
            if !tint {
                continue;
            }
            if let Some(kv3::Value::Array { items: v, .. }) = p.get_mut("m_value").map(|n| &mut n.value) {
                for (c, x) in v.iter_mut().take(3).enumerate() {
                    if let Some(n) = kv.number_of(x) {
                        any |= kv.set_number(x, n * k[c]).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
    }
    kv.root = root;
    if !any {
        return Err("no colour tint to darken".into());
    }
    let data = kv3::write(&kv).map_err(|e| e.to_string())?;
    resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string())
}

/// Each group's files, in GROUPS' order; a group with nothing on this map is empty.
pub type Plan = IndexMap<&'static str, Vec<(String, Fill)>>;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}

/// Whether a material under `props_nature/` is a rock or cliff rather than grass/plants.
/// Valve puts dota's cliff walls and river/campfire rocks under `models/props_nature/`, so the
/// blanket `props_nature/` match for `grass` used to hide cliffs (`cliff_wall001..003`,
/// `river_rocks001`) on the Plants slider. Exclude `grass` so `grass_clump_cliffedge_green` stays
/// in `grass`.
fn is_nature_rock(m: &str) -> bool {
    m.starts_with("materials/models/props_nature/")
        && !m.contains("grass")
        && re(r"(cliff|rock|boulder|stone)").is_match(m)
}

/// Materials that build or rim the two Roshan pits, plus neutral camp ruins (shared with pit
/// rims), kept out of every optimization group including `rocks`.
///
/// Measured on stock `maps/dota.vpk` (`n0.vwnod_c` + `dota.gnv` + `default_ents.vents`):
/// - `props_nature/cliff_wall003*`: 259 total (13 Top + 14 Bot pit walls, 247/259 = 95% blocked),
///   baked into one aggregate model inside `dota.vpk` so material exclusion is the cleanest rule;
/// - `props_rock/crystal_01*`: 5/5 (100%) are Bot pit crystals (4/5 = 80% blocked);
/// - `props_debris/neutral_creep_camp*`: 186 total (3 Top + 3 Bot pit ruins);
/// - `props_debris/bad_sticks001*`: 3/3 (100%) blocked, 2/3 symmetrically on Top/Bot pit rims.
fn is_roshan_pit(m: &str) -> bool {
    m.starts_with("materials/models/props_nature/cliff_wall003")
        || m.starts_with("materials/models/props_rock/crystal_01")
        || m.starts_with("materials/models/props_debris/neutral_creep_camp")
        || m.starts_with("materials/models/props_debris/bad_sticks001")
}

/// The group a material of the map belongs to, if any.
///
/// Both Roshan pits (`is_roshan_pit`) stay out of every group. Every remaining rock or cliff
/// material (`props_rock/`, and `props_nature/` matching `cliff|rock|boulder|stone` except grass)
/// stays until `rocks` (stock `maps/dota.vpk` instance counts across all layers: `campfire_rocks001`
/// 1351/2243 blocked, `river_rocks001` 511/902, `cliff_wall001` 90/103, `cliff_wall002` 59/60,
/// `crystal_02` 49/52, `ground_rock001` 2/24). `props_debris/` (except pit/camp ruins),
/// `props_bones/`, `props_magic/`, team war banners (`props_teams/bannerbase_*` and
/// `team_*banner*`, 8/43 blocked) and water-camp `props_structures/dead_fish.vmat` (5/26 blocked)
/// go earlier in `smallRocks`. `props_tree/tree_oak_leaves_08.vmat` (1,055 bush instances, 0 trees)
/// goes to `grass`, while `tree_oak_leaves_05.vmat` stays `None` because 77 cuttable oak trees also
/// use it as skin 5.
pub fn material_group(m: &str) -> Option<&'static str> {
    if is_roshan_pit(m) {
        return None;
    }
    if re(r"^materials/(models/props_wildlife/|nature/card_flowers)").is_match(m) {
        return Some("critters");
    }
    if is_nature_rock(m) {
        return Some("rocks");
    }
    if re(r"^materials/(models/props_nature/|nature/card_grass)").is_match(m)
        || m == "materials/models/props_tree/tree_oak_leaves_08.vmat"
    {
        return Some("grass");
    }
    if re(r"^materials/overlays/(blood|petals|leaves)").is_match(m) {
        return Some("stains");
    }
    if m.starts_with("materials/models/props_rock/") {
        return Some("rocks");
    }
    if re(r"^materials/models/(props_debris|props_bones|props_magic)/").is_match(m)
        || re(r"^materials/models/(props_teams/(bannerbase|team_(diretide_)?banner)|promotional/team_banner)")
            .is_match(m)
        || m == "materials/models/props_structures/dead_fish.vmat"
    {
        return Some("smallRocks");
    }
    if re(r"^materials/models/effects/(waterfall|fountain_waterfall|liquid_pour)").is_match(m) {
        return Some("waterfalls");
    }
    if re(r"^materials/(models/effects/(riverflow|water_edges)|blends/dire_lava)").is_match(m) {
        return Some("river");
    }
    if re(r"lightrays").is_match(m) {
        return Some("rays");
    }
    None
}

/// The group a particle the map names belongs to: fire, glow and light, or the rest of its ambience.
/// A building's destruction effect (dire_tower002_destruction, radiant_tower002_dest_lvl1): kept
/// whole, since a building falls through it.
pub fn is_destruction(p: &str) -> bool {
    re(r"_dest(ruction)?(_|.|$)").is_match(p)
}

pub fn map_particle_group(p: &str) -> &'static str {
    // fireflies are lights in the air, not fire
    if re(r"(firefl|light|glow|ray)").is_match(p) {
        "rays"
    } else if re(r"(fire|flame|torch|lamp|candle|brazier|ember|lantern)").is_match(p) {
        "fires"
    } else {
        "mapFx"
    }
}

/// A tree's kind: its model's name without the numbers and letters that tell the variants apart
/// (dire_tree004b and dire_tree007 are dire_tree, tree_oak_02 is tree_oak).
pub fn tree_kind(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model);
    let name = name.strip_suffix("_c").unwrap_or(name);
    let name = name.strip_suffix(".vmdl").unwrap_or(name);
    re(r"_?\d+[a-z]?\b|_?\d+[a-z]?(_|$)").replace_all(name, "$1").trim_end_matches('_').to_string()
}

/// The group of a particle of pak01 by its folder, if it is one the window takes out whole.
pub fn pak_particle_group(p: &str) -> Option<&'static str> {
    if !p.ends_with(".vpcf_c") {
        return None;
    }
    if p.starts_with("particles/base_attacks/ranged_tower_") {
        Some("towerFx")
    } else if p.starts_with("particles/econ/courier/") {
        Some("courierFx")
    } else if p.starts_with("particles/econ/events/") {
        Some("eventFx")
    } else if p.starts_with("particles/rain_fx/") {
        Some("weather")
    } else {
        None
    }
}

/// How heavy a compiled model is to draw, by its bytes: the model's file and every mesh it names
/// (a static tree keeps its geometry in a .vmesh of its own, and its .vmdl alone is the smallest of
/// all). None for a model pak01 does not hold.
pub fn model_weight(pak: &Index, path: &str) -> Option<usize> {
    let file = pak.read(path).ok().flatten()?;
    let meshes: usize = resource::references(&file)
        .unwrap_or_default()
        .iter()
        .filter(|r| r.ends_with(".vmesh") || r.ends_with(".vmesh_c"))
        .filter_map(|r| {
            let r = r.to_lowercase();
            let c = if r.ends_with("_c") { r } else { format!("{r}_c") };
            pak.read(&c).ok().flatten().map(|d| d.len())
        })
        .sum();
    Some(file.len() + meshes)
}

/// A tree the map stands, and not a stump, a sapling or a tree being cut.
fn is_tree(m: &str) -> bool {
    m.starts_with("models/props_tree/") && !re(r"(stump|grow|cut|destr|fall|sapling)").is_match(m)
}

/// What the map names: its materials, the particles it starts, and its models, each lowercased
/// and without the `_c` of the compiled file, the models' own materials among the materials.
/// The map's materials, its models and its particles, as map_names reads them.
pub type MapNames = (BTreeSet<String>, BTreeSet<String>, Vec<String>);

pub fn map_names(map: &Index, pak: &Index) -> Result<MapNames, String> {
    let material = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?\.vmat").expect("a fixed pattern");
    let particle = BytesRegex::new(r"(?-u)particles/[A-Za-z0-9_/.-]+?\.vpcf").expect("a fixed pattern");
    let model = BytesRegex::new(r"(?-u)models/[A-Za-z0-9_/.-]+?\.vmdl").expect("a fixed pattern");
    let low = |b: &[u8]| String::from_utf8_lossy(b).to_lowercase();
    let mut mats = BTreeSet::new();
    let mut fx = BTreeSet::new();
    let mut models: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in map.paths().map(str::to_string).collect::<Vec<_>>() {
        let text = map.read(&p).map_err(|e| e.to_string())?.unwrap_or_default();
        mats.extend(material.find_iter(&text).map(|m| low(m.as_bytes())));
        fx.extend(particle.find_iter(&text).map(|m| low(m.as_bytes())));
        for m in model.find_iter(&text) {
            let m = low(m.as_bytes());
            if seen.insert(m.clone()) {
                models.push(m);
            }
        }
    }
    for m in &models {
        if let Some(data) = pak.read(&format!("{m}_c")).map_err(|e| e.to_string())? {
            mats.extend(material.find_iter(&data).map(|x| low(x.as_bytes())));
        }
    }
    Ok((mats, fx, models))
}

/// Material shared between Radiant bushes (world-node aggregate/nature props) and cuttable
/// `ent_dota_tree` oaks (`tree_oak_01`/`01b`, skin 5). Kept out of `material_group` so trees keep
/// their leaves; world-node bush models carrying it are instead rewritten in `grass` to bind
/// `TRANSPARENT_MAT`.
pub const SHARED_BUSH_MATERIAL: &str = "materials/models/props_tree/tree_oak_leaves_05.vmat";
const TRANSPARENT_MAT: &str = "materials/dev/transparent.vmat";

/// Rewrite a compiled model so every reference to `mat` (RERL + KV3 blocks such as MDAT/DATA)
/// points at `materials/dev/transparent.vmat`, keeping its draw-call table and geometry intact.
pub fn hide_model_material(file: &[u8], mat: &str) -> Vec<u8> {
    resource::renamed(file, &|s| s.eq_ignore_ascii_case(mat).then(|| TRANSPARENT_MAT.to_string()))
}

/// Model paths placed on `ent_dota_tree` entities across every entity lump of `map` (lowercased,
/// without `_c`), so non-tree optimization steps never rewrite or swap a cuttable tree model.
fn tree_entity_models(map: &Index) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for p in map.paths().filter(|p| p.ends_with(".vents_c")).map(str::to_string).collect::<Vec<_>>() {
        let Ok(Some(bytes)) = map.read(&p) else { continue };
        let Ok(data) = resource::data(&bytes, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for e in kv.root.get("m_entityKeyValues").map(|n| n.items()).unwrap_or(&[]) {
            let Some(vals) = e.get("keyValues3Data").and_then(|d| d.get("values")) else { continue };
            if vals.get("classname").and_then(kv3::Node::as_str) != Some("ent_dota_tree") {
                continue;
            }
            if let Some(m) = vals.get("model").and_then(kv3::Node::as_str) {
                let m = m.to_lowercase();
                let m = m.strip_suffix("_c").unwrap_or(&m).to_string();
                if !m.is_empty() {
                    out.insert(m);
                }
            }
        }
    }
    out
}

/// World-node bush models (aggregates or `models/props_nature/` scene objects, never
/// `ent_dota_tree` models) that bind `SHARED_BUSH_MATERIAL`, rewritten to bind `TRANSPARENT_MAT`.
/// Keeping the aggregate model's geometry and draw-call count avoids draw-call index mismatches
/// with `m_aggregateMeshes` (`m_nDrawCallIndex` 0..3 on stock `dota.vpk`).
fn shared_bush_models(map: &Index, pak: &Index) -> Result<Vec<(String, Fill)>, String> {
    let tree_models = tree_entity_models(map);
    let mut candidates = BTreeSet::new();
    for p in map.paths().filter(|p| p.ends_with(".vwnod_c")).map(str::to_string).collect::<Vec<_>>() {
        let Some(bytes) = map.read(&p).map_err(|e| e.to_string())? else { continue };
        let Ok(data) = resource::data(&bytes, "DATA", 0) else { continue };
        let Ok(kv) = kv3::read(data) else { continue };
        for o in kv.root.get("m_aggregateSceneObjects").map(|n| n.items()).unwrap_or(&[]) {
            if let Some(m) = o.get("m_renderableModel").and_then(kv3::Node::as_str) {
                let m = m.to_lowercase();
                candidates.insert(m.strip_suffix("_c").unwrap_or(&m).to_string());
            }
        }
        for o in kv.root.get("m_sceneObjects").map(|n| n.items()).unwrap_or(&[]) {
            if let Some(m) = o.get("m_renderableModel").and_then(kv3::Node::as_str) {
                let m = m.to_lowercase();
                let m = m.strip_suffix("_c").unwrap_or(&m);
                if m.starts_with("models/props_nature/") {
                    candidates.insert(m.to_string());
                }
            }
        }
    }
    let mut out = Vec::new();
    for m in candidates {
        if m.starts_with("models/props_tree/") || tree_models.contains(&m) {
            continue;
        }
        let path_c = format!("{m}_c");
        let bytes = match map.read(&path_c).map_err(|e| e.to_string())? {
            Some(b) => b,
            None => match pak.read(&path_c).map_err(|e| e.to_string())? {
                Some(b) => b,
                None => continue,
            },
        };
        let Ok(refs) = resource::references(&bytes) else { continue };
        if !refs.iter().any(|r| r.eq_ignore_ascii_case(SHARED_BUSH_MATERIAL)) {
            continue;
        }
        let rewritten = hide_model_material(&bytes, SHARED_BUSH_MATERIAL);
        if rewritten != bytes {
            out.push((path_c, Fill::Bytes(rewritten.into())));
        }
    }
    Ok(out)
}

/// Each group's files on `map`, with what goes in place of each.
pub fn plan(map: &Index, pak: &Index) -> Result<Plan, String> {
    let (mats, fx, models) = map_names(map, pak)?;
    let mut out: Plan = GROUPS.iter().map(|g| (*g, Vec::new())).collect();
    for m in mats {
        if let Some(g) = material_group(&m) {
            let p = format!("{m}_c");
            if pak.has(&p) {
                out[g].push((p, Fill::Material));
            }
        }
    }
    out["grass"].extend(shared_bush_models(map, pak)?);
    for f in fx {
        let p = format!("{f}_c");
        // a building's fall is what its destruction effect shows: silent, a tower just vanished
        if is_destruction(&f) {
            continue;
        }
        if pak.has(&p) && pak_particle_group(&p).is_none() {
            out[map_particle_group(&f)].push((p, Fill::Particle));
        }
    }
    for p in pak.paths() {
        if let Some(g) = pak_particle_group(p) {
            out[g].push((p.to_string(), Fill::Particle));
        }
    }
    // every tree of the map as the lightest of its kind, or as the lightest of them all
    let trees: Vec<(String, usize)> = models
        .iter()
        .filter(|m| is_tree(m))
        .filter_map(|m| {
            let p = format!("{m}_c");
            model_weight(pak, &p).map(|n| (p, n))
        })
        .collect();
    if let Some((light, _)) = trees.iter().min_by_key(|(p, n)| (*n, p.clone())) {
        for (p, _) in &trees {
            if p != light {
                out["trees"].push((p.clone(), Fill::Model(light.clone())));
            }
        }
    }
    let mut kinds: IndexMap<String, Vec<&(String, usize)>> = IndexMap::new();
    for t in &trees {
        kinds.entry(tree_kind(&t.0)).or_default().push(t);
    }
    for list in kinds.values() {
        let Some((light, _)) = list.iter().min_by_key(|(p, n)| (*n, p.clone())) else { continue };
        for (p, _) in list.iter().map(|t| (&t.0, t.1)) {
            if p != light {
                out["treesSimple"].push((p.clone(), Fill::Model(light.clone())));
            }
        }
    }
    // the ground: the map's terrain blends, lava left as it burns
    let (mats_again, _, _) = map_names(map, pak)?;
    for m in mats_again.iter().filter(|m| m.starts_with("materials/blends/") && !m.contains("lava")) {
        let p = format!("{m}_c");
        if pak.has(&p) {
            out["dusk"].push((p.clone(), Fill::Darken(DUSK)));
            out["dark"].push((p, Fill::Darken(DARK)));
        }
    }
    for list in out.values_mut() {
        list.sort_by(|a, b| a.0.cmp(&b.0));
        list.dedup_by(|a, b| a.0 == b.0);
    }
    spare(&mut out, pak, &std::collections::HashSet::new());
    Ok(out)
}

/// The particles of the plan something that plays uses taken back out of it (fx_in_use.rs): the
/// game's own effects and swaps, and `more`, the particles the user's installed mods bring and name.
pub fn spare(plan: &mut Plan, pak: &Index, more: &std::collections::HashSet<String>) {
    let silenced: std::collections::HashSet<String> =
        plan.values().flatten().filter(|(_, f)| *f == Fill::Particle).map(|(p, _)| p.to_lowercase()).collect();
    if silenced.is_empty() {
        return;
    }
    let used = crate::fx_in_use::in_use(&crate::fx_in_use::graph(pak), &silenced, more);
    if used.is_empty() {
        return;
    }
    for list in plan.values_mut() {
        list.retain(|(p, f)| *f != Fill::Particle || !used.contains(&p.to_lowercase()));
    }
}

/// What the window's 3D scene shows for a group: the map's own models it takes away (or, for the
/// trees, the heavy ones and the one they become), and a few of its effects.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Sample {
    pub models: Vec<String>,
    pub particles: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// the materials the group turns transparent, as the game names them (no _c): the whole map's
    /// 3D view hides the parts that wear them
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<String>,
    /// the trees' groups: each tree model the map stands (no _c) and the one it becomes
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub swaps: Vec<[String; 2]>,
}

/// A few of each group's things to stand in the scene, read off the map and the plan.
pub fn samples(map: &Index, pak: &Index, plan: &Plan) -> Result<IndexMap<&'static str, Sample>, String> {
    let (_, _, models) = map_names(map, pak)?;
    let material = BytesRegex::new(r"(?-u)materials/[A-Za-z0-9_/.-]+?.vmat").expect("a fixed pattern");
    let mut out: IndexMap<&'static str, Sample> = GROUPS.iter().map(|g| (*g, Sample::default())).collect();
    let lamp = re(r"(lamp|torch|lantern|brazier|candle)");
    let plain = |p: &str| p.strip_suffix("_c").unwrap_or(p).to_string();
    for m in &models {
        let p = format!("{m}_c");
        if m.starts_with("models/props_tree/") {
            continue;
        }
        let group = if lamp.is_match(m) {
            Some("fires")
        } else {
            // a model all of whose materials one group takes is that group's
            let Some(data) = pak.read(&p).ok().flatten() else { continue };
            let groups: BTreeSet<Option<&str>> = material
                .find_iter(&data)
                .map(|x| material_group(&String::from_utf8_lossy(x.as_bytes()).to_lowercase()))
                .collect();
            match groups.into_iter().collect::<Vec<_>>().as_slice() {
                [Some(g)] => Some(*g),
                _ => None,
            }
        };
        if let Some(g) = group {
            out[g].models.push(m.clone());
        }
    }
    // what reads as the group at a glance first: bushes before cliffs, bones before crystals
    let typical = [
        "bush", "grass", "flower", "fern", "plant", "bones", "banner", "debris", "rock", "stone", "cliff", "water",
        "lamp", "torch", "lantern",
    ];
    let rank = |m: &String| typical.iter().position(|w| m.contains(w)).unwrap_or(typical.len());
    for s in out.values_mut() {
        s.models.sort_by_key(rank);
        s.models.truncate(4);
    }
    for (g, list) in plan {
        out[*g].materials = list
            .iter()
            .filter(|(p, f)| *f == Fill::Material && p.ends_with(".vmat_c"))
            .map(|(p, _)| p.strip_suffix("_c").unwrap_or(p).to_string())
            .collect();
    }
    for g in ["trees", "treesSimple"] {
        out[g].swaps = plan[g]
            .iter()
            .filter_map(|(p, f)| match f {
                Fill::Model(to) => Some([plain(p), plain(to)]),
                _ => None,
            })
            .collect();
    }
    if let Some((_, Fill::Model(light))) = plan["trees"].first() {
        out["trees"].after = Some(plain(light));
    }
    for g in ["mapFx", "rays", "fires", "towerFx", "courierFx", "eventFx", "weather"] {
        // the parents rather than their children: a name with a few parts, ambient ones first
        let mut fx: Vec<&String> = plan[g].iter().filter(|(_, f)| *f == Fill::Particle).map(|(p, _)| p).collect();
        fx.sort_by_key(|p| (!p.contains("ambient"), p.matches('_').count(), p.len()));
        out[g].particles = fx.into_iter().take(3).map(|p| p.strip_suffix("_c").unwrap_or(p).to_string()).collect();
    }
    Ok(out)
}

/// A particle that starts, shows nothing and ends: `file` with every renderer, emitter, operator,
/// initializer and child taken out. What it names stays named: those are the game's own files.
pub fn silent_particle(file: &[u8]) -> Result<Vec<u8>, String> {
    let mut kv = kv3::read(resource::data(file, "DATA", 0).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for key in [
        "m_Renderers",
        "m_Emitters",
        "m_Operators",
        "m_Initializers",
        "m_Children",
        "m_ForceGenerators",
        "m_Constraints",
        "m_PreEmissionOperators",
    ] {
        if let Some(kv3::Value::Array { items, .. }) = kv.root.get_mut(key).map(|n| &mut n.value) {
            items.clear();
        }
    }
    let data = kv3::write(&kv).map_err(|e| e.to_string())?;
    resource::replace(file, "DATA", 0, &data).map_err(|e| e.to_string())
}

/// The silent particle, made from the smallest particle of the groups that reads and writes back.
pub fn silent_from(pak: &Index, plan: &Plan) -> Result<Vec<u8>, String> {
    let mut tried: Vec<(usize, String)> = plan
        .values()
        .flatten()
        .filter(|(_, f)| *f == Fill::Particle)
        .take(400)
        .filter_map(|(p, _)| pak.read(p).ok().flatten().map(|d| (d.len(), p.clone())))
        .collect();
    tried.sort();
    for (_, p) in tried.iter().take(20) {
        if let Some(file) = pak.read(p).ok().flatten() {
            if let Ok(out) = silent_particle(&file) {
                return Ok(out);
            }
        }
    }
    Err("no particle of the game could be made silent".into())
}

#[cfg(test)]
#[path = "map_optimize_tests.rs"]
mod tests;
