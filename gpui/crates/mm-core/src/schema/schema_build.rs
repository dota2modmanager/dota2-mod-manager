//! What goes into the item table: every enabled record's
//! patches, each pick of the item builder built once and kept. A pick is kept by item and effects
//! for as long as the game's table and the game are the ones it was built from; the sounds and
//! portraits, made from all the picks at once, for as long as the picks ask for the same ones.
//!
//! The TypeScript runs this as a generator a step at a time so the main process can draw between
//! the steps; here the shell runs the whole build off its main thread, so it is one call, with the
//! bar's count handed to `progress`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::arcana_bases::{bases_attached, game_bases, wants_game_base, window_color, without_base_files, BasePick, TERRORBLADE_BASE};
use crate::game_base::pick_in_gem_color;
use crate::courier_models::{look_patch, LookPick, UnitLook};
use crate::i18n::t;
use crate::item_builder::{effect_key, item_effect_patch, item_voices, worn_item_patch};
use crate::item_builder_ability_fx::{fx_slot_of, merge_fx_patches, FxJoin};
use crate::item_builder_assets::{
    compiled_asset_path, game_asset_entries, hero_model_bytes, hero_model_path, AssetCopy, ItemAssets, PortraitSwap, SpriteSwap,
    Summons,
};
use crate::item_builder_fx_patch::ability_fx_patch;
use crate::item_builder_personas::{
    bodygroups_on_plain_body, is_selector_slot, left_out, persona_assets, persona_bodies, persona_records,
    persona_scale_of, persona_scales, personas_on, ReadyBase,
};
use crate::item_builder_refits::{pick_models, refits_of};
use crate::item_builder_styles::style_of;
use crate::item_sounds::{sound_entries, SoundSwap, VoiceCue};
use crate::vpk::{entry_at, Entry, Index};

/// A patch of the table as a build makes it: the fields past `source` are an item builder pick's.
#[derive(Debug, Clone)]
pub struct TablePatch {
    pub id: String,
    pub block: Vec<u8>,
    pub assets: Option<Vec<Entry>>,
    pub source: String,
    pub own: Option<String>,
    pub added: Option<Vec<String>>,
    pub unplaced: Option<bool>,
    /// worn as an item: a persona whose base is not here is worn only through the table
    pub item: Option<bool>,
    /// the paid item a pick wears, by its id in the game's table
    pub item_id: Option<String>,
    /// a part of an arcana whose base is here (not a persona's): the base's files are its look
    /// without the table, so its block in items_game is not taken apart again on top of them
    pub based: bool,
    /// the model another pick makes of this one's (an arcana's body has heads made again for it)
    pub refit: Option<String>,
    /// a courier or a ward, for its files without the table
    pub look: Option<UnitLook>,
    fx: bool,
}

#[cfg(test)]
impl TablePatch {
    /// A patch of a block and its files, the rest left empty.
    pub fn of(block: &[u8], assets: Vec<Entry>) -> Self {
        TablePatch {
            id: String::new(),
            block: block.to_vec(),
            assets: Some(assets),
            source: String::new(),
            own: None,
            added: None,
            unplaced: None,
            item: None,
            item_id: None,
            based: false,
            refit: None,
            look: None,
            fx: false,
        }
    }

    /// An item pick worn as an item, with no model of its own, for tests of the picks' files.
    pub(crate) fn worn_pick(id: &str, block: &[u8], based: bool) -> Self {
        TablePatch {
            id: id.into(),
            block: block.to_vec(),
            assets: Some(Vec::new()),
            source: id.into(),
            own: None,
            added: Some(Vec::new()),
            unplaced: Some(false),
            item: Some(true),
            item_id: Some(id.into()),
            based,
            refit: None,
            look: None,
            fx: false,
        }
    }
}

impl FxJoin for TablePatch {
    fn id(&self) -> &str {
        &self.id
    }
    fn block_mut(&mut self) -> &mut Vec<u8> {
        &mut self.block
    }
    fn take_assets(&mut self) -> Vec<Entry> {
        self.assets.take().unwrap_or_default()
    }
    fn add_assets(&mut self, more: Vec<Entry>) {
        self.assets.get_or_insert_with(Vec::new).extend(more);
    }
    fn source_mut(&mut self) -> &mut String {
        &mut self.source
    }
}

/// The shared files as the picks' pak takes them: `paths` the ones the table's copy carries,
/// `entries` the pak's own, made of the item picks alone.
#[derive(Debug, Clone, Default)]
pub struct FilesShared {
    pub paths: Vec<String>,
    pub entries: Vec<Entry>,
}

/// What a build gives: the patches, the files every patch's own win over, and the shared files.
#[derive(Debug, Clone, Default)]
pub struct Built {
    pub list: Vec<TablePatch>,
    pub beneath: Vec<Entry>,
    pub files_shared: FilesShared,
}

/// A pick of the item builder as built: its block, and the game's files under the plain paths.
struct ItemPick {
    id: String,
    block: Vec<u8>,
    own: Option<String>,
    added: Vec<String>,
    unplaced: bool,
    kinetic: Vec<String>,
    heroes: Vec<String>,
    swaps: ItemAssets,
    assets: Vec<Entry>,
}

fn text_of(rec: &Value, key: &str) -> String {
    match rec.get(key) {
        None => "undefined".into(),
        Some(v) => crate::js::string(v),
    }
}

/// `String(rec.slot || '')`.
fn slot_of(rec: &Value) -> String {
    rec.get("slot").filter(|v| crate::js::truthy(v)).map(crate::js::string).unwrap_or_default()
}

fn name_of(rec: &Value) -> String {
    rec.get("name").map(crate::js::string).unwrap_or_else(|| "undefined".into())
}

fn enabled(rec: &Value) -> bool {
    rec.get("enabled") != Some(&Value::Bool(false))
}

/// The particles the ability effects picks replace, taken out of every other patch and out of the
/// game's items that replace them too (item_builder_fx_first.rs), so the pick is what the game shows.
fn fx_over_worn(vanilla: &[u8], out: &mut Vec<TablePatch>) -> Result<(), crate::kv::KvError> {
    use crate::item_builder_fx_first::{fx_particles, items_over, without_particles};
    let mut taken = HashSet::new();
    for p in out.iter().filter(|p| p.fx) {
        taken.extend(fx_particles(&p.block)?);
    }
    if taken.is_empty() {
        return Ok(());
    }
    let mut skip: HashSet<String> = HashSet::new();
    let mut source = String::new();
    for p in out.iter_mut() {
        skip.insert(p.id.clone());
        if p.fx {
            if source.is_empty() {
                source = p.source.clone();
            }
            continue;
        }
        if let Some(b) = without_particles(&p.block, &taken)? {
            p.block = b;
        }
    }
    for (id, block) in items_over(vanilla, &taken, &skip)? {
        out.push(TablePatch {
            id,
            block,
            assets: None,
            source: source.clone(),
            own: None,
            added: None,
            unplaced: None,
            item: None,
            item_id: None,
            based: false,
            refit: None,
            look: None,
            fx: false,
        });
    }
    Ok(())
}

