//! Where things are in a picture of the bench's game, worked out from the units' health bars
//! (tools/dota-bench/bars.ps1), and what the bench does with each ability. Nothing here touches the
//! game: it is the arithmetic the scenario leans on, kept apart to be tested.
//!
//! Positions are pixels of the 1920x1080 window. A unit's body is below its bar by a distance that
//! shrinks as the camera moves away; 110 px was measured at the camera distance of 700.

use mm_core::js;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub kind: String,
    pub x0: i32,
    pub x1: i32,
    pub y: i32,
    pub x: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub key: String,
    pub enemy: bool,
}

/// What each hero casts when --skills is not given: its abilities, Aghanim's Scepter's and Shard's
/// (both are given before), the ultimate last, since it can kill the enemy the others aim at.
pub const DEFAULT_SKILLS: &str = "q,w,e,d,f,r@enemy";

pub fn default_skills_for(hero: &str) -> &'static str {
    match hero {
        "terrorblade" => "e,w",
        "necrolyte" => "q,w,d@enemy,f,r@enemy",
        _ => DEFAULT_SKILLS,
    }
}

/// The scan code of a key as dotakeys names it, for the ones the bench presses.
pub fn scan_code(key: &str) -> Option<u16> {
    match key {
        "`" => Some(0x29),
        "\\" => Some(0x2B),
        "I" => Some(0x17),
        "F11" => Some(0x57),
        "F12" => Some(0x58),
        "INSERT" => Some(0x52),
        _ => None,
    }
}

/// The bars from bars.ps1's output: colour, left and right end, the mana row's height, the middle.
pub fn read_bars(output: &str) -> Vec<Bar> {
    output
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() != 4 || !matches!(parts[0], "red" | "green" | "other") {
                return None;
            }
            let x0: i32 = parts[1].parse().ok()?;
            let x1: i32 = parts[2].parse().ok()?;
            let y: i32 = parts[3].parse().ok()?;
            let x = js::round((x0 + x1) as f64 / 2.0) as i32;
            Some(Bar {
                kind: parts[0].to_string(),
                x0,
                x1,
                y,
                x,
            })
        })
        .collect()
}

/// Where to click a unit: its body, under its bar.
pub fn body_of(bar: &Bar, camera: f64) -> [i32; 2] {
    [bar.x, bar.y + js::round(110.0 * 700.0 / camera) as i32]
}

fn near(a: &Bar, b: &Bar, d: i32) -> bool {
    (a.x - b.x).abs() <= d && (a.y - b.y).abs() <= d
}

/// The bar of `kind` that is in `after` and was not in `before`: the unit just spawned.
pub fn spawned(before: &[Bar], after: &[Bar], kind: &str) -> Option<Bar> {
    after
        .iter()
        .find(|b| b.kind == kind && !before.iter().any(|o| o.kind == kind && near(o, b, 30)))
        .cloned()
}

/// The bar of `kind` closest to where a unit was, skipping the ones near `not` (another unit of
/// the same colour): the enemy hero is told from the dummy by where each stood.
pub fn follow(bars: &[Bar], last: (i32, i32), kind: &str, not: &[&Bar]) -> Option<Bar> {
    let mut best: Option<(&Bar, i64)> = None;
    for b in bars
        .iter()
        .filter(|b| b.kind == kind && !not.iter().any(|n| near(n, b, 30)))
    {
        let dx = i64::from(b.x - last.0);
        let dy = i64::from(b.y - last.1);
        let dist = dx * dx + dy * dy;
        if best.is_none_or(|(_, d)| dist < d) {
            best = Some((b, dist));
        }
    }
    best.map(|(b, _)| b.clone())
}

