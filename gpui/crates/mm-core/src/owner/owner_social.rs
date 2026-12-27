//! Likes on catalog mods and follows of their authors (catalog/social.rs), for the window.
//!
//! Every call reaches the service off the lock: the lock is held only to copy the service's
//! address out of the remote config and the client out of Core.

use std::sync::Mutex;

use serde_json::{json, Value};

use crate::owner::{arg, Owner, R};

pub const CHANNELS: &[&str] = &["social:state", "social:mark"];

/// The variable that points the account service at another address, for testing.
pub const CLOUD_API_VAR: &str = "MM_CLOUD_API";

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| answer(o, channel, args))
}

/// The address an environment variable names for a test, when it names an acceptable one
/// (social::accept_base: https, or http on this machine). One it does not accept is ignored,
/// and said once in the log.
pub fn env_base(o: &Owner, var: &'static str) -> Option<String> {
    static SAID: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let raw = std::env::var(var).ok().filter(|v| !v.trim().is_empty())?;
    let base = crate::social::accept_base(&raw);
    if base.is_none() {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if !said.contains(&var) {
            said.push(var);
            o.diag(&format!("{var} ignored: expected https, or http on 127.0.0.1, [::1] or localhost"));
        }
    }
    base
}

/// The service's address when the config names one (or the test variable does), and the client.
pub fn service(o: &Owner) -> (Option<String>, std::sync::Arc<crate::social::Social>) {
    let forced = env_base(o, CLOUD_API_VAR);
    let c = o.core();
    (forced.or_else(|| c.remote.cloud_api()), c.social.clone())
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> R {
    let (api, social) = service(o);
    match channel {
        "social:state" => {
            if let Some(api) = api.as_deref() {
                fill_account(o, api, &social);
            }
            Ok(social.snapshot(api.as_deref(), crate::js::truthy(&arg(args, 0))))
        }
        "social:mark" => {
            // follows share the channel with likes and are switched on their own
            if arg(args, 0).as_str() == Some("follow") {
                if let Some(note) = o.remote.off("follows", None, crate::owner::note_lang_now()) {
                    return Ok(crate::owner::off_answer(note));
                }
            }
            let Some(api) = api else {
                return Ok(json!({ "error": crate::i18n::t("Лайки пока выключены", &[]) }));
            };
            let kind =
                crate::social::Kind::parse(arg(args, 0).as_str().unwrap_or("")).ok_or("expected like or follow")?;
            let name = crate::js::string(&arg(args, 1));
            let on = arg(args, 2) == Value::Bool(true);
            Ok(social.mark(&api, kind, &name, on).unwrap_or_else(|e| json!({ "error": e })))
        }
        other => Err(format!("no handler for {other}")),
    }
}

/// A session is kept but the settings hold no account (or one from before authors and handle were
/// kept): ask the service who it is, once per run.
fn fill_account(o: &Owner, api: &str, social: &crate::social::Social) {
    let current = o.core().settings.get("account").cloned();
    if !social.account_wanted(current.as_ref()) {
        return;
    }
    match social.fetch_account(api) {
        Ok(account) => {
            // the session may have been ended meanwhile: do not bring the account back
            if social.signed_in() {
                // the core's guard ends with this statement, before the log takes its own turn
                let saved = o.core().settings.set("account", account);
                if let Err(e) = saved {
                    o.diag(&format!("cloud account: {e}"));
                }
            }
        }
        Err(e) => o.diag(&format!("cloud account: {e}")),
    }
}
