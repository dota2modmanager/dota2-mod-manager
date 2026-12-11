//! The map of one's own: the window "Своя карта" builds maps/dota.vpk out of a base (the game's
//! default map, one of its terrains or a catalog terrain, map_base.rs) with the weather and the
//! dark look written in (map_build.rs, map_light.rs), and a pak of its own beside it for what goes
//! on the ground: a catalog terrain's materials, the ground darkened with the map, the ground in
//! polygons (ground_build.rs). A record of its own in My mods, apart from Optimization
//! (map_decor.rs), which reads whatever map is on and takes things off it.
//!
//! The record keeps what it was made of as names, `generated.map`: "base:game:winter",
//! "weather:snow", "dusk" or "dark", "facets:small", "tint:rrggbb", "trees:one-size" (every tree
//! at its model's own size, map_build.rs one_size_trees), "trees:by-side" (every tree on its
//! side's model, map_build.rs side_trees).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::generated_pak::{files_json, swap_pak, write_pak};
use crate::i18n::t;
use crate::installer::Installer;
use crate::library::Library;
use crate::map_decor::{decor_pak, Look, MapChoice, WEATHER_KEYS};
use crate::overlays::LibFile;
use crate::vpk::Index;

pub const MAP_REL: &str = "maps/dota.vpk";

/// The name of every tree at one size.
pub const ONE_SIZE: &str = "trees:one-size";
/// The name of the high-ground boundary line on walkable ramps (highground.rs).
pub const HIGHGROUND_LINE: &str = "terrain:highground-line";
/// The name of neutral camp spawn-box borders (map_marks.rs).
pub const CAMP_BORDERS: &str = "terrain:camp-borders";
/// The name of cliff ward-spot circles (map_marks.rs).
pub const WARD_SPOTS: &str = "terrain:ward-spots";
/// The name of no-ward trigger zone outlines (map_marks.rs).
pub const NO_WARD_ZONES: &str = "terrain:no-ward-zones";
/// The name of rune spawn circles (map_marks.rs).
pub const RUNE_SPOTS: &str = "terrain:rune-spots";
/// The name of the vision a ward on each cliff would have, dashed (map_marks.rs). It took the
/// place of Watcher vision circles (`terrain:watcher-radius`), which a record may still carry and
/// which now draws nothing.
pub const WARD_VISION: &str = "terrain:ward-vision";
/// The name of Roshan pit border outlines (map_marks.rs).
pub const ROSHAN_PIT: &str = "terrain:roshan-pit";
/// The name of Tormentor area circles (map_marks.rs).
pub const TORMENTOR_AREA: &str = "terrain:tormentor-area";

/// The name of every tree on its side's model.
pub const BY_SIDE: &str = "trees:by-side";

fn tree_options(names: &[String]) -> (bool, bool) {
    (names.iter().any(|n| n == ONE_SIZE), names.iter().any(|n| n == BY_SIDE))
}

fn push_tree_options(kept: &mut Vec<String>, one_size: bool, trees_by_side: bool) {
    if one_size {
        kept.push(ONE_SIZE.to_string());
    }
    if trees_by_side {
        kept.push(BY_SIDE.to_string());
    }
}

fn mark_options(names: &[String]) -> crate::map_marks::MapMarksFlags {
    let has = |k: &str| names.iter().any(|n| n == k);
    crate::map_marks::MapMarksFlags {
        camp_borders: has(CAMP_BORDERS),
        ward_spots: has(WARD_SPOTS),
        no_ward_zones: has(NO_WARD_ZONES),
        rune_spots: has(RUNE_SPOTS),
        ward_vision: has(WARD_VISION),
        roshan_pit: has(ROSHAN_PIT),
        tormentor_area: has(TORMENTOR_AREA),
    }
}

