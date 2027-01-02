//! The item table and the search-path patch, kept in step with the library and the installed game:
//!   - the table is ALWAYS rebuilt from the installed game's own items_game.txt, so it can never
//!     be the stale copy a mod happened to ship;
//!   - a mod's changes live in the library record (record.schema), never in its VPK;
//!   - nothing is written to the game unless the user turned the patch on; without it, the
//!     item builder's picks go as a pak of files in the language folder.
//!
//! The service holds what lives between builds (the picks built once, the game's table read once
//! per game build); the installer, the library and the settings are handed to each call, so the
//! shell decides how they are shared with its build thread (`background_builds.rs`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::hero_pedestals::PedestalAsk;
use crate::installer::Installer;
use crate::item_builder_everyone::{everyone_wears_by_hero, heroes_in_table, stock_on_everyone, SchemaPatch};
use crate::item_builder_everyone_budget::{
    heroes_by_recency, within_budget, Budgeted, EVERYONE_ENTRY_BUDGET, STOCK_ENTRY_BUDGET,
};
use crate::item_files_service::ItemFilesPak;
use crate::library::Library;
use crate::patcher;
use crate::schema_build::{is_files_pick, TableBuild};
use crate::schema_deploy;
use crate::schema_merge::{Conflict, Patch};
use crate::settings::Settings;
use crate::stock_props::{stock_couriers, stock_wards};
use crate::worn_in_dota::Worn;
use crate::worn_mods::{self, Without, WornMods};

/// The app's own code, as a stamp: a build the item builder made is only as right as the code
/// that made it, so a new build of the app builds the picks again. The TypeScript hashes its
/// sources at start; here the crate's version and, from CI, the commit say the same.
pub fn builder_stamp() -> String {
    match option_env!("MM_BUILD_SHA") {
        Some(sha) if !sha.is_empty() => format!("rs-{}-{}", env!("CARGO_PKG_VERSION"), &sha[..sha.len().min(12)]),
        _ => format!("rs-{}", env!("CARGO_PKG_VERSION")),
    }
}

/// What a build of the table answers.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refreshed {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patches: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflicts: Option<Vec<Conflict>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<usize>,
    /// stopped before it wrote, for a newer build that did
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superseded: Option<bool>,
    /// stopped by Cancel on the bar
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<bool>,
}

fn failed(e: impl ToString) -> Refreshed {
    Refreshed { ok: false, error: Some(e.to_string()), ..Default::default() }
}

/// What heal did; `rebuild` asks the caller for a build in the background (`background: true`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Healed {
    pub ok: bool,
    pub healed: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip)]
    pub rebuild: bool,
}

/// What a call is handed: the app's state, and where its news goes.
pub struct Ctx<'a> {
    pub inst: &'a Installer,
    pub lib: &'a mut Library,
    pub settings: &'a mut Settings,
    pub log: &'a mut dyn FnMut(String),
    /// the paths, lowercased, the written table's picks fill (none once it is taken off)
    pub on_deployed: &'a mut dyn FnMut(HashSet<String>),
}

impl Ctx<'_> {
    fn game(&self) -> Option<PathBuf> {
        self.settings.get("dotaGamePath").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from)
    }
    fn on(&self, key: &str) -> bool {
        self.settings.get(key).is_some_and(crate::js::truthy)
    }
    fn set(&mut self, key: &str, v: Value) -> Result<(), String> {
        self.settings.set(key, v).map_err(|e| e.to_string())
    }
    fn mods_off(&self) -> bool {
        self.inst.master_is_off().unwrap_or(false)
    }
    /// The library as a build sees it: the picks match mode holds back taken off in this copy
    /// only (schema/match_hold.rs).
    fn records(&self) -> Vec<Value> {
        crate::match_hold::as_built(self.lib.list(), self.settings)
    }
    fn picks_on(&self) -> usize {
        self.records().iter().filter(|r| r.get("enabled") != Some(&Value::Bool(false)) && is_files_pick(r)).count()
    }
    /// What the player wears in Dota, for their own look to go over it (worn_in_dota.rs), and the
    /// paks of their mods; none with the replacing off.
    fn worn(&self) -> (Vec<Worn>, Vec<PathBuf>) {
        let Some(game) = self.game().filter(|_| self.on("replaceWorn")) else { return Default::default() };
        let worn = crate::worn_in_dota::read(&game);
        let mods = if worn.is_empty() { vec![] } else { worn_mods::paks(self.inst, self.lib.list(), Without::Recolours) };
        (worn, mods)
    }
    /// The paks of the player's mods, while a pick gives its hero an item's pictures alone: the
    /// portrait's camera goes with a body of a mod's.
    fn picture_mods(&self) -> Vec<PathBuf> {
        let on = |r: &Value| r.get("enabled") != Some(&Value::Bool(false)) && crate::schema_build::is_pictures_pick(r);
        if !self.records().iter().any(on) {
            return vec![];
        }
        worn_mods::paks(self.inst, self.lib.list(), Without::Recolours)
    }
    /// What the last build took of `worn`, told apart from the next; null for nothing worn.
    fn worn_stamp(&self) -> Value {
        let (worn, mut mods) = self.worn();
        let pictures = self.picture_mods();
        if worn.is_empty() && pictures.is_empty() {
            return Value::Null;
        }
        if mods.is_empty() {
            mods = pictures;
        }
        let size = |p: &PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
        let mods: Vec<_> = mods.iter().map(|p| (p.file_name().map(|n| n.to_os_string()), size(p))).collect();
        json!(format!("{:08x}", crc32fast::hash(format!("{worn:?}{mods:?}").as_bytes())))
    }
    /// Whether what is worn, or the mods over it, is not what the last build saw.
    pub fn worn_changed(&self) -> bool {
        self.settings.get("wornStamp").cloned().unwrap_or(Value::Null) != self.worn_stamp()
    }
    /// The picks, and a pedestal chosen counts as one: it is built into the same pak.
    fn looks_on(&self) -> usize {
        self.picks_on() + PedestalAsk::of(self.settings).chosen.len()
    }
}

