//! Rules ported from `test/config-files.test.js`: signed remote configs, notices, presets and
//! keeping private signing keys out of the repository.

use serde_json::Value;

use super::{is_ymd, Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "config/signed-lf",
            run: signed_lf,
        },
        Rule {
            id: "config/notices-until",
            run: notices_until,
        },
        Rule {
            id: "config/presets-shape",
            run: presets_shape,
        },
        Rule {
            id: "config/sig-beside-file",
            run: sig_beside_file,
        },
        Rule {
            id: "config/no-private-keys",
            run: no_private_keys,
        },
    ]
}

fn signed_lf(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "config/signed-lf";
    let mut out = Vec::new();
    for file in ["config/app.json", "config/presets.json"] {
        let sig_file = format!("{file}.sig");
        match repo.read_bytes(&sig_file) {
            Ok(bytes) if bytes.len() <= 80 => out.push(Problem::new(
                ID,
                &sig_file,
                format!("signature is too short ({} bytes); re-sign {file}", bytes.len()),
            )),
            Ok(_) => {}
            Err(e) => out.push(Problem::new(ID, &sig_file, e)),
        }
        match repo.read_bytes(file) {
            Ok(bytes) if bytes.contains(&0x0d) => out.push(Problem::new(
                ID,
                file,
                "has CRLF line endings; convert to LF and re-sign",
            )),
            Ok(_) => {}
            Err(e) => out.push(Problem::new(ID, file, e)),
        }
    }
    out
}

fn notices_until(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "config/notices-until";
    let raw = match repo.read_text("config/app.json") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "config/app.json", e)],
    };
    let val: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return vec![Problem::new(ID, "config/app.json", format!("invalid JSON: {e}"))],
    };
    let mut out = Vec::new();
    if let Some(notices) = val.get("notices").and_then(Value::as_array) {
        for n in notices {
            let until = n.get("until").and_then(Value::as_str).unwrap_or("");
            if !is_ymd(until) {
                let id = n.get("id").and_then(Value::as_str).unwrap_or("<unnamed>");
                out.push(Problem::new(
                    ID,
                    "config/app.json",
                    format!("notice \"{id}\" has no valid YYYY-MM-DD `until` date"),
                ));
            }
        }
    }
    out
}

fn is_slug(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

fn truthy_str(v: Option<&Value>) -> bool {
    v.is_some_and(mm_core::js::truthy)
}

fn presets_shape(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "config/presets-shape";
    let raw = match repo.read_text("config/presets.json") {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, "config/presets.json", e)],
    };
    let val: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return vec![Problem::new(ID, "config/presets.json", format!("invalid JSON: {e}"))],
    };
    let mut out = Vec::new();
    if val.get("version").and_then(Value::as_u64) != Some(1) {
        out.push(Problem::new(ID, "config/presets.json", "expected `version` to be 1"));
    }
    let Some(presets) = val.get("presets").and_then(Value::as_array) else {
        out.push(Problem::new(ID, "config/presets.json", "missing `presets` array"));
        return out;
    };
    for p in presets {
        let id = p.get("id").and_then(Value::as_str).unwrap_or("");
        let about = p.get("about");
        let mods = p.get("mods").and_then(Value::as_array);
        let ok = is_slug(id)
            && truthy_str(p.get("ru"))
            && truthy_str(p.get("en"))
            && truthy_str(about.and_then(|a| a.get("ru")))
            && truthy_str(about.and_then(|a| a.get("en")))
            && mods.is_some_and(|list| {
                !list.is_empty()
                    && list
                        .iter()
                        .all(|m| truthy_str(m.get("category")) && truthy_str(m.get("name")))
            });
        if !ok {
            out.push(Problem::new(
                ID,
                "config/presets.json",
                format!(
                    "preset \"{id}\" must have slug id, ru/en titles, about.ru/about.en and non-empty mods with category and name"
                ),
            ));
        }
    }
    out
}

fn sig_beside_file(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "config/sig-beside-file";
    const FILE: &str = "gpui/crates/mm-core/src/catalog/remote_config.rs";
    let text = match repo.read_lf(FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, FILE, e)],
    };
    let mut out = Vec::new();
    if !text.contains(
        r#"CONFIG_URL: &str = "https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/main/config/app.json""#,
    ) {
        out.push(Problem::new(
            ID,
            FILE,
            "CONFIG_URL no longer points at main/config/app.json",
        ));
    }
    if !text.contains(r#"fetch_text(&format!("{CONFIG_URL}.sig")"#) {
        out.push(Problem::new(
            ID,
            FILE,
            "signature is no longer fetched from {CONFIG_URL}.sig beside the file",
        ));
    }
    out
}