fn persona_of(rec: &Value) -> Option<&Value> {
    rec.get("persona").filter(|p| crate::js::truthy(p))
}

/// A persona's slot with nothing picked, wearing the game's own item for it (persona_records).
fn given_of(rec: &Value) -> bool {
    persona_of(rec).and_then(|p| p.get("given")).is_some_and(crate::js::truthy)
}

/// A plain stock item a persona takes off, worn with its effects off (persona_records).
fn off_of(rec: &Value) -> bool {
    persona_of(rec).and_then(|p| p.get("off")).is_some_and(crate::js::truthy)
}

/// The same-slot wearable a pick is written over instead of the hero's default (#679), if any.
fn replaced_of(rec: &Value) -> Option<&str> {
    rec.get("targetItemId").and_then(Value::as_str).filter(|t| !t.is_empty())
}

/// A record's effect ids as the builder takes them: a list, or a comma list.
/// Whether a pick gives its hero the item's pictures alone.
pub fn is_pictures_pick(rec: &Value) -> bool {
    is_item_pick(rec) && crate::item_builder::pictures_only(&effect_ids(rec))
}

fn effect_ids(rec: &Value) -> Vec<String> {
    match rec.get("effectId") {
        Some(Value::Array(a)) => a.iter().map(crate::js::string).collect(),
        Some(v) if crate::js::truthy(v) => crate::js::string(v).split(',').map(String::from).collect(),
        _ => vec![],
    }
}

/// Whether a record is a pick of the item builder.
pub fn is_item_pick(rec: &Value) -> bool {
    let slot = slot_of(rec);
    rec.get("categoryId").and_then(Value::as_str) == Some("cosmetic") && (slot == "items" || slot.starts_with("item:"))
}

/// Whether a record is a pick that works with the table off (schema::goes_as_files).
pub fn is_files_pick(rec: &Value) -> bool {
    rec.get("categoryId").and_then(Value::as_str) == Some("cosmetic") && crate::schema::goes_as_files(&slot_of(rec))
}

/// Which files a base fills, as a short name: a new version of a base builds its own parts again.
fn base_signature(r: &ReadyBase) -> String {
    let mut paths: Vec<&String> = r.paths.iter().collect();
    paths.sort();
    let joined: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
    let hex = hex::encode(Sha1::digest(joined.join("\n").as_bytes()));
    hex[..10].to_string()
}

fn own_base<'a>(rec: &Value, ready: &'a [ReadyBase]) -> Option<&'a ReadyBase> {
    let id = text_of(rec, "itemId");
    ready.iter().find(|r| r.base.parts.contains(&id))
}

/// A pick by item and effects, by the base of its own arcana set when one is here, by the refit
/// another pick makes of its model, and by how much bigger a persona's body makes its models.
fn pick_key(rec: &Value, ready: &[ReadyBase], refit: Option<&str>, scale: Option<f64>) -> String {
    let mut key = format!("{}|{}", text_of(rec, "itemId"), effect_key(&effect_ids(rec)));
    let fx = fx_slot_of(&slot_of(rec));
    if fx != 0 {
        key += &format!("#fx{fx}");
    }
    if let Some(own) = own_base(rec, ready) {
        key += &format!("|{}:{}", own.base.id, base_signature(own));
    }
    if let Some(p) = persona_of(rec) {
        key += &format!("@{}", p.get("target").map(crate::js::string).unwrap_or_else(|| "undefined".into()));
        if given_of(rec) {
            key += "+given";
        }
    }
    if let Some(t) = replaced_of(rec) {
        key += &format!("@replace:{t}");
    }
    if let Some(r) = refit.filter(|r| !r.is_empty()) {
        key += &format!("~{r}");
    }
    if let Some(s) = scale.filter(|&s| s != 0.0 && !s.is_nan()) {
        key += &format!("*{}", crate::js::number(s));
    }
    key
}

/// A swap of the shared files, and whether a persona asked for it (the picks' pak leaves those out).
type Asked<T> = Vec<(T, bool)>;

fn mine<T: Clone>(swaps: &Asked<T>) -> Vec<T> {
    swaps.iter().filter(|(_, p)| !p).map(|(s, _)| s.clone()).collect()
}

fn all<T: Clone>(swaps: &Asked<T>) -> Vec<T> {
    swaps.iter().map(|(s, _)| s.clone()).collect()
}

/// A file out of the game's pak01.
type Read = dyn Fn(&str) -> Option<Vec<u8>>;

/// The game's pak01, opened once for a build.
struct Pak {
    path: PathBuf,
    index: Option<Arc<Index>>,
}

impl Pak {
    fn exists(&self) -> bool {
        self.path.exists()
    }
    /// The index; "Не найден" for a game without the pak, as gameAssetEntries throws.
    fn index(&mut self) -> Result<Arc<Index>, String> {
        if let Some(ix) = &self.index {
            return Ok(ix.clone());
        }
        if !self.exists() {
            return Err(t("Не найден {0}", &[json!(self.path.to_string_lossy())]));
        }
        let ix = crate::vpk_shared::shared_index(&self.path).map_err(|e| e.to_string())?;
        self.index = Some(ix.clone());
        Ok(ix)
    }
}