/// The game's table and the stamp of its content.
type Base = Arc<(Vec<u8>, String)>;

/// The item table's service: the picks built once, the game's table read once per game build.
pub struct SchemaService {
    pub backup_dir: PathBuf,
    table: TableBuild,
    /// the picks without the table: a pak in the language folder (none: picks wait for the table)
    files: Option<ItemFilesPak>,
    cache: Option<(String, Base)>,
    /// the stamp and the content of the table read last, known after the table itself was let go
    last: Option<(String, String)>,
    /// every hero of the cached table, worked out once per table read
    heroes: Option<(Base, Vec<String>)>,
    /// one more for every build begun: a build made meanwhile by another is not written over it
    epoch: u64,
}

/// What a build is made from, as the app's state said when it began. Asked again before the
/// write: a change meanwhile that asked no build of its own still is not written over.
#[derive(PartialEq)]
pub struct Inputs {
    mods_off: bool,
    schema_patch: bool,
    everyone: bool,
    stock_look: bool,
    stock_wards: bool,
    stock_couriers: bool,
    stock_portraits: bool,
    excluded: HashSet<String>,
    stock_excluded: HashSet<String>,
    picks: usize,
    records: Vec<Value>,
    pedestals: PedestalAsk,
    worn: Vec<Worn>,
    mods: Vec<PathBuf>,
    picture_mods: Vec<PathBuf>,
}

/// The items worn in Dota that the player's look goes over, and the files of their mods.
struct OverWorn {
    ids: HashSet<String>,
    mods: WornMods,
}

impl Inputs {
    fn over_worn(
        &self,
        text: &[u8],
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
        log: &mut dyn FnMut(String),
    ) -> Result<OverWorn, String> {
        if self.worn.is_empty() {
            return Ok(OverWorn { ids: HashSet::new(), mods: WornMods::default() });
        }
        let said = std::cell::RefCell::new(Vec::new());
        let mods = WornMods::open(&self.mods, &|m| said.borrow_mut().push(m.to_string()));
        said.into_inner().into_iter().for_each(&mut *log);
        let err = |e: crate::kv::KvError| e.to_string();
        let worn = crate::worn_in_dota::records(text, &self.worn).map_err(err)?;
        let ids =
            crate::worn_in_dota::replaced(text, &worn, &self.records, &|p| mods.has(p), read).map_err(err)?;
        if !ids.is_empty() {
            log(format!("schema: the player's look goes over {} item(s) worn in Dota", ids.len()));
        }
        Ok(OverWorn { ids, mods })
    }

    /// The bodies the items worn in Dota put their heroes in, but those of `replaced`, which the
    /// player's look goes over.
    fn worn_bodies(&self, text: &[u8], replaced: &HashSet<String>) -> Result<Vec<(String, String)>, String> {
        let err = |e: crate::kv::KvError| e.to_string();
        if self.worn.is_empty() {
            return Ok(vec![]);
        }
        let places = crate::schema::places_of(text).map_err(err)?;
        let worn = crate::worn_in_dota::records(text, &self.worn).map_err(err)?;
        let ids = worn.iter().filter_map(|r| r["itemId"].as_str()).filter(|id| !replaced.contains(*id));
        let blocks = ids.filter_map(|id| places.get(id)).map(|&(from, to)| &text[from..to]);
        Ok(blocks.flat_map(|b| crate::hero_pedestals::bodies_of_block(b, false)).collect())
    }

    fn of(ctx: &Ctx) -> Self {
        let hero_set = |key: &str| -> HashSet<String> {
            ctx.settings
                .get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default()
        };
        let (stock_look, stock_excluded) = stock_look_inputs(ctx.settings);
        let (worn, mods) = ctx.worn();
        Inputs {
            worn,
            mods,
            picture_mods: ctx.picture_mods(),
            mods_off: ctx.mods_off(),
            schema_patch: ctx.on("schemaPatch"),
            everyone: ctx.on("everyoneWearsMine"),
            stock_look,
            stock_wards: ctx.on("stockWards"),
            stock_couriers: ctx.on("stockCouriers"),
            stock_portraits: ctx.on("heroPortraitsStock"),
            excluded: hero_set("everyoneExcluded"),
            stock_excluded,
            picks: ctx.picks_on(),
            records: ctx.records(),
            pedestals: PedestalAsk::of(ctx.settings),
        }
    }
}

/// Whether `stock_look` runs and which heroes it skips. Normally Settings' `stockLookOn` and
/// `stockLookExcluded`; while a plan is active with `matchPlanStockOthers` on, `stock_look` runs
/// with only the planned heroes excluded so even dressed non-planned heroes show stock.
pub(crate) fn stock_look_inputs(settings: &Settings) -> (bool, HashSet<String>) {
    if let Some(planned) = crate::match_hold::plan_stock_excluded(settings) {
        return (true, planned);
    }
    let on = settings.get("stockLookOn").is_some_and(crate::js::truthy);
    let excluded = settings
        .get("stockLookExcluded")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    (on, excluded)
}

/// A build begun: what it needs to be made away from the app's state.
pub struct Job {
    epoch: u64,
    game: PathBuf,
    base: Base,
    table: TableBuild,
    files: Option<ItemFilesPak>,
    inputs: Inputs,
}

/// What `begin` answers: a build to make, or one already done.
pub enum Begun {
    Done(Refreshed),
    Job(Box<Job>),
}

/// A build made, for `finish` to write.
pub struct Made {
    job: Box<Job>,
    out: Result<Making, String>,
}

