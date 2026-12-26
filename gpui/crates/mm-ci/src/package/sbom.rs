//! CycloneDX 1.5 SBOM of the crates linked into `mm-gpui` across every release target
//! (`dota2-mod-manager.cdx.json`), at the versions `gpui/Cargo.lock` pins.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};

use indexmap::IndexMap;
use serde_json::{json, Map, Value};

use super::release::PackageJson;

pub const PROGRAM: &str = "mm-gpui";

/// What `release.yml` builds for.
pub const TARGETS: &[&str] = &[
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
];

#[derive(Debug, Clone)]
pub struct MetadataPackage {
    pub id: String,
    pub name: String,
    pub version: String,
    pub license: Option<String>,
    pub license_file: Option<String>,
    pub repository: Option<String>,
    pub source: Option<String>,
    pub authors: Vec<String>,
    pub manifest_path: String,
    pub is_proc_macro: bool,
}

#[derive(Debug, Clone)]
pub struct LinkedNode {
    pub pkg: MetadataPackage,
    pub deps: Vec<String>,
    pub root: bool,
}

fn non_empty_str(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn parse_package(v: &Value) -> Result<MetadataPackage, String> {
    let req = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(String::from)
            .ok_or_else(|| format!("cargo metadata package missing {k}"))
    };
    let is_proc_macro = v
        .get("targets")
        .and_then(Value::as_array)
        .is_some_and(|targets| {
            targets.iter().any(|t| {
                t.get("kind")
                    .and_then(Value::as_array)
                    .is_some_and(|kinds| kinds.iter().any(|k| k.as_str() == Some("proc-macro")))
            })
        });
    let authors = v
        .get("authors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Ok(MetadataPackage {
        id: req("id")?,
        name: req("name")?,
        version: req("version")?,
        license: non_empty_str(v, "license"),
        license_file: non_empty_str(v, "license_file"),
        repository: non_empty_str(v, "repository"),
        source: non_empty_str(v, "source"),
        authors,
        manifest_path: v
            .get("manifest_path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        is_proc_macro,
    })
}

/// The checksum of each registry package in `Cargo.lock`, by `"name@version"`.
pub fn lock_checksums(text: &str) -> HashMap<String, String> {
    let normalized = text.replace("\r\n", "\n");
    let mut sums = HashMap::new();
    for block in normalized.split("[[package]]").skip(1) {
        let field = |name: &str| -> Option<&str> {
            let prefix = format!("{name} = \"");
            block.lines().find_map(|line| {
                line.strip_prefix(&prefix)
                    .and_then(|rest| rest.strip_suffix('"'))
                    .filter(|val| !val.contains('"'))
            })
        };
        if let (Some(name), Some(version), Some(checksum)) =
            (field("name"), field("version"), field("checksum"))
        {
            sums.insert(format!("{name}@{version}"), checksum.to_string());
        }
    }
    sums
}

/// The packages linked into the program, out of one target's `cargo metadata`: each with the ids
/// it links.
pub fn linked(metadata: &Value) -> Result<IndexMap<String, LinkedNode>, String> {
    let pkgs_arr = metadata
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "cargo metadata missing packages".to_string())?;
    let mut packages: HashMap<String, MetadataPackage> = HashMap::with_capacity(pkgs_arr.len());
    for v in pkgs_arr {
        let p = parse_package(v)?;
        packages.insert(p.id.clone(), p);
    }

    let ws_members: Vec<&str> = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .ok_or_else(|| "cargo metadata missing workspace_members".to_string())?
        .iter()
        .filter_map(Value::as_str)
        .collect();

    let nodes_arr = metadata
        .get("resolve")
        .and_then(|r| r.get("nodes"))
        .and_then(Value::as_array)
        .ok_or_else(|| "cargo metadata missing resolve.nodes".to_string())?;
    let mut nodes: HashMap<&str, &Value> = HashMap::with_capacity(nodes_arr.len());
    for n in nodes_arr {
        if let Some(id) = n.get("id").and_then(Value::as_str) {
            nodes.insert(id, n);
        }
    }

    let root = packages
        .values()
        .find(|p| p.name == PROGRAM && ws_members.contains(&p.id.as_str()))
        .ok_or_else(|| format!("cargo metadata names no {PROGRAM}"))?;
    let root_id = root.id.clone();

    let mut found: IndexMap<String, LinkedNode> = IndexMap::new();
    let mut queue = vec![root_id.clone()];
    while let Some(id) = queue.pop() {
        if found.contains_key(&id) {
            continue;
        }
        let pkg = packages
            .get(&id)
            .ok_or_else(|| format!("cargo metadata missing package {id}"))?
            .clone();
        let node = nodes
            .get(id.as_str())
            .ok_or_else(|| format!("cargo metadata missing resolve node {id}"))?;
        let mut deps = Vec::new();
        if let Some(dep_arr) = node.get("deps").and_then(Value::as_array) {
            for dep in dep_arr {
                let Some(dep_pkg_id) = dep.get("pkg").and_then(Value::as_str) else {
                    continue;
                };
                let has_normal = dep
                    .get("dep_kinds")
                    .and_then(Value::as_array)
                    .is_some_and(|ks| ks.iter().any(|k| k.get("kind").is_some_and(Value::is_null)));
                if !has_normal {
                    continue;
                }
                let is_macro = packages.get(dep_pkg_id).is_some_and(|p| p.is_proc_macro);
                if !is_macro {
                    deps.push(dep_pkg_id.to_string());
                }
            }
        }
        for d in &deps {
            queue.push(d.clone());
        }
        let is_root = id == root_id;
        found.insert(id, LinkedNode { pkg, deps, root: is_root });
    }
    Ok(found)
}

