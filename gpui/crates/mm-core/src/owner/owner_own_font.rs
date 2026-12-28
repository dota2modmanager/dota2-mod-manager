//! The window for the game's text in a font of the user's own (looks/own_font.rs).

use serde_json::{Value, json};

use crate::own_font::OwnFont;
use crate::owner::{Core, Owner, R, arg};

pub const CHANNELS: &[&str] = &["font:state", "font:set"];

pub fn handle(o: &Owner, channel: &str, args: &[Value]) -> Option<R> {
    CHANNELS.contains(&channel).then(|| Ok(answer(o, channel, args)))
}

fn answer(o: &Owner, channel: &str, args: &[Value]) -> Value {
    if channel == "font:state" {
        let (svc, lib) = {
            let c = o.core();
            (OwnFont::new(&c.user_data), c.library.clone())
        };
        let mut out = svc.state(&lib);
        out["ok"] = Value::Bool(true);
        return out;
    }
    if let Some(stop) = o.blocked("install") {
        return stop;
    }
    let bytes = match crate::owner::bytes_of(&arg(args, 2)) {
        Ok(b) => b,
        Err(e) => return json!({ "error": e }),
    };
    let (part, file) = (crate::js::string(&arg(args, 0)), arg(args, 1));
    let mut lines = Vec::new();
    let r = {
        let mut c = o.core();
        let svc = OwnFont::new(&c.user_data);
        let Core { installer, library, .. } = &mut *c;
        let font = bytes.as_deref().map(|b| (file.as_str().unwrap_or(""), b));
        svc.set(installer, library, &part, font, &mut |m| lines.push(m))
    };
    for l in lines {
        o.diag(&l);
    }
    match r {
        Ok(record) => json!({ "ok": true, "record": record }),
        Err(e) => json!({ "error": e }),
    }
}