enum Making {
    Superseded,
    /// nothing to put in the table: it is taken off
    Nothing {
        left_out: Option<Vec<String>>,
        stock_left_out: Option<Vec<String>>,
    },
    Files {
        filled: HashSet<String>,
        left_out: Option<Vec<String>>,
    },
    Table {
        ready: Box<schema_deploy::Prepared>,
        filled: HashSet<String>,
        left_out: Option<Vec<String>>,
        stock_left_out: Option<Vec<String>>,
    },
}

impl SchemaService {
    pub fn new(user_data_dir: &Path, with_files: bool) -> Self {
        SchemaService {
            backup_dir: user_data_dir.join("backups").join("patch"),
            table: TableBuild::new(),
            files: with_files.then(ItemFilesPak::default),
            cache: None,
            last: None,
            heroes: None,
            epoch: 0,
        }
    }

    /// Whether the pak of files has something to carry with no pick in it: the default cosmetics, wards
    /// or couriers of everybody.
    fn dresses_others(ctx: &Ctx) -> bool {
        stock_look_inputs(ctx.settings).0 || ctx.on("stockWards") || ctx.on("stockCouriers")
    }

    fn stamp_of(table: Option<&str>) -> Option<String> {
        table.map(|t| format!("{t}|{}", builder_stamp()))
    }

    /// The game's own table, read once per build of the game: a stat() of its paks notices one.
    pub fn vanilla(&mut self, game: &Path) -> Result<Base, String> {
        let stamp = crate::pak_stamp::game_schema_stamp(game).ok();
        if let (Some(s), Some((have, base))) = (&stamp, &self.cache) {
            if s == have {
                return Ok(base.clone());
            }
        }
        let base: Base = Arc::new(crate::schema::read_game_schema(game)?);
        let read = stamp.clone().map(|s| (s, base.1.clone()));
        // the same game read again after `rest`: what was built from it still holds
        if read.is_none() || read != self.last {
            self.table.forget();
        }
        self.last = read;
        self.cache = stamp.map(|s| (s, base.clone()));
        Ok(base)
    }

    /// The table let go while nobody looks at the app (owner_rest.rs). The picks built stay: the
    /// next pick would otherwise wait for all of them.
    pub fn rest(&mut self) {
        self.cache = None;
        self.heroes = None;
    }

    /// Every hero of the game's item table, for Settings: from the copy a build already read, so
    /// opening Settings does not read the 50 MB table on the window's thread. With `read` (the
    /// stock look is on, and its hero field needs them) the table is read once if no build has yet.
    pub fn table_heroes(&mut self, game: Option<&Path>, read: bool) -> Vec<String> {
        if self.cache.is_none() && read {
            if let Some(g) = game {
                let _ = self.vanilla(g);
            }
        }
        let Some((_, base)) = &self.cache else { return Vec::new() };
        if let Some((b, h)) = &self.heroes {
            if Arc::ptr_eq(b, base) {
                return h.clone();
            }
        }
        let h = heroes_in_table(&base.0);
        self.heroes = Some((base.clone(), h.clone()));
        h
    }

    fn drop_table(ctx: &mut Ctx, game: &Path) -> Result<Refreshed, String> {
        schema_deploy::undeploy(game, patcher::FOLDER).map_err(|e| e.to_string())?;
        ctx.set("schemaStamp", Value::Null)?;
        ctx.set("schemaPending", json!(false))?;
        (ctx.on_deployed)(HashSet::new());
        Ok(Refreshed { ok: true, deployed: Some(false), patches: Some(0), ..Default::default() })
    }

