//! A catalog mod in 3D before it goes in: a hero or an item of one (models/mod_look.rs), or a model of
//! the world, a ward, a creep, a tower and the like (models/mod_props.rs). The mod window's stage.
//! The mod's archive is downloaded as an install would, unpacked once per version, and the hero
//! preview of the item builder draws the hero with the mod's files read before the game's.

use std::sync::Mutex;

use serde_json::{json, Value};

use crate::hero_preview::{Game, HeroModels, HeroPreview};
use crate::mod_look::{Look, LookExporter};
use crate::owner::{arg, Owner, R};
use crate::owner_preview3d::{has_tool, pack, shown};

pub const CHANNELS: &[&str] = &["preview3d:modHero", "preview3d:modModels", "preview3d:modProps"];

/// The catalog's categories whose mods the stage can show a hero for: a hero, and an item of a hero.
const SHOWN: [&str; 2] = ["heroes", "hero-items"];

/// one unpacking at a time: the window asks for the hero and then the models of the same mod
static UNPACKING: Mutex<()> = Mutex::new(());

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

/// The mod unpacked, downloaded the first time and again when the catalog has a new version.
fn look(o: &Owner, category: &str, file: &str) -> Result<Look, String> {
    if !SHOWN.contains(&category) && !crate::mod_props::PROPS.contains(&category) {
        return Err(format!("no 3D for {category}"));
    }
    let got = crate::owner_mods::download(o, category, file, file);
    // the download's bar is the install's, which an install closes when it is done; the stage has
    // no install after it, and the bar stood at "0.0 / 0.0 MB" for good
    match &got {
        Ok(_) => o.progress(json!({ "type": "done", "label": file })),
        Err(e) => o.progress(json!({ "type": "error", "label": file, "message": e })),
    }
    let zip = got?;
    let stamp = crate::mod_look::stamp_of(&zip);
    // each version of the archive in a folder of its own: the models exported out of the last one
    // are never taken for this one's, and nothing has to be deleted from under a running export
    let (root, game) = {
        let c = o.core();
        (c.glb.loose_root(&format!("look/{category}/{file}/{stamp}")), c.game())
    };
    let (Some(root), Some(game)) = (root, game) else {
        return Err(crate::i18n::t("Не найдена папка игры", &[]));
    };
    let _one = UNPACKING.lock().unwrap_or_else(|e| e.into_inner());
    let files = match crate::mod_look::listed(&root, &stamp) {
        Some(f) => f,
        None => crate::mod_look::unpack(&zip, &root, &game.join("dota"))?,
    };
    Ok(Look::new(&root, files))
}

fn pak01(o: &Owner) -> Option<std::sync::Arc<crate::vpk::Index>> {
    let game = o.core().game()?;
    crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok()
}

/// (category, file, hint): the hero the mod is for, by its files or else by `hint`, the catalog's
/// name for it; `{hero: "shadow_shaman"}`, `{hero: null}` for a mod of no hero, `{error}`.
fn mod_hero(o: &Owner, args: &[Value]) -> Value {
    let (category, file, hint) =
        (crate::js::string(&arg(args, 0)), crate::js::string(&arg(args, 1)), crate::js::string(&arg(args, 2)));
    let look = match look(o, &category, &file) {
        Ok(l) => l,
        Err(e) => {
            o.diag(&format!("mod look: {e}"));
            return json!({ "error": e });
        }
    };
    let Some(index) = pak01(o) else {
        return json!({ "error": crate::i18n::t("Не найдена папка игры", &[]) });
    };
    json!({ "hero": ModFiles { look, index }.hero(&hint) })
}