fn push_mark_options(kept: &mut Vec<String>, flags: crate::map_marks::MapMarksFlags) {
    for (on, key) in [
        (flags.camp_borders, CAMP_BORDERS),
        (flags.ward_spots, WARD_SPOTS),
        (flags.no_ward_zones, NO_WARD_ZONES),
        (flags.rune_spots, RUNE_SPOTS),
        (flags.ward_vision, WARD_VISION),
        (flags.roshan_pit, ROSHAN_PIT),
        (flags.tormentor_area, TORMENTOR_AREA),
    ] {
        if on {
            kept.push(key.to_string());
        }
    }
}

/// The names a map is made of that are not the map's base or weather: the dark look.
pub const LOOKS: [&str; 2] = ["dusk", "dark"];

fn io(e: std::io::Error) -> String {
    e.to_string()
}

/// The record this window made.
pub fn mine(lib: &Library) -> Option<Value> {
    lib.list().iter().find(|r| r.get("generated").and_then(|g| g.get("map")).is_some_and(Value::is_array)).cloned()
}

/// A name a map record keeps, as against one of Optimization's groups.
pub fn is_map_name(n: &str) -> bool {
    LOOKS.contains(&n)
        || ["base:", "weather:", "facets:", "tint:", "ground:", "trees:", "terrain:"].iter().any(|p| n.starts_with(p))
}