/// A rectangle around points, at least `min` big, kept inside the window: [x, y, w, h].
pub fn frame(points: &[[i32; 2]], pad: i32, min: [i32; 2], win: [i32; 2]) -> [i32; 4] {
    if points.is_empty() {
        return [0, 0, min[0].min(win[0]), min[1].min(win[1])];
    }
    let min_x = points.iter().map(|p| p[0]).min().unwrap_or(0) - pad;
    let max_x = points.iter().map(|p| p[0]).max().unwrap_or(0) + pad;
    let min_y = points.iter().map(|p| p[1]).min().unwrap_or(0) - pad;
    let max_y = points.iter().map(|p| p[1]).max().unwrap_or(0) + pad;
    let grow = |a: f64, b: f64, want: f64| -> (f64, f64) {
        let m = (want - (b - a)).max(0.0);
        (a - m / 2.0, b + m / 2.0)
    };
    let (x0, x1) = grow(f64::from(min_x), f64::from(max_x), f64::from(min[0]));
    let (y0, y1) = grow(f64::from(min_y), f64::from(max_y), f64::from(min[1]));
    let w = win[0].min(js::round(x1 - x0) as i32);
    let h = win[1].min(js::round(y1 - y0) as i32);
    let x = 0.max((win[0] - w).min(js::round(x0) as i32));
    let y = 0.max((win[1] - h).min(js::round(y0) as i32));
    [x, y, w, h]
}

/// The abilities to cast, from "q,w,r@enemy": a key each, and whether it is aimed at the enemy
/// hero. An aimed one is cast with the cursor already on the enemy, which works for quick cast as
/// much as for the click after the key; one with no target is cast where it stands.
pub fn read_skills(spec: &str) -> Result<Vec<Skill>, String> {
    let mut out = Vec::new();
    for raw in spec.split(',') {
        let s = raw.trim().to_ascii_lowercase();
        if s.is_empty() {
            continue;
        }
        let (key, at) = match s.split_once('@') {
            Some((k, a)) => (k, Some(a)),
            None => (s.as_str(), None),
        };
        if key.len() != 1 || !key.bytes().all(|b| b.is_ascii_lowercase()) {
            return Err(format!("bench: \"{s}\" is not a key"));
        }
        if let Some(target) = at.filter(|t| !t.is_empty()) {
            if target != "enemy" {
                return Err(format!("bench: \"{s}\": the only target is @enemy"));
            }
        }
        out.push(Skill {
            key: key.to_string(),
            enemy: at == Some("enemy"),
        });
    }
    Ok(out)
}

/// The key a player bound to an action, from their dotakeys_personal.lst ("Console",
/// "InspectHeroInWorld"), or None. The file is KeyValues with no escapes: the action's block holds
/// "Key" "\\" for the backslash key.
pub fn bind_of(lst: &str, action: &str) -> Option<String> {
    let needle = format!("\"{action}\"");
    let mut from = 0;
    while let Some(rel) = lst[from..].find(&needle) {
        let after = from + rel + needle.len();
        let rest = lst[after..].trim_start();
        if let Some(inside) = rest.strip_prefix('{') {
            let block = inside.split('}').next()?;
            return key_in_block(block);
        }
        from = after;
    }
    None
}

fn key_in_block(block: &str) -> Option<String> {
    let mut from = 0;
    while let Some(rel) = block[from..].find("\"Key\"") {
        let after = from + rel + 5;
        let rest = &block[after..];
        let trimmed = rest.trim_start_matches([' ', '\t']);
        if trimmed.len() < rest.len() {
            if let Some(val_rest) = trimmed.strip_prefix('"') {
                let end = val_rest.find(['"', '\r', '\n'])?;
                if val_rest.as_bytes()[end] == b'"' {
                    return Some(val_rest[..end].to_string());
                }
            }
        }
        from = after;
    }
    None
}

/// The commands of a batch the game answered "Unknown command" to, by their first word: the
/// retail game drops the developers' ones (dota_camera_yaw) although their names are in its dlls.
pub fn unknown_commands(log: &str, cmds: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    for c in cmds {
        if let Some(first) = c.split_whitespace().next() {
            if !names.iter().any(|n: &String| n == first) {
                names.push(first.to_string());
            }
        }
    }
    names
        .into_iter()
        .filter(|n| {
            let suffix = format!("Unknown command: {n}");
            log.lines().any(|line| line.trim_end().ends_with(&suffix))
        })
        .collect()
}