/// (category, file, hero, slots): the hero in the slots' stock items as preview3d:models answers,
/// with the mod's files over the game's. The user's installed looks stay off it: the stage shows
/// this mod alone.
fn mod_models(o: &Owner, args: &[Value]) -> Value {
    let (category, file, hero) =
        (crate::js::string(&arg(args, 0)), crate::js::string(&arg(args, 1)), crate::js::string(&arg(args, 2)));
    let asked = arg(args, 3).as_array().cloned().unwrap_or_default();
    let started = (o.opts.now)();
    let (tool, glb, vanilla) = {
        let mut core = o.core();
        let c = &mut *core;
        let game = c.game();
        let text = game.as_deref().and_then(|g| c.schema.vanilla(g).ok());
        (has_tool(c), c.glb.clone(), text)
    };
    if !tool {
        return json!({ "ok": false, "reason": "no-tool" });
    }
    let look = match look(o, &category, &file) {
        Ok(l) => l,
        Err(e) => {
            o.diag(&format!("mod look: {e}"));
            return json!({ "ok": false, "reason": "no-mod", "error": e });
        }
    };
    let (Some(ix), Some(vanilla)) = (pak01(o), vanilla) else { return json!({ "ok": false, "reason": "no-game" }) };
    let text = look.items_game().unwrap_or_else(|| vanilla.0.clone());
    let slots = stock_slots(&text, &hero).unwrap_or(asked);
    let read = |p: &str| look.read(p).or_else(|| ix.read(p).ok().flatten());
    let has = |p: &str| look.has(p) || ix.has(p);
    let paths = || look.paths().map(String::from).chain(ix.paths().map(String::from)).collect::<Vec<_>>();
    let game = Game { read: &read, has: &has, paths: &paths };
    let exporter = LookExporter { glb: glb.as_ref(), look: &look };
    let lines = Mutex::new(Vec::<String>::new());
    let log = |m: &str| lines.lock().unwrap_or_else(|e| e.into_inner()).push(m.to_string());
    // its own preview: the item builder's keeps the game's models under the same names
    let got = HeroPreview::new().models(&text, Some(&game), &[], &exporter, &hero, &slots, true, &log);
    for l in lines.into_inner().unwrap_or_default() {
        o.diag(&l);
    }
    match got {
        Ok(HeroModels::Shown(s)) => {
            o.diag(&format!("mod look: {file} answered in {} ms", ((o.opts.now)() - started).round()));
            pack(o, shown(&s))
        }
        Ok(HeroModels::Not(r)) => json!({ "ok": false, "reason": r }),
        Err(e) => {
            o.diag(&format!("mod look: {e}"));
            json!({ "ok": false, "reason": "no-body", "error": e })
        }
    }
}

