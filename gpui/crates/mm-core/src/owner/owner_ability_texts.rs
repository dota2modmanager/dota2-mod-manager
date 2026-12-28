//! The window for the words of heroes' abilities in the player's own (looks/ability_texts.rs).

use serde_json::{Value, json};

use crate::ability_texts::AbilityTexts;
use crate::owner::{Core, Owner, R, arg};

pub const CHANNELS: &[&str] = &["abilitytexts:heroes", "abilitytexts:hero", "abilitytexts:set"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn ok(r: Result<Value, String>) -> Value {
    match r {
        Ok(mut v) => {
            v["ok"] = Value::Bool(true);
            v
        }
        Err(e) => json!({ "error": e }),
    }
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    let hero = crate::js::string(&arg(args, 0));
    if channel != "abilitytexts:set" {
        let c = o.core();
        let svc = AbilityTexts::new(c.game());
        return ok(if channel == "abilitytexts:hero" {
            svc.hero(&c.installer, &c.library, &hero)
        } else {
            svc.heroes(&c.library)
        });
    }
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let texts = arg(args, 1)
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| (crate::js::string(&x["token"]), x["text"].clone()))
        .collect();
    let mut lines = Vec::new();
    let r = {
        let mut c = o.core();
        let svc = AbilityTexts::new(c.game());
        let Core { installer, library, .. } = &mut *c;
        let r = svc.set(installer, library, &hero, &texts, &mut |m| lines.push(m));
        if r.is_ok() {
            crate::owner_packs::after_deploy_master(&c);
        }
        r
    };
    for l in lines {
        o.diag(&l);
    }
    ok(r.map(|record| json!({ "record": record })))
}
