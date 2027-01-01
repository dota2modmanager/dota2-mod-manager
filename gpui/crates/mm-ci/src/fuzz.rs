//! fuzz: broken files thrown at the parsers that read other people's files, for as long as you like.
//!
//! The parsers' own tests run a few hundred cases, which is the right size for a gate. This is the
//! same damage with the brakes off: give it a seed and a number of iterations and leave it running.
//! A parser may refuse a file; one that panics, or takes longer than the budget, is a finding, and
//! the file is written to fuzz-output/ with the seed that produced it.
//!
//!   fuzz                        20000 VPK cases from a seed of the clock's
//!   fuzz --target zip           the same for the archive door (safe_zip.rs)
//!   fuzz --target kv            the same for Valve's text KeyValues (kv.rs)
//!   fuzz --seed 20260916        the same cases every time
//!   fuzz --iterations 500000    a long run
//!
//! Exit code 1 means it found something. The file it wrote is the test case: add it to the parser's
//! tests before fixing the parser, so the fix has proof.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::{Duration, Instant};

use mm_core::kv;
use mm_core::safe_zip::{write_zip, OpenedZip, Source};
use mm_core::vpk;

use crate::game::write_file;
use crate::modkit::parts::parse_args;
use crate::Out;

/// xorshift, so a seed means the same bytes on every machine.
struct Random(u32);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / 4294967296.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

fn sample_vpk() -> Vec<u8> {
    let file = |path: &str, body: &str| vpk::entry_at(path, body.as_bytes().to_vec().into());
    vpk::build(&[
        file("materials/models/heroes/wisp/wisp_color.vtex_c", "colour bytes"),
        file("panorama/images/heroes/npc_dota_hero_wisp_png.vtex_c", "portrait"),
        file("root_file.txt", "at the archive root"),
    ])
}

fn sample_zip() -> Result<Vec<u8>, String> {
    write_zip(&[
        ("mod/pak01_dir.vpk".into(), "payload ".repeat(400).into_bytes()),
        ("mod/readme.txt".into(), b"install by hand".to_vec()),
        ("fonts/a.ttf".into(), (0..3000u32).map(|i| (i * 7919 % 251) as u8).collect()),
    ])
}

fn sample_kv() -> Vec<u8> {
    br#""DOTAGameItems"
{
    // sample KeyValues block with nested blocks, quotes and comments
    "items"
    {
        "101"
        {
            "name"      "item_blink"
            prefab      wearable
            "visuals"
            {
                "asset"     "models/heroes/wisp/{particle}.vmdl"
            }
        }
        "102"
        {
            "comment"   "brace } inside quotes"
        }
    }
}
"#
    .to_vec()
}

/// One mutated copy: sometimes cut short, then some bytes changed, `keep` of the start left alone.
fn damage(base: &[u8], random: &mut Random, keep: usize, cut: f64, flips: usize) -> Vec<u8> {
    let mut buf = base.to_vec();
    if random.next() < cut {
        buf.truncate(keep + random.below(buf.len() - keep));
    }
    for _ in 0..1 + random.below(flips) {
        if buf.len() > keep {
            let at = keep + random.below(buf.len() - keep);
            buf[at] = random.below(256) as u8;
        }
    }
    buf
}

