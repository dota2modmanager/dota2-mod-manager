//! The profile page's own numbers (app/usage_stats.rs): what was counted on this machine, and the
//! one place the other channels hand an event to be counted.
//!
//! The account part of the page (who is signed in, the role, likes, follows, published presets)
//! comes through the channels that already carry it; this file adds only what never leaves the PC.

use serde_json::Value;

use crate::owner::{Owner, R};
use crate::usage_stats::{self, Event};

pub const CHANNELS: &[&str] = &["profile:stats", "profile:submissions"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| answer(o, channel, args))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> R {
    match channel {
        "profile:stats" => {
            let dir = o.core().user_data.clone();
            Ok(usage_stats::snapshot(&dir))
        }
        // the author's submissions to the catalog (catalog/submissions.rs), asked of GitHub off the lock
        "profile:submissions" => {
            let author = crate::js::string(&crate::owner::arg(args, 0));
            let net = o.core().net.clone();
            Ok(match crate::submissions::fetch(&net, &author, (o.opts.now)()) {
                Ok(items) => serde_json::json!({ "ok": true, "items": items }),
                Err(e) => serde_json::json!({ "error": e }),
            })
        }
        other => Err(format!("no handler for {other}")),
    }
}

/// Count one event. Called after the action it counts has worked; a count that cannot be written
/// is noted in the log and the action's answer stays as it was.
pub fn count(o: &Owner, event: Event) {
    let dir = o.core().user_data.clone();
    if let Err(e) = usage_stats::record(&dir, (o.opts.now)(), event) {
        o.diag(&format!("usage stats: {e}"));
    }
}

/// Dota started from Play: every mod that is on now.
pub fn count_launch(o: &Owner) {
    let on = usage_stats::enabled_mods(o.core().library.list());
    count(o, Event::Launched { on });
}
