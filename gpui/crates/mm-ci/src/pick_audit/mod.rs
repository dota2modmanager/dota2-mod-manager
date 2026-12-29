//! pick-audit: every pick the item builder offers, built as the app builds it and checked for what
//! the game will draw. Read only for the game: the paks are written into a folder of the audit's own.
//!
//!   pick-audit
//!   pick-audit --hero earthshaker,axe --mode files
//!   pick-audit --item 34379 --keep --out <dir>
//!
//!   --game <dir>     the game folder (default: the one in the app's settings)
//!   --hero a,b       only these heroes (as the builder names them: earthshaker, wisp)
//!   --item 1,2       only these items (an arcana of a combination goes in anyway)
//!   --mode m         files, table or both (default both): the pak of the language folder, which
//!                    is all of a build in safe mode, or the item table's pak
//!   --no-combos      without the arcanas built with each item over their base
//!   --sets           whole sets in place of single items: each alone, and with each arcana of its hero
//!   --out <dir>      where report.md, report.json and picks.txt go (default: a new temporary folder);
//!                    tools/live/dota/shoot.py films the lines of picks.txt in the game
//!   --keep           keep every build's paks in <out>/paks, for a look in a viewer
//!   --limit n        the first n picks only, for a quick run
//!   --jobs n         share the picks out over n threads
//!
//! For each pick: the model at its stock path is its own, or an arcana base's that is the same part;
//! every model in the pak names materials, meshes and files a pak has; and without the table, the
//! material set of its style and the arcana level's body group are in its files. The report ranks
//! the kinds of failure by how many picks they break and how badly.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use indexmap::IndexMap;
use mm_core::item_builder_assets::{compiled_asset_path, hero_model_path};
use mm_core::item_builder_refits::{pick_models, refits_of};
use mm_core::schema_build::{Built, TableBuild};
use mm_core::vpk::{self, Entry, Index};
use mm_core::{data, item_builder_sets, item_builder_slots, item_builder_styles, item_files, item_skin, js, kv, schema};
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::bases::base_paths;
use crate::game::{index_of, latin1, resolve, write_file, RUN};
use crate::modkit::parts::{parse_args, Opts};
use crate::Out;

mod checks;
mod facts;
mod picks;
mod report;
#[cfg(test)]
mod tests;

use checks::{judge_animations, judge_arcana_group, judge_own_path, judge_skin, unresolved, OwnPath};
use facts::{model_facts, ModelFacts};
use picks::{audit_picks, audit_sets, AuditPick, Offer, Pick};
use report::{Failed, Finding};

type Facts = Arc<ModelFacts>;

/// What every build is checked against, read once: the game's paks, the item table, each hero's
/// stock paths, and the facts of each model seen, by its bytes.
struct Context<'a> {
    text: &'a [u8],
    game: Arc<Index>,
    core: Option<Index>,
    /// each hero's stock items' models, and its body: the paths the game loads whatever the table says
    stock: HashMap<String, Vec<String>>,
    seen: Mutex<HashMap<[u8; 20], Facts>>,
}

impl<'a> Context<'a> {
    fn new(text: &'a [u8], game: Arc<Index>, core: Option<Index>) -> Result<Context<'a>, String> {
        let say = |e: kv::KvError| e.to_string();
        let mut stock: HashMap<String, Vec<String>> = HashMap::new();
        for i in schema::list_items(text).map_err(say)?.iter().filter(|i| i.prefab == "default_item" && !i.model.is_empty()) {
            for hero in item_builder_slots::item_heroes(text, i.start).map_err(say)? {
                let model = compiled_asset_path(&i.model);
                let all = stock.entry(hero).or_default();
                if !all.contains(&model) {
                    all.push(model);
                }
            }
        }
        let mut ctx = Context { text, game, core, stock: HashMap::new(), seen: Mutex::default() };
        for (hero, all) in &mut stock {
            // a hero without a script has no body to name
            if let Some(body) = ctx.body_path(hero).filter(|b| !all.contains(b)) {
                all.push(body);
            }
        }
        ctx.stock = stock;
        Ok(ctx)
    }
    fn body_path(&self, hero: &str) -> Option<String> {
        hero_model_path(&|p| self.of_game(p), hero).ok().map(|m| compiled_asset_path(&m))
    }
    fn of_game(&self, p: &str) -> Option<Vec<u8>> {
        self.game.read(p).ok().flatten()
    }
    fn facts(&self, buf: Option<impl AsRef<[u8]>>) -> Option<Facts> {
        let buf = buf?;
        let key: [u8; 20] = Sha1::digest(buf.as_ref()).into();
        if let Some(f) = self.seen.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Some(f.clone());
        }
        let made = Arc::new(model_facts(buf.as_ref()));
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).insert(key, made.clone());
        Some(made)
    }
}

