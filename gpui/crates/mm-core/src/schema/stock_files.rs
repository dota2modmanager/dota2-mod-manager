//! The game's default cosmetics on every hero without the item table: files alone, for the picks'
//! pak (item_files_service.rs). Each paid item keeps its line in the game's table, so the game still
//! loads its own paths; those paths get the default's files instead. Its models and model swaps
//! become the default model they replace, its particle swaps the default particle, its snapshots the
//! default snapshot, and the effects it adds become an empty particle. Paths a default item or any
//! item's `asset` uses are the game's own and are never written: a paid item's effect that is also
//! the default's (Terrorblade's sword glow) stays, and the shared null particle is not touched.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use regex::bytes::Regex;

use crate::item_builder_everyone::{everyone_wears_by_hero, over_worn, stock_on_everyone, SchemaPatch};
use crate::item_builder_everyone_budget::within_budget;
use crate::stock_props::{stock_couriers, stock_wards};
use crate::item_builder_slots::{is_persona_item, item_heroes};
use crate::kv::latin1;
use crate::schema::{items_of, SchemaItem};
use crate::vpk::{entry_at, Bytes, Entry};

/// The effect put where a paid item adds one of its own.
const EMPTY_PARTICLE: &str = "particles/dev/empty_particle.vpcf_c";

/// What `stock_files` made, with counts for the log.
#[derive(Default)]
pub struct StockFiles {
    pub entries: Vec<Entry>,
    pub models: usize,
    pub effects_off: usize,
    pub effects_swapped: usize,
}

/// The last answer, and what it was made from.
type Kept = Option<(String, Arc<StockFiles>)>;
static KEPT: Mutex<Kept> = Mutex::new(None);
/// One more for every asking: an answer nobody asked for since goes.
static ASKED: AtomicU64 = AtomicU64::new(0);
const KEEP: std::time::Duration = std::time::Duration::from_secs(180);

/// [`stock_files`] for a player choosing one item after another: the files of a hundred heroes are
/// the same for each of those builds, thousands of reads all over the game's paks, slow on a hard
/// disk. They are over a hundred megabytes, so they are kept only while the
/// choosing goes on. `game` tells the game's build and pak apart.
pub fn stock_files_kept(
    game: &str,
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    heroes: &[String],
    taken: &HashSet<String>,
) -> Result<StockFiles, String> {
    let made = kept_in(&KEPT, game, text, read, heroes, taken);
    let asked = ASKED.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new().name("stock-files-idle".into()).spawn(move || {
        std::thread::sleep(KEEP);
        if ASKED.load(Ordering::SeqCst) == asked {
            let_go();
        }
    });
    made
}

fn kept_in(
    place: &Mutex<Kept>,
    game: &str,
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    heroes: &[String],
    taken: &HashSet<String>,
) -> Result<StockFiles, String> {
    let key = format!("{game}|{}|{}", crc32fast::hash(text), heroes.join(","));
    let held = place.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|k| k.0 == key).map(|k| k.1.clone());
    let whole = match held {
        Some(whole) => whole,
        None => {
            // the old answer first: two of them do not fit well
            *place.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let made = Arc::new(stock_files(text, read, heroes, &HashSet::new())?);
            *place.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, made.clone()));
            made
        }
    };
    Ok(StockFiles {
        entries: whole.entries.iter().filter(|e| !taken.contains(&e.path().to_lowercase())).cloned().collect(),
        ..*whole
    })
}

/// The answer kept, let go.
pub fn let_go() {
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn modifier_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?is-u)"asset_modifier\d*"\s*\{([^{}]*)\}"#).unwrap())
}

fn field(block: &[u8], key: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?i-u)"([a-z_]+)"\s+"([^"]*)""#).unwrap());
    re.captures_iter(block)
        .find(|c| c[1].eq_ignore_ascii_case(key.as_bytes()))
        .map(|c| latin1(&c[2]).to_lowercase().replace('\\', "/"))
}

fn compiled(p: &str) -> String {
    if p.ends_with("_c") {
        p.to_string()
    } else {
        format!("{p}_c")
    }
}

/// The default look of every hero in `heroes` (short names) as files over the paid items' paths,
/// none of them in `taken` (lowercase paths the picks already fill).
pub fn stock_files(
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    heroes: &[String],
    taken: &HashSet<String>,
) -> Result<StockFiles, String> {
    if heroes.is_empty() {
        return Ok(StockFiles::default());
    }
    // the models: each paid item's model is the hero's default model of its slot
    let models = stock_on_everyone(text, read, heroes).map_err(|e| e.to_string())?;
    let wanted: HashSet<&str> = heroes.iter().map(String::as_str).collect();
    let dressed = |i: &SchemaItem| -> Result<bool, String> {
        let worn_by = item_heroes(text, i.start).map_err(|e| e.to_string())?;
        Ok(worn_by.iter().any(|h| wanted.contains(h.trim_start_matches("npc_dota_hero_"))))
    };
    laid_over(text, read, taken, models.into_iter().map(|(_, p)| p), &dressed, &|_| false)
}

/// The items `ids` the player wears in Dota laid over by what their hero has in those slots, `read`
/// giving the player's own files ahead of the game's. The effects of an item in `picked` stay: the
/// player's look has them itself.
pub fn worn_files(
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ids: &HashSet<String>,
    picked: &HashSet<String>,
    taken: &HashSet<String>,
) -> Result<Vec<Entry>, String> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let models = over_worn(text, &[], &[], read, ids).map_err(|e| e.to_string())?;
    let dressed = |i: &SchemaItem| Ok(ids.contains(&i.id) && !picked.contains(&i.id));
    Ok(laid_over(text, read, taken, models.into_iter(), &dressed, &|i| picked.contains(&i.id))?.entries)
}

