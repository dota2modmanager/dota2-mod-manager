//! Whether a hero swings through its attacks, read from how much each picture of the bench's burst
//! differs from the next (`win::picture::frame_diffs`). A swing moves the whole body every 80 ms; a
//! hero standing still while its hits land changes only around the dummy and the damage numbers.
//!
//! Measured on 17 bursts of issue #118 whose answer was known: the median difference was 14.1 to 20.1
//! for every build that swung (the plain hero, the catalog's Crimson arcana, the fixed build) and
//! 5.3 to 8.1 for every one that stood still. An idle fidget moves a few pictures in a row, which the
//! median does not take for a swing: that fidget was once taken for the attack by eye.

use mm_core::js;

pub const SWING: f64 = 11.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AttackVerdict {
    pub median: Option<f64>,
    pub swings: Option<bool>,
}

/// The median of the differences, and whether that is a swing.
pub fn attack_verdict(diffs: &[f64]) -> AttackVerdict {
    let mut sorted: Vec<f64> = diffs.iter().copied().filter(|d| d.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    if sorted.len() < 4 {
        return AttackVerdict {
            median: None,
            swings: None,
        };
    }
    let mid = sorted.len() / 2;
    let median = if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    };
    AttackVerdict {
        median: Some(js::round(median * 100.0) / 100.0),
        swings: Some(median >= SWING),
    }
}

/// Parse a "diffs: d1 d2 ..." line (kept for the ported verdict tests).
#[cfg(test)]
pub fn read_diffs(output: &str) -> Vec<f64> {
    let Some(line) = output.lines().find(|l| l.starts_with("diffs:")) else {
        return Vec::new();
    };
    line[6..]
        .split_whitespace()
        .filter_map(|s| s.parse::<f64>().ok())
        .collect()
}
