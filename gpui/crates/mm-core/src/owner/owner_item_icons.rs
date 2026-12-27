//! The window for the items' icons of the user's own (looks/item_icons.rs): what there is and what
//! is on, one item's icon set or put back, and all of them put back.

use serde_json::{Map, Value, json};

use crate::item_icons::ItemIcons;
use crate::owner::{Core, Owner, R, arg};

pub const CHANNELS: &[&str] = &["itemicons:state", "itemicons:set", "itemicons:clear"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    if channel == "itemicons:state" {
        let (svc, lib) = {
            let c = o.core();
            (ItemIcons::new(&c.user_data, c.game()), c.library.clone())
        };
        // two text tables of megabytes are read here: not under the core
        return match svc.state(&lib, crate::i18n::lang().code()) {
            Ok(Value::Object(m)) => {
                let mut out = Map::new();
                out.insert("ok".into(), Value::Bool(true));
                out.extend(m);
                Value::Object(out)
            }
            Ok(_) => json!({ "ok": true }),
            Err(e) => json!({ "error": e }),
        };
    }
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let png = match crate::owner::bytes_of(&arg(args, 2)) {
        Ok(b) => b,
        Err(e) => return json!({ "error": e }),
    };
    let mut lines = Vec::new();
    let r = {
        let mut c = o.core();
        let svc = ItemIcons::new(&c.user_data, c.game());
        let Core { installer, library, .. } = &mut *c;
        let mut log = |m| lines.push(m);
        let r = if channel == "itemicons:clear" {
            svc.clear(installer, library, &mut log)
        } else {
            let (item, from) = (crate::js::string(&arg(args, 0)), arg(args, 1));
            svc.set(installer, library, (&item, from.as_str(), png.as_deref()), &mut log)
        };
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