/// Everybody's item of the player's heroes laid over by the player's own look, `mine` its files:
/// with the heroes `order` names as far as `budget` goes, and who did not fit.
pub fn everyone_files(
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    mine: &[Entry],
    order: &[String],
    picked: &HashSet<String>,
    budget: usize,
) -> Result<(Vec<Entry>, Vec<String>), String> {
    if order.is_empty() {
        return Ok((vec![], vec![]));
    }
    let all = everyone_wears_by_hero(text, &[], mine, read, Some(order)).map_err(|e| e.to_string())?;
    let kept = within_budget(all, &[], mine, order, budget);
    let ids: HashSet<String> = kept.patches.iter().map(|p| p.id.clone()).collect();
    let taken: HashSet<String> = mine.iter().map(|e| e.path().to_lowercase()).collect();
    let dressed = |i: &SchemaItem| Ok(ids.contains(&i.id) && !picked.contains(&i.id));
    let made =
        laid_over(text, read, &taken, kept.patches.into_iter(), &dressed, &|i| picked.contains(&i.id))?;
    Ok((made.entries, kept.left))
}

/// Everybody's ward and courier laid over by the game's default one, but for the paths `taken`.
pub fn prop_files(
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    wards: bool,
    couriers: bool,
    taken: &HashSet<String>,
) -> Result<Vec<Entry>, String> {
    let mut all = if wards { stock_wards(text, read).map_err(|e| e.to_string())? } else { vec![] };
    if couriers {
        all.extend(stock_couriers(text, read).map_err(|e| e.to_string())?);
    }
    let ids: HashSet<String> = all.iter().map(|p| p.id.clone()).collect();
    let dressed = |i: &SchemaItem| Ok(ids.contains(&i.id));
    Ok(laid_over(text, read, taken, all.into_iter(), &dressed, &|i| i.baseitem)?.entries)
}

/// The files of `models`, and those that turn off or swap back the effects of the items `dressed`
/// names. The paths the game's default items use are its own, and so are those of `kept`.
fn laid_over(
    text: &[u8],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    taken: &HashSet<String>,
    models: impl Iterator<Item = SchemaPatch>,
    dressed: &dyn Fn(&SchemaItem) -> Result<bool, String>,
    kept: &dyn Fn(&SchemaItem) -> bool,
) -> Result<StockFiles, String> {
    let mut out = StockFiles::default();
    let mut seen: HashSet<String> = taken.clone();
    for a in models.flat_map(|p| p.assets) {
        if seen.insert(a.path().to_lowercase()) {
            out.models += 1;
            out.entries.push(a);
        }
    }
    let items = items_of(text).map_err(|e| e.to_string())?;
    let re = modifier_re();
    // the game's own paths: what the default items create, and what any item swaps away from
    let mut own: HashSet<String> = HashSet::new();
    for i in items.iter() {
        for c in re.captures_iter(&text[i.start..i.end]) {
            if let Some(a) = field(&c[1], "asset") {
                own.insert(compiled(&a));
            }
            if i.prefab == "default_item" || kept(i) {
                if let Some(m) = field(&c[1], "modifier") {
                    own.insert(compiled(&m));
                }
            }
        }
    }
    let Some(empty) = read(EMPTY_PARTICLE).map(Bytes::from) else {
        return Ok(out);
    };
    let mut copies: HashMap<String, Option<Bytes>> = HashMap::new();
    let mut copy = |path: &str| -> Option<Bytes> {
        copies.entry(path.to_string()).or_insert_with(|| read(path).map(Bytes::from)).clone()
    };
    for item in items.iter() {
        if item.prefab == "default_item" || item.prefab == "bundle" || is_persona_item(item) {
            continue;
        }
        if !dressed(item)? {
            continue;
        }
        for c in re.captures_iter(&text[item.start..item.end]) {
            let b = &c[1];
            let (Some(ty), Some(m)) = (field(b, "type"), field(b, "modifier")) else { continue };
            let to = compiled(&m);
            if own.contains(&to) || seen.contains(&to) {
                continue;
            }
            let from = field(b, "asset").map(|a| compiled(&a));
            let data = match ty.as_str() {
                "particle_create" if m.starts_with("particles/econ/") => {
                    out.effects_off += 1;
                    Some(empty.clone())
                }
                "particle" if m.starts_with("particles/econ/") || m.starts_with("particles/units/heroes/") => {
                    out.effects_swapped += 1;
                    Some(from.as_deref().and_then(&mut copy).unwrap_or_else(|| empty.clone()))
                }
                "particle_snapshot" if m.starts_with("particles/models/items/") => {
                    from.as_deref().and_then(&mut copy).inspect(|_| out.effects_swapped += 1)
                }
                "model" | "entity_model" | "hero_model_change" if m.starts_with("models/items/") => {
                    from.as_deref().and_then(&mut copy).inspect(|_| out.models += 1)
                }
                _ => None,
            };
            if let Some(data) = data {
                seen.insert(to.clone());
                out.entries.push(Entry { data, ..entry_at(&to, crate::vpk::empty()) });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "stock_files_tests.rs"]
mod tests;