fn ref_of(pkg: &MetadataPackage) -> String {
    format!("{}@{}", pkg.name, pkg.version)
}

/// Replace `/\s*\/\s*/g` with `" OR "` to match SPDX expressions from older crate manifests.
fn spdx_expression(license: &str) -> String {
    let mut out = String::with_capacity(license.len() + 8);
    let mut rest = license;
    while let Some(pos) = rest.find('/') {
        let before = rest[..pos].trim_end_matches(|c: char| c.is_whitespace());
        out.push_str(before);
        out.push_str(" OR ");
        rest = rest[pos + 1..].trim_start_matches(|c: char| c.is_whitespace());
    }
    out.push_str(rest);
    out
}

fn component(pkg: &MetadataPackage, targets: &[String], sums: &HashMap<String, String>) -> Value {
    let bom_ref = ref_of(pkg);
    let mut obj = Map::new();
    obj.insert("type".into(), json!("library"));
    obj.insert("bom-ref".into(), json!(bom_ref));
    obj.insert("name".into(), json!(pkg.name));
    obj.insert("version".into(), json!(pkg.version));
    obj.insert("scope".into(), json!("required"));
    if let Some(sum) = sums.get(&bom_ref) {
        obj.insert("hashes".into(), json!([{ "alg": "SHA-256", "content": sum }]));
    }
    if let Some(ref license) = pkg.license {
        obj.insert(
            "licenses".into(),
            json!([{ "expression": spdx_expression(license) }]),
        );
    }
    if pkg.source.is_some() {
        obj.insert(
            "purl".into(),
            json!(format!("pkg:cargo/{}@{}", pkg.name, pkg.version)),
        );
    }
    if let Some(ref repo) = pkg.repository {
        obj.insert(
            "externalReferences".into(),
            json!([{ "type": "vcs", "url": repo }]),
        );
    }
    let props: Vec<Value> = targets
        .iter()
        .map(|value| json!({ "name": "d2mm:target", "value": value }))
        .collect();
    obj.insert("properties".into(), Value::Array(props));
    Value::Object(obj)
}

/// Build the CycloneDX 1.5 document from per-target `cargo metadata` values.
pub fn sbom_doc(
    per_target: &[(&str, &Value)],
    sums: &HashMap<String, String>,
    pkg: &PackageJson,
    date_iso: &str,
    serial: &str,
) -> Result<Value, String> {
    let mut seen: BTreeMap<String, (MetadataPackage, Vec<String>)> = BTreeMap::new();
    let app = format!("{}@{}", pkg.name, pkg.version);
    let mut links: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    links.insert(app.clone(), BTreeSet::new());

    for &(target, metadata) in per_target {
        let found = linked(metadata)?;
        for node in found.values() {
            let r = if node.root { app.clone() } else { ref_of(&node.pkg) };
            let entry = links.entry(r.clone()).or_default();
            for dep_id in &node.deps {
                if let Some(dep_node) = found.get(dep_id) {
                    entry.insert(ref_of(&dep_node.pkg));
                }
            }
            if node.root {
                continue;
            }
            seen.entry(r)
                .or_insert_with(|| (node.pkg.clone(), Vec::new()))
                .1
                .push(target.to_string());
        }
    }

    let components: Vec<Value> = seen
        .values()
        .map(|(crate_pkg, targets)| component(crate_pkg, targets, sums))
        .collect();
    let dependencies: Vec<Value> = links
        .into_iter()
        .map(|(r, deps)| {
            let mut dep = Map::new();
            dep.insert("ref".into(), json!(r));
            dep.insert(
                "dependsOn".into(),
                Value::Array(deps.into_iter().map(Value::String).collect()),
            );
            Value::Object(dep)
        })
        .collect();

    let mut app_comp = Map::new();
    app_comp.insert("type".into(), json!("application"));
    app_comp.insert("bom-ref".into(), json!(app));
    app_comp.insert("name".into(), json!(pkg.name));
    app_comp.insert("version".into(), json!(pkg.version));
    app_comp.insert("description".into(), json!(pkg.description));
    app_comp.insert("licenses".into(), json!([{ "expression": pkg.license }]));
    app_comp.insert(
        "externalReferences".into(),
        json!([{ "type": "website", "url": pkg.homepage }]),
    );

    let mut meta = Map::new();
    meta.insert("timestamp".into(), json!(date_iso));
    meta.insert("component".into(), Value::Object(app_comp));

    let mut doc = Map::new();
    doc.insert(
        "$schema".into(),
        json!("http://cyclonedx.org/schema/bom-1.5.schema.json"),
    );
    doc.insert("bomFormat".into(), json!("CycloneDX"));
    doc.insert("specVersion".into(), json!("1.5"));
    doc.insert("serialNumber".into(), json!(format!("urn:uuid:{serial}")));
    doc.insert("version".into(), json!(1));
    doc.insert("metadata".into(), Value::Object(meta));
    doc.insert("components".into(), Value::Array(components));
    doc.insert("dependencies".into(), Value::Array(dependencies));
    Ok(Value::Object(doc))
}

/// Run `cargo metadata --locked --format-version 1 --filter-platform <target>` in `gpui_dir`.
pub fn cargo_metadata(gpui_dir: &Path, target: &str) -> Result<Value, String> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            target,
        ])
        .current_dir(gpui_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo metadata ({target}): {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata ({target}) exited with {}",
            output
                .status
                .code()
                .map_or_else(|| "signal".into(), |c| c.to_string())
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata JSON ({target}): {e}"))
}