/// The arcana level an item's visuals give in a style.
pub fn arcana_level(visuals: &[u8], style: u64) -> Result<i64, kv::KvError> {
    let mut level = 0.0f64;
    let mut blocks = Vec::new();
    kv::each_child(visuals, kv::block_bounds(visuals, 0)?, |c| {
        let key = latin1(c.key).to_lowercase();
        if c.is_block() && key.strip_prefix("asset_modifier").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) {
            blocks.push(c);
        }
        true
    })?;
    for block in blocks {
        let mut fields: HashMap<String, String> = HashMap::new();
        kv::each_child(visuals, block.block_body()?, |f| {
            if let Some(v) = f.value {
                fields.insert(latin1(f.key).to_lowercase(), latin1(v));
            }
            true
        })?;
        let number = |key: &str| fields.get(key).map(|v| js::to_number(&Value::from(v.as_str())));
        let worn = number("style").is_none_or(|at| at == style as f64);
        if worn && fields.get("type").is_some_and(|t| t.eq_ignore_ascii_case("arcana_level")) {
            level = level.max(number("level").filter(|l| l.is_finite()).unwrap_or(0.0));
        }
    }
    Ok(level as i64)
}

/// What a pick wears: its model in its style, its material set, and the arcana level it gives.
struct Wears {
    model: Option<String>,
    skin: u64,
    level: i64,
    heroes: Vec<String>,
}

fn wears(text: &[u8], pick: &Pick) -> Result<Option<Wears>, kv::KvError> {
    let Some((start, _)) = schema::find_item(text, &pick.item, None)? else { return Ok(None) };
    let visuals = mm_core::item_visuals(text, start)?.unwrap_or_else(|| b"\"visuals\"\r\n{\r\n}".to_vec());
    let (styled, model, _) = item_builder_styles::with_style(&visuals, pick.style)?;
    let own = || -> Result<String, kv::KvError> {
        let fields = schema::item_fields(text, start)?;
        Ok(fields.into_iter().rfind(|(k, _)| k == "model_player").map(|(_, v)| v).unwrap_or_default())
    };
    let model = match model.map(|m| latin1(&m)).filter(|m| !m.is_empty()) {
        Some(m) => m,
        None => own()?,
    };
    // an item with a model names its own set apart from the one it paints the hero's body in
    let skin = if model.is_empty() { item_skin::worn_skin(&styled, 0, None)? } else { item_skin::own_skin(&styled)? };
    Ok(Some(Wears {
        model: (!model.is_empty()).then(|| compiled_asset_path(&model)),
        skin,
        level: arcana_level(&styled, pick.style)?,
        heroes: item_builder_slots::item_heroes(text, start)?,
    }))
}

/// The table's pak as the app lays it: the first file of a path wins, every pick's ahead of the bases'.
pub fn table_entries<'a>(assets: impl IntoIterator<Item = &'a [Entry]>, beneath: &'a [Entry]) -> Vec<Entry> {
    let mut seen = HashSet::new();
    let all = assets.into_iter().chain([beneath]).flatten();
    all.filter(|e| seen.insert(e.path().to_lowercase())).cloned().collect()
}

/// A pak a mode wrote, read back from the audit's folder, and what of the picks it left out.
struct MadePak {
    pak: Index,
    left: Vec<item_files::LeftBehind>,
}

/// The pak the game would get of a build in one mode: `files`, the default, "safe mode", is the
/// picks' pak in the language folder; `table` the item table's, every pick's files ahead of the
/// bases'. The settings that add more (the stock look, pedestals, everybody's look) stay off.
fn make_pak(ctx: &Context, built: &Built, mode: &str, dir: &Path) -> Result<MadePak, String> {
    let (entries, left) = if mode == "files" {
        let made = item_files::item_files(&built.list, &built.beneath, &|p| ctx.of_game(p), Some(&built.files_shared))?;
        (made.entries, made.left)
    } else {
        (table_entries(built.list.iter().map(|p| p.assets.as_deref().unwrap_or(&[])), &built.beneath), vec![])
    };
    let file = dir.join(mode).join("pak01_dir.vpk");
    write_file(&file, &vpk::build(&entries))?;
    Ok(MadePak { pak: Index::open(&file).map_err(|e| e.to_string())?, left })
}