    /// Rebuild and write the table, or remove it when nothing needs one. `stop`: a newer build took
    /// over (asked before the write); `progress`: (done, total) of the picks built anew. The shell's
    /// build in the background takes the three steps apart (`begin`, `make`, `finish`) to hold the
    /// app's state only for the first and the last.
    pub fn refresh(
        &mut self,
        ctx: &mut Ctx,
        stop: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Refreshed {
        let job = match self.begin(ctx) {
            Begun::Done(r) => return r,
            Begun::Job(job) => job,
        };
        let made = Self::make(job, stop, progress, ctx.log);
        self.finish(ctx, made, stop)
    }

    /// A build's first step, holding the app's state: what it builds from, taken. A build with
    /// nothing to make (the table only taken off) is done here.
    pub fn begin(&mut self, ctx: &mut Ctx) -> Begun {
        let Some(game) = ctx.game() else {
            return Begun::Done(Refreshed { ok: false, reason: Some("no-game-path".into()), ..Default::default() });
        };
        // said before the build and unsaid when one writes: an app closed in between left the game a
        // change behind the library, and the next start did not notice
        if let Err(e) = ctx.set("schemaPending", json!(true)) {
            return Begun::Done(failed(e));
        }
        self.epoch += 1;
        let worn = ctx.worn_stamp();
        if let Err(e) = ctx.set("wornStamp", worn) {
            return Begun::Done(failed(e));
        }
        let run = (|| -> Result<Result<Box<Job>, Refreshed>, String> {
            // the master switch renames the language folder's paks; the table, in a folder of its
            // own, goes too, and the switch builds it again
            if ctx.mods_off() {
                let done = Self::drop_table(ctx, &game)?;
                // the files Dota checks, as Valve shipped them
                patcher::unpatch(&game, Some(patcher::FOLDER), &self.backup_dir)?;
                return Ok(Err(done));
            }
            if !ctx.on("schemaPatch") {
                // without the table the picks' pak also carries the default cosmetics (stock_files.rs)
                let (worn, mods) = ctx.worn();
                let nothing = ctx.looks_on() == 0
                    && !Self::dresses_others(ctx)
                    && (worn.is_empty() || mods.is_empty());
                if self.files.is_none() || nothing {
                    if self.files.is_some() {
                        ItemFilesPak::clear(ctx.inst, ctx.lib)?;
                    }
                    return Self::drop_table(ctx, &game).map(Err);
                }
            } else if self.files.is_some() {
                ItemFilesPak::clear(ctx.inst, ctx.lib)?;
            }
            let base = self.vanilla(&game)?;
            // taken after the pak of picks went, which changes the library
            let inputs = Inputs::of(ctx);
            Ok(Ok(Box::new(Job {
                epoch: self.epoch,
                game,
                base,
                table: std::mem::take(&mut self.table),
                files: self.files.take(),
                inputs,
            })))
        })();
        match run {
            Ok(Ok(job)) => Begun::Job(job),
            Ok(Err(done)) => Begun::Done(done),
            Err(e) => Begun::Done(failed(e)),
        }
    }

    /// The slow step: the picks built, the table merged and packed. It reads the game and nothing
    /// of the app's state, so the shell runs it without holding that, and the window keeps
    /// answering meanwhile.
    pub fn make(
        mut job: Box<Job>,
        stop: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(usize, usize),
        log: &mut dyn FnMut(String),
    ) -> Made {
        let out = Self::make_in(&mut job, stop, progress, log);
        Made { job, out }
    }

    fn make_in(
        job: &mut Job,
        stop: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(usize, usize),
        log: &mut dyn FnMut(String),
    ) -> Result<Making, String> {
        let Job { game, base, inputs, table, files, .. } = job;
        let records = &inputs.records;
        table.bodies_of_mods(&inputs.picture_mods);
        let mut built = table.build(&base.0, game, records, progress, log)?;
        for p in built.list.iter_mut().filter(|p| p.item == Some(true)) {
            if let Some(block) = crate::schema::io_cube::without_the_orb(&p.block) {
                p.block = block;
            }
        }
        if inputs.stock_portraits {
            crate::schema::stock_portraits::keep_stock_portraits(&mut built)?;
        }
        if !inputs.schema_patch {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            let read = |p: &str| ix.read(p).ok().flatten();
            let pak_key = crate::vpk_shared::key_of(ix.dir_path()).map_err(|e| e.to_string())?;
            let files = files.as_mut().expect("begin keeps the pak only with picks to put in it");
            let said = std::cell::RefCell::new(None);
            let others: Vec<String> = if inputs.everyone {
                heroes_by_recency(records).into_iter().filter(|h| !inputs.excluded.contains(h)).collect()
            } else {
                vec![]
            };
            let left_out = std::cell::RefCell::new(None);
            let props = |taken: &HashSet<String>| {
                crate::schema::stock_files::prop_files(
                    &base.0,
                    &read,
                    inputs.stock_wards,
                    inputs.stock_couriers,
                    taken,
                )
            };
            let stock = |taken: &HashSet<String>| -> Result<Vec<crate::vpk::Entry>, String> {
                let props = props(taken)?;
                if !inputs.stock_look {
                    return Ok(props);
                }
                // a hero in everybody's look is not put back in the default one
                let out: HashSet<String> = left_out.borrow().iter().flatten().cloned().collect();
                let mine = |h: &String| others.contains(h) && !out.contains(h);
                let heroes: Vec<String> = heroes_in_table(&base.0)
                    .into_iter()
                    .filter(|h| !inputs.stock_excluded.contains(h) && !mine(h))
                    .collect();
                let made = crate::schema::stock_files::stock_files_kept(&pak_key, &base.0, &read, &heroes, taken)?;
                *said.borrow_mut() = Some(format!(
                    "item files: default cosmetics on {} heroes without the table: {} models, {} effects off, {} effects swapped",
                    heroes.len(),
                    made.models,
                    made.effects_off,
                    made.effects_swapped
                ));
                Ok(props.into_iter().chain(made.entries).collect())
            };
            let over = inputs.over_worn(&base.0, &read, log)?;
            let picked: HashSet<String> = records
                .iter()
                .filter(|r| is_files_pick(r) && r.get("enabled") != Some(&Value::Bool(false)))
                .filter_map(|r| r["itemId"].as_str().map(String::from))
                .collect();
            let worn_over = |mine: &[crate::vpk::Entry]| {
                let own: HashMap<String, &crate::vpk::Entry> =
                    mine.iter().map(|e| (e.path().to_lowercase(), e)).collect();
                let read = |p: &str| own.get(p).map(|e| e.data.to_vec()).or_else(|| over.mods.read(p)).or_else(|| read(p));
                let taken = own.keys().cloned().collect();
                let mut made = crate::schema::stock_files::worn_files(&base.0, &read, &over.ids, &picked, &taken)?;
                // a mod with its own file for the worn item is what the player put there
                made.retain(|e| !over.mods.has(&e.path().to_lowercase()));
                if inputs.everyone {
                    let all: Vec<crate::vpk::Entry> = mine.iter().cloned().chain(made.iter().cloned()).collect();
                    let (more, left) = crate::schema::stock_files::everyone_files(
                        &base.0,
                        &read,
                        &all,
                        &others,
                        &picked,
                        // no limit in files: all 124 heroes, 19,687 of them, were seen working on 2027-01-02
                        usize::MAX,
                    )?;
                    made.extend(more.into_iter().filter(|e| !over.mods.has(&e.path().to_lowercase())));
                    left_out.replace(Some(left));
                }
                Ok(made)
            };
            let bodies = inputs.worn_bodies(&base.0, &over.ids)?;
            let filled = files.build(&built, &read, inputs.picks, &inputs.pedestals, &bodies, &worn_over, &stock, log)?;
            if let Some(line) = said.take() {
                log(line);
            }
            return Ok(Making::Files { filled, left_out: left_out.take() });
        }
        if built.list.iter().any(|p| p.unplaced == Some(true)) {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            crate::schema::unplaced_in_table::put_in_bodies(&mut built, &base.0, &|p| ix.read(p).ok().flatten())?;
        }
        let mut list: Vec<SchemaPatch> = built
            .list
            .iter()
            .map(|p| SchemaPatch {
                id: p.id.clone(),
                block: p.block.clone(),
                assets: p.assets.clone().unwrap_or_default(),
                source: p.source.clone(),
            })
            .collect();
        if built.list.iter().any(|p| p.added.as_ref().is_some_and(|a| !a.is_empty())) {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            let read = |p: &str| ix.read(p).ok().flatten();
            crate::schema::effects_on_models::put_on_models(&mut list, &built.list, &built.beneath, &read)?;
        }
        let over = if inputs.worn.is_empty() {
            None
        } else {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            Some(inputs.over_worn(&base.0, &|p| ix.read(p).ok().flatten(), log)?)
        };
        // each hero's pedestal sewn into the model the picks leave it, the game's hidden under it
        let mut beneath = built.beneath.clone();
        let worn = built.list.iter().filter(|p| p.item == Some(true)).map(|p| p.block.as_slice());
        let pedestals = crate::hero_pedestals::pedestals(&inputs.pedestals.chosen, worn);
        if !pedestals.is_empty() {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            let read = |p: &str| ix.read(p).ok().flatten();
            let current = |p: &str| {
                list.iter()
                    .flat_map(|x| x.assets.iter())
                    .chain(beneath.iter())
                    .find(|e| e.path().to_lowercase() == p)
                    .map(|e| e.data.to_vec())
            };
            // an arcana's own body is another file
            let mut bodies = inputs.worn_bodies(&base.0, over.as_ref().map_or(&HashSet::new(), |o| &o.ids))?;
            let picks = built.list.iter().filter(|p| p.item == Some(true));
            bodies.extend(picks.flat_map(|p| crate::hero_pedestals::bodies_of_block(&p.block, true)));
            let lifts = &inputs.pedestals.lifts;
            let sewn = crate::hero_pedestals::pedestal_files(&pedestals, lifts, &bodies, &current, &read, false, log);
            let paths: HashSet<String> = sewn.entries.iter().map(|e| e.path().to_lowercase()).collect();
            for p in list.iter_mut() {
                p.assets.retain(|e| !paths.contains(&e.path().to_lowercase()));
            }
            beneath.retain(|e| !paths.contains(&e.path().to_lowercase()));
            beneath.extend(sewn.entries);
            crate::hero_pedestals::hide_in_table(&mut list, &base.0, &sewn.heroes)?;
        }
        // the player's own look over what they wear in Dota
        if let Some(over) = over {
            let ix =
                crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
            let read = |p: &str| ix.read(p).ok().flatten();
            let read = |p: &str| over.mods.read(p).or_else(|| read(p));
            let mut more = crate::item_builder_everyone::over_worn(&base.0, &list, &beneath, &read, &over.ids)
                .map_err(|e| e.to_string())?;
            for p in more.iter_mut() {
                p.assets.retain(|e| !over.mods.has(&e.path().to_lowercase()));
            }
            list.extend(more);
        }
        // every other player of the hero in the user's look, when asked for
        let mut left_out = None;
        if inputs.everyone {
            let (more, left) = Self::everyone(&inputs.excluded, &base.0, &list, &beneath, records, game, log)?;
            list.extend(more);
            left_out = Some(left);
        }
        // every other hero in the game's default items, yielding to own picks and everyone above
        let mut stock_left_out = None;
        if inputs.stock_look {
            let (more, left) = Self::stock_look(&inputs.stock_excluded, &base.0, &list, &beneath, game, log)?;
            list.extend(more);
            stock_left_out = Some(left);
        }
        // every paid ward and/or courier as the game's default, yielding to picks above
        if inputs.stock_wards || inputs.stock_couriers {
            let more =
                Self::stock_props(inputs.stock_wards, inputs.stock_couriers, &base.0, &list, &beneath, game, log)?;
            list.extend(more);
        }
        if list.is_empty() {
            return Ok(Making::Nothing { left_out, stock_left_out });
        }
        if stop() {
            return Ok(Making::Superseded);
        }
        crate::schema::roshan_paint::keep_look(&base.0, &mut list)?;
        let colors = crate::hero_paint_service::HeroPaintService::effect_colors(&base.0, records)?;
        for p in list.iter_mut().filter(|_| !colors.is_empty()) {
            if let Some(block) = crate::particle_points::painted_block(&p.block, &colors)? {
                p.block = block;
            }
        }
        let patches: Vec<Patch> =
            list.iter().map(|p| Patch { id: p.id.clone(), block: p.block.clone(), source: p.source.clone() }).collect();
        let mut assets: Vec<&[crate::vpk::Entry]> = list.iter().map(|p| p.assets.as_slice()).collect();
        assets.push(&beneath);
        let ready = schema_deploy::prepare(&patches, &assets, (&base.0, &base.1))?;
        // with the bases' files, which the arcana window covered with Valve's: a plain body
        let filled =
            list.iter().flat_map(|p| p.assets.iter()).chain(&beneath).map(|e| e.path().to_lowercase()).collect();
        Ok(Making::Table { ready: Box::new(ready), filled, left_out, stock_left_out })
    }

    /// The last step, holding the app's state again: what was built goes back, and is written
    /// unless a newer build took over or what it was built from changed meanwhile.
    pub fn finish(&mut self, ctx: &mut Ctx, made: Made, stop: &dyn Fn() -> bool) -> Refreshed {
        let Made { job, out } = made;
        let Job { epoch, game, base, table, files, inputs } = *job;
        // another build began while this one was made: it has the newer picks, and writes
        let current = epoch == self.epoch;
        if current {
            self.table = table;
            self.files = files;
            // the game was read anew meanwhile: a pick's files can change with its block the same
            if self.last.as_ref().map(|l| &l.1) != Some(&base.1) {
                self.table.forget();
            }
        }
        let making = match out {
            Ok(m) => m,
            Err(e) => return failed(e),
        };
        if matches!(making, Making::Superseded) || !current || stop() || Inputs::of(ctx) != inputs {
            return Refreshed { ok: true, superseded: Some(true), ..Default::default() };
        }
        let run = (|| -> Result<Refreshed, String> {
            // the mods are back on after the master switch took the search path out
            if inputs.schema_patch && !patcher::state(&game, Some(&patcher::folders(ctx.settings)))?.patched {
                patcher::apply(&game, &patcher::folders(ctx.settings), &self.backup_dir)?;
            }
            match making {
                Making::Superseded => Ok(Refreshed { ok: true, superseded: Some(true), ..Default::default() }),
                Making::Files { filled, left_out } => {
                    if let Some(left) = left_out {
                        ctx.set("everyoneLeftOut", json!(left))?;
                    }
                    // the table's, if one was up: the pak takes over after it
                    let out = Self::drop_table(ctx, &game)?;
                    if let Some(files) = self.files.as_mut() {
                        if filled.is_empty() && ctx.looks_on() == 0 {
                            // nothing worn was in the way after all
                            ItemFilesPak::clear(ctx.inst, ctx.lib)?;
                        } else {
                            files.commit(ctx.inst, ctx.lib, ctx.log)?;
                        }
                    }
                    ctx.set("schemaStamp", json!(Self::stamp_of(Some(&base.1))))?;
                    // files have no budget: every hero asked for is dressed stock
                    ctx.set("stockLookLeftOut", json!([]))?;
                    (ctx.on_deployed)(filled);
                    Ok(Refreshed { deployed: Some(true), patches: Some(inputs.picks), ..out })
                }
                Making::Nothing { left_out, stock_left_out } => {
                    if let Some(left) = left_out {
                        ctx.set("everyoneLeftOut", json!(left))?;
                    }
                    if let Some(left) = stock_left_out {
                        ctx.set("stockLookLeftOut", json!(left))?;
                    }
                    Self::drop_table(ctx, &game)
                }
                Making::Table { ready, filled, left_out, stock_left_out } => {
                    if let Some(left) = left_out {
                        ctx.set("everyoneLeftOut", json!(left))?;
                    }
                    if let Some(left) = stock_left_out {
                        ctx.set("stockLookLeftOut", json!(left))?;
                    }
                    schema_deploy::write(&game, patcher::FOLDER, &ready.buf)?;
                    let res = ready.deployed;
                    ctx.set("schemaStamp", json!(Self::stamp_of(Some(&res.stamp))))?;
                    ctx.set("schemaPending", json!(false))?;
                    (ctx.on_deployed)(filled);
                    Ok(Refreshed {
                        ok: true,
                        deployed: Some(true),
                        patches: Some(res.applied.len()),
                        missing: Some(res.missing),
                        conflicts: Some(res.conflicts),
                        bytes: Some(res.bytes),
                        ..Default::default()
                    })
                }
            }
        })();
        run.unwrap_or_else(failed)
    }

    /// Everybody's look for every hero the user built but those they left out, the one built most
    /// lately first, as much of it as the game can take (crate::item_builder_everyone_budget). Who
    /// did not fit comes back too, for `everyoneLeftOut` in Settings.
    fn everyone(
        excluded: &HashSet<String>,
        text: &[u8],
        own: &[SchemaPatch],
        beneath: &[crate::vpk::Entry],
        records: &[Value],
        game: &std::path::Path,
        log: &mut dyn FnMut(String),
    ) -> Result<(Vec<SchemaPatch>, Vec<String>), String> {
        let heroes: Vec<String> = heroes_by_recency(records).into_iter().filter(|h| !excluded.contains(h)).collect();
        if heroes.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let ix =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        let read = |p: &str| ix.read(p).ok().flatten();
        let all = everyone_wears_by_hero(text, own, beneath, &read, Some(&heroes)).map_err(|e| e.to_string())?;
        let kept = within_budget(all, own, beneath, &heroes, EVERYONE_ENTRY_BUDGET);
        if !kept.left.is_empty() {
            log(format!(
                "schema: my look on everyone left out {} hero(es) to stay under the game's limit: {}",
                kept.left.len(),
                kept.left.join(", ")
            ));
        }
        Ok((kept.patches, kept.left))
    }

    /// Default items for every hero in the table except `excluded`, yielding to existing picks
    /// and everybody's look, whole heroes alphabetically up to `STOCK_ENTRY_BUDGET`.
    fn stock_look(
        excluded: &HashSet<String>,
        text: &[u8],
        list: &[SchemaPatch],
        beneath: &[crate::vpk::Entry],
        game: &std::path::Path,
        log: &mut dyn FnMut(String),
    ) -> Result<(Vec<SchemaPatch>, Vec<String>), String> {
        let heroes: Vec<String> = heroes_in_table(text).into_iter().filter(|h| !excluded.contains(h)).collect();
        if heroes.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let ix =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        let read = |p: &str| ix.read(p).ok().flatten();
        let all = stock_on_everyone(text, &read, &heroes).map_err(|e| e.to_string())?;
        let kept = budget_stock_patches(all, list, beneath, &heroes, STOCK_ENTRY_BUDGET);
        if !kept.left.is_empty() {
            log(format!(
                "schema: default cosmetics on everyone left out {} hero(es) to stay under the game's limit: {}",
                kept.left.len(),
                kept.left.join(", ")
            ));
        }
        Ok((kept.patches, kept.left))
    }

    /// Default ward and/or courier for every paid one in the table, yielding to patches and paths
    /// already in `list` or `beneath`.
    fn stock_props(
        wards: bool,
        couriers: bool,
        text: &[u8],
        list: &[SchemaPatch],
        beneath: &[crate::vpk::Entry],
        game: &std::path::Path,
        log: &mut dyn FnMut(String),
    ) -> Result<Vec<SchemaPatch>, String> {
        let ix =
            crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).map_err(|e| e.to_string())?;
        let read = |p: &str| ix.read(p).ok().flatten();
        let ward_patches = if wards { stock_wards(text, &read).map_err(|e| e.to_string())? } else { Vec::new() };
        let courier_patches =
            if couriers { stock_couriers(text, &read).map_err(|e| e.to_string())? } else { Vec::new() };
        let ward_split = ward_patches.len();
        let mut combined = ward_patches;
        combined.extend(courier_patches);
        let (kept, ward_kept, courier_kept) = filter_stock_props(combined, ward_split, list, beneath);
        let assets: usize = kept.iter().map(|p| p.assets.len()).sum();
        log(format!("schema: default props added {ward_kept} ward(s), {courier_kept} courier(s), {assets} model(s)"));
        Ok(kept)
    }

