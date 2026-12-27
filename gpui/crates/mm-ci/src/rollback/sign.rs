//! Describing, serializing and Ed25519-signing `config/app.json`.

use std::collections::HashSet;

use ed25519_dalek::{Signer, SigningKey};
use mm_core::{catalog_signature, js, remote_config};
use serde_json::{Map, Value};

use super::logic::{readme, str_field};
use crate::bases::base64_of;

/// What the file is doing today, one line each.
pub fn describe(config: &Value, today: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(min) = config.get("minSupported").and_then(Value::as_object) {
        let version = min.get("version").and_then(Value::as_str).unwrap_or("");
        if !version.is_empty() {
            let until = min.get("until").and_then(Value::as_str).unwrap_or("");
            let state = if !until.is_empty() && until < today { "expired " } else { "require " };
            let suffix = if until.is_empty() { String::new() } else { format!(" (until {until})") };
            let note = [min.get("en").and_then(Value::as_str).unwrap_or(""), min.get("ru").and_then(Value::as_str).unwrap_or("")]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or("");
            lines.push(format!("{state}        >= {version}{suffix}: {note}"));
        }
    }
    if let Some(features) = config.get("features").and_then(Value::as_object) {
        for (name, f) in features {
            if f.get("off") == Some(&Value::Bool(true)) {
                let note = [str_field(f, "en"), str_field(f, "ru")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
                lines.push(format!("OFF EVERYWHERE  {name}: {note}"));
            }
        }
    }
    let mut block_ids = HashSet::new();
    if let Some(blocks) = config.get("blocks").and_then(Value::as_array) {
        for b in blocks {
            let id = str_field(b, "id");
            block_ids.insert(id.to_string());
            let min_v = str_field(b, "minVersion");
            let max_v = str_field(b, "maxVersion");
            let range = if min_v == max_v { min_v.to_string() } else { format!("{min_v}-{max_v}") };
            let until = str_field(b, "until");
            let state = if !until.is_empty() && until < today { "expired " } else { "blocked " };
            lines.push(format!("{state}        {} in {range} until {until}  ({id})", str_field(b, "feature")));
        }
    }
    if let Some(notices) = config.get("notices").and_then(Value::as_array) {
        for n in notices {
            let id = str_field(n, "id");
            if block_ids.contains(id) {
                continue;
            }
            let until = str_field(n, "until");
            let state = if !until.is_empty() && until < today { "expired " } else { "notice  " };
            let until_label = if until.is_empty() { "no end" } else { until };
            lines.push(format!("{state}        {id} until {until_label}"));
        }
    }
    if let Some(mirrors) = config.get("mirrors").and_then(Value::as_array) {
        for m in mirrors {
            lines.push(format!("mirror          {}: {}", str_field(m, "id"), str_field(m, "base")));
        }
    }
    if let Some(issues) = config.get("issues").and_then(Value::as_array) {
        for i in issues {
            let until = str_field(i, "until");
            let revoked = i.get("revoked").is_some_and(js::truthy);
            let state = if !until.is_empty() && until < today {
                "expired "
            } else if revoked {
                "revoked "
            } else {
                "issue   "
            };
            let suffix = if until.is_empty() { String::new() } else { format!(" (until {until})") };
            lines.push(format!(
                "{state}        {} / {}: {}{suffix}",
                str_field(i, "cat"),
                str_field(i, "mod"),
                str_field(i, "en")
            ));
        }
    }
    let testers = config
        .get("beta")
        .and_then(|b| b.get("ids"))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if testers > 0 {
        lines.push(format!("beta            {testers} account(s) offered the unreleased build"));
    }
    if lines.is_empty() {
        vec!["nothing is switched off and nobody is told anything".into()]
    } else {
        lines
    }
}

/// Put the current `_readme` first while keeping every other key in the order it was read.
pub fn with_readme(config: &Value) -> Value {
    let mut out = Map::new();
    out.insert("_readme".into(), Value::String(readme()));
    if let Some(obj) = config.as_object() {
        for (k, v) in obj {
            if k != "_readme" {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// The bytes to commit: `JSON.stringify(config, null, 2)` + LF, because the signature is over what
/// git publishes.
pub fn serialize(config: &Value) -> String {
    format!("{}\n", js::stringify(config, "  "))
}

/// Parse an Ed25519 private key from PKCS#8 PEM (v1 or v2, RFC 8410). Never includes key content
/// in the returned error.
pub fn parse_private_key(pem: &str) -> Result<SigningKey, String> {
    const ERR: &str = "CATALOG_KEY is not an Ed25519 private key in PKCS#8 PEM";
    let mut inside = false;
    let mut closed = false;
    let mut body = String::new();
    for raw_line in pem.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line == "-----BEGIN PRIVATE KEY-----" {
            if inside || closed {
                return Err(ERR.into());
            }
            inside = true;
            continue;
        }
        if line == "-----END PRIVATE KEY-----" {
            if !inside {
                return Err(ERR.into());
            }
            inside = false;
            closed = true;
            continue;
        }
        if inside && !line.is_empty() {
            if !line.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
                return Err(ERR.into());
            }
            body.push_str(line);
        }
    }
    if !closed || body.is_empty() || !body.len().is_multiple_of(4) {
        return Err(ERR.into());
    }
    let der = js::base64_decode(&body);
    // SEQUENCE { version (0 or 1), AlgorithmIdentifier (Ed25519 OID 1.3.101.112), PrivateKey }
    let inner = match der.as_slice() {
        [0x30, len, rest @ ..] if usize::from(*len) < 0x80 && rest.len() == usize::from(*len) => rest,
        [0x30, 0x81, len, rest @ ..] if rest.len() == usize::from(*len) => rest,
        _ => return Err(ERR.into()),
    };
    const ALG_AND_KEY: [u8; 11] = [0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
    let after_ver = match inner {
        [0x02, 0x01, 0x00 | 0x01, rest @ ..] => rest,
        _ => return Err(ERR.into()),
    };
    let rest = after_ver.strip_prefix(&ALG_AND_KEY).ok_or(ERR)?;
    let seed: [u8; 32] = rest.get(..32).and_then(|s| s.try_into().ok()).ok_or(ERR)?;
    if rest.len() > 32 && !matches!(rest.get(32), Some(0xa0 | 0x81)) {
        return Err(ERR.into());
    }
    Ok(SigningKey::from_bytes(&seed))
}

/// Sign `bytes` and verify against the pinned public key before anything is written.
pub fn sign_for(bytes: &[u8], private_pem: &str, pinned: Option<&str>) -> Result<String, String> {
    let pinned = pinned.unwrap_or(remote_config::CONFIG_PUBLIC_KEY);
    let signer = parse_private_key(private_pem)?;
    let sig = base64_of(&signer.sign(bytes).to_bytes());
    if !catalog_signature::configured(pinned) || !catalog_signature::verify(bytes, &sig, pinned) {
        return Err(
            "this key is not the one the app pins (CONFIG_PUBLIC_KEY in gpui/crates/mm-core/src/catalog/remote_config.rs): \
             every copy would ignore what it signed"
                .into(),
        );
    }
    Ok(format!("{sig}\n"))
}
