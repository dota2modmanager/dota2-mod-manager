//! How fast the real map runs, for the bench's --fps. The hero demo stands on a small map of its
//! own, so what a mod does to the frame rate on the real one takes a match: a private lobby,
//! paused, with the camera put on each spot in turn. The figure is the game's own: cl_resetfps,
//! then cl_printfps, which the game's cfg/perftest.cfg uses and which needs a lobby with cheats on.
//!
//! Measured 2026-11-06 on an RTX 4060 at 1080p: the same build came back within 1-2% round after
//! round. That machine stands at 280-330 FPS with the processor as the limit, so a mod that costs
//! the graphics card shows up less there than on a weaker one; a second pass held at 60 FPS reads
//! how busy the card is, as its load times its clock, since it slows its clock down when it has
//! time.

use indexmap::IndexMap;
use mm_core::js;
use serde_json::{json, Map, Value};

/// Spots of the map: world x, y, for dota_camera_set_lookatpos. Grass, forest, water, a base.
pub const SPOTS: &[(&str, [i32; 2])] = &[
    ("mid", [0, 0]),
    ("rad_jungle", [-1500, -4000]),
    ("rad_forest", [-4500, -1500]),
    ("dire_jungle", [2500, 3500]),
    ("river_top", [-3000, 3000]),
    ("river_bot", [3500, -3500]),
    ("rad_base", [-6500, -6000]),
];

#[derive(Debug, Clone, PartialEq)]
pub struct SpotMetrics {
    pub fps: Option<f64>,
    pub busy: Option<f64>,
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn has_1000_frames(line: &str) -> bool {
    const NEEDLE: &str = "1000 frames";
    let bytes = line.as_bytes();
    let mut start = 0;
    while let Some(rel) = line[start..].find(NEEDLE) {
        let pos = start + rel;
        let end = pos + NEEDLE.len();
        let left_ok = pos == 0 || !is_word_byte(bytes[pos - 1]);
        let right_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        start = pos + 1;
    }
    false
}

/// What cl_printfps wrote: the average over the last 1000 frames, or None.
pub fn read_fps(log: &str) -> Option<f64> {
    let line = log.split('\n').rfind(|l| has_1000_frames(l))?;
    let bytes = line.as_bytes();
    let mut search = 0;
    while let Some(rel) = line[search..].find(" fps") {
        let end = search + rel;
        let mut start = end;
        while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
            start -= 1;
        }
        if start < end {
            if let Ok(fps) = line[start..end].parse::<f64>() {
                return (fps.is_finite() && fps > 0.0).then_some(fps);
            }
            return None;
        }
        search = end + 4;
    }
    None
}

/// One nvidia-smi line, "load, clock", as the card's busy figure, or None.
pub fn read_busy(line: &str) -> Option<f64> {
    let mut parts = line.split(',');
    let load: f64 = parts.next()?.trim().parse().ok()?;
    let clock: f64 = parts.next()?.trim().parse().ok()?;
    (load.is_finite() && clock.is_finite() && load >= 0.0 && clock > 0.0)
        .then_some(load * clock / 1000.0)
}

/// The mean of what could be read, rounded to one decimal, or None.
pub fn mean(values: &[Option<f64>]) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0usize;
    for v in values.iter().flatten().copied().filter(|n| n.is_finite()) {
        sum += v;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let rounded = js::round(sum / count as f64 * 10.0) / 10.0;
    Some(if rounded == 0.0 { 0.0 } else { rounded })
}

/// Each spot of one run against another: the percent it gained, negative when it lost.
pub fn fps_change(
    run: &IndexMap<String, SpotMetrics>,
    against: &IndexMap<String, SpotMetrics>,
) -> IndexMap<String, SpotMetrics> {
    let change = |now: Option<f64>, was: Option<f64>| -> Option<f64> {
        let (a, b) = (now?, was?);
        if a == 0.0 || b == 0.0 || !a.is_finite() || !b.is_finite() {
            return None;
        }
        let pct = js::round((a / b - 1.0) * 1000.0) / 10.0;
        Some(if pct == 0.0 { 0.0 } else { pct })
    };
    let mut out = IndexMap::new();
    for (spot, m) in run {
        let was = against.get(spot);
        out.insert(
            spot.clone(),
            SpotMetrics {
                fps: change(m.fps, was.and_then(|w| w.fps)),
                busy: change(m.busy, was.and_then(|w| w.busy)),
            },
        );
    }
    out
}

pub fn metrics_to_json(map: &IndexMap<String, SpotMetrics>) -> Value {
    let mut obj = Map::new();
    for (spot, m) in map {
        obj.insert(spot.clone(), json!({ "fps": m.fps, "busy": m.busy }));
    }
    Value::Object(obj)
}

pub fn metrics_from_json(value: &Value) -> IndexMap<String, SpotMetrics> {
    let mut out = IndexMap::new();
    if let Some(obj) = value.as_object() {
        for (spot, m) in obj {
            out.insert(
                spot.clone(),
                SpotMetrics {
                    fps: m["fps"].as_f64(),
                    busy: m["busy"].as_f64(),
                },
            );
        }
    }
    out
}

/// Plain-text summary table for `--against`, replacing Node's console.table.
pub fn format_table(change: &IndexMap<String, SpotMetrics>) -> String {
    let opt = |v: Option<f64>| v.map_or_else(|| "null".to_string(), |n| n.to_string());
    let mut out = format!("{:<14} {:>8} {:>8}\n", "spot", "fps", "busy");
    for (spot, m) in change {
        out.push_str(&format!(
            "{:<14} {:>8} {:>8}\n",
            spot,
            opt(m.fps),
            opt(m.busy)
        ));
    }
    out
}