    /// A Dota update overwrites the patched gameinfo and moves the item table underneath our
    /// build: put both right. Runs on startup and before launching the game. With `background`,
    /// a table to build is left to the caller (`rebuild`), not built here.
    pub fn heal(&mut self, ctx: &mut Ctx, background: bool) -> Healed {
        let Some(game) = ctx.game() else { return Healed { ok: true, ..Default::default() } };
        let mut out = Healed { ok: true, ..Default::default() };
        let run = (|| -> Result<(), String> {
            // every mod switched off asks for the same files as safe mode
            if !ctx.on("schemaPatch") || ctx.mods_off() {
                // a Dota update reaches the picks' pak as it reaches the table
                if self.files.is_some() && (ctx.picks_on() > 0 || Self::dresses_others(ctx)) && !ctx.mods_off() {
                    let stamp = Self::stamp_of(Some(&self.vanilla(&game)?.1));
                    if json!(stamp) != ctx.settings.get("schemaStamp").cloned().unwrap_or(Value::Null) {
                        out.rebuild = true;
                    }
                }
                if self.files.is_some() && !ctx.mods_off() && ctx.worn_changed() {
                    out.rebuild = true;
                }
                // safe mode needs the game's own file, the one Valve signed: any patch left on from
                // before goes, signed and current or not (an unsigned or outdated one fails Valve's
                // check before going online, and a signed one is still not what safe mode promises)
                if patcher::unpatch(&game, Some(patcher::FOLDER), &self.backup_dir)? {
                    out.healed.push("vanilla");
                }
                return Ok(());
            }
            let st = patcher::state(&game, Some(&patcher::folders(ctx.settings)))?;
            if !st.patched || st.outdated {
                patcher::apply(&game, &patcher::folders(ctx.settings), &self.backup_dir)?;
                out.healed.push("patch");
            } else if st.signable && !st.signed {
                // a Dota update or Steam's check replaced dota.signatures: the line only, not gameinfo
                patcher::resign(&game, &patcher::folders(ctx.settings), &self.backup_dir)?;
                out.healed.push("patch");
            }
            if schema_deploy::sweep_unfinished(&game, patcher::FOLDER, std::process::id()) > 0 {
                (ctx.log)("schema: a write another run left unfinished was taken away".into());
            }
            let stamp = Self::stamp_of(Some(&crate::schema::read_game_schema(&game)?.1));
            if json!(stamp) != ctx.settings.get("schemaStamp").cloned().unwrap_or(Value::Null)
                || !schema_deploy::is_deployed(&game, patcher::FOLDER)
                || ctx.on("schemaPending")
                || ctx.worn_changed()
            {
                if background {
                    out.rebuild = true;
                } else {
                    let r = self.refresh(ctx, &|| false, &mut |_, _| {});
                    if let Some(e) = r.error {
                        (ctx.log)(format!("schema: the build after the repair failed: {e}"));
                    }
                }
                out.healed.push("schema");
            }
            Ok(())
        })();
        if let Err(e) = run {
            out.ok = false;
            out.error = Some(e);
        }
        out
    }

