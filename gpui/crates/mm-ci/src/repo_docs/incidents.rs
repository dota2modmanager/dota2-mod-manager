//! Rebuilds the incident table in docs/incidents/README.md from the write-ups in docs/incidents/.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::dota_watch::cmp_ci;
use crate::sandbox::tree::repo_root;
use crate::Out;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incident {
    pub name: String,
    pub title: String,
    pub date: String,
    pub versions: String,
    pub fixed_in: String,
}

fn read_lf(path: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(raw.replace("\r\n", "\n"))
}

pub fn parse_incident(name: &str, text: &str) -> Result<Incident, String> {
    let norm = text.replace("\r\n", "\n");
    let mut fields: HashMap<String, String> = HashMap::new();

    const META_HEAD: &str = "| Field | Value |\n| --- | --- |";
    if let Some(head_pos) = norm.find(META_HEAD) {
        let rest = &norm[head_pos + META_HEAD.len()..];
        if let Some(end_pos) = rest.find("\n\n") {
            let block = rest[..end_pos].trim();
            for line in block.split('\n') {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() >= 3 {
                    let field = parts[1].trim();
                    let value = parts[2..parts.len() - 1].join("|").trim().to_string();
                    fields.insert(field.to_string(), value);
                }
            }
        }
    }

    let title = norm
        .lines()
        .find_map(|line| line.strip_prefix("# ").filter(|s| !s.is_empty()))
        .unwrap_or("")
        .to_string();

    let date = fields
        .get("Date")
        .cloned()
        .ok_or_else(|| format!("{name}: missing Date field"))?;

    Ok(Incident {
        name: name.to_string(),
        title,
        date,
        versions: fields.get("Versions").cloned().unwrap_or_default(),
        fixed_in: fields.get("Fixed in").cloned().unwrap_or_default(),
    })
}

pub fn build_table_from(files: &[(String, String)]) -> Result<String, String> {
    let mut sorted: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));

    let mut incidents: Vec<Incident> = Vec::with_capacity(sorted.len());
    for (name, text) in sorted {
        incidents.push(parse_incident(name, text)?);
    }
    incidents.sort_by(|a, b| cmp_ci(&a.date, &b.date));

    let mut lines = vec![
        "| Found | Incident | Versions | Fixed in |".to_string(),
        "| --- | --- | --- | --- |".to_string(),
    ];
    for incident in incidents {
        lines.push(format!(
            "| {} | [{}]({}) | {} | {} |",
            incident.date, incident.title, incident.name, incident.versions, incident.fixed_in
        ));
    }
    Ok(lines.join("\n"))
}

/// The README with its table rebuilt from the write-ups. A README where the table cannot be found
/// is refused: handed back unchanged, it would still equal what a check compares it with, and the
/// index would quietly stop following the folder.
pub fn build_from(readme_text: &str, files: &[(String, String)]) -> Result<String, String> {
    const TABLE_HEAD: &str =
        "| Found | Incident | Versions | Fixed in |\n| --- | --- | --- | --- |\n";
    const AFTER_TABLE: &str = "\n## Writing one";

    let norm = readme_text.replace("\r\n", "\n");
    let table_start = norm.find(TABLE_HEAD).ok_or_else(|| {
        "docs/incidents/README.md: no incident table before \"## Writing one\"".to_string()
    })?;
    let body_start = table_start + TABLE_HEAD.len();
    let rel_end = norm[body_start..].find(AFTER_TABLE).ok_or_else(|| {
        "docs/incidents/README.md: no incident table before \"## Writing one\"".to_string()
    })?;
    let table_end = body_start + rel_end;

    let table = build_table_from(files)?;
    // The slice ends before the blank line that separates the table from the heading, so put it back.
    Ok(format!(
        "{}{table}\n{}",
        &norm[..table_start],
        &norm[table_end..]
    ))
}

pub fn build(readme_text: &str, dir: &Path) -> Result<String, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") && name != "README.md" {
            let text = read_lf(&dir.join(&name))?;
            files.push((name, text));
        }
    }
    build_from(readme_text, &files)
}

pub fn run_in(root: &Path, args: &[String], out: Out, err: Out) -> Result<u8, String> {
    let check = args.iter().any(|a| a == "--check");
    let dir = root.join("docs").join("incidents");
    let readme = dir.join("README.md");
    let actual = read_lf(&readme)?;
    let expected = build(&actual, &dir)?;

    if check {
        if actual == expected {
            tell!(out, "docs/incidents/README.md is current");
            return Ok(0);
        }
        writeln!(
            err,
            "docs/incidents/README.md is out of date. Run: npm run docs"
        )
        .map_err(|e| e.to_string())?;
        return Ok(1);
    }

    fs::write(&readme, expected).map_err(|e| format!("{}: {e}", readme.display()))?;
    tell!(out, "wrote docs/incidents/README.md");
    Ok(0)
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let root = repo_root()?;
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    run_in(&root, args, out, &mut err)
}