/// One item builder pick made from the game: its block out of the item table and its files out of
/// the pak. It touches nothing shared, so the picks a build has not made yet are made side by side.
#[allow(clippy::too_many_arguments)]
fn make_pick(
    vanilla: &[u8],
    pak_path: &Path,
    ix: &Arc<Index>,
    rec: &Value,
    own: Option<&ReadyBase>,
    refit: Option<&str>,
    scale: Option<f64>,
    log: &mut dyn FnMut(String),
) -> Result<ItemPick, String> {
    // a summon's plain model, from the game's unit scripts: read only for an item that swaps one
    let mut summons: Option<Summons> = None;
    let pak_path = pak_path.to_path_buf();
    let mut resolve = |u: &str, h: &[String], m: &str| -> Option<String> {
        if summons.is_none() {
            let ix = crate::vpk_shared::shared_index(&pak_path).ok()?;
            summons = Some(Summons::new(move |p: &str| ix.read(p).ok().flatten()));
        }
        summons.as_mut()?.resolve(u, h, m)
    };
    let item_id = text_of(rec, "itemId");
    let mut ids = effect_ids(rec);
    ids.retain(|id| !crate::item_builder::pictures_only(std::slice::from_ref(id)));
    // in an ability effects slot the item gives its effects for that ability and no model
    let fx = fx_slot_of(&slot_of(rec));
    let mut pick = if fx != 0 {
        let p = ability_fx_patch(vanilla, &item_id, &ids, fx, Some(&mut resolve))?;
        ItemPick {
            id: p.id,
            block: p.block,
            own: p.own,
            added: p.added,
            unplaced: p.unplaced,
            kinetic: vec![],
            heroes: vec![],
            swaps: p.assets,
            assets: vec![],
        }
    } else {
        let target = persona_of(rec).and_then(|p| p.get("target")).and_then(Value::as_str).or(replaced_of(rec));
        // the game's own item of a persona's slot is worn over its host, where a pick of it
        // would empty the slot
        let p = if off_of(rec) {
            crate::empty_slot::effects_off_patch(vanilla, &item_id)?
        } else {
            let patch = if given_of(rec) { worn_item_patch } else { item_effect_patch };
            patch(vanilla, &item_id, &ids, target, Some(&mut resolve), refit)?
        };
        ItemPick {
            id: p.id,
            block: p.block,
            own: p.own,
            added: p.added,
            unplaced: p.unplaced,
            kinetic: p.kinetic,
            heroes: p.heroes,
            swaps: p.assets,
            assets: vec![],
        }
    };
    let skip = |p: &str| own.is_some_and(|o| o.paths.contains(p));
    let files = game_asset_entries(&reader(ix.clone()), &pick.swaps.asset_copies, &skip)?;
    let name = name_of(rec);
    let mut calm = |p: &str, d: Vec<u8>| match crate::models::clip_effects::without_falling(&d) {
        Ok(calm) => calm.unwrap_or(d),
        Err(why) => {
            log(format!("schema: {name}: {p} keeps the effects of its clips: {why}"));
            d
        }
    };
    let models = |(p, d): (String, Vec<u8>)| if p.ends_with(".vmdl_c") { (calm(&p, d), p) } else { (d, p) };
    let entries = files.into_iter().map(models).map(|(d, p)| entry_at(&p, d.into())).collect();
    pick.assets = crate::model_scale::scaled_models(entries, scale, &mut |p, why| {
        log(format!("schema: {name}: {p} left at its own size: {why}"))
    });
    Ok(pick)
}

fn reader(ix: Arc<Index>) -> impl Fn(&str) -> Option<Vec<u8>> {
    move |p: &str| ix.read(p).ok().flatten()
}

/// What goes into the table: every enabled record's patches, each item builder pick built once.
#[derive(Default)]
pub struct TableBuild {
    built: HashMap<String, Arc<ItemPick>>,
    shared: HashMap<String, (String, Vec<Entry>)>,
    built_from: Option<(usize, u32)>,
    built_game: Option<PathBuf>,
    /// the bases made from the game's files for the picks as they were, by those picks: a second
    /// of work on every build otherwise, the same for every pick that is not an arcana's
    bases: Option<(String, Vec<ReadyBase>)>,
    /// the heroes' models that the player's mods bring, asked for a pick of pictures alone
    modded: HashSet<String>,
}