fn no_private_keys(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "config/no-private-keys";
    let mut out = Vec::new();
    for dir in ["", "config", "tools", "build", "gpui"] {
        let entries = match repo.list_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                let label = if dir.is_empty() { "." } else { dir };
                out.push(Problem::new(ID, label, e));
                continue;
            }
        };
        for entry in entries {
            if entry.is_dir || !(entry.name.ends_with(".pem") || entry.name.ends_with(".key")) {
                continue;
            }
            let rel = if dir.is_empty() {
                entry.name.clone()
            } else {
                format!("{dir}/{}", entry.name)
            };
            match repo.read_bytes(&rel) {
                Ok(bytes) if bytes.windows(b"PRIVATE KEY".len()).any(|w| w == b"PRIVATE KEY") => {
                    out.push(Problem::new(
                        ID,
                        rel,
                        "private key committed to the repository; remove and rotate it",
                    ));
                }
                Ok(_) => {}
                Err(e) => out.push(Problem::new(ID, rel, e)),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn sig() -> String {
        "A".repeat(88)
    }

    fn base_repo() -> MemRepo {
        MemRepo::new()
            .with_file(
                "config/app.json",
                "{\n  \"notices\": [{\"id\": \"n1\", \"until\": \"2027-01-01\"}]\n}\n",
            )
            .with_file("config/app.json.sig", sig())
            .with_file(
                "config/presets.json",
                "{\"version\":1,\"presets\":[{\"id\":\"p-1\",\"ru\":\"Р\",\"en\":\"E\",\"about\":{\"ru\":\"О\",\"en\":\"A\"},\"mods\":[{\"category\":\"heroes\",\"name\":\"Axe\"}]}]}\n",
            )
            .with_file("config/presets.json.sig", sig())
            .with_file(
                "gpui/crates/mm-core/src/catalog/remote_config.rs",
                "const CONFIG_URL: &str = \"https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/main/config/app.json\";\nfetch_text(&format!(\"{CONFIG_URL}.sig\"))\n",
            )
            .with_dir("tools")
            .with_dir("build")
    }

    #[test]
    fn signed_lf_catches_crlf_and_short_sig() {
        let mut repo = base_repo();
        assert!(signed_lf(&repo).is_empty());

        repo.set_file("config/app.json", "{\r\n}\r\n");
        repo.set_file("config/presets.json.sig", "short");
        assert_eq!(signed_lf(&repo).len(), 2);
    }

    #[test]
    fn notices_until_catches_missing_date() {
        let mut repo = base_repo();
        assert!(notices_until(&repo).is_empty());

        repo.set_file("config/app.json", r#"{"notices":[{"id":"open"}]}"#);
        let probs = notices_until(&repo);
        assert_eq!(probs.len(), 1);
        assert!(probs[0].message.contains("open"));
    }

    #[test]
    fn presets_shape_catches_missing_translation_or_wrong_version() {
        let mut repo = base_repo();
        assert!(presets_shape(&repo).is_empty());

        repo.set_file(
            "config/presets.json",
            r#"{"version":2,"presets":[{"id":"BAD","ru":"x","en":"","about":{"ru":"a"},"mods":[]}]}"#,
        );
        assert_eq!(presets_shape(&repo).len(), 2);
    }

    #[test]
    fn sig_beside_file_catches_detached_sig_url() {
        let mut repo = base_repo();
        assert!(sig_beside_file(&repo).is_empty());

        repo.set_file(
            "gpui/crates/mm-core/src/catalog/remote_config.rs",
            "const CONFIG_URL: &str = \"https://example.com/app.json\";\n",
        );
        assert_eq!(sig_beside_file(&repo).len(), 2);
    }

    #[test]
    fn no_private_keys_catches_committed_pem() {
        let mut repo = base_repo();
        assert!(no_private_keys(&repo).is_empty());

        repo.set_file(
            "config/signing.pem",
            "-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----\n",
        );
        let probs = no_private_keys(&repo);
        assert_eq!(probs.len(), 1);
        assert_eq!(probs[0].file, "config/signing.pem");
    }
}
