//! The catalog kept fresh behind the one on show: at the start when the kept copy is old, and while
//! the window is open whenever GitHub's own moved on (the core asks with the stamp it holds, so a day
//! with nothing new downloads nothing).
use std::time::Duration;

use gpui::Context;
use serde_json::Value;

use crate::Shell;

const ASK_EVERY: Duration = Duration::from_secs(10 * 60);
/// A kept copy older than this is fetched again behind the list, in ms.
const KEPT_FOR: f64 = 30. * 60. * 1000.;

/// How a catalog is fetched: with the loading screen, or behind the one on show, which then stays
/// when nothing newer comes. `Told` says so when it did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    Shown,
    Behind,
    Told,
}

/// Whether the answer is a catalog just fetched, not the kept one again (`stale` says why it is old).
pub fn came(v: &Value) -> bool {
    v["mods"].is_object() && v["stale"].is_null()
}

/// Whether the copy just shown is to be fetched again: old, and not already the answer of a fetch.
pub fn is_old(v: &Value, now: f64) -> bool {
    v["stale"].is_null() && now - v["fetchedAt"].as_f64().unwrap_or(0.) > KEPT_FOR
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64)
}

impl Shell {
    /// Asks every ten minutes whether the catalog moved on, for as long as the window is there.
    pub fn watch_catalog(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(ASK_EVERY).await;
            let asked = this.update(cx, |this, cx| {
                if this.off("catalog").is_some() || this.switches.required.is_some() {
                    return;
                }
                this.call("catalog:changed", vec![], cx, |this, r, cx| {
                    if r.is_ok_and(|v| v["changed"] == true) {
                        this.fetch_catalog(true, How::Told, cx);
                    }
                })
            });
            if asked.is_err() {
                break;
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_catalog_just_fetched_takes_the_place_of_the_one_on_show() {
        assert!(came(&json!({ "mods": {}, "fetchedAt": 5 })));
        assert!(!came(&json!({ "mods": {}, "fetchedAt": 5, "stale": "HTTP 503" })));
        assert!(!came(&json!({ "error": "offline" })));
    }

    #[test]
    fn a_copy_older_than_half_an_hour_is_fetched_again() {
        let now = 10. * KEPT_FOR;
        assert!(is_old(&json!({ "mods": {}, "fetchedAt": now - KEPT_FOR - 1. }), now));
        assert!(!is_old(&json!({ "mods": {}, "fetchedAt": now - KEPT_FOR + 1. }), now));
        // no date at all is a copy from an old version
        assert!(is_old(&json!({ "mods": {}, "fetchedAt": null }), now));
        // the fetch was just tried and failed: not again at once
        assert!(!is_old(&json!({ "mods": {}, "fetchedAt": 1, "stale": "offline" }), now));
    }

    /// The core had the question and the window never asked it: a kept catalog then never changed.
    #[test]
    fn the_window_asks_from_its_start() {
        let main = include_str!("main.rs");
        assert!(main.contains("me.watch_catalog(cx);"));
        assert!(main.contains("catalog_watch::is_old(&v, catalog_watch::now_ms())"));
    }
}