impl TableBuild {
    /// The paks of mods to look for heroes' bodies in.
    pub fn bodies_of_mods(&mut self, paks: &[PathBuf]) {
        let mods = crate::worn_mods::WornMods::open(paks, &|_| {});
        let models = mods.paths().map(str::to_lowercase).filter(|p| p.starts_with("models/") && p.ends_with(".vmdl_c"));
        self.modded = models.collect();
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Everything kept, let go: the game was patched, and a pick's files can change with its block the same.
    pub fn forget(&mut self) {
        self.built.clear();
        self.shared.clear();
        self.bases = None;
    }

    /// The item builder's enabled picks, for which arcana bases they put on: not a plain one of
    /// a hero with a persona on, which the build leaves out.
    pub fn picks(records: &[Value]) -> Vec<BasePick> {
        let on: Vec<Value> = records.iter().filter(|r| enabled(r) && is_item_pick(r)).cloned().collect();
        let personas = personas_on(&on);
        on.iter()
            .filter(|r| left_out(r, &personas).is_none() && !is_pictures_pick(r))
            .map(|r| BasePick { item_id: text_of(r, "itemId"), style: style_of(&effect_key(&effect_ids(r))) })
            .collect()
    }

    fn shared_entries(
        &mut self,
        name: &str,
        inputs: Value,
        make: impl FnOnce() -> Result<Vec<Entry>, String>,
    ) -> Result<Vec<Entry>, String> {
        let key = inputs.to_string();
        if let Some((k, entries)) = self.shared.get(name) {
            if *k == key {
                return Ok(entries.clone());
            }
        }
        let entries = make()?;
        self.shared.insert(name.to_string(), (key, entries.clone()));
        Ok(entries)
    }

    /// The soundevents, portrait settings and sprite sheet every pick rewrites, as one copy of each.
    #[allow(clippy::too_many_arguments)]
    fn shared_files(
        &mut self,
        pak: &mut Pak,
        tag: &str,
        sounds: Vec<SoundSwap>,
        voices: Vec<VoiceCue>,
        portraits: Vec<PortraitSwap>,
        sprites: Vec<SpriteSwap>,
        log: &mut dyn FnMut(String),
    ) -> Vec<Entry> {
        let mut out = Vec::new();
        let r = self.shared_entries(&format!("portraits{tag}"), json!([portraits, sprites]), || {
            if portraits.is_empty() && sprites.is_empty() {
                return Ok(Vec::new());
            }
            let ix = pak.index()?;
            // the build gives the portraits no log of their own, as the TypeScript does not
            Ok(crate::item_portraits::portrait_entries(&reader(ix.clone()), &portraits, &sprites, &mut |_| {}))
        });
        match r {
            Ok(e) => out.extend(e),
            Err(e) => log(format!("schema: the heroes' portraits left out of the build: {e}")),
        }
        let r = self.shared_entries(&format!("sounds{tag}"), json!([sounds, voices]), || {
            if sounds.is_empty() && voices.is_empty() {
                return Ok(Vec::new());
            }
            let ix = pak.index()?;
            Ok(sound_entries(&ix, &sounds, &voices).into_iter().map(|(p, d)| entry_at(&p, d.into())).collect())
        });
        match r {
            Ok(e) => out.extend(e),
            Err(e) => log(format!("schema: the items' sounds left out of the build: {e}")),
        }
        out
    }

    /// The picks not made yet, made side by side on every core before the table is put together
    /// in order: each reads its item and its files on its own, and the first build after a start,
    /// or after "Dress all", is hundreds of them. A pick that fails is left for the build in order,
    /// which says why. Returns how many were made, the progress so far.
    #[allow(clippy::too_many_arguments)]
    fn make_fresh(
        &mut self,
        vanilla: &[u8],
        pak: &mut Pak,
        recs: &[Value],
        keys: &[Option<String>],
        ready: &[ReadyBase],
        refits: &IndexMap<usize, String>,
        scales: &IndexMap<String, f64>,
        total: usize,
        progress: &mut dyn FnMut(usize, usize),
        log: &mut dyn FnMut(String),
    ) -> usize {
        use rayon::prelude::*;
        let mut seen: HashSet<&str> = HashSet::new();
        let fresh: Vec<(usize, &str)> = keys
            .iter()
            .enumerate()
            .filter_map(|(k, key)| Some((k, key.as_deref()?)))
            .filter(|(k, key)| {
                recs[*k].get("categoryId").and_then(Value::as_str) == Some("cosmetic")
                    && !self.built.contains_key(*key)
                    && seen.insert(key)
            })
            .collect();
        if fresh.len() < 2 || !pak.exists() {
            return 0;
        }
        let Ok(ix) = pak.index() else { return 0 };
        let path = pak.path.clone();
        let mut done = 0;
        // in rounds, so the bar moves while they are made
        let round = rayon::current_num_threads().max(1) * 4;
        for chunk in fresh.chunks(round) {
            let made: Vec<(&str, Result<ItemPick, String>, Vec<String>)> = chunk
                .par_iter()
                .map(|&(k, key)| {
                    let rec = &recs[k];
                    let mut lines = Vec::new();
                    let scale = persona_scale_of(rec, scales);
                    let refit = refits.get(&k).map(String::as_str);
                    let pick = make_pick(vanilla, &path, &ix, rec, own_base(rec, ready), refit, scale, &mut |m| lines.push(m));
                    (key, pick, lines)
                })
                .collect();
            for (key, pick, lines) in made {
                if let Ok(pick) = pick {
                    for l in lines {
                        log(l);
                    }
                    self.built.insert(key.to_string(), Arc::new(pick));
                    done += 1;
                    progress(done, total);
                }
            }
        }
        done
    }

    /// A pick built, or the one built before for the same key.
    #[allow(clippy::too_many_arguments)]
    fn built_pick(
        &mut self,
        vanilla: &[u8],
        pak: &mut Pak,
        key: &str,
        rec: &Value,
        own: Option<&ReadyBase>,
        refit: Option<&str>,
        scale: Option<f64>,
        log: &mut dyn FnMut(String),
    ) -> Result<Arc<ItemPick>, String> {
        if let Some(p) = self.built.get(key) {
            return Ok(p.clone());
        }
        let ix = pak.index()?;
        let pick = Arc::new(make_pick(vanilla, &pak.path, &ix, rec, own, refit, scale, log)?);
        self.built.insert(key.to_string(), pick.clone());
        Ok(pick)
    }

    /// Enabled mods' lifted item blocks and the free cosmetics the user picked. `records` is the
    /// whole library; `progress` gets (done, total) after each pick built anew.
    pub fn build(
        &mut self,
        vanilla: &[u8],
        game: &Path,
        records: &[Value],
        progress: &mut dyn FnMut(usize, usize),
        log: &mut dyn FnMut(String),
    ) -> Result<Built, String> {
        let from = (vanilla.len(), crc32fast::hash(vanilla));
        if self.built_from != Some(from) || self.built_game.as_deref() != Some(game) {
            self.forget();
            self.built_from = Some(from);
            self.built_game = Some(game.to_path_buf());
        }
        let mut pak = Pak { path: game.join("dota").join("pak01_dir.vpk"), index: None };
        let mut used: HashSet<String> = HashSet::new();
        // the bases, made from the game's files (Terrorblade's in the arcana window's colour while
        // its record is on), with their models' attachments numbered as the game's
        let picks = Self::picks(records);
        let window = window_color(records);
        let here = if !wants_game_base(&picks) || !pak.exists() {
            Vec::new()
        } else {
            let key = format!("{picks:?}|{window:?}");
            match &self.bases {
                Some((k, made)) if *k == key => made.clone(),
                _ => {
                    let ix = pak.index()?;
                    let read = reader(ix.clone());
                    let paths = || ix.paths().map(String::from).collect();
                    let made = bases_attached(game_bases(&picks, vanilla, &read, &paths, window, log), &read);
                    self.bases = Some((key, made.clone()));
                    made
                }
            }
        };
        // the persona bases without another item's effects
        let mut ready = crate::persona_base_effects::without_others_effects(vanilla, here).map_err(|e| e.to_string())?;
        let mut sounds: Asked<SoundSwap> = Vec::new();
        let mut voices: Asked<VoiceCue> = Vec::new();
        let mut portraits: Asked<PortraitSwap> = Vec::new();
        let mut sprites: Asked<SpriteSwap> = Vec::new();
        // the pictures of the picks that give nothing else
        let mut pictures: Vec<Entry> = Vec::new();
        // a persona whose base is here is on without the table too: the base is its body
        let worn = |rec: &Value| {
            persona_of(rec).is_none()
                || ready.iter().any(|r| {
                    r.base.persona == Some(true) && slot_of(rec).starts_with(&format!("item:{}:", r.base.hero))
                })
        };
        let mut gems: IndexMap<String, IndexSet<String>> = IndexMap::new();
        // the motions the worn items switch on, by hero: the table does it on this side alone, and
        // Valve's server, which knows of no item, goes on sending the plain ones
        let mut motions: IndexMap<String, IndexSet<String>> = IndexMap::new();
        let on_records: Vec<Value> = records.iter().filter(|r| enabled(r)).cloned().collect();
        let (all_records, left) = persona_records(&on_records, vanilla).map_err(|e| e.to_string())?;
        // the ability effects slots' picks first: the build keeps the first file of a path and
        // the first sound swap, and in the game the slot's effects win over those of the item worn
        let is_fx = |r: &Value| fx_slot_of(&slot_of(r)) != 0;
        let recs: Vec<Value> =
            all_records.iter().filter(|r| is_fx(r)).chain(all_records.iter().filter(|r| !is_fx(r))).cloned().collect();
        for (rec, why) in &left {
            log(format!("schema: {} left out of the build: {why}", name_of(rec)));
        }
        let mut models = IndexMap::new();
        for (k, rec) in recs.iter().enumerate() {
            if is_item_pick(rec) && !is_fx(rec) && !is_pictures_pick(rec) {
                if let Some(m) =
                    pick_models(vanilla, &text_of(rec, "itemId"), &effect_ids(rec)).map_err(|e| e.to_string())?
                {
                    models.insert(k, m);
                }
            }
        }
        let refits = refits_of(&models);
        // a persona's body compiled bigger than Valve's makes its items as big, and its voice
        let on = personas_on(&recs);
        for hero in on.keys() {
            let layouts = crate::item_builder_slots::persona_layouts(vanilla).map_err(|e| e.to_string())?;
            let cues: Vec<VoiceCue> = match layouts.get(hero).and_then(|l| l.voice.as_ref()) {
                Some(v) => item_voices(vanilla, v.start)
                    .map_err(|e| e.to_string())?,
                None => vec![],
            };
            let selector = recs.iter().find(|r| {
                let slot = slot_of(r);
                is_selector_slot(&slot) && persona_of(r).is_some() && slot.starts_with(&format!("item:{hero}:"))
            });
            let persona = selector.is_some_and(|s| !worn(s));
            voices.extend(cues.into_iter().map(|c| (c, persona)));
        }
        let (scales, bodies) = if !on.is_empty() && pak.exists() {
            let ix = pak.index()?;
            let read = reader(ix.clone());
            (persona_scales(&on, &ready, &read), persona_bodies(vanilla, &on, &ready, &read))
        } else {
            (IndexMap::new(), IndexMap::new())
        };
        let keys: Vec<Option<String>> = recs
            .iter()
            .enumerate()
            .map(|(k, r)| {
                is_item_pick(r)
                    .then(|| pick_key(r, &ready, refits.get(&k).map(String::as_str), persona_scale_of(r, &scales)))
            })
            .collect();
        let total = keys.iter().flatten().filter(|k| !self.built.contains_key(*k)).count();
        let mut done = self.make_fresh(vanilla, &mut pak, &recs, &keys, &ready, &refits, &scales, total, progress, log);
        let mut out: Vec<TablePatch> = Vec::new();
        // each item pick's patch, by where it is in `out`, and its own model
        let mut owned: Vec<(usize, Option<String>)> = Vec::new();
        // each costume's patch, by where it is in `out`, and the sets it puts the heroes' bodies in
        let mut costumes: Vec<(usize, Vec<(String, u64)>)> = Vec::new();
        // a target saved by an older table, or edited by hand, is checked against this one
        let mut replacements = crate::item_replacement::Replacements::new(vanilla);
        for (k, rec) in recs.iter().enumerate() {
            if rec.get("categoryId").and_then(Value::as_str) == Some("cosmetic") {
                let fresh = keys[k].as_ref().is_some_and(|key| !self.built.contains_key(key));
                let name = name_of(rec);
                let r: Result<(), String> = (|| {
                    if let Some(key) = &keys[k] {
                        if replaced_of(rec).is_some() {
                            replacements.check(&slot_of(rec), &text_of(rec, "itemId"), rec.get("targetItemId"))?;
                        }
                        let scale = persona_scale_of(rec, &scales);
                        let refit = refits.get(&k).map(String::as_str);
                        let pick =
                            self.built_pick(vanilla, &mut pak, key, rec, own_base(rec, &ready), refit, scale, log)?;
                        used.insert(key.clone());
                        let item_id = text_of(rec, "itemId");
                        if is_pictures_pick(rec) {
                            pictures.extend(pick.assets.iter().filter(|e| e.path().starts_with("panorama/images/")).cloned());
                            // the live portrait's camera is set for the item's body: over the stock one it
                            // looked at Earthshaker's back
                            let ix = pak.index()?;
                            let read = reader(ix.clone());
                            portraits.extend(pick.swaps.portraits.iter().filter_map(|p| {
                                let body = crate::item_builder_assets::hero_model_path(&read, &p.hero).ok()?;
                                let body = crate::item_builder_assets::compiled_asset_path(&body).to_lowercase();
                                self.modded.contains(&body).then(|| (p.clone(), false))
                            }));
                            sprites.extend(pick.swaps.sprites.iter().map(|s| (s.clone(), false)));
                            // the slot's stock item as it is, for the pictures to have a patch to go with
                            if let Some((start, end)) =
                                crate::schema::find_item(vanilla, &pick.id, None).map_err(|e| e.to_string())?
                            {
                                out.push(TablePatch {
                                    id: pick.id.clone(),
                                    block: vanilla[start..end].to_vec(),
                                    assets: Some(vec![]),
                                    source: name.clone(),
                                    own: None,
                                    added: None,
                                    unplaced: None,
                                    item: None,
                                    item_id: None,
                                    based: false,
                                    refit: None,
                                    look: None,
                                    fx: false,
                                });
                            }
                            return Ok(());
                        }
                        let assets = if persona_of(rec).is_some() && !is_selector_slot(&slot_of(rec)) {
                            persona_assets(rec, pick.assets.clone(), &ready)
                        } else {
                            without_base_files(&item_id, pick.assets.clone(), &ready)
                        };
                        let hero = slot_of(rec).split(':').nth(1).unwrap_or("").to_string();
                        let gem_base = ready
                            .iter()
                            .find(|b| b.base.recolor.is_some() && b.base.hero == hero && !b.base.parts.contains(&item_id));
                        let assets = match gem_base {
                            Some(b) if persona_of(rec).is_none() => {
                                let ix = pak.index()?;
                                let read = reader(ix.clone());
                                let color = window.filter(|_| b.base.id == TERRORBLADE_BASE);
                                pick_in_gem_color(&b.base, assets, color, &read)
                            }
                            _ => assets,
                        };
                        let is_worn = worn(rec);
                        let based = persona_of(rec).is_none()
                            && !is_fx(rec)
                            && own_base(rec, &ready).is_some_and(|b| b.base.persona != Some(true));
                        let mut block = pick.block.clone();
                        if persona_of(rec).is_some() {
                            let hero = slot_of(rec).split(':').nth(1).unwrap_or("").to_string();
                            if let Some((from, to)) = bodies.get(&hero) {
                                block = bodygroups_on_plain_body(&block, from, to).map_err(|e| e.to_string())?;
                            }
                        }
                        owned.push((out.len(), pick.own.clone()));
                        if slot_of(rec).ends_with(":costume") {
                            let sets = pick.swaps.asset_copies.iter().filter_map(|c| match c {
                                AssetCopy::Hero { hero, skin: Some(set), .. } => Some((hero.clone(), *set)),
                                _ => None,
                            });
                            costumes.push((out.len(), sets.collect()));
                        }
                        out.push(TablePatch {
                            id: pick.id.clone(),
                            block,
                            assets: Some(assets),
                            source: name.clone(),
                            own: pick.own.clone(),
                            added: Some(pick.added.clone()),
                            unplaced: Some(pick.unplaced),
                            item: Some(is_worn),
                            item_id: Some(item_id.clone()),
                            based,
                            refit: refit.map(String::from),
                            look: None,
                            fx: is_fx(rec),
                        });
                        let persona = !is_worn;
                        sounds.extend(pick.swaps.sounds.iter().map(|s| (s.clone(), persona)));
                        voices.extend(pick.swaps.voices.iter().map(|s| (s.clone(), persona)));
                        // a persona's body bigger than Valve's is framed as much further off
                        portraits.extend(pick.swaps.portraits.iter().map(|p| {
                            let hero = p.hero.strip_prefix("npc_dota_hero_").unwrap_or(&p.hero);
                            let mut p = p.clone();
                            if let Some(&s) = scales.get(hero).filter(|s| **s != 0.0) {
                                p.scale = Some(s);
                            }
                            (p, persona)
                        }));
                        sprites.extend(pick.swaps.sprites.iter().map(|s| (s.clone(), persona)));
                        let has_body = pick.swaps.asset_copies.iter().any(|c| matches!(c, AssetCopy::Hero { .. }));
                        if persona_of(rec).is_none() && !is_fx(rec) && !has_body {
                            let on = crate::item_files::motions_of(&pick.block).map_err(|e| e.to_string())?;
                            for hero in pick.heroes.iter().filter(|_| !on.is_empty()) {
                                motions.entry(hero.clone()).or_default().extend(on.iter().cloned());
                            }
                        }
                        if !pick.kinetic.is_empty() {
                            for hero in &pick.heroes {
                                gems.entry(hero.clone()).or_default().extend(pick.kinetic.iter().cloned());
                            }
                        }
                    } else {
                        let ix = pak.index().ok();
                        let none = |_: &str| None;
                        let read: Box<Read> = match &ix {
                            Some(ix) => Box::new(reader(ix.clone())),
                            None => Box::new(none),
                        };
                        let style = style_of(&effect_key(&effect_ids(rec)));
                        let look = LookPick { name: &name, slot: &slot_of(rec), item_id: &text_of(rec, "itemId"), style };
                        if let Some(p) = look_patch(vanilla, &read, &look, log)? {
                            if let Some(ix) = &ix {
                                let lines = crate::announcer_voice::announcer_swaps(ix, vanilla, look.slot, look.item_id);
                                sounds.extend(lines.into_iter().map(|s| (s, false)));
                            }
                            let unit = crate::unit_look_files::is_unit_slot(look.slot).then(|| UnitLook {
                                slot: look.slot.to_string(),
                                item_id: look.item_id.to_string(),
                                style,
                            });
                            if let Some(unit) = &unit {
                                let own = crate::courier_models::unit_sounds(vanilla, unit)?;
                                sounds.extend(own.into_iter().map(|s| (s, false)));
                            }
                            out.push(TablePatch {
                                id: p.id,
                                block: p.block,
                                assets: (!p.assets.is_empty()).then_some(p.assets),
                                source: p.source,
                                own: None,
                                added: None,
                                unplaced: None,
                                item: None,
                                item_id: None,
                                based: false,
                                refit: None,
                                look: unit,
                                fx: false,
                            });
                        }
                    }
                    Ok(())
                })();
                // a donor Valve removed drops out of the build, and so does a pick the builder refuses
                if let Err(e) = r {
                    log(format!("schema: {name} left out of the build: {e}"));
                }
                if fresh {
                    done += 1;
                    progress(done, total);
                }
                continue;
            }
            let Some(list) = rec.get("schema").and_then(Value::as_array) else { continue };
            for d in list {
                out.push(TablePatch {
                    id: d.get("id").map(crate::js::string).unwrap_or_else(|| "undefined".into()),
                    block: crate::kv::to_latin1(&d.get("block").map(crate::js::string).unwrap_or_default()),
                    assets: None,
                    source: name_of(rec),
                    own: None,
                    added: None,
                    unplaced: None,
                    item: None,
                    item_id: None,
                    based: false,
                    refit: None,
                    look: None,
                    fx: false,
                });
            }
        }
        // a pick's own model keeps its stock path: another pick's file at that path is taken out
        let taken: HashSet<String> = owned.iter().filter_map(|(_, o)| o.clone().filter(|o| !o.is_empty())).collect();
        if !taken.is_empty() {
            for (at, own) in &owned {
                if let Some(assets) = &mut out[*at].assets {
                    assets.retain(|e| {
                        let p = e.path().to_lowercase();
                        own.as_deref() == Some(p.as_str()) || !taken.contains(&p)
                    });
                }
            }
        }
        for (at, sets) in &costumes {
            let mut bodies = Vec::new();
            for (hero, set) in sets {
                let read = reader(pak.index()?);
                bodies.push((compiled_asset_path(&hero_model_path(&read, hero)?).to_lowercase(), *set));
            }
            costume_under(&mut out, *at, &mut ready, &bodies);
        }
        // an ability effect picked goes over the one a worn item gives the same ability
        fx_over_worn(vanilla, &mut out).map_err(|e| e.to_string())?;
        // every hero's picks in one ability effects slot dress the one stock item all heroes wear there
        let mut list = merge_fx_patches(out, |p| p.fx).map_err(|e| e.to_string())?;
        // the soundevents, portraits and sprites of every pick go into one copy of each, ahead of
        // all other files, on an item pick where there is one
        let first = list
            .iter()
            .position(|p| p.assets.is_some() && p.item == Some(true))
            .or_else(|| list.iter().position(|p| p.assets.is_some()))
            // an announcer alone brings no files of its own
            .or_else(|| (!sounds.is_empty() && !list.is_empty()).then_some(0));
        let mut made = match first {
            Some(_) => self.shared_files(&mut pak, "", all(&sounds), all(&voices), all(&portraits), all(&sprites), log),
            None => Vec::new(),
        };
        made.extend(pictures.iter().cloned());
        if let Some(at) = first {
            let mut assets = made.clone();
            assets.extend(list[at].assets.take().unwrap_or_default());
            list[at].assets = Some(assets);
        }
        // the picks' pak, without the table, carries no persona
        let from_persona = sounds.iter().any(|x| x.1)
            || voices.iter().any(|x| x.1)
            || portraits.iter().any(|x| x.1)
            || sprites.iter().any(|x| x.1);
        let paths = made.iter().map(|e| e.path().to_lowercase()).collect();
        let entries = if from_persona {
            let (sounds, voices) = (mine(&sounds), mine(&voices));
            let mut own = self.shared_files(&mut pak, "-items", sounds, voices, mine(&portraits), mine(&sprites), log);
            own.extend(pictures);
            own
        } else {
            made
        };
        // a pick taken off lets its files go; one match mode holds back (schema/match_hold.rs) keeps
        // them, so turning the mode off is quick. A key starts with its item.
        let held: Vec<String> = records
            .iter()
            .filter(|r| r.get("heldForMatch") == Some(&Value::Bool(true)))
            .map(|r| format!("{}|", text_of(r, "itemId")))
            .collect();
        self.built.retain(|k, _| used.contains(k) || held.iter().any(|h| k.starts_with(h.as_str())));
        // a gem's go the same way: beside an arcana, the plain body with them took its body's place
        for (hero, on) in std::mem::take(&mut gems) {
            motions.entry(hero).or_default().extend(on);
        }
        if !motions.is_empty() {
            let read = reader(pak.index()?);
            for (hero, on) in motions {
                let at = compiled_asset_path(&hero_model_path(&read, &hero)?).to_lowercase();
                // an arcana's own body takes the other items' motions into itself
                let body = list
                    .iter_mut()
                    .flat_map(|p| p.assets.iter_mut().flatten())
                    .chain(ready.iter_mut().flat_map(|r| r.entries.iter_mut()))
                    .find(|e| e.path().eq_ignore_ascii_case(&at));
                let Some(body) = body else {
                    gems.entry(hero).or_default().extend(on);
                    continue;
                };
                let on: Vec<String> = on.into_iter().collect();
                *body = entry_at(&at, hero_model_bytes(body.data.to_vec(), &on).into());
            }
        }
        let worn_gems: Vec<(String, Vec<String>)> = gems
            .iter()
            .map(|(hero, on)| {
                let mut on: Vec<String> = on.iter().cloned().collect();
                on.sort_by(|a, b| crate::js::cmp_utf16(a, b));
                (hero.clone(), on)
            })
            .collect();
        let moves = self.shared_entries("kinetic", json!(worn_gems), || {
            let ix = pak.index()?;
            let worn: IndexMap<String, Vec<String>> =
                gems.iter().map(|(h, on)| (h.clone(), on.iter().cloned().collect())).collect();
            let files = crate::item_builder_kinetic::kinetic_entries(&reader(ix.clone()), &worn)?;
            Ok(files.into_iter().map(|(p, d)| entry_at(&p, d.into())).collect())
        });
        let moves = moves.unwrap_or_else(|e| {
            log(format!("schema: the items' and gems' animations left out of the build: {e}"));
            Vec::new()
        });
        let mut beneath: Vec<Entry> = ready.into_iter().flat_map(|r| r.entries).collect();
        beneath.extend(moves);
        Ok(Built { list, beneath, files_shared: FilesShared { paths, entries } })
    }
}

/// A costume is the plain hero and his stock items in other colours. Where an arcana or another item
/// worn brings a model of its own, that one stays, and a body of its own takes the costume's set:
/// under Legion Commander's costume her arcana lost its body with the motions, and its swords.
fn costume_under(out: &mut [TablePatch], at: usize, ready: &mut [ReadyBase], bodies: &[(String, u64)]) {
    let Some(mine) = out[at].assets.take() else { return };
    let mut kept = Vec::new();
    for e in mine {
        let path = e.path().to_lowercase();
        let worn = out.iter_mut().filter(|p| p.item == Some(true) && !p.fx).flat_map(|p| p.assets.iter_mut().flatten());
        let theirs = worn.chain(ready.iter_mut().flat_map(|r| r.entries.iter_mut()));
        let mut theirs: Vec<&mut Entry> = theirs.filter(|t| t.path().eq_ignore_ascii_case(&path)).collect();
        if !path.ends_with(".vmdl_c") || theirs.is_empty() {
            kept.push(e);
            continue;
        }
        let Some((_, set)) = bodies.iter().find(|(body, _)| *body == path) else { continue };
        for t in theirs.iter_mut() {
            if let Some(painted) = crate::model_skin::with_skin(&t.data, *set as usize) {
                **t = entry_at(&path, painted.into());
            }
        }
    }
    out[at].assets = Some(kept);
}

#[cfg(test)]
mod costume_tests {
    use super::*;

