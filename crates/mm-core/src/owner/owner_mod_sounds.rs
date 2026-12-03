//! A catalog sound mod heard before it goes in (catalog/mod_sounds.rs): the mod window asks for
//! the list of its sounds once the player clicks to hear them, and for one sound at a time as
//! each is played. Nothing is written to the game; the game's pak01 is only read, for the sounds
//! of a mod that brings none of its own and only points events at the game's.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::mod_sounds::{Opened, CATEGORIES};
use crate::owner::{arg, Owner, R};
use crate::owner_preview3d::pack;

/// The longest track of the catalog's music packs is under 20 MB.
const MOST_BYTES: usize = 64 << 20;

pub const CHANNELS: &[&str] = &["catalog:modSounds", "catalog:modSound"];

/// The mod open now, by its key; the list and its sounds are asked for one after the other.
/// Held only to look and to swap, never across a download, so the open mod's sounds keep
/// playing while another mod's archive comes.
static OPEN: Mutex<Option<(String, Arc<Opened>)>> = Mutex::new(None);

/// One unpacking into `mod-sounds` at a time: two would write the same folder.
static UNPACKING: Mutex<()> = Mutex::new(());

const FOLDER: &str = "mod-sounds";

fn held(key: &str) -> Option<Arc<Opened>> {
    let open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    open.as_ref().filter(|(k, _)| k == key).map(|(_, o)| o.clone())
}

/// Bytes the last mod heard keeps in the app's data; counted with the download cache.
pub fn folder_size(user_data: &std::path::Path) -> u64 {
    crate::installer_downloads::folder_size(&user_data.join(FOLDER))
}

/// Close the mod and take its VPKs away, as clearing the download cache does.
pub fn forget(user_data: &std::path::Path) {
    let _unpacking = UNPACKING.lock().unwrap_or_else(|e| e.into_inner());
    // its indexes hold the VPKs open, and Windows will not delete an open file
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_dir_all(user_data.join(FOLDER));
}

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn opened(o: &Owner, category: &str, file: &str) -> Result<Arc<Opened>, String> {
    if !CATEGORIES.contains(&category) {
        return Err(format!("no sounds for {category}"));
    }
    let key = format!("{category}/{file}");
    if let Some(open) = held(&key) {
        return Ok(open);
    }
    let _unpacking = UNPACKING.lock().unwrap_or_else(|e| e.into_inner());
    // another call may have opened it while this one waited
    if let Some(open) = held(&key) {
        return Ok(open);
    }
    let got = crate::owner_mods::download(o, category, file, file);
    // the download's bar is the install's, which only an install closes (owner_mod_look.rs)
    match &got {
        Ok(_) => o.progress(json!({ "type": "done", "label": file })),
        Err(e) => o.progress(json!({ "type": "error", "label": file, "message": e })),
    }
    let zip = got?;
    let root: PathBuf = o.core().user_data.join(FOLDER);
    // the folder is about to be replaced: a mod left open over it would read nothing, and a
    // failed unpacking must not leave the window hearing a half-written folder as the old mod
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let open = Arc::new(
        crate::mod_sounds::open(&zip, &root, &key)
            .map_err(|e| crate::i18n::t("Не удалось открыть архив мода: {0}", &[json!(e)]))?,
    );
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, open.clone()));
    Ok(open)
}

fn pak01(o: &Owner) -> Option<Arc<crate::vpk::Index>> {
    let game = o.core().game()?;
    crate::vpk_shared::shared_index(&game.join("dota").join("pak01_dir.vpk")).ok()
}

/// (category, file): `{sounds: [{path, game}]}`, or `{error}` when the archive did not come.
fn list(o: &Owner, args: &[Value]) -> Value {
    let (category, file) = (crate::js::string(&arg(args, 0)), crate::js::string(&arg(args, 1)));
    let open = match opened(o, &category, &file) {
        Ok(x) => x,
        Err(e) => {
            o.diag(&format!("mod sounds: {e}"));
            return json!({ "error": e });
        }
    };
    let own = open.sounds();
    // the game's index only for a mod that needs it: it is 90 MB to read the first time
    let named = if own.is_empty() { open.named_sounds() } else { vec![] };
    let ix = if named.is_empty() { None } else { pak01(o) };
    let sounds = crate::mod_sounds::listing(own, named, |p| ix.as_ref().is_some_and(|i| i.has(p)));
    json!({ "sounds": sounds })
}

/// (category, file, path): `{mime, seconds, silent, bytes}`, or `{error}`; `{error: "ADPCM"}` for
/// a sound in a format the page cannot play.
fn sound(o: &Owner, args: &[Value]) -> Value {
    let (category, file, path) =
        (crate::js::string(&arg(args, 0)), crate::js::string(&arg(args, 1)), crate::js::string(&arg(args, 2)));
    if !path.ends_with(".vsnd_c") {
        return json!({ "error": "not a sound" });
    }
    let bytes = match opened(o, &category, &file) {
        // the game's own copy only stands in for a mod that brings no sounds and names the game's:
        // for a mod that brings its own, the game's file at that path is the sound it replaces
        Ok(open) => match open.read(&path) {
            Some(b) => Some(b),
            None if open.sounds().is_empty() => pak01(o).and_then(|i| i.read(&path).ok().flatten()),
            None => None,
        },
        Err(e) => return json!({ "error": e }),
    };
    let Some(bytes) = bytes else {
        return json!({ "error": crate::i18n::t("Звука нет ни в моде, ни в папке игры", &[]) });
    };
    // a whole album in one file would be several copies of itself on its way to the page
    if bytes.len() > MOST_BYTES {
        return json!({ "error": crate::i18n::t("Звук слишком большой, чтобы его послушать здесь", &[]) });
    }
    match crate::vsnd::playable(&bytes) {
        Ok(p) => pack(
            o,
            json!({
                "mime": p.mime,
                "seconds": p.seconds,
                "silent": p.silent,
                "bytes": { "$b64": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &p.bytes) },
            }),
        ),
        Err(e) => {
            o.diag(&format!("mod sound {path}: {e}"));
            json!({ "error": e })
        }
    }
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    match channel {
        "catalog:modSounds" => list(o, args),
        "catalog:modSound" => sound(o, args),
        _ => Value::Null,
    }
}