/// (category, file, index): a catalog mod of the world as the hero stage answers preview3d:models
/// (models/mod_props.rs): the model at `index` of the mod's models stands as the body, in its idle,
/// dressed with its pictures (the mod's over the game's), with its attachments and the particles
/// its model lists (a ward's glow, an ancient's ambience); the others stand beside it. `models`
/// names them all, for the window's tabs.
fn mod_props(o: &Owner, args: &[Value]) -> Value {
    let (category, file) = (crate::js::string(&arg(args, 0)), crate::js::string(&arg(args, 1)));
    let index = arg(args, 2).as_u64().unwrap_or(0) as usize;
    if !crate::mod_props::PROPS.contains(&category.as_str()) {
        return json!({ "ok": false, "reason": "no-mod", "error": format!("no 3D for {category}") });
    }
    let started = (o.opts.now)();
    let (tool, glb) = {
        let c = o.core();
        (has_tool(&c), c.glb.clone())
    };
    if !tool {
        return json!({ "ok": false, "reason": "no-tool" });
    }
    let look = match look(o, &category, &file) {
        Ok(l) => l,
        Err(e) => {
            o.diag(&format!("mod look: {e}"));
            return json!({ "ok": false, "reason": "no-mod", "error": e });
        }
    };
    let Some(ix) = pak01(o) else { return json!({ "ok": false, "reason": "no-game" }) };
    let read = |p: &str| look.read(p).or_else(|| ix.read(p).ok().flatten());
    let units = ix.read("scripts/npc/npc_units.txt").ok().flatten();
    let models = crate::mod_props::models_for(&category, look.paths(), units.as_deref());
    let models = crate::mod_props::distinct(models, &read, crate::mod_props::MAX_MODELS);
    if models.is_empty() {
        return json!({ "ok": false, "reason": "no-models" });
    }
    let groups = crate::mod_props::groups_of(&category, &models);
    let index = index.min(groups.len() - 1);
    let exporter = LookExporter { glb: glb.as_ref(), look: &look };
    // one model after another: two models of one mod share pictures, and the toolchain exporting
    // both at once wrote the same files from two processes and failed on them
    let dressed: Vec<Option<(Option<String>, Vec<u8>)>> = models
        .iter()
        .map(|model| {
            let clip = crate::mod_props::clip_of(&read, read(&format!("{model}_c")).as_deref());
            let clips = crate::model_glb::Clips::Some(clip.iter().cloned().collect());
            let file = crate::loadout_resources::Exporter::glbs(&exporter, std::slice::from_ref(model), &clips, false)
                .get(model)
                .cloned()
                .flatten()?;
            let wanted = crate::loadout_resources::Wanted { file, model: model.clone(), skin: 0 };
            let got = crate::loadout_resources::loadout_models(&[wanted], &read, &exporter, Some(&mut |_| {})).ok()?;
            Some((clip, got.into_iter().next().flatten()?))
        })
        .collect();
    let at = |m: &String| models.iter().position(|x| x == m).and_then(|i| dressed[i].clone());
    let group = &groups[index];
    let Some((clip, body)) = at(&group[0]) else { return json!({ "ok": false, "reason": "no-models" }) };
    let body_file = read(&format!("{}_c", group[0]));
    let particles = prop_particles(&category, &group[0], body_file.as_deref(), &look, &ix);
    let defs: Vec<Value> = particles.iter().map(|x| x.def.clone()).collect();
    let resources = crate::loadout_resources::loadout_resources(&defs, &read, &exporter);
    let sprites = crate::hero_preview::sprites_of(&defs, &resources, &exporter);
    // the rest of its group in its place, the other groups' first models beside it
    let parts: Vec<crate::hero_preview::ShownPart> = group[1..]
        .iter()
        .filter_map(|m| {
            let (_, glb) = at(m)?;
            Some(crate::hero_preview::ShownPart {
                slot: "prop".into(),
                name: m.clone(),
                glb,
                attachments: crate::particle_spec::model_attachments(read(&format!("{m}_c")).as_deref()),
                hidden: vec![],
            })
        })
        .collect();
    let companions: Vec<crate::hero_companions::Companion> = groups
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .filter_map(|(_, g)| {
            let (clip, glb) = at(&g[0])?;
            Some(crate::hero_companions::Companion { model: g[0].clone(), clip, glb })
        })
        .collect();
    let shown_now = crate::hero_preview::Shown {
        body,
        clip: clip.unwrap_or_default(),
        stage: crate::hero_showcase::hero_stage(None, None, &[]),
        pedestal: None,
        model: group[0].clone(),
        motions: vec![],
        parts,
        missing: vec![],
        hidden: vec![],
        attachments: crate::particle_spec::model_attachments(body_file.as_deref()),
        hitboxes: crate::particle_spec::model_hitbox_sets(body_file.as_deref()),
        particles,
        sprites,
        resources,
        companions,
    };
    o.diag(&format!(
        "mod look: {file}, group {} of {} ({} models), {} effects, in {} ms",
        index + 1,
        groups.len(),
        group.len(),
        shown_now.particles.len(),
        ((o.opts.now)() - started).round()
    ));
    let mut answer = shown(&shown_now);
    // the window's tabs: each group by its first model
    answer["models"] = json!(groups.iter().map(|g| g[0].clone()).collect::<Vec<_>>());
    answer["index"] = json!(index);
    pack(o, answer)
}

/// The particles of a prop's body: those its model lists and those of its category and of the mod at
/// the game's paths (mod_props.rs), read with the mod's files over the game's.
fn prop_particles(
    category: &str,
    body: &str,
    body_file: Option<&[u8]>,
    look: &Look,
    ix: &crate::vpk::Index,
) -> Vec<crate::hero_preview_fx::PlannedFx> {
    if crate::mod_props::no_effects(category) {
        return vec![];
    }
    let read = |p: &str| look.read(p).or_else(|| ix.read(p).ok().flatten());
    let named = |p: &str| {
        let names = read(&format!("{p}_c")).and_then(|b| crate::resource::references(&b).ok()).unwrap_or_default();
        names.into_iter().filter(|r| r.ends_with(".vpcf")).collect()
    };
    let more = crate::mod_props::effects_for(category, body, look.paths(), &|p| ix.has(p), &named);
    let mut budget: i64 = 256;
    let none = std::collections::HashMap::new();
    let mut read_fx = |p: &str| read(p);
    let hung = crate::model_particles::model_hung_particles(body_file);
    let hung: Vec<_> = hung
        .iter()
        .filter_map(|h| {
            let def = crate::particle_spec::particle_def(&mut read_fx, &h.path, &mut budget, 0, &none)?;
            Some(crate::hero_preview_fx::PlannedFx { part: -1, def: crate::hero_preview_fx::hung(&def, &h.place) })
        })
        .collect();
    crate::model_particles::model_particle_entries(body_file)
        .into_iter()
        .chain(more.into_iter().map(|path| crate::model_particles::Listed { path, config: String::new() }))
        .filter_map(|l| {
            let def = crate::particle_spec::particle_def(&mut read_fx, &l.path, &mut budget, 0, &none)?;
            let def = crate::particle_spec::bind_item_particle(&def, None, &l.config);
            Some(crate::hero_preview_fx::PlannedFx { part: -1, def })
        })
        .chain(hung)
        .collect()
}