    /// On the game's own files: Legion Commander's arcana keeps its body and its swords under the
    /// Diretide costume, the body in the costume's colours, and the stock items are in theirs.
    #[test]
    fn a_costume_colours_an_arcana_and_takes_nothing_off_it() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01").map(PathBuf::from) else { return };
        let game = pak.parent().unwrap().parent().unwrap();
        let ix = crate::vpk_shared::shared_index(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let rec = |slot: &str, id: &str| {
            json!({ "id": id, "name": id, "categoryId": "cosmetic", "slot": format!("item:legion_commander:{slot}"),
                "itemId": id, "effectId": "", "enabled": true })
        };
        let build = |records: &[Value]| {
            let built = TableBuild::new().build(&text, game, records, &mut |_, _| {}, &mut |l| panic!("{l}")).unwrap();
            let files = crate::item_files::item_files(&built.list, &built.beneath, &read, Some(&built.files_shared));
            files.unwrap().entries
        };
        let (arcana, costume) = (rec("hero_base", "5810"), rec("costume", "18313"));
        let (alone, both) = (build(std::slice::from_ref(&arcana)), build(&[arcana, costume.clone()]));
        let file = |all: &[Entry], name: &str| {
            let at = format!("models/heroes/legion_commander/{name}.vmdl_c");
            all.iter().find(|e| e.path().eq_ignore_ascii_case(&at)).map(|e| e.data.to_vec()).unwrap_or_else(|| panic!("no {at}"))
        };
        let drawn = |model: &[u8]| crate::model_parts::materials_drawn(model).unwrap();
        assert!(file(&both, "legion_commander").len() * 10 > file(&alone, "legion_commander").len() * 9, "the arcana's body");
        assert!(drawn(&file(&both, "legion_commander")).iter().all(|m| m.contains("fall20")), "in the costume's colours");
        assert_eq!(drawn(&file(&both, "legion_commander_weapon")), drawn(&file(&alone, "legion_commander_weapon")));
        for files in [&both, &build(&[costume])] {
            assert!(drawn(&file(files, "legion_commander_head")).iter().all(|m| m.contains("fall20")));
        }
    }
}

#[cfg(test)]
mod body_style_tests {
    use super::*;