type Call = (&'static str, fn(&[u8]));

const VPK_CALLS: [Call; 3] = [
    ("list_paths", |b| drop(vpk::list_paths(b))),
    ("list_path_crcs", |b| drop(vpk::list_path_crcs(b))),
    ("list_entries", |b| drop(vpk::list_entries(b))),
];
const ZIP_CALLS: [Call; 1] = [("open_zip", |b| {
    if let Ok(mut zip) = OpenedZip::open(Source::Bytes(b.to_vec()), Some("fuzz.zip"), None) {
        for f in zip.files.clone() {
            let _ = zip.read(&f);
        }
    }
})];
const KV_CALLS: [Call; 1] = [("kv", |b| {
    if let Ok(root) = kv::block_bounds(b, 0) {
        if let Ok(kids) = kv::children(b, root) {
            for kid in kids {
                if let Some(body) = kid.body {
                    let _ = kv::children(b, body);
                }
            }
        }
    }
})];

/// Why this input is a finding, or None when the parser behaved.
fn misbehaves(call: fn(&[u8]), buf: &[u8], budget: Duration) -> Option<String> {
    let started = Instant::now();
    if let Err(panic) = catch_unwind(AssertUnwindSafe(|| call(buf))) {
        let said = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
        return Some(format!("panicked: {}", said.unwrap_or_default().chars().take(120).collect::<String>()));
    }
    let took = started.elapsed();
    (took > budget).then(|| format!("took {}ms", took.as_millis()))
}

pub fn run(args: &[String], out: Out) -> Result<u8, String> {
    let opts = parse_args(args, &[]);
    let number = |key: &str, or: u64| opts.text(key).map_or(Ok(or), |v| v.parse().map_err(|_| format!("--{key} is a number")));
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
    let seed = number("seed", u64::from(clock))? as u32;
    let iterations = number("iterations", 20000)?;
    let budget = number("budget", 2000)?;
    let target = opts.text("target").unwrap_or("vpk");
    let (base, calls, keep, cut, flips) = match target {
        "vpk" => (sample_vpk(), &VPK_CALLS[..], 12, 0.35, 4),
        "zip" => (sample_zip()?, &ZIP_CALLS[..], 0, 0.3, 6),
        "kv" => (sample_kv(), &KV_CALLS[..], 0, 0.35, 6),
        other => {
            mm_core::say!("--target has to be one of vpk, zip, kv, not \"{other}\"");
            return Ok(2);
        }
    };
    tell!(out, "{target}: seed {seed}, {iterations} iterations, budget {budget}ms per call");
    let mut random = Random(seed.max(1));
    let mut found = Vec::new();
    for i in 0..iterations {
        let buf = damage(&base, &mut random, keep, cut, flips);
        for (name, call) in calls {
            let Some(why) = misbehaves(*call, &buf, Duration::from_millis(budget)) else { continue };
            let file = Path::new("fuzz-output").join(format!("{name}-seed{seed}-{i}.{target}"));
            write_file(&file, &buf)?;
            found.push(format!("{name} on iteration {i}: {why} ({})", file.display()));
        }
        if found.len() >= 20 {
            break;
        }
    }
    for line in &found {
        tell!(out, "FOUND  {line}");
    }
    if found.is_empty() {
        tell!(out, "no findings in {iterations} iterations");
    } else {
        tell!(out, "\n{} finding(s). Add one to the tests of the {target} parser, then fix it.", found.len());
    }
    Ok(u8::from(!found.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_damage_and_the_parsers_only_refuse() {
        let base = sample_vpk();
        let (mut a, mut b) = (Random(7), Random(7));
        for _ in 0..50 {
            assert_eq!(damage(&base, &mut a, 12, 0.35, 4), damage(&base, &mut b, 12, 0.35, 4));
        }
        for target in ["vpk", "zip", "kv"] {
            let args = ["--seed", "20260916", "--iterations", "300", "--target", target].map(String::from);
            let mut said = Vec::new();
            assert_eq!(run(&args, &mut said), Ok(0), "{}", String::from_utf8_lossy(&said));
        }
    }

    #[test]
    fn a_parser_that_panics_or_is_slow_is_a_finding() {
        let quick = Duration::from_secs(5);
        assert!(misbehaves(|_| panic!("index out of bounds"), b"", quick).unwrap().contains("index out of bounds"));
        assert!(misbehaves(|_| std::thread::sleep(Duration::from_millis(5)), b"", Duration::ZERO).unwrap().starts_with("took"));
        assert_eq!(misbehaves(|_| {}, b"", quick), None);
    }
}