/// A mod's files over the game's, for a renderer that reads them itself.
pub struct ModFiles {
    look: Look,
    index: std::sync::Arc<crate::vpk::Index>,
}

impl ModFiles {
    /// Unpacks a mod's zip into `root` and layers its files over the game's `pak01_dir.vpk`.
    pub fn open(zip: &std::path::Path, root: &std::path::Path, game: &std::path::Path) -> Result<ModFiles, String> {
        let stamp = crate::mod_look::stamp_of(zip);
        let files = match crate::mod_look::listed(root, &stamp) {
            Some(f) => f,
            None => crate::mod_look::unpack(zip, root, &game.join("dota"))?,
        };
        let index =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        Ok(ModFiles { look: Look::new(root, files), index })
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.look.read(path).or_else(|| self.index.read(path).ok().flatten())
    }

    fn has(&self, path: &str) -> bool {
        self.look.has(path) || self.index.has(path)
    }

    /// The mod has a file of its own for this one. A mod often carries along copies of the game's
    /// textures, and of the plain ones every material falls back to: those change nothing.
    fn replaces(&self, path: &str) -> bool {
        !path.starts_with("materials/default/")
            && self.look.read(path).is_some_and(|own| self.index.read(path).ok().flatten() != Some(own))
    }

    /// The mod brings this model, or a material or a texture of it.
    fn changes(&self, model: &str) -> bool {
        let mut names = vec![model.to_string()];
        for _ in 0..3 {
            if names.iter().any(|n| self.replaces(&format!("{n}_c"))) {
                return true;
            }
            let read = names.iter().filter_map(|n| self.read(&format!("{n}_c")));
            names = read.filter_map(|b| crate::resource::references(&b).ok()).flatten().collect();
            names.retain(|n| [".vmesh", ".vmat", ".vtex"].iter().any(|e| n.ends_with(e)));
        }
        false
    }

    /// The model has nothing in it, which is how a mod hides one of the game's.
    fn is_hidden(&self, model: &str) -> bool {
        let names = self.read(&format!("{model}_c")).and_then(|b| crate::resource::references(&b).ok());
        names.is_some_and(|n| !n.iter().any(|n| [".vmesh", ".vmat", ".vpcf"].iter().any(|e| n.ends_with(e))))
    }

    /// The hero the mod is for (without `npc_dota_hero_`), by its files or else by `hint`.
    pub fn hero(&self, hint: &str) -> Option<String> {
        let read = |p: &str| self.read(p);
        let game_paths: Vec<String> =
            self.index.paths().filter(|p| p.starts_with("scripts/npc/heroes/")).map(String::from).collect();
        crate::mod_look::hero_of(self.look.paths(), &game_paths, &read, hint)
            .map(|h| h.trim_start_matches("npc_dota_hero_").to_string())
    }
}

fn mod_files(o: &Owner, category: &str, file: &str) -> Result<ModFiles, String> {
    let look = look(o, category, file)?;
    let index = pak01(o).ok_or_else(|| crate::i18n::t("Не найдена папка игры", &[]))?;
    Ok(ModFiles { look, index })
}