    /// On the game's own files: with the item table on, Monkey King's body wears the look of each style
    /// of his arcana, as it does without the table, and has the arcana's motions.
    #[test]
    fn monkey_kings_body_is_in_the_style_picked_with_the_table_as_without_it() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01").map(PathBuf::from) else { return };
        let game = pak.parent().unwrap().parent().unwrap();
        let ix = crate::vpk_shared::shared_index(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        let at = "models/heroes/monkey_king/monkey_king.vmdl_c";
        let plain = read(at).unwrap();
        for (style, look) in [("", "monkey_king_arcana"), ("style-1", "monkey_king_arcana_style1")] {
            let rec = json!({ "id": "a", "name": "a", "categoryId": "cosmetic", "slot": "item:monkey_king:hero_base",
                "itemId": "9050", "effectId": style, "enabled": true });
            let built = TableBuild::new().build(&text, game, &[rec], &mut |_, _| {}, &mut |l| panic!("{l}")).unwrap();
            let files = crate::item_files::item_files(&built.list, &built.beneath, &read, Some(&built.files_shared)).unwrap();
            let table = built.list.iter().flat_map(|p| p.assets.iter().flatten()).chain(&built.beneath);
            for (how, body) in [("table", table.collect::<Vec<_>>()), ("files", files.entries.iter().collect())] {
                let body = body.iter().find(|e| e.path().eq_ignore_ascii_case(at)).unwrap_or_else(|| panic!("{how}: no body"));
                let drawn = crate::model_parts::materials_drawn(&body.data).unwrap();
                assert!(drawn.iter().any(|m| m.ends_with(&format!("/{look}.vmat"))), "{how} {style:?}: {drawn:?}");
                assert!(body.data.len() > plain.len() * 2, "{how} {style:?}: the motions are in, {}", body.data.len());
            }
        }
    }
}

#[cfg(test)]
mod pictures_tests {
    use super::*;

