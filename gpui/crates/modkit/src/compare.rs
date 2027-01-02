//! `modkit compare <yours> <theirs>`: how near a mod built again is to the one it follows. Two
//! compilers never write the same bytes, so a file counts by what is in it: a text by its lines, a
//! picture by its pixels, a sound by its samples.

use mm_core::{resource, vsnd, vtex_decode};

use crate::explain::{facts, lines_changed};
use crate::paks::ModFiles;
use crate::parts::Opts;
use crate::Out;

#[derive(Debug, PartialEq)]
pub enum Near {
    /// byte for byte
    Same,
    /// written by another compiler, with the same in it
    Alike,
    Apart(String),
}

/// The mean difference of two pictures' channels, 0..255; what is under no alpha does not count.
pub fn apart(a: &[u8], b: &[u8]) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for (x, y) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        n += 4;
        sum += u64::from(x[3].abs_diff(y[3]));
        if x[3] > 0 || y[3] > 0 {
            sum += (0..3).map(|i| u64::from(x[i].abs_diff(y[i]))).sum::<u64>();
        }
    }
    sum as f64 / n.max(1) as f64
}

pub fn near(path: &str, own: &[u8], theirs: &[u8]) -> Near {
    if own == theirs {
        return Near::Same;
    }
    match path.rsplit('.').next().unwrap_or("") {
        "vtex_c" => match (vtex_decode::rgba_of(own), vtex_decode::rgba_of(theirs)) {
            (Ok(a), Ok(b)) if (a.width, a.height) != (b.width, b.height) => {
                Near::Apart(format!("{}x{} against {}x{}", a.width, a.height, b.width, b.height))
            }
            // the block compression of a second pass alone moves a channel by about this much
            (Ok(a), Ok(b)) => match apart(&a.pixels, &b.pixels) {
                d if d < 3.0 => Near::Alike,
                d => Near::Apart(format!("the pixels differ by {d:.1} of 255")),
            },
            _ => Near::Apart("a picture that does not open".into()),
        },
        "vsnd_c" => match (vsnd::playable(own), vsnd::playable(theirs)) {
            (Ok(a), Ok(b)) if a.bytes == b.bytes => Near::Alike,
            (Ok(_), Ok(_)) => {
                let long = |f| vsnd::info(f).map_or(0.0, |i| i.seconds);
                Near::Apart(format!("another sound, {:.1} s against {:.1} s", long(own), long(theirs)))
            }
            _ => Near::Apart("a sound that does not open".into()),
        },
        _ => {
            if let (Some(a), Some(b)) = (facts(path, own), facts(path, theirs)) {
                let (gone, added) = lines_changed(&b, &a);
                return match (gone.len(), added.len()) {
                    (0, 0) => Near::Alike,
                    (g, n) => Near::Apart(format!("-{g} +{n} lines")),
                };
            }
            match (resource::references(own), resource::references(theirs)) {
                (Ok(a), Ok(b)) if a != b => Near::Apart("names other files".into()),
                _ => Near::Apart(format!("{} bytes against {}", own.len(), theirs.len())),
            }
        }
    }
}

/// modkit compare <yours> <theirs> [--full]
pub fn compare(opts: &Opts, out: Out) -> Result<u8, String> {
    let own = ModFiles::open(opts.word(0).ok_or("give your mod, then the one it follows")?)?;
    let theirs = ModFiles::open(opts.word(1).ok_or("give your mod, then the one it follows")?)?;
    let (mut same, mut alike, mut other) = (0, 0, vec![]);
    for (p, data) in &theirs.files {
        match own.get(p).map(|o| near(p, o, data)) {
            Some(Near::Same) => same += 1,
            Some(Near::Alike) => alike += 1,
            Some(Near::Apart(why)) => other.push(format!("{p}: {why}")),
            None => other.push(format!("{p}: not in yours")),
        }
    }
    let more: Vec<&String> = own.files.iter().map(|(p, _)| p).filter(|p| theirs.get(p).is_none()).collect();
    tell!(
        out,
        "{} files: {same} the same, {alike} with the same in them, {} different; {} only in yours",
        theirs.files.len(),
        other.len(),
        more.len()
    );
    let most = if opts.has("full") { usize::MAX } else { 25 };
    for l in other.iter().take(most) {
        tell!(out, "  {l}");
    }
    for p in more.iter().take(most) {
        tell!(out, "  only in yours: {p}");
    }
    Ok(u8::from(!other.is_empty() || !more.is_empty()))
}
