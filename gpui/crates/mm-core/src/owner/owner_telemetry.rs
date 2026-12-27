//! The owner's half of the usage statistics (app/telemetry.rs): what the window can ask about them,
//! the facts a ping is made from, and the daily send on a thread of its own.
//!
//! The window can see the exact ping that would go (`telemetry:preview`, Settings → Privacy) and
//! start the install over under a new id (`telemetry:newId`).

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Weak;
use std::time::Duration;

use serde_json::{json, Value};

use crate::owner::{Owner, R};
use crate::telemetry::{payload, Facts};

pub const CHANNELS: &[&str] = &["telemetry:preview", "telemetry:newId"];

/// The first ping waits for the start to settle; then the thread looks once an hour.
const FIRST_WAIT: Duration = Duration::from_secs(90);
const LOOK_EVERY: Duration = Duration::from_secs(3600);
const TIMEOUT_MS: u64 = 15_000;

pub fn handle(o: &Owner, channel: &str, _args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| {
        Ok(match channel {
            "telemetry:preview" => {
                let p = ping(o);
                json!({ "ping": p, "official": o.telemetry.official(), "on": on(o), "url": crate::telemetry::api() })
            }
            "telemetry:newId" => {
                let old = o.telemetry.id();
                let id = o.telemetry.new_identity();
                forget_remote(o, old);
                json!({ "ok": true, "id": id })
            }
            _ => Value::Null,
        })
    })
}

/// Switched on in Settings and not switched off by the remote config.
pub fn on(o: &Owner) -> bool {
    if !o.telemetry_on.load(Ordering::SeqCst) {
        return false;
    }
    let c = o.core();
    let lang = c.settings.get("uiLang").and_then(Value::as_str).unwrap_or("en").to_string();
    let off = c.remote.feature("telemetry", &lang).0;
    drop(c);
    // minSupported holds the network back as well
    !off && o.required().is_none()
}

pub fn facts(o: &Owner) -> Facts {
    let (settings, records, mods_file) = {
        let c = o.core();
        (c.settings.all(), c.library.list().to_vec(), c.catalog.cache_path("mods.json"))
    };
    let text = |k: &str| settings.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Facts {
        version: o.opts.app_version.clone(),
        os: crate::owner_support::platform(),
        lang: text("uiLang"),
        portable: crate::portable_update::portable_dir().is_some(),
        beta: o.opts.app_version.contains('-'),
        discord: settings.get("account").is_some_and(crate::js::truthy),
        records,
        mods_data: crate::download_stats::CatalogModsReader::new(&mods_file).read(),
    }
}

pub fn ping(o: &Owner) -> Value {
    payload(&o.telemetry.id(), &facts(o), &o.telemetry.usage())
}

/// One day's ping, if it is due and allowed; the counts it carried are taken off only once it is in.
pub fn send_if_due(o: &Owner) {
    let now = (o.opts.now)();
    if !o.telemetry.official() || !on(o) || !o.telemetry.due(now) {
        return;
    }
    o.telemetry.renew_if_old(now);
    let usage: BTreeMap<String, u64> = o.telemetry.usage();
    let body = payload(&o.telemetry.id(), &facts(o), &usage);
    let net = o.core().net.clone();
    let text = crate::js::stringify(&body, "");
    match net.direct(
        "POST",
        &crate::telemetry::api(),
        &[("Content-Type", "application/json")],
        Some(text.as_bytes()),
        TIMEOUT_MS,
    ) {
        Ok((status, _)) if (200..300).contains(&status) => o.telemetry.sent(now, &usage),
        Ok((status, _)) => {
            o.telemetry.not_sent(now);
            o.diag(&format!("stats: HTTP {status}"));
        }
        Err(e) => {
            o.telemetry.not_sent(now);
            o.diag(&format!("stats: {}", e.message));
        }
    }
}

/// The daily send, for as long as the owner lives.
pub fn start(owner: Weak<Owner>) {
    let Some(o) = owner.upgrade() else { return };
    if !o.telemetry.official() {
        return;
    }
    // the crashes since the last start, as a number (app/crash_log.rs): counted once each
    if o.telemetry_on.load(Ordering::SeqCst) {
        for _ in 0..crate::crash_log::count_new(&o.opts.user_data) {
            o.telemetry.count("crash:app");
        }
    }
    drop(o);
    let _ = crate::owner::core_watch::spawn_named("telemetry", move || {
        // a test run (MM_TELEMETRY_URL) does not wait for the start to settle
        std::thread::sleep(if crate::telemetry::pointed_elsewhere() { Duration::from_secs(5) } else { FIRST_WAIT });
        loop {
            let Some(o) = owner.upgrade() else { return };
            send_if_due(&o);
            drop(o);
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

/// Settings' switch changed: off drops what was counted here and asks the service to delete this
/// install's raw pings.
pub fn switched(o: &Owner, on: bool) {
    o.telemetry_on.store(on, Ordering::SeqCst);
    if !on {
        o.telemetry.forget_counts();
        forget_remote(o, o.telemetry.id());
    }
}

/// The service deletes the raw pings of an install number (`DELETE /ping/<id>`), in the background:
/// the window does not wait on the network for a switch. A build that never sends has none to delete.
fn forget_remote(o: &Owner, id: String) {
    if !o.telemetry.official() || !crate::telemetry::valid_id(&id) || o.feature_off("telemetry") {
        return;
    }
    let net = o.core().net.clone();
    let url = format!("{}/{id}", crate::telemetry::api());
    let log = o.log.clone();
    let _ = crate::owner::core_watch::spawn_named("telemetry-forget", move || {
        let line = match net.direct("DELETE", &url, &[], None, TIMEOUT_MS) {
            Ok((status, _)) => format!("stats: asked to forget this install's pings: HTTP {status}"),
            Err(e) => format!("stats: could not ask to forget this install's pings: {}", e.message),
        };
        log.push(&line);
    });
}