/// `staged_mod` over unpacked files: the hero in its stock items with the mod's files over the
/// game's, falling back to `vanilla` when the mod does not bring `items_game.txt`; and those of his
/// creatures the mod is for.
pub fn stage_mod(
    files: &ModFiles,
    vanilla: &[u8],
    hero: &str,
    log: &dyn Fn(&str),
) -> Result<(crate::hero_preview::Plan, Vec<crate::hero_companions::Beside>), String> {
    let own = files.look.items_game();
    let text = own.as_deref().unwrap_or(vanilla);
    let slots = stock_slots(text, hero).unwrap_or_default();
    let paths =
        || files.look.paths().map(String::from).chain(files.index.paths().map(String::from)).collect::<Vec<_>>();
    let game = Game { read: &|p| files.read(p), has: &|p| files.has(p), paths: &paths };
    let (plan, _) = crate::hero_preview_staged::staged(text, &game, &[], hero, &slots, log)?;
    // a mod of a creature alone (Broodmother's spiderlings, the Spirit Bear) changes nothing on the
    // hero, so the creature stands next to him
    let own = std::iter::once(&plan.body).chain(plan.parts.iter().map(|p| &p.model));
    let mut near = vec![];
    if !own.into_iter().any(|m| files.changes(m)) {
        near = crate::hero_companions::beside(text, &game, &[], hero, &slots, &plan)?;
        near.retain(|b| files.changes(&b.model));
    }
    Ok((plan, near))
}

/// preview3d:modModels for the renderer that needs no exported models: the hero in its stock items
/// with the mod's files over the game's, the creatures the mod is for, and those files.
pub fn staged_mod(
    o: &Owner,
    category: &str,
    file: &str,
    hero: &str,
) -> Result<(crate::hero_preview::Plan, Vec<crate::hero_companions::Beside>, ModFiles), String> {
    let files = mod_files(o, category, file)?;
    let vanilla = if files.look.has("scripts/items/items_game.txt") {
        Vec::new()
    } else {
        let mut core = o.core();
        let c = &mut *core;
        let game = c.game().ok_or_else(|| crate::i18n::t("Не найдена папка игры", &[]))?;
        c.schema.vanilla(&game)?.0.clone()
    };
    let (plan, near) = stage_mod(&files, &vanilla, hero, &|m| o.diag(m))?;
    Ok((plan, near, files))
}

/// What a mod of the world puts on the stage.
pub struct StagedProp {
    /// The models that stand in one place, each with the clip it idles in.
    pub models: Vec<(String, Option<String>)>,
    pub particles: Vec<crate::hero_preview_fx::PlannedFx>,
    /// The first model of each group there is, and which of them this is.
    pub groups: Vec<String>,
    pub index: usize,
}

/// `staged_prop` over unpacked files.
pub fn stage_prop(files: &ModFiles, category: &str, index: usize) -> Result<StagedProp, String> {
    let read = |p: &str| files.read(p);
    let units = files.index.read("scripts/npc/npc_units.txt").ok().flatten();
    let named = crate::mod_props::models_for(category, files.look.paths(), units.as_deref());
    let mut models = crate::mod_props::distinct(named, &read, usize::MAX);
    if models.iter().any(|m| !files.is_hidden(m)) {
        models.retain(|m| !files.is_hidden(m));
    }
    let groups = crate::mod_props::groups_of(category, &models);
    let index = index.min(groups.len().saturating_sub(1));
    let group = groups.get(index).ok_or("the mod has no models to show")?;
    let file_of = |m: &String| read(&format!("{m}_c"));
    let particles = prop_particles(category, &group[0], file_of(&group[0]).as_deref(), &files.look, &files.index);
    let models = group.iter().map(|m| (m.clone(), crate::mod_props::clip_of(&read, file_of(m).as_deref()))).collect();
    let groups = groups.iter().map(|g| g[0].clone()).collect();
    Ok(StagedProp { models, particles, groups, index })
}

/// preview3d:modProps for the renderer that needs no exported models.
pub fn staged_prop(o: &Owner, category: &str, file: &str, index: usize) -> Result<(StagedProp, ModFiles), String> {
    let files = mod_files(o, category, file)?;
    let prop = stage_prop(&files, category, index)?;
    Ok((prop, files))
}