    /// An arcana taken for its pictures alone: the portrait and the icons, and nothing of the hero's
    /// models, which a mod may have made.
    #[test]
    fn an_arcanas_pictures_go_in_without_its_model() {
        let Some(pak) = std::env::var_os("MM_TEST_PAK01").map(PathBuf::from) else { return };
        let game = pak.parent().unwrap().parent().unwrap();
        let ix = crate::vpk_shared::shared_index(&pak).unwrap();
        let read = |p: &str| ix.read(p).ok().flatten();
        let text = read(crate::schema::SCHEMA_REL).unwrap();
        // Planetfall, which changes the body and so the portrait
        let build = |effect: &str, modded: bool| {
            let rec = json!({ "id": "a", "name": "a", "categoryId": "cosmetic", "slot": "item:earthshaker:hero_base",
                "itemId": "12692", "effectId": effect, "enabled": true });
            let mut table = TableBuild::new();
            if modded {
                table.modded.insert("models/heroes/earthshaker/earthshaker.vmdl_c".into());
            }
            let built = table.build(&text, game, &[rec], &mut |_, _| {}, &mut |l| panic!("{l}")).unwrap();
            let files = crate::item_files::item_files(&built.list, &built.beneath, &read, Some(&built.files_shared));
            let files: Vec<String> = files.unwrap().entries.iter().map(|e| e.path().to_lowercase()).collect();
            let table = built.list.iter().flat_map(|p| p.assets.iter().flatten()).chain(&built.beneath);
            (files, table.map(|e| e.path().to_lowercase()).collect::<Vec<_>>())
        };
        let ((files, table), (plain, _)) = (build("pictures", true), build("pictures", false));
        assert!(!plain.iter().any(|p| p == "scripts/npc/portraits.txt"), "the stock body keeps its camera: {plain:?}");
        for paths in [&files, &table, &plain] {
            let has = |p: &str| paths.iter().any(|x| x.contains(p));
            assert!(std::ptr::eq(paths, &plain) || has("scripts/npc/portraits.txt"), "{paths:?}");
            assert!(has("panorama/images/heroes/npc_dota_hero_earthshaker"), "{paths:?}");
            assert!(!has(".vmdl_c") && !has(".vpcf_c") && !has("soundevents"), "{paths:?}");
        }
        assert!(build("", false).0.iter().any(|p| p.ends_with("earthshaker.vmdl_c")), "worn whole it brings the body");
    }
}

#[cfg(test)]
mod real_game_timing {
    use super::*;

