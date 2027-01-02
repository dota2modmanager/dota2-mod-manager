//! The skill (skills/dota2-modding) tells an assistant which commands to type. It goes out with this
//! program, so what it names has to be here.

use std::fs;
use std::path::{Path, PathBuf};

fn skill() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills")
}

fn pages(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pages(&path, into);
        } else if path.extension().is_some_and(|e| e == "md") {
            into.push(path);
        }
    }
}

/// The program's code without its tests: the names of its commands and options are strings in it.
fn code() -> String {
    let files = fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap();
    let files = files.map(|f| f.unwrap().path()).filter(|p| p.is_file() && !p.to_string_lossy().ends_with("tests.rs"));
    files.map(|p| fs::read_to_string(p).unwrap()).collect()
}

/// The command lines of a page: `modkit ...` in backquotes or on a line of a fenced block.
fn lines(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, part) in text.split("```").enumerate() {
        if i % 2 == 1 {
            let joined = part.replace("\\\r\n", " ").replace("\\\n", " ");
            let calls = joined.lines().filter_map(|l| l.find("modkit ").map(|at| l[at..].to_string()));
            found.extend(calls.map(|l| l.split(" #").next().unwrap_or_default().to_string()));
        } else {
            let spans = part.split('`').skip(1).step_by(2).filter(|s| s.starts_with("modkit "));
            found.extend(spans.map(|s| s.replace(['\r', '\n'], " ")));
        }
    }
    found
}

fn word(s: &str) -> &str {
    s.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).next().unwrap_or_default()
}

#[test]
fn every_command_and_option_the_skill_names_is_in_the_program() {
    let code = code();
    let commands = &code[code.find("let answer = match name").unwrap()..];
    let commands = &commands[..commands.find("other =>").unwrap()];
    let (mut files, mut seen, mut wrong) = (Vec::new(), 0, Vec::new());
    pages(&skill(), &mut files);
    for file in &files {
        for line in lines(&fs::read_to_string(file).unwrap()) {
            let mut words = line.split_whitespace().skip(1);
            let name = word(words.next().unwrap_or_default());
            if name.is_empty() {
                continue; // `modkit <command>`
            }
            seen += 1;
            if name != "help" && !commands.contains(&format!("\"{name}\"")) {
                wrong.push(format!("{}: no command {name}: {line}", file.display()));
            }
            for option in words.filter_map(|w| w.trim_start_matches(['[', '(']).strip_prefix("--")).map(word) {
                if !code.contains(&format!("\"{option}\"")) && !code.contains(&format!("\"--{option}\"")) {
                    wrong.push(format!("{}: no option --{option}: {line}", file.display()));
                }
            }
        }
    }
    assert!(seen > 50, "only {seen} commands found in {} pages", files.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_skill_s_links_lead_somewhere() {
    let mut files = Vec::new();
    pages(&skill(), &mut files);
    let mut wrong = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap();
        for link in text.split("](").skip(1).filter_map(|l| l.split(')').next()) {
            let path = link.split('#').next().unwrap_or_default();
            if !path.is_empty() && !path.contains("://") && !file.parent().unwrap().join(path).exists() {
                wrong.push(format!("{}: {link}", file.display()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_skill_asks_for_this_version_of_the_program() {
    let setup = fs::read_to_string(skill().join("dota2-modding/SETUP.md")).unwrap();
    let asked: Vec<&str> = setup.split("modkit-v").skip(1).map(|v| v.split(['/', ' ', ')']).next().unwrap()).collect();
    assert!(!asked.is_empty() && asked.iter().all(|v| *v == env!("CARGO_PKG_VERSION")), "{asked:?}");
    let plugin: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(skill().join(".claude-plugin/plugin.json")).unwrap()).unwrap();
    assert_eq!(plugin["version"], env!("CARGO_PKG_VERSION"));
}