/// Every slot of the hero in its stock item, out of the item table. The item builder's slots leave
/// out a hero with nothing to pick (one with no paid items yet): there the stage had no weapon,
/// and a mod of that weapon showed nothing.
fn stock_slots(text: &[u8], hero: &str) -> Option<Vec<Value>> {
    let short = hero.trim_start_matches("npc_dota_hero_");
    let all = crate::item_builder_slots::stock_item_slots(text).ok()?;
    let mine: Vec<Value> = all
        .iter()
        .filter(|s| s.ability_fx.is_none() && !s.target_id.is_empty() && s.hero_ids.iter().any(|h| h == short))
        .map(|s| json!({ "slot": s.slot, "stock": s.target_id }))
        .collect();
    (!mine.is_empty()).then_some(mine)
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    match channel {
        "preview3d:modHero" => mod_hero(o, args),
        "preview3d:modModels" => mod_models(o, args),
        "preview3d:modProps" => mod_props(o, args),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_zip(path: &std::path::Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn copies_of_the_games_files_change_nothing() {
        let root = std::env::temp_dir().join(format!("mm-owner-mod-look-{}", uuid::Uuid::new_v4().simple()));
        let game = root.join("game");
        std::fs::create_dir_all(game.join("dota")).unwrap();
        let file = |path: &str, bytes: &[u8]| crate::vpk::entry_at(path, bytes.to_vec().into());
        let pak = [file("materials/a.vtex_c", b"a"), file("materials/b.vtex_c", b"b"), file("materials/default/c.vtex_c", b"c")];
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), crate::vpk::build(&pak)).unwrap();
        let zip = root.join("mod.zip");
        write_zip(&zip, &[("materials/a.vtex_c", b"a"), ("materials/b.vtex_c", b"x"), ("materials/default/c.vtex_c", b"x")]);
        let files = ModFiles::open(&zip, &root.join("mod"), &game).unwrap();
        let of = |p: &str| (files.has(p), files.replaces(p));
        assert_eq!(of("materials/a.vtex_c"), (true, false));
        assert_eq!(of("materials/b.vtex_c"), (true, true));
        assert_eq!(of("materials/default/c.vtex_c"), (true, false));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mod_files_layers_zip_over_game_and_stages_hero_and_prop() {
        let root = std::env::temp_dir().join(format!("mm-owner-mod-look-{}", uuid::Uuid::new_v4().simple()));
        let game = root.join("game");
        std::fs::create_dir_all(game.join("dota")).unwrap();
        let hero_txt = br#""DOTAHeroes"
{
	"npc_dota_hero_pudge"
	{
		"Model"		"models/heroes/pudge/pudge.vmdl"
	}
}
"#;
        let units_txt = br#""DOTAUnits"
{
	"npc_dota_observer_wards"
	{
		"Model"		"models/props_gameplay/default_ward.vmdl"
	}
}
"#;
        let pak = crate::vpk::build(&[
            crate::vpk::entry_at("scripts/npc/heroes/npc_dota_hero_pudge.txt", hero_txt.to_vec().into()),
            crate::vpk::entry_at("scripts/npc/npc_units.txt", units_txt.to_vec().into()),
            crate::vpk::entry_at("models/props_gameplay/default_ward.vmdl_c", b"game-ward".to_vec().into()),
            crate::vpk::entry_at("materials/shared.vmat_c", b"game-mat".to_vec().into()),
        ]);
        std::fs::write(game.join("dota/pak01_dir.vpk"), pak).unwrap();

        let hero_zip = root.join("hero.zip");
        write_zip(
            &hero_zip,
            &[
                ("models/heroes/pudge/pudge_weapon.vmdl_c", b"mod-weapon"),
                ("materials/shared.vmat_c", b"mod-mat"),
            ],
        );
        let files = ModFiles::open(&hero_zip, &root.join("unpack-hero"), &game).unwrap();
        assert_eq!(files.read("materials/shared.vmat_c").as_deref(), Some(&b"mod-mat"[..]));
        assert_eq!(files.read("models/props_gameplay/default_ward.vmdl_c").as_deref(), Some(&b"game-ward"[..]));
        assert_eq!(files.hero("").as_deref(), Some("pudge"));

        let vanilla = br#""items_game"
{
	"items"
	{
	}
}
"#;
        let (plan, _) = stage_mod(&files, vanilla, "pudge", &|_| {}).unwrap();
        assert_eq!(plan.body, "models/heroes/pudge/pudge.vmdl");

        let ward_zip = root.join("ward.zip");
        write_zip(&ward_zip, &[("materials/models/props_gameplay/ward_color.vtex_c", b"recolor")]);
        let prop_files = ModFiles::open(&ward_zip, &root.join("unpack-ward"), &game).unwrap();
        let staged = stage_prop(&prop_files, "wards", 0).unwrap();
        assert_eq!(staged.groups, ["models/props_gameplay/default_ward.vmdl"]);
        assert_eq!(staged.models, [("models/props_gameplay/default_ward.vmdl".to_string(), None)]);
        assert_eq!(staged.index, 0);

        let _ = std::fs::remove_dir_all(&root);
    }
}