    /// Turn the patch on or off: the only place that edits files of the game install itself, and
    /// reached only from an explicit user action.
    pub fn set_enabled(&mut self, ctx: &mut Ctx, on: bool) -> Value {
        let Some(game) = ctx.game() else { return json!({ "error": "no-game-path" }) };
        let run = (|| -> Result<Value, String> {
            if on {
                // under mods that are off the edit waits for them (`finish`)
                if !ctx.mods_off() {
                    patcher::apply(&game, &patcher::folders(ctx.settings), &self.backup_dir)?;
                }
                ctx.set("schemaPatch", json!(true))?;
                // refresh answers with its own ok, which is the one that counts
                return Ok(json!(self.refresh(ctx, &|| false, &mut |_, _| {})));
            }
            ctx.set("schemaPatch", json!(false))?;
            // the patch goes even when the table's pak cannot be taken away; the first error is told
            let undone = schema_deploy::undeploy(&game, patcher::FOLDER).map_err(|e| e.to_string());
            let reverted = patcher::revert(&game, Some(patcher::FOLDER), &self.backup_dir);
            undone?;
            reverted?;
            ctx.set("schemaStamp", Value::Null)?;
            Ok(json!({ "ok": true, "deployed": false }))
        })();
        run.unwrap_or_else(|e| json!({ "error": e }))
    }