    /// MM_GAME=<game folder> MM_MANIFEST=<user data>/manifest.json cargo test --release -p mm-core
    /// build_time_on_the_real_game -- --ignored --nocapture; RAYON_NUM_THREADS=1 for the old pace.
    /// Builds the table in memory only: nothing is written to the game.
    #[test]
    #[ignore]
    fn build_time_on_the_real_game() {
        let game = PathBuf::from(std::env::var("MM_GAME").unwrap());
        let text = std::fs::read_to_string(std::env::var("MM_MANIFEST").unwrap()).unwrap();
        let manifest: Value = serde_json::from_str(&text).unwrap();
        let records = manifest["installed"].as_array().unwrap().clone();
        let (vanilla, _) = crate::schema::read_game_schema(&game).unwrap();
        let mut table = TableBuild::new();
        let t = std::time::Instant::now();
        let built = table.build(&vanilla, &game, &records, &mut |_, _| {}, &mut |_| {}).unwrap();
        eprintln!("built {} patches in {:?} on {} threads", built.list.len(), t.elapsed(), rayon::current_num_threads());
        // the next build, as after a pick: what is kept is not made again
        let t = std::time::Instant::now();
        table.build(&vanilla, &game, &records, &mut |_, _| {}, &mut |_| {}).unwrap();
        eprintln!("built again in {:?}", t.elapsed());
    }
}
