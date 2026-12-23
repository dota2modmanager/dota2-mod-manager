//! The window for background music of the user's own (looks/own_music_service.rs): the songs on
//! now, a song kept for the build, and the build with Valve's compiler.

use serde_json::{json, Value};

use crate::own_music_service::OwnMusic;
use crate::owner::{arg, Core, Owner, R};

pub const CHANNELS: &[&str] = &["music:state", "music:keep", "music:install"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    match channel {
        "music:state" => {
            let c = o.core();
            let mut v = OwnMusic::state(&c.library);
            let store = OwnMusic::new(&c.user_data, c.game());
            for s in v["songs"].as_array_mut().into_iter().flatten().filter(|s| s.is_object()) {
                s["file"] = json!(store.file_of(s["id"].as_str().unwrap_or_default()));
            }
            v["ok"] = Value::Bool(true);
            v
        }
        "music:keep" => {
            let bytes = match crate::owner::bytes_of(&arg(args, 0)) {
                Ok(Some(b)) => b,
                Ok(None) => return json!({ "error": crate::i18n::t("Нужен MP3 или WAV", &[]) }),
                Err(e) => return json!({ "error": e }),
            };
            let c = o.core();
            let store = OwnMusic::new(&c.user_data, c.game());
            match store.keep(&bytes) {
                Ok(id) => json!({ "ok": true, "file": store.file_of(&id), "id": id }),
                Err(e) => json!({ "error": e }),
            }
        }
        "music:install" => {
            let songs = arg(args, 0).as_array().cloned().unwrap_or_default();
            let on = |i: usize| arg(args, i) == Value::Bool(true);
            let places = crate::own_music_service::Places { menu: on(1), game: on(2) };
            install(o, &songs, places, &mut crate::run_process::run_low)
        }
        _ => json!({ "error": "unknown channel" }),
    }
}

/// music:install, split so the compile runs with the core's lock let go: a build can take an hour,
/// and holding the lock across it froze every other channel (the window hung). The service, the
/// compiler and the keeper are taken under the lock, the songs compiled with nothing held, and the
/// result installed under the lock again over the record as it is then. `run_low` is the compile's
/// process runner; a test passes a blocking one.
pub fn install(
    o: &Owner,
    songs: &[Value],
    places: crate::own_music_service::Places,
    run_low: crate::wine::RunProcess,
) -> Value {
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let mut lines = Vec::new();
    // prepare under the lock: owned values the compile needs, then the guard is let go
    let (svc, rc, k) = {
        let c = o.core();
        (OwnMusic::new(&c.user_data, c.game()), crate::owner_compiler::compiler(&c), crate::owner_compiler::keeper(&c))
    };
    // the compile, with nothing held: the compiler writes its own scratch addon, never the library
    let mut compile =
        |job: &crate::resource_compiler::CompileJob| rc.compile_together(job, k.as_ref(), &mut *run_low, &mut |_| {});
    let built = svc.compile_songs(songs, places, &mut compile, &mut |m| lines.push(m));
    // install under the lock again: the record re-read as it is now
    let r = {
        let mut c = o.core();
        let r = built.and_then(|b| {
            let Core { installer, library, .. } = &mut *c;
            svc.install_built(installer, library, b, false, &mut |m| lines.push(m))
        });
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(&c);
        }
        r
    };
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
#[path = "owner_music_tests.rs"]
mod tests;
