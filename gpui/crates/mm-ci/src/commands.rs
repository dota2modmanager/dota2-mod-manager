use mm_core::toolchain;
use serde_json::{json, Value};

pub fn toolchain_pins() -> Value {
    let mut all = Vec::new();
    for (name, builds) in toolchain::built_in_pins() {
        for (build, pin) in builds {
            all.push(json!({
                "name": name,
                "build": build,
                "pin": { "version": pin.version, "url": pin.url, "sha256": pin.sha256, "bytes": pin.bytes },
                "fallback": toolchain::fallback_name(&name, &pin.version, &build),
            }));
        }
    }
    Value::Array(all)
}
