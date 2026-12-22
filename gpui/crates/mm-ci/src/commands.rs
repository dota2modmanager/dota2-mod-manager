use std::io::{BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use mm_core::{beta, catalog_signature, hero_names, remote_config, toolchain, vpk, vpk_analyze};
use serde_json::{json, Map, Value};

/// What a mod's archive says about it: the fingerprint, its paths, and whose mod it is.
fn read_vpk(path: &Path) -> Result<Value, String> {
    let buf = std::fs::read(path).map_err(|e| e.to_string())?;
    let fp = vpk::fingerprint_vpk(&buf).map_err(|e| e.to_string())?;
    let paths = vpk::list_paths(&buf).map_err(|e| e.to_string())?;
    let analysis = vpk_analyze::analyze_vpk_paths(&paths);
    let subjects: Vec<Value> = vpk_analyze::subject_heroes(&analysis)
        .into_iter()
        .map(|h| json!({ "id": h.id, "name": h.name, "slots": h.slots, "models": h.models }))
        .collect();
    Ok(json!({ "fp": fp, "paths": paths, "kind": analysis.kind, "subjects": subjects }))
}

/// A mod of loose files (cursors, fonts). The name is the one it is installed under, which the
/// file holding its bytes need not have.
fn read_loose(request: &str) -> Result<Value, String> {
    let request: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let list = request["files"].as_array().ok_or("no list of files")?;
    let mut files = Vec::with_capacity(list.len());
    for f in list {
        let (Some(name), Some(path)) = (f["name"].as_str(), f["path"].as_str()) else {
            return Err("a file without a name and a path".into());
        };
        files.push((name.to_string(), std::fs::read(path).map_err(|e| e.to_string())?));
    }
    let borrowed: Vec<(String, &[u8])> = files.iter().map(|(n, d)| (n.clone(), d.as_slice())).collect();
    Ok(json!({ "fp": vpk::fingerprint_files(&borrowed) }))
}

/// One answer a line, flushed as it is made: the caller keeps the process and asks while it
/// downloads. A file that cannot be read answers with `error` and the rest go on.
pub fn fingerprint(input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), String> {
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }
        let loose = line.starts_with('{');
        let read =
            catch_unwind(AssertUnwindSafe(|| if loose { read_loose(&line) } else { read_vpk(Path::new(&line)) }))
                .unwrap_or_else(|_| Err("the archive could not be read".into()));
        let mut answer = Map::new();
        if !loose {
            answer.insert("path".into(), json!(line));
        }
        match read {
            Ok(Value::Object(fields)) => answer.extend(fields),
            Ok(_) => {}
            Err(e) => {
                answer.insert("error".into(), json!(e));
            }
        }
        writeln!(out, "{}", Value::Object(answer)).and_then(|()| out.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn vpk_paths(file: &Path) -> Result<Value, String> {
    let say = |e: vpk::VpkError| format!("{}: {e}", file.display());
    let index = vpk::read_index_file(file).map_err(say)?;
    Ok(json!(vpk::list_paths(&index).map_err(say)?))
}

/// Asked by id rather than handed the tables, so that the folding of spellings stays here.
pub fn hero_names(input: &str) -> Value {
    let mut all = Map::new();
    for id in input.lines().filter(|l| !l.is_empty()) {
        all.insert(
            id.into(),
            json!({ "canon": hero_names::canonical(id), "name": hero_names::display_name(id), "key": hero_names::key(id) }),
        );
    }
    Value::Object(all)
}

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

/// The app's own rules for the signed config, for tools/rollback.mjs. Signing stays with the
/// caller: no private key comes here, only a signature to check against a public one.
pub fn config_check(request: &Value) -> Result<Value, String> {
    let mut answer = Map::new();
    answer.insert(
        "constants".into(),
        json!({
            "switchable": remote_config::SWITCHABLE,
            "blocksSince": remote_config::BLOCKS_SINCE,
            "maxTesters": remote_config::MAX_TESTERS,
            "maxMirrors": remote_config::MAX_MIRRORS,
            "publicKey": remote_config::CONFIG_PUBLIC_KEY,
        }),
    );
    let pair = |v: &Value| match (v[0].as_str(), v[1].as_str()) {
        (Some(a), Some(b)) => Ok((a.to_string(), b.to_string())),
        _ => Err("a pair of strings was expected".to_string()),
    };
    if let Some(v) = request.get("cmp") {
        let (a, b) = pair(v)?;
        answer.insert("cmp".into(), json!(remote_config::cmp_version(&a, &b)));
    }
    if let Some(v) = request.get("normalize") {
        answer.insert("normalize".into(), remote_config::normalize(v));
    }
    if let Some(v) = request.get("idHash") {
        let (id, salt) = pair(v)?;
        answer.insert("idHash".into(), json!(beta::id_hash(&id, &salt)));
    }
    if let Some(v) = request.get("verify") {
        let (Some(data), Some(sig), Some(key)) = (v["data"].as_str(), v["sig"].as_str(), v["key"].as_str()) else {
            return Err("verify needs data (base64), sig and key".into());
        };
        let ok = catalog_signature::verify(&mm_core::js::base64_decode(data), sig, key);
        answer.insert("verify".into(), json!(ok));
    }
    Ok(Value::Object(answer))
}
