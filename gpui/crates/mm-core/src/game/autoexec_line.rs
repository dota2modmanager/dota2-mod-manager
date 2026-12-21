//! One line of ours in the game's autoexec.cfg, under a comment of ours: the comment is how the
//! app knows the line is its own, so only those two lines are ever touched and the user's stay.
//! The emblem ring (arcana/emblem_ring.rs) and the tree click boxes (game/tree_hitboxes.rs) keep one.

use std::path::Path;

/// autoexec's text with our line in it when `on`, without it otherwise; the user's lines kept.
/// `theirs` is a line of the user's that already does what ours would: then ours is not added.
pub fn with_line(text: &str, mark: &str, line: &str, theirs: impl Fn(&str) -> bool, on: bool) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines = crate::js::lines(text);
    let mut kept: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if crate::js::trim(lines[i]) == mark {
            if lines.get(i + 1).is_some_and(|l| crate::js::trim(l) == line) {
                i += 1;
            }
            i += 1;
            continue;
        }
        kept.push(lines[i]);
        i += 1;
    }
    while kept.last().is_some_and(|l| crate::js::trim(l).is_empty()) {
        kept.pop();
    }
    if on && !kept.iter().any(|l| theirs(l)) {
        kept.push(mark);
        kept.push(line);
    }
    if kept.is_empty() {
        String::new()
    } else {
        kept.join(eol) + eol
    }
}

/// Put the line in or take it out of <game>/dota/cfg/autoexec.cfg; writes only on a change.
pub fn keep_line(
    game: &Path,
    mark: &str,
    line: &str,
    theirs: impl Fn(&str) -> bool,
    on: bool,
) -> Result<Option<&'static str>, String> {
    let file = game.join("dota").join("cfg").join("autoexec.cfg");
    let text = match std::fs::read(&file) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) if !on => return Ok(None),
        Err(_) => String::new(),
    };
    let next = with_line(&text, mark, line, theirs, on);
    if next == text {
        return Ok(None);
    }
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, next).map_err(|e| e.to_string())?;
    Ok(Some(if on { "added" } else { "removed" }))
}

/// A line that sets `convar` to `value`, quoted or not, with a comment after it or not.
pub fn sets(l: &str, convar: &str, value: &str) -> bool {
    let ws = crate::js::SPACE_CLASS;
    regex::Regex::new(&format!(r#"^{ws}*{}{ws}+"?{}"?{ws}*(//.*)?$"#, regex::escape(convar), regex::escape(value)))
        .is_ok_and(|r| r.is_match(l))
}