    /// The picks the table puts on, for asking the arcana bases at start.
    pub fn picks(records: &[Value]) -> Vec<crate::arcana_bases::BasePick> {
        TableBuild::picks(records)
    }
}

/// Two mods changing the same item block DIFFERENTLY: only one of them can be in the built table,
/// so the library has to say so. Identical blocks are not a conflict at all.
pub fn conflicts(records: &[Value]) -> Vec<Value> {
    let flat = |s: &str| s.split(|c: char| c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, (Value, Vec<Value>, HashSet<String>)> = HashMap::new();
    for rec in records {
        if rec.get("enabled") == Some(&Value::Bool(false)) {
            continue;
        }
        let Some(blocks) = rec.get("schema").and_then(Value::as_array) else { continue };
        for d in blocks {
            let id = d.get("id").map(crate::js::string).unwrap_or_default();
            let entry = by_id.entry(id.clone()).or_insert_with(|| {
                order.push(id.clone());
                (d.get("name").cloned().unwrap_or(Value::Null), Vec::new(), HashSet::new())
            });
            entry.1.push(rec.get("name").cloned().unwrap_or(Value::Null));
            entry.2.insert(flat(&d.get("block").map(crate::js::string).unwrap_or_default()));
        }
    }
    order
        .into_iter()
        .filter_map(|id| {
            let (name, mods, texts) = by_id.remove(&id)?;
            (texts.len() > 1).then(|| json!({ "id": id, "name": name, "mods": mods }))
        })
        .collect()
}

/// The patch and the built table as Settings shows them; the patcher's own state is merged in.
pub fn state(inst: &Installer, lib: &Library, settings: &Settings, with_files: bool) -> Value {
    let recs = lib.list();
    let on = |r: &&Value| r.get("enabled") != Some(&Value::Bool(false));
    let mods = recs
        .iter()
        .filter(on)
        .filter(|r| r.get("schema").and_then(Value::as_array).is_some_and(|a| !a.is_empty()))
        .count();
    let left = if with_files { ItemFilesPak::left(lib).as_array().map_or(0, Vec::len) } else { 0 };
    // a pick that goes as files asks nothing of the table, unless a part of it stays behind
    let picked = recs
        .iter()
        .filter(on)
        .filter(|r| r.get("categoryId").and_then(Value::as_str) == Some("cosmetic") && !(with_files && is_files_pick(r)))
        .count()
        + left;
    let mut out = Map::new();
    out.insert("enabled".into(), json!(settings.get("schemaPatch").is_some_and(crate::js::truthy)));
    out.insert("modsOff".into(), json!(false));
    out.insert("folder".into(), json!(patcher::FOLDER));
    out.insert("patched".into(), json!(false));
    out.insert("signed".into(), json!(false));
    out.insert("foreign".into(), Value::Null);
    out.insert("deployed".into(), json!(false));
    out.insert("stale".into(), json!(false));
    out.insert("mods".into(), json!(mods));
    out.insert("cosmeticsPicked".into(), json!(picked));
    out.insert("conflicts".into(), json!(conflicts(recs)));
    let Some(game) = settings.get("dotaGamePath").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from)
    else {
        return Value::Object(out);
    };
    let run = (|| -> Result<(), String> {
        let st = patcher::state(&game, Some(&patcher::folders(settings)))?;
        if let Value::Object(m) = serde_json::to_value(st).map_err(|e| e.to_string())? {
            out.extend(m);
        }
        out.insert("modsOff".into(), json!(inst.master_is_off().unwrap_or(false)));
        let deployed = schema_deploy::is_deployed(&game, patcher::FOLDER);
        out.insert("deployed".into(), json!(deployed));
        if deployed {
            let stamp = SchemaService::stamp_of(Some(&crate::schema::read_game_schema(&game)?.1));
            out.insert(
                "stale".into(),
                json!(json!(stamp) != settings.get("schemaStamp").cloned().unwrap_or(Value::Null)),
            );
        }
        Ok(())
    })();
    if let Err(e) = run {
        out.insert("error".into(), json!(e));
    }
    Value::Object(out)
}

