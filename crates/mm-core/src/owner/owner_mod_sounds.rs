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

pub const CHANNELS: &[&str] = &["catalog:modSounds", "catalog:modSound"];

/// The mod open now, by its key; the list and its sounds are asked for one after the other.
static OPEN: Mutex<Option<(String, Arc<Opened>)>> = Mutex::new(None);

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn opened(o: &Owner, category: &str, file: &str) -> Result<Arc<Opened>, String> {
    if !CATEGORIES.contains(&category) {
        return Err(format!("no sounds for {category}"));
    }
    let key = format!("{category}/{file}");
    let mut held = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, open)) = held.as_ref().filter(|(k, _)| *k == key) {
        return Ok(open.clone());
    }
    let got = crate::owner_mods::download(o, category, file, file);
    // the download's bar is the install's, which only an install closes (owner_mod_look.rs)
    match &got {
        Ok(_) => o.progress(json!({ "type": "done", "label": file })),
        Err(e) => o.progress(json!({ "type": "error", "label": file, "message": e })),
    }
    let zip = got?;
    let root: PathBuf = o.core().user_data.join("mod-sounds");
    let open = Arc::new(
        crate::mod_sounds::open(&zip, &root, &key)
            .map_err(|e| crate::i18n::t("Не удалось открыть архив мода: {0}", &[json!(e)]))?,
    );
    *held = Some((key, open.clone()));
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
        Ok(open) => open.read(&path).or_else(|| pak01(o).and_then(|i| i.read(&path).ok().flatten())),
        Err(e) => return json!({ "error": e }),
    };
    let Some(bytes) = bytes else {
        return json!({ "error": crate::i18n::t("Звука нет ни в моде, ни в папке игры", &[]) });
    };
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