fn names_of(raw: &Value) -> Vec<String> {
    raw.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// A record's files (overlays::files_of reads the list itself, not the record: handed a record, it
/// found none, and every new map left the old pak in the game, 2026-12-03).
fn rec_files(rec: &Value) -> Vec<LibFile> {
    crate::overlays::files_of(&rec["files"])
}

fn is_map_file(f: &LibFile) -> bool {
    f.root == "lang" && f.rel_path.replace('\\', "/").eq_ignore_ascii_case(MAP_REL)
}

pub struct MapMake {
    game: Option<PathBuf>,
    user_data: PathBuf,
    line_style: crate::map_line_style::LineStyle,
}

impl MapMake {
    pub fn new(game: Option<PathBuf>, user_data: &Path) -> Self {
        MapMake { game, user_data: user_data.to_path_buf(), line_style: crate::map_line_style::LineStyle::default() }
    }

    pub fn with_line_style(mut self, line_style: crate::map_line_style::LineStyle) -> Self {
        self.line_style = line_style;
        self
    }

    fn game(&self) -> Result<&Path, String> {
        self.game.as_deref().ok_or_else(|| t("Не указана папка игры", &[]))
    }

    /// The record on now, its names and whether it is switched on.
    pub fn state(lib: &Library) -> Value {
        match mine(lib) {
            Some(rec) => {
                json!({
                    "id": rec["id"],
                    "names": rec["generated"]["map"],
                    "lineStyle": rec["generated"].get("lineStyle").cloned().unwrap_or(Value::Null),
                    "enabled": rec.get("enabled") != Some(&Value::Bool(false)),
                })
            }
            None => Value::Null,
        }
    }

    /// The map the ground of `names` is read from: its base's, else the game's default.
    fn base_index(&self, choice: &MapChoice) -> Result<Index, String> {
        let game = self.game()?;
        let file = crate::map_base::base_file(game, &self.user_data, choice.base.as_ref())
            .unwrap_or_else(|| game.join("dota").join(MAP_REL));
        Index::open(&file).map_err(|e| e.to_string())
    }

    /// The grounds the polygons are cut for: the terrain blends of the map these names build on.
    pub fn grounds(&self, raw: &Value) -> Vec<String> {
        let names = names_of(raw);
        let choice = MapChoice::of(names.iter().map(String::as_str));
        self.base_index(&choice).map(|m| crate::map_ground::blends_of(&m)).unwrap_or_default()
    }

    /// Before the window had two records Optimization made the map too: such a record gives its map
    /// file and names to a map record of their own, which is built at once so that what the old pak
    /// did for the ground (darker, in polygons) goes on in the map's own pak; the old pak is
    /// Optimization's again from its next build.
    pub fn adopt_legacy(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> Result<(), String> {
        if mine(lib).is_some() {
            return Ok(());
        }
        let Some(old) = lib
            .list()
            .iter()
            .find(|r| r.get("generated").and_then(|g| g.get("decor")).is_some_and(Value::is_array))
            .cloned()
        else {
            return Ok(());
        };
        let names = names_of(&old["generated"]["decor"]);
        let (map_names, rest): (Vec<String>, Vec<String>) = names.into_iter().partition(|n| is_map_name(n));
        let files = rec_files(&old);
        let (map_files, pak_files): (Vec<LibFile>, Vec<LibFile>) = files.into_iter().partition(is_map_file);
        if map_names.is_empty() && map_files.is_empty() {
            return Ok(());
        }
        let pictures = Self::kept_pictures(inst, &old);
        let off = old.get("enabled") == Some(&Value::Bool(false));
        lib.update(&old["id"], &json!({ "files": files_json(&pak_files), "generated": { "decor": rest } }), None)
            .map_err(io)?;
        let new = json!({
            "name": t("Своя карта", &[]), "categoryId": "terrains", "styleLabel": null, "fileRef": null, "preview": null,
            "files": files_json(&map_files),
        });
        let made = lib.add(&new, None).map_err(io)?;
        let mut fields = json!({ "generated": { "map": map_names.clone() } });
        if off {
            fields["enabled"] = Value::Bool(false);
        }
        lib.update(&made["id"], &fields, None).map_err(io)?;
        log(format!(
            "map make: the map of the Optimization record moved to a record of its own ({})",
            map_names.join(", ")
        ));
        self.put(inst, lib, &map_names, pictures, true).map(|_| ())
    }

    /// The pictures in polygons a record's paks hold (ground_build.rs), for a build that compiled none.
    pub fn kept_pictures(inst: &Installer, rec: &Value) -> Vec<crate::vpk::Entry> {
        let Ok(lang) = inst.lang_folder() else { return vec![] };
        let mut out = Vec::new();
        for f in rec_files(rec).iter().filter(|f| !is_map_file(f)) {
            let Ok(ix) = Index::open(&lang.join(&f.rel_path)) else { continue };
            let paths: Vec<String> = ix.paths().filter(|p| p.ends_with(".vtex_c")).map(str::to_string).collect();
            for p in paths {
                if let Ok(Some(d)) = ix.read(&p) {
                    out.push(crate::vpk::entry_at(&p, d.into()));
                }
            }
        }
        out
    }

    /// The map built written into the language folder: the game reads one maps/dota.vpk, so a
    /// terrain another record put there is switched off first, as the catalog does with a second.
    fn put_map(
        &self,
        inst: &Installer,
        lib: &mut Library,
        bytes: &[u8],
        own: &str,
        off: bool,
    ) -> Result<LibFile, String> {
        let file = LibFile::new("lang", MAP_REL);
        let others: Vec<Value> = lib
            .list()
            .iter()
            .filter(|r| crate::js::string(&r["id"]) != own && r.get("enabled") != Some(&Value::Bool(false)))
            .filter(|r| rec_files(r).iter().any(is_map_file))
            .cloned()
            .collect();
        for r in others {
            let id = crate::js::string(&r["id"]);
            inst.set_enabled(&rec_files(&r), false, Some(&id))?;
            lib.set_enabled(&r["id"], false, None).map_err(io)?;
        }
        let to = inst.ensure_lang_folder()?.join(MAP_REL);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d).map_err(io)?;
        }
        crate::file_tx::write_into(bytes, &to, None).map_err(io)?;
        if off {
            inst.set_enabled(std::slice::from_ref(&file), false, Some(own))?;
        }
        Ok(file)
    }

    /// The map file the record put in the language folder, when it has one.
    fn kept_map(inst: &Installer, rec: &Value) -> Option<Vec<u8>> {
        rec_files(rec).iter().find(|f| is_map_file(f))?;
        std::fs::read(inst.lang_folder().ok()?.join(MAP_REL)).ok()
    }

    /// The map and its pak built from `names`, put in My mods in place of the record before.
    pub fn put(
        &self,
        inst: &Installer,
        lib: &mut Library,
        names: &[String],
        extra: Vec<crate::vpk::Entry>,
        keep_off: bool,
    ) -> Result<Value, String> {
        let game = self.game()?.to_path_buf();
        let choice = MapChoice::of(names.iter().map(String::as_str));
        let style = crate::ground_facets::Style::of(names.iter().map(String::as_str));
        let dark = names.iter().any(|n| n == "dark");
        let dusk = !dark && names.iter().any(|n| n == "dusk");
        let light = if dark {
            Some(crate::map_light::DARK)
        } else if dusk {
            Some(crate::map_light::DUSK)
        } else {
            None
        };
        let (one_size, trees_by_side) = tree_options(names);
        let highground_line = names.iter().any(|n| n == HIGHGROUND_LINE);
        let mark_flags = mark_options(names);
        if choice.is_plain()
            && style.is_plain()
            && light.is_none()
            && !one_size
            && !trees_by_side
            && !highground_line
            && !mark_flags.any()
        {
            return Err(t("Выбери ландшафт, погоду или вид карты", &[]));
        }
        let old = mine(lib);
        let pak =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        let line_material =
            if highground_line { crate::highground::pick_line_material(&pak, &self.line_style) } else { None };
        let mark_materials = crate::map_marks::pick_mark_materials(&pak, mark_flags, &self.line_style);
        let map_look = crate::map_build::MapLook {
            terrain: choice.base.as_ref().and_then(|b| b.word().map(str::to_string)),
            weather: choice.weather.map(|w| crate::map_build::WEATHERS[w].to_string()),
            light,
            one_size,
            trees_by_side,
            highground_line,
            line_material: line_material.clone(),
            camp_borders: mark_flags.camp_borders,
            ward_spots: mark_flags.ward_spots,
            no_ward_zones: mark_flags.no_ward_zones,
            rune_spots: mark_flags.rune_spots,
            ward_vision: mark_flags.ward_vision,
            roshan_pit: mark_flags.roshan_pit,
            tormentor_area: mark_flags.tormentor_area,
            mark_materials: mark_materials.clone(),
            line_style: self.line_style.clone(),
            hide_bushes: crate::map_decor::hides_bushes(lib),
        };
        // a catalog terrain that is a pak of materials needs no map of its own: it goes into the pak
        let under = crate::map_base::catalog_entries(&self.user_data, choice.base.as_ref());
        let builds_map = (choice.base.is_some() && under.is_empty()) || !map_look.is_plain();
        let base_file = crate::map_base::base_file(&game, &self.user_data, choice.base.as_ref());
        let map_bytes: Option<Vec<u8>> = if builds_map {
            match &base_file {
                Some(b) => {
                    let base = Index::open(b).map_err(|e| e.to_string())?;
                    let default = Index::open(&game.join("dota").join(MAP_REL)).map_err(|e| e.to_string())?;
                    Some(crate::map_build::build_map(&base, &default, &map_look)?.0)
                }
                // a catalog terrain this computer has not kept: the map built before stays
                None => old.as_ref().and_then(|r| Self::kept_map(inst, r)),
            }
        } else {
            None
        };
        // The map's geometry is the base's: a catalog whole-map base is a kept copy as old as that
        // terrain's build, so the record carries that date and is marked stale once the game's map
        // moves on (terrain_age.rs). The game's own map is current, dated now.
        let ages = crate::terrain_age::TerrainAges {
            downloads_dir: Some(inst.downloads_dir()),
            game: self.game.clone(),
            store_file: Some(self.user_data.join("terrain-ages.json")),
        };
        let map_built_at = self.map_built_at(&ages, &choice, base_file.as_deref(), old.as_ref(), map_bytes.is_some());
        // A map built on a base older than the game's map is stale as it lands: it goes in off,
        // the way a catalog terrain older than the game's map does (terrain_age.rs). Without this
        // the window's "apply" switched a stale map on, and owner_library.rs refusing to enable
        // stale records was moot.
        let built_stale = map_bytes.is_some()
            && crate::terrain_age::is_stale(map_built_at, crate::terrain_age::game_map_time(Some(game.as_path())));
        // the pak: the terrain's materials, the ground darkened with the map, the ground in polygons
        let base = self.base_index(&choice)?;
        let plan = crate::map_optimize::plan(&base, &pak)?;
        let groups: Vec<&str> = if dark {
            vec!["dark"]
        } else if dusk {
            vec!["dusk"]
        } else {
            vec![]
        };
        // a build with nothing compiled (the one after a Dota update) keeps the pictures it had
        let mut extra = match (&old, extra.is_empty() && style.facets.is_some()) {
            (Some(r), true) => Self::kept_pictures(inst, r),
            _ => extra,
        };
        // Bundle the dedicated line and mark materials in the companion pak too so higher-priority
        // terrain paks cannot shadow them even if mounted after maps/dota.vpk.
        for (path, mat) in [
            (crate::highground::LINE_MATERIAL_COMPILED, line_material.as_ref()),
            (crate::map_marks::CAMP_MATERIAL_COMPILED, mark_materials.camp_borders.as_ref()),
            (crate::map_marks::WARD_MATERIAL_COMPILED, mark_materials.ward_spots.as_ref()),
            (crate::map_marks::NO_WARD_MATERIAL_COMPILED, mark_materials.no_ward_zones.as_ref()),
            (crate::map_marks::RUNE_MATERIAL_COMPILED, mark_materials.rune_spots.as_ref()),
            (crate::map_marks::WARD_VISION_MATERIAL_COMPILED, mark_materials.ward_vision.as_ref()),
            (crate::map_marks::ROSHAN_MATERIAL_COMPILED, mark_materials.roshan_pit.as_ref()),
            (crate::map_marks::TORMENTOR_MATERIAL_COMPILED, mark_materials.tormentor_area.as_ref()),
        ] {
            if let Some(bytes) = mat.and_then(|m| m.bytes.as_ref()) {
                extra.push(crate::vpk::entry_at(path, bytes.clone().into()));
            }
        }
        let look = Look {
            tint: style.tint,
            grounds: if style.tint.is_some() { crate::map_ground::blends_of(&base) } else { vec![] },
            extra,
            under,
        };
        let has_pak = !groups.is_empty() || style.tint.is_some() || !look.extra.is_empty() || !look.under.is_empty();
        let vpk = if has_pak { Some(decor_pak(&pak, &plan, &groups, &[], &look)?) } else { None };
        let mut kept: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
        if let Some([r, g, b]) = style.tint {
            kept.push(format!("tint:{r:02x}{g:02x}{b:02x}"));
        }
        if let Some(f) = style.facets {
            kept.push(format!("facets:{}", f.name()));
        }
        if let Some(b) = &choice.base {
            kept.push(format!("base:{}", b.name()));
        }
        if let Some(w) = choice.weather {
            kept.push(format!("weather:{}", WEATHER_KEYS[w]));
        }
        push_tree_options(&mut kept, one_size, trees_by_side);
        if highground_line {
            kept.push(HIGHGROUND_LINE.to_string());
        }
        push_mark_options(&mut kept, mark_flags);
        let g = if highground_line || mark_flags.any() {
            json!({ "map": kept, "lineStyle": self.line_style.to_json() })
        } else {
            json!({ "map": kept })
        };
        let name = t("Своя карта", &[]);
        if let Some(old) = old {
            let off = built_stale || (keep_off && old.get("enabled") == Some(&Value::Bool(false)));
            let id = crate::js::string(&old["id"]);
            let had_pak = rec_files(&old).iter().any(|f| !is_map_file(f));
            let mut files = match &vpk {
                Some(v) if had_pak => swap_pak(inst, &old, v, off)?,
                Some(v) => {
                    inst.remove(&rec_files(&old), Some(&id), true)?;
                    let f = write_pak(inst, v)?;
                    if off {
                        inst.set_enabled(&f, false, Some(&id))?;
                    }
                    f
                }
                None => {
                    inst.remove(&rec_files(&old), Some(&id), true)?;
                    vec![]
                }
            };
            if let Some(bytes) = &map_bytes {
                files.push(self.put_map(inst, lib, bytes, &id, off)?);
            }
            let fields = json!({
                "name": name, "files": files_json(&files), "generated": g, "enabled": !off,
                "updatedAt": crate::js::json_number(crate::library::now()),
                "mapBuiltAt": map_built_at.map(crate::js::json_number).unwrap_or(Value::Null),
            });
            return Ok(lib.update(&old["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null));
        }
        let mut files = match &vpk {
            Some(v) => write_pak(inst, v)?,
            None => vec![],
        };
        if let Some(bytes) = &map_bytes {
            files.push(self.put_map(inst, lib, bytes, "", built_stale)?);
        }
        let new = json!({
            "name": name, "categoryId": "terrains", "styleLabel": null, "fileRef": null, "preview": null,
            "files": files_json(&files),
        });
        let made = lib.add(&new, None).map_err(io)?;
        let fields = json!({
            "generated": g, "enabled": !built_stale,
            "mapBuiltAt": map_built_at.map(crate::js::json_number).unwrap_or(Value::Null),
        });
        Ok(lib.update(&made["id"], &fields, None).map_err(io)?.unwrap_or(Value::Null))
    }

    /// The date the built map's geometry carries (`mapBuiltAt` on the record): a catalog whole-map
    /// base is a kept copy as old as that terrain's build, the game's own map is current. None when
    /// no map was built. terrain_age.rs marks the record stale by this once the game's map moves on.
    fn map_built_at(
        &self,
        ages: &crate::terrain_age::TerrainAges,
        choice: &MapChoice,
        base_file: Option<&Path>,
        old: Option<&Value>,
        built: bool,
    ) -> Option<f64> {
        if !built {
            return None;
        }
        if let Some(crate::map_base::Base::Catalog(f)) = choice.base.as_ref() {
            // a pak of materials draws on the current default map, not on a kept copy
            if !crate::map_base::catalog_pak(&self.user_data, f).is_file() {
                return match base_file {
                    // the kept copy: dated by the note taken when it was downloaded (that is the
                    // geometry the build uses), else by the catalog's answer for the archive
                    Some(_) => crate::map_base::kept_built_at(&self.user_data, f).or_else(|| ages.catalog_built_at(f)),
                    // not kept: the map built before was reused, keep its date
                    None => old.and_then(|r| r.get("mapBuiltAt")).and_then(Value::as_f64).filter(|n| n.is_finite()),
                };
            }
        }
        Some(crate::library::now())
    }

    /// The record's id when a Dota update reached it (`ids`): its map is built again.
    pub fn due(lib: &Library, ids: &[String]) -> Option<String> {
        let id = mine(lib)?.get("id").map(crate::js::string)?;
        ids.contains(&id).then_some(id)
    }

    /// The record built again from the game there now (after a Dota update), kept off when it was off.
    pub fn rebuild_now(&self, inst: &Installer, lib: &mut Library, log: &mut dyn FnMut(String)) -> Option<String> {
        let rec = mine(lib)?;
        let id = rec.get("id").map(crate::js::string)?;
        let names = names_of(&rec["generated"]["map"]);
        match self.put(inst, lib, &names, vec![], true) {
            Ok(_) => Some(id),
            Err(e) => {
                log(format!("map make: could not build again after the update: {e}"));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// After a Dota update the map of one's own and a hero's own sounds are built again when the
    /// update reached them, and only then.
    #[test]
    fn a_patch_owes_the_own_map_and_the_own_sounds_it_reached() {
        use crate::ability_sounds_service::AbilitySoundsService;
        use serde_json::json;
        let ud = std::env::temp_dir().join(format!("mm-own-due-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let mut lib = crate::library::Library::new(&ud);
        let mut add = |generated: serde_json::Value| {
            let made = lib.add(&json!({ "name": "x", "files": [] }), None).unwrap();
            lib.update(&made["id"], &json!({ "generated": generated }), None).unwrap();
            crate::js::string(&made["id"])
        };
        let map = add(json!({ "map": ["dusk"] }));
        let axe = add(json!({ "sounds": "axe", "edits": [], "rule": 2 }));
        add(json!({ "sounds": "lina", "edits": [], "rule": 2 }));
        // built by the old rule, with the events file in the pak: owed at the next update, reached or not
        let old = add(json!({ "sounds": "pudge", "edits": [] }));
        assert_eq!(super::MapMake::due(&lib, &[map.clone(), axe.clone()]), Some(map.clone()));
        assert_eq!(super::MapMake::due(&lib, std::slice::from_ref(&axe)), None);
        let pudge = (old, "pudge".to_string());
        assert_eq!(AbilitySoundsService::due(&lib, &[map, axe.clone()]), vec![(axe, "axe".to_string()), pudge.clone()]);
        assert_eq!(AbilitySoundsService::due(&lib, &[]), vec![pudge]);
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn the_map_names_are_told_from_the_groups() {
        for n in [
            "dusk",
            "dark",
            "base:game:winter",
            "weather:snow",
            "facets:small",
            "tint:ff0000",
            "trees:one-size",
            "trees:by-side",
            "terrain:highground-line",
            "terrain:camp-borders",
            "terrain:ward-spots",
            "terrain:no-ward-zones",
            "terrain:rune-spots",
            "terrain:ward-vision",
            "terrain:roshan-pit",
            "terrain:tormentor-area",
        ] {
            assert!(super::is_map_name(n), "{n}");
        }
        for n in ["grass", "rocks", "weather", "mapFx"] {
            assert!(!super::is_map_name(n), "{n}");
        }
    }

    #[test]
    fn mark_option_names_gate_and_round_trip() {
        assert!(crate::map_build::MapLook::default().is_plain());
        assert!(!super::mark_options(&[]).any());
        for key in [
            super::CAMP_BORDERS,
            super::WARD_SPOTS,
            super::NO_WARD_ZONES,
            super::RUNE_SPOTS,
            super::WARD_VISION,
            super::ROSHAN_PIT,
            super::TORMENTOR_AREA,
        ] {
            let owned = vec![key.to_string()];
            assert!(super::is_map_name(key), "{key}");
            let flags = super::mark_options(&owned);
            assert!(flags.any(), "{key} must trip MapMarksFlags::any");
            let look = crate::map_build::MapLook {
                camp_borders: flags.camp_borders,
                ward_spots: flags.ward_spots,
                no_ward_zones: flags.no_ward_zones,
                rune_spots: flags.rune_spots,
                ward_vision: flags.ward_vision,
                roshan_pit: flags.roshan_pit,
                tormentor_area: flags.tormentor_area,
                ..Default::default()
            };
            assert!(!look.is_plain(), "{key} must make MapLook non-plain");
            assert_eq!(look.mark_flags(), flags);
            let mut kept = Vec::new();
            super::push_mark_options(&mut kept, flags);
            assert_eq!(kept, owned);
        }
        // Empty option list is rejected by MapMake::put before touching the game tree.
        let ud = std::env::temp_dir().join(format!("mm-marks-gate-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let mm = super::MapMake::new(Some(ud.clone()), &ud);
        let inst = crate::installer::Installer::new(Some(ud.clone()), "english");
        let mut lib = crate::library::Library::new(&ud);
        assert!(mm.put(&inst, &mut lib, &[], vec![], false).is_err());
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn tree_option_names_round_trip() {
        assert_eq!(super::ONE_SIZE, "trees:one-size");
        assert_eq!(super::BY_SIDE, "trees:by-side");
        for names in [vec![super::BY_SIDE], vec![super::ONE_SIZE, super::BY_SIDE]] {
            let owned: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
            let (one_size, trees_by_side) = super::tree_options(&owned);
            let look = crate::map_build::MapLook { one_size, trees_by_side, ..Default::default() };
            assert!(!look.is_plain());
            assert!(look.trees_by_side);
            let mut kept = Vec::new();
            super::push_tree_options(&mut kept, one_size, trees_by_side);
            assert_eq!(kept, owned);
            assert!(kept.iter().all(|n| super::is_map_name(n)));
        }
    }

    /// A new map takes the old one's pak out of the game: on 2026-12-03 every map of one's own
    /// left the one before in the language folder, read as the record's files and finding none.
    #[test]
    fn a_records_files_are_read_off_the_record() {
        let rec = serde_json::json!({ "id": "x", "files": [
            { "root": "lang", "relPath": "pak02_dir.vpk" }, { "root": "lang", "relPath": "maps/dota.vpk" },
        ] });
        let files = super::rec_files(&rec);
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|f| !super::is_map_file(f)), "the record has a pak to take out");
        assert!(files.iter().any(super::is_map_file));
    }

    /// "Своя карта" on a catalog whole-map base carries that base's build date, so the record is
    /// marked stale against a newer game map; on the game's own map it is dated now (issue #122).
    #[test]
    fn the_own_map_carries_its_bases_build_date() {
        use crate::map_decor::MapChoice;
        use crate::terrain_age::TerrainAges;
        let ud = std::env::temp_dir().join(format!("mm-map-date-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        let game = ud.join("game");
        std::fs::create_dir_all(game.join("dota").join("maps")).unwrap();
        std::fs::write(game.join("dota").join("maps").join("dota.vpk"), b"map").unwrap();
        let mm = super::MapMake::new(Some(game.clone()), &ud);
        let ages = TerrainAges {
            downloads_dir: Some(ud.join("downloads")),
            game: Some(game.clone()),
            store_file: Some(ud.join("terrain-ages.json")),
        };
        // the catalog's cached answer for the base: a map built long ago
        let cached = serde_json::json!({ "catalog": { "T.zip": { "hash": "h", "builtAt": 1000.0 } } });
        std::fs::write(ud.join("terrain-ages.json"), serde_json::to_string(&cached).unwrap()).unwrap();
        let choice = MapChoice::of(["base:catalog:T.zip"]);
        let kept = ud.join("map-bases").join("abc").join("dota.vpk");
        let at = mm.map_built_at(&ages, &choice, Some(kept.as_path()), None, true);
        assert_eq!(at, Some(1000.0), "the catalog base's old build date");
        // the note taken at the download wins: the kept copy is that upload's geometry, and the
        // catalog's answer may be for a re-upload the copy was not refreshed to yet
        crate::map_base::note_kept(&ud, "T.zip", Some("h2"), Some(500.0));
        assert_eq!(mm.map_built_at(&ages, &choice, Some(kept.as_path()), None, true), Some(500.0));
        let rec = serde_json::json!({ "id": "m", "name": "Своя карта", "enabled": true,
            "files": [{ "root": "lang", "relPath": "maps/dota.vpk" }], "mapBuiltAt": at });
        assert!(ages.is_stale_record(&rec), "an old base leaves the own map marked");
        // the game's own map is current, dated now
        let gchoice = MapChoice::of(["base:game:winter", "weather:snow"]);
        let gbase = game.join("dota").join("maps").join("dota_winter.vpk");
        let gat = mm.map_built_at(&ages, &gchoice, Some(gbase.as_path()), None, true);
        assert!(gat.unwrap() > 1000.0);
        let grec = serde_json::json!({ "id": "g",
            "files": [{ "root": "lang", "relPath": "maps/dota.vpk" }], "mapBuiltAt": gat });
        assert!(!ages.is_stale_record(&grec), "the game's own map is not old");
        // no map built: no date
        assert_eq!(mm.map_built_at(&ages, &choice, Some(kept.as_path()), None, false), None);
        let _ = std::fs::remove_dir_all(ud);
    }
}