/// Drop stock patches and assets already covered by own picks, beneath or everybody's look,
/// then keep whole heroes in `heroes` order while the pak stays within `budget`.
fn budget_stock_patches(
    mut all: Vec<(String, SchemaPatch)>,
    list: &[SchemaPatch],
    beneath: &[crate::vpk::Entry],
    heroes: &[String],
    budget: usize,
) -> Budgeted {
    let existing_ids: HashSet<&str> = list.iter().map(|p| p.id.as_str()).collect();
    let existing_paths: HashSet<String> =
        list.iter().flat_map(|p| p.assets.iter()).chain(beneath).map(|e| e.path().to_lowercase()).collect();
    all.retain_mut(|(_, p)| {
        if existing_ids.contains(p.id.as_str()) {
            return false;
        }
        p.assets.retain(|e| !existing_paths.contains(&e.path().to_lowercase()));
        !p.assets.is_empty()
    });
    within_budget(all, list, beneath, heroes, budget)
}

/// Drop stock-prop patches whose id is already in `list` and any asset whose path is already in
/// `list`, `beneath`, or an earlier kept patch. Keeps patches with zero remaining assets so
/// visuals-only overrides (e.g. skin or particle stripping) still apply.
fn filter_stock_props(
    patches: Vec<SchemaPatch>,
    ward_split: usize,
    list: &[SchemaPatch],
    beneath: &[crate::vpk::Entry],
) -> (Vec<SchemaPatch>, usize, usize) {
    let mut existing_ids: HashSet<String> = list.iter().map(|p| p.id.clone()).collect();
    let mut existing_paths: HashSet<String> =
        list.iter().flat_map(|p| p.assets.iter()).chain(beneath).map(|e| e.path().to_lowercase()).collect();
    let mut out = Vec::with_capacity(patches.len());
    let (mut wards, mut couriers) = (0usize, 0usize);
    for (i, mut p) in patches.into_iter().enumerate() {
        if !existing_ids.insert(p.id.clone()) {
            continue;
        }
        p.assets.retain(|e| existing_paths.insert(e.path().to_lowercase()));
        if i < ward_split {
            wards += 1;
        } else {
            couriers += 1;
        }
        out.push(p);
    }
    (out, wards, couriers)
}

#[cfg(test)]
#[path = "schema_service_tests.rs"]
mod tests;
