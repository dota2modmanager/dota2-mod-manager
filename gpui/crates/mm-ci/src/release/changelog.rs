//! The shape of a release's section in CHANGELOG.md and CHANGELOG.ru.md (RELEASING.md, "Writing the
//! changelog"). The app's "What's new" window sizes each change by the heading it stands under, so a
//! section of another shape is shown wrong to everybody who updates.
//!
//! test/release-contract.test.js holds pull requests to it, `release-preflight` a tag.

use mm_core::js::{is_space, slice_utf16, trim};

use super::state::changelog_section;

/// The first version written this way; the sections before it stay as they were.
const SINCE: [f64; 3] = [6.0, 1.0, 0.0];
/// The headings, in the only order they may come in.
const HEADINGS: [(&str, [&str; 3]); 2] = [
    ("CHANGELOG.md", ["Highlights", "New", "Fixed"]),
    ("CHANGELOG.ru.md", ["Главное", "Новое", "Исправлено"]),
];
/// One large card and four small ones.
const MOST_HIGHLIGHTS: usize = 5;

pub fn held(version: &str) -> bool {
    let core = version.split('-').next().unwrap_or("");
    let v: Vec<f64> = core.split('.').map(|p| if trim(p).is_empty() { 0.0 } else { trim(p).parse().unwrap_or(f64::NAN) }).collect();
    match SINCE.iter().enumerate().find(|(i, n)| v.get(*i) != Some(*n)) {
        None => true,
        Some((i, n)) => v.get(i).is_some_and(|x| x > n),
    }
}

struct Group {
    title: String,
    items: Vec<String>,
}

/// The section's headings with their items, each item on one line.
fn groups_of(section: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut open = false;
    for line in section.split('\n') {
        let after = line.trim_start_matches('#');
        let hashes = line.len() - after.len();
        if (1..=6).contains(&hashes) && after.starts_with(is_space) {
            let title = if line.starts_with("### ") { trim(after) } else { trim(line) };
            groups.push(Group { title: title.into(), items: Vec::new() });
            open = false;
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if groups.is_empty() {
                groups.push(Group { title: String::new(), items: Vec::new() });
            }
            if let Some(group) = groups.last_mut() {
                group.items.push(trim(item).into());
                open = true;
            }
        } else if open && line.starts_with(is_space) && !trim(line).is_empty() {
            if let Some(item) = groups.last_mut().and_then(|g| g.items.last_mut()) {
                item.push(' ');
                item.push_str(trim(line));
            }
        } else {
            open = false;
        }
    }
    groups
}

/// `^\*\*([^*]+)\*\*(.*)$` of an item: the bold part and what follows.
fn bold(item: &str) -> Option<(&str, &str)> {
    let rest = item.strip_prefix("**")?;
    let (title, after) = rest.split_at(rest.find('*')?);
    let after = after.strip_prefix("**")?;
    (!title.is_empty()).then_some((title, after))
}

/// What is wrong with a version's section in one of the files, in words.
fn file_problems(file: &str, names: &[&str; 3], log: &str, version: &str) -> Vec<String> {
    let section = changelog_section(log, version);
    if section.is_empty() {
        return vec![format!("{file} has no section for {version}")];
    }
    let mut out = Vec::new();
    let mut say = |s: String| out.push(format!("{file} {version}: {s}"));
    let groups = groups_of(&section);
    let listed = names.map(|n| format!("### {n}")).join(", ");
    for g in &groups {
        let t = g.title.as_str();
        if !names.contains(&t) {
            let what = if t.is_empty() { "a list above the first heading".into() } else { format!("heading \"{t}\"") };
            say(format!("{what}; only {listed}"));
        }
    }
    let known: Vec<&str> = groups.iter().map(|g| g.title.as_str()).filter(|t| names.contains(t)).collect();
    let ordered: Vec<&str> = names.iter().copied().filter(|n| known.contains(n)).collect();
    if known.join(",") != ordered.join(",") {
        say(format!("each heading once, in the order {}", names.join(", ")));
    }
    if known.is_empty() {
        say("no headings".into());
    }
    if known.contains(&names[1]) && !known.contains(&names[0]) {
        say(format!("\"{}\" without \"{}\": say what matters most", names[1], names[0]));
    }
    for Group { title, items } in &groups {
        if items.is_empty() {
            say(format!("nothing under \"{title}\""));
        }
        if title == names[0] && items.len() > MOST_HIGHLIGHTS {
            say(format!("{} items under \"{title}\", at most {MOST_HIGHLIGHTS}", items.len()));
        }
        for item in items {
            match bold(item) {
                None => say(format!("starts without **bold**: \"{}\"", slice_utf16(item, 60))),
                Some((head, rest)) if title == names[0] && (!head.ends_with(['.', '!', '?']) || trim(rest).is_empty()) => {
                    say(format!("under \"{title}\" an item is \"**Title.** What it does.\": \"{}\"", slice_utf16(item, 60)));
                }
                Some(_) => {}
            }
        }
    }
    out
}

/// What is wrong with a version in both files; `read` gives a file's text by its name.
pub fn problems(read: &dyn Fn(&str) -> Result<String, String>, version: &str) -> Result<Vec<String>, String> {
    if !held(version) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut shapes = Vec::new();
    for (file, names) in &HEADINGS {
        let log = read(file)?;
        out.extend(file_problems(file, names, &log, version));
        let shape: Vec<(Option<usize>, usize)> = groups_of(&changelog_section(&log, version))
            .iter()
            .map(|g| (names.iter().position(|n| *n == g.title), g.items.len()))
            .collect();
        shapes.push(shape);
    }
    if out.is_empty() && shapes[0] != shapes[1] {
        let told = |list: &[(Option<usize>, usize)]| {
            list.iter()
                .map(|(h, n)| format!("{} {n}", h.map_or("undefined", |h| HEADINGS[0].1[h])))
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push(format!(
            "{version}: the two files list different changes: English {}; Russian {}",
            told(&shapes[0]),
            told(&shapes[1])
        ));
    }
    Ok(out)
}