/// The failures of one build in one mode.
fn audit_build(ctx: &Context, pick: &AuditPick, built: &Built, logs: &[String], mode: &str, made: &MadePak) -> Result<Vec<Finding>, String> {
    let say = |e: kv::KvError| e.to_string();
    let mut out: Vec<Finding> = Vec::new();
    let mut fail = |kind: &'static str, path: &str, detail: String| {
        let f = Finding { kind, path: path.into(), detail };
        if !out.contains(&f) {
            out.push(f);
        }
    };
    let pak = &made.pak;
    let of_pak = |p: &str| pak.read(p).ok().flatten();
    let has = |p: &str| pak.has(p) || ctx.game.has(p) || ctx.core.as_ref().is_some_and(|c| c.has(p));
    let read_any = |p: &str| {
        of_pak(p).or_else(|| ctx.of_game(p)).or_else(|| ctx.core.as_ref().and_then(|c| c.read(p).ok().flatten()))
    };
    let base = |p: &str| {
        // the last of a path, as the app's own map of them keeps
        ctx.facts(built.beneath.iter().rfind(|e| e.path().eq_ignore_ascii_case(p)).map(|e| e.data.clone()))
    };
    let refs_of = |vmat: &str| ctx.facts(read_any(&format!("{vmat}_c"))).map(|f| f.refs.clone()).unwrap_or_default();
    let textures = |f: &ModelFacts| -> Vec<String> {
        f.materials.iter().flat_map(|m| refs_of(m)).filter(|r| r.ends_with(".vtex")).collect()
    };
    let mut models = IndexMap::new();
    for (i, p) in pick.picks.iter().enumerate() {
        if let Some(m) = pick_models(ctx.text, &p.item, &p.effects()).map_err(say)? {
            models.insert(i, m);
        }
    }
    let refits = refits_of(&models);
    let mut levels: Vec<(String, i64)> = Vec::new();

    for (i, p) in pick.picks.iter().enumerate() {
        let w = wears(ctx.text, p).map_err(say)?;
        for hero in w.iter().filter(|w| w.level > 0).flat_map(|w| &w.heroes) {
            let level = w.as_ref().map_or(0, |w| w.level);
            match levels.iter_mut().find(|(h, _)| h == hero) {
                Some((_, l)) => *l = (*l).max(level),
                None => levels.push((hero.clone(), level)),
            }
        }
        let name = p.name();
        let Some(patch) = built.list.iter().find(|b| b.source == name) else {
            let mark = format!("{name} left out of the build: ");
            let why = logs.iter().find_map(|l| l.split_once(&mark)).map(|(_, why)| why.to_string());
            fail("build-error", "", why.unwrap_or_else(|| "not in the build".into()));
            continue;
        };
        if mode == "files" && made.left.iter().any(|l| l.source == name && l.what.iter().any(|w| w == "its model")) {
            fail("unplaced", "", "its model has no stock path and did not go into the body (the window says so)".into());
        }
        // the arcana a pick is made with is checked where it is picked alone
        let (true, Some(own), Some(w)) = (i >= pick.from, &patch.own, &w) else { continue };
        let Some(model) = &w.model else { continue };
        let stock = ctx.facts(ctx.of_game(own));
        let refit = refits.get(&i).map(|m| compiled_asset_path(m));
        let want: Vec<Facts> = [Some(model.clone()), refit].into_iter().flatten().filter_map(|m| ctx.facts(ctx.of_game(&m))).collect();
        // the slot's own stock item picked for it, or an item whose model is the stock one
        let is_stock = |f: &Facts| !f.name.is_empty() && stock.as_ref().is_some_and(|s| s.name == f.name);
        if want.is_empty() || want.iter().any(is_stock) {
            continue;
        }
        let x = ctx.facts(of_pak(own));
        let body = w.heroes.iter().find_map(|h| base(&ctx.body_path(h)?));
        let there = base(own);
        let verdict = judge_own_path(&OwnPath {
            x: x.as_deref(),
            want: want.iter().map(|f| f.as_ref()).collect(),
            stock: stock.as_deref(),
            base: there.as_deref(),
            body: body.as_deref(),
            textures: &textures,
        });
        match (verdict, &x) {
            (Err((kind, detail)), _) => fail(kind, own, detail),
            (Ok("own"), Some(x)) if mode == "files" && w.skin > 0 => {
                // against the model worn there: a refit numbers its materials its own way
                let worn = want.iter().find(|f| f.name == x.name).unwrap_or(&want[0]);
                if let Err((kind, detail)) = judge_skin(x, worn, w.skin) {
                    fail(kind, own, detail);
                }
            }
            _ => {}
        }
    }

    // every model the pak carries names files that are there
    for p in pak.paths().filter(|p| p.ends_with(".vmdl_c")) {
        let Some(f) = ctx.facts(of_pak(p)) else { continue };
        let original = ctx.facts(ctx.of_game(&format!("{}_c", f.name))).or_else(|| ctx.facts(ctx.of_game(p)));
        for (kind, r) in unresolved(&f, &has, &|q| pak.has(q), &refs_of, original.as_deref()) {
            fail(kind, p, r);
        }
        // Tiny's bodies have no clips and name the stock model for them
        let borrows = of_pak(p).is_some_and(|m| !mm_core::model_loadout::included_models(&m).is_empty());
        let stock = if borrows { None } else { ctx.facts(ctx.of_game(p)) };
        if let Some(Err((kind, detail))) = stock.map(|stock| judge_animations(&f, &stock)) {
            fail(kind, p, detail);
        }
    }

    // without the table nothing sets an arcana's level: every model of its hero has to show it by default
    if mode == "files" {
        for (hero, level) in &levels {
            for p in ctx.stock.get(hero).into_iter().flatten() {
                let Some(f) = ctx.facts(of_pak(p).or_else(|| ctx.of_game(p))) else { continue };
                if let Err((kind, detail)) = judge_arcana_group(&f, *level) {
                    let whose = if pak.has(p) { "" } else { "the game's own file: " };
                    fail(kind, p, format!("{whose}{detail}"));
                }
            }
        }
    }
    Ok(out)
}

fn list(opts: &Opts, key: &str) -> Option<Vec<String>> {
    let all = |v: &str| v.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    opts.text(key).map(all)
}

/// Which commit a checkout is at, for the report.
fn commit() -> String {
    let said = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output();
    let said = said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if said.is_empty() { "?".into() } else { said }
}

/// Is `path` this folder or in it?
fn is_inside(path: &str, folder: &Path) -> bool {
    let slashed = |p: &str| format!("{}/", p.replace('\\', "/").trim_end_matches('/').to_lowercase());
    slashed(path).starts_with(&slashed(&resolve(&folder.to_string_lossy())))
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &["no-combos", "sets", "keep"]);
    let game = crate::game::game_folder(opts.text("game"))?;
    let modes: &[&'static str] = match opts.text("mode").unwrap_or("both") {
        "files" => &["files"],
        "table" => &["table"],
        "both" => &["files", "table"],
        _ => {
            mm_core::say!("usage: {RUN} pick-audit [--game \"<...>/dota 2 beta/game\"] [--hero a,b] [--item 1,2] [--mode files|table|both] [--no-combos] [--sets] [--out <dir>] [--keep] [--limit n] [--jobs n]");
            return Ok(2);
        }
    };
    let dir = match opts.text("out") {
        Some(dir) => PathBuf::from(resolve(dir)),
        None => std::env::temp_dir().join(format!("d2mm-pick-audit-{}", std::process::id())),
    };
    // the one rule that matters: nothing of this goes into the game's folder
    if is_inside(&dir.to_string_lossy(), Path::new(&game).parent().unwrap_or(Path::new(&game))) {
        mm_core::say!("refused: {} is inside the game's folder", dir.display());
        return Ok(2);
    }
    let paks = dir.join("paks");

    let say = |e: kv::KvError| e.to_string();
    let (text, stamp) = schema::read_game_schema(Path::new(&game))?;
    let index = index_of(&game)?;
    let core = Path::new(&game).join("core").join("pak01_dir.vpk");
    let core = if core.exists() { Some(Index::open(&core).map_err(|e| e.to_string())?) } else { None };
    let slots = item_builder_slots::item_slots(&text).map_err(say)?;
    let (heroes, items) = (list(&opts, "hero"), list(&opts, "item"));
    let offer = Offer {
        slots: &slots,
        bases: data::arcana_bases(),
        base_paths: &|id| base_paths(&index, id),
        stock_path: &|id| {
            let (start, _) = schema::find_item(&text, id, None).ok()??;
            let fields = schema::item_fields(&text, start).ok()?;
            fields.into_iter().rfind(|(k, _)| k == "model_player").map(|(_, m)| compiled_asset_path(&m))
        },
        hero: &|h| heroes.as_ref().is_none_or(|all| all.iter().any(|x| x == h)),
        item: &|id| items.as_ref().is_none_or(|all| all.iter().any(|x| x == id)),
        combos: !opts.has("no-combos"),
    };
    let mut all = match opts.has("sets") {
        true => audit_sets(&offer, &item_builder_sets::item_sets(&text, &slots).map_err(say)?),
        false => audit_picks(&offer),
    };
    if let Some(n) = opts.text("limit") {
        all.truncate(n.parse().map_err(|_| "--limit is a number")?);
    }
    let jobs = opts.text("jobs").and_then(|j| j.parse().ok()).filter(|j| *j > 0).unwrap_or(1usize);
    let ctx = Context::new(&text, index, core)?;
    let started = Instant::now();
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let results: Mutex<Vec<(usize, Failed)>> = Mutex::default();

    // a builder kept across picks, as the app keeps one: a pick built once is built once
    let work = |job: usize| {
        let mut table = TableBuild::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(pick) = all.get(at) else { return };
            let records: Vec<Value> = pick.picks.iter().map(Pick::record).collect();
            let mut logs = Vec::new();
            let to = if opts.has("keep") {
                let plain = |c: char| if c.is_ascii_alphanumeric() || "_.+-".contains(c) { c } else { '_' };
                paks.join(pick.key.chars().map(plain).collect::<String>())
            } else {
                paks.join(job.to_string())
            };
            let built = catch_unwind(AssertUnwindSafe(|| {
                table.build(&text, Path::new(&game), &records, &mut |_, _| {}, &mut |l| logs.push(l))
            }));
            let built = match built {
                Ok(built) => built,
                Err(_) => {
                    table = TableBuild::new();
                    Err("the build panicked".into())
                }
            };
            for mode in modes {
                let findings = match &built {
                    Err(e) => vec![Finding { kind: "build-error", path: String::new(), detail: e.clone() }],
                    Ok(built) => catch_unwind(AssertUnwindSafe(|| {
                        make_pak(&ctx, built, mode, &to).and_then(|made| audit_build(&ctx, pick, built, &logs, mode, &made))
                    }))
                    .unwrap_or_else(|_| Err("the check panicked".into()))
                    .unwrap_or_else(|e| vec![Finding { kind: "audit-error", path: String::new(), detail: e }]),
                };
                if !findings.is_empty() {
                    let failed = Failed { pick, mode, findings };
                    results.lock().unwrap_or_else(|e| e.into_inner()).push((at, failed));
                }
            }
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 50 == 0 || n == all.len() {
                let s = started.elapsed().as_secs_f64();
                let left = s / n as f64 * (all.len() - n) as f64;
                mm_core::say!("{n}/{} picks, {s:.0} s, ~{left:.0} s left", all.len());
            }
        }
    };
    std::thread::scope(|s| (0..jobs).for_each(|job| drop(s.spawn(move || work(job)))));

    if !opts.has("keep") {
        let _ = std::fs::remove_dir_all(&paks);
    }
    let mut results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results.sort_by_key(|(at, _)| *at);
    let results: Vec<Failed> = results.into_iter().map(|(_, r)| r).collect();
    let broken: HashSet<&str> = results.iter().map(|r| r.pick.key.as_str()).collect();
    let combos = all.iter().filter(|p| p.combo).count();
    let facts = [
        // what was built from: the game's table and this code
        format!("items_game {stamp}, app {}", commit()),
        format!(
            "{} picks built ({} alone or with their persona, {combos} with an arcana over its base), modes: {}",
            all.len(),
            all.len() - combos,
            modes.join(", ")
        ),
        format!("{} picks with at least one failure; {} s", broken.len(), started.elapsed().as_secs()),
    ];
    let ranked = report::rank_kinds(&results);
    write_file(&dir.join("report.md"), report::markdown(&ranked, &facts).as_bytes())?;
    // the failed ones first: a film that stops early has them
    let (bad, good): (Vec<&AuditPick>, Vec<&AuditPick>) = all.iter().partition(|p| broken.contains(p.key.as_str()));
    let lines: Vec<String> = bad.into_iter().chain(good).map(AuditPick::line).collect();
    write_file(&dir.join("picks.txt"), (lines.join("\n") + "\n").as_bytes())?;
    write_file(&dir.join("report.json"), js::stringify(&report::json(&ranked, &facts), " ").as_bytes())?;
    for f in &facts {
        tell!(out, "{f}");
    }
    for k in &ranked {
        tell!(
            out,
            "  {:>6}  {:<20} weight {}, {} heroes, {} causes",
            k.picks.len(),
            k.kind,
            k.weight,
            k.heroes.len(),
            k.causes.len()
        );
    }
    tell!(out, "report: {}", dir.join("report.md").display());
    Ok(0)
}
