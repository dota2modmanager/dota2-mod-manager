//! A TrueType or OpenType font put in the place of one of the game's.
//!
//! Panorama finds a font by the family, the weight and the slant written inside the file, never by
//! the file's name, so a font laid over radiance-bold.otf as it came is a font nobody asks for.
//! [`FontFile::dressed_as`] gives it the game font's `name` table, weight and style. It takes the
//! game font's line height too, scaled to its own units: the interface is laid out by it, and a
//! font with taller lines pushes text out of its panel.

use std::collections::BTreeMap;

use crate::i18n::t;

type Tag = [u8; 4];

/// What makes a font variable. Without them it is the plain font it starts from, which is what is
/// wanted here: fontconfig lists each named style of a variable font with a weight of its own.
const VARIABLE: [&Tag; 8] = [b"fvar", b"gvar", b"avar", b"cvar", b"HVAR", b"VVAR", b"MVAR", b"STAT"];

/// The most a compressed font may unpack to.
const MAX_UNPACKED: usize = 128 * 1024 * 1024;

/// The font's tables, by tag.
#[derive(PartialEq)]
pub struct FontFile {
    flavor: [u8; 4],
    tables: BTreeMap<Tag, Vec<u8>>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
fn put(b: &mut [u8], at: usize, v: [u8; 2]) {
    b[at..at + 2].copy_from_slice(&v);
}

/// A table's checksum: its big-endian words added up, the last one padded with zeros.
fn checksum(b: &[u8]) -> u32 {
    b.chunks(4).fold(0u32, |sum, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

impl FontFile {
    /// The font in `bytes` (the first one of a collection), or why it cannot be used, in words.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let not_a_font = || t("Нужен файл шрифта TTF, OTF или WOFF", &[]);
        if bytes.starts_with(b"wOFF") {
            return Self::whole(Self::unpacked(bytes).ok_or_else(|| t("Файл шрифта повреждён", &[]))?);
        }
        let start = match bytes.get(..4) {
            Some(b"ttcf") => u32_at(bytes, 12).ok_or_else(not_a_font)? as usize,
            _ => 0,
        };
        let flavor: [u8; 4] = bytes.get(start..start + 4).and_then(|b| b.try_into().ok()).ok_or_else(not_a_font)?;
        if !matches!(&flavor, b"OTTO" | b"true" | [0, 1, 0, 0]) {
            return Err(not_a_font());
        }
        let count = u16_at(bytes, start + 4).ok_or_else(not_a_font)? as usize;
        let mut tables = BTreeMap::new();
        for i in 0..count {
            let at = start + 12 + 16 * i;
            let tag: Tag = bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).ok_or_else(not_a_font)?;
            let (from, len) = u32_at(bytes, at + 8).zip(u32_at(bytes, at + 12)).ok_or_else(not_a_font)?;
            let data = (from as usize).checked_add(len as usize).and_then(|to| bytes.get(from as usize..to));
            tables.insert(tag, data.ok_or_else(|| t("Файл шрифта повреждён", &[]))?.to_vec());
        }
        Self::whole(FontFile { flavor, tables })
    }

    /// A web font (WOFF 1): the same tables, each packed by zlib when that makes it smaller.
    fn unpacked(bytes: &[u8]) -> Option<Self> {
        use std::io::Read;
        let flavor: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
        let (mut tables, mut total) = (BTreeMap::new(), 0usize);
        for i in 0..u16_at(bytes, 12)? as usize {
            let at = 44 + 20 * i;
            let tag: Tag = bytes.get(at..at + 4)?.try_into().ok()?;
            let [from, packed, len] = [4, 8, 12].map(|n| u32_at(bytes, at + n).map(|v| v as usize));
            let (from, packed, len) = (from?, packed?, len?);
            total = total.checked_add(len).filter(|t| *t <= MAX_UNPACKED)?;
            let raw = bytes.get(from..from.checked_add(packed)?)?;
            let mut data = Vec::new();
            if packed < len {
                flate2::read::ZlibDecoder::new(raw).take(len as u64).read_to_end(&mut data).ok()?;
            } else {
                data.extend_from_slice(raw);
            }
            (data.len() == len).then(|| tables.insert(tag, data))?;
        }
        Some(FontFile { flavor, tables })
    }

    /// The font, when it has every table the game reads.
    fn whole(font: Self) -> Result<Self, String> {
        let long = |tag: &Tag, n: usize| font.tables.get(tag).is_some_and(|b| b.len() >= n);
        let drawn = long(b"CFF ", 4) || (long(b"glyf", 1) && long(b"loca", 2));
        let whole = long(b"head", 54) && long(b"hhea", 36) && long(b"OS/2", 78) && long(b"name", 6);
        if !(drawn && whole && long(b"cmap", 4) && long(b"hmtx", 4) && long(b"maxp", 6)) || font.units() == 0 {
            return Err(t("В этом файле не весь шрифт: Дота его не прочитает", &[]));
        }
        Ok(font)
    }

    /// The font as a plain file: what a web font or one of a collection is kept as.
    pub fn bytes(&self) -> Vec<u8> {
        let mut tables = self.tables.clone();
        tables.get_mut(b"head").expect("read() asks for it")[8..12].fill(0);
        self.written(&tables)
    }

    fn units(&self) -> u16 {
        u16_at(&self.tables[b"head"], 18).unwrap_or(0)
    }

    /// How many bytes the file takes, about.
    pub fn weighs(&self) -> usize {
        self.tables.values().map(Vec::len).sum()
    }

    /// 100 to 900: 400 is regular, 700 is bold.
    pub fn weight(&self) -> u16 {
        u16_at(&self.tables[b"OS/2"], 4).unwrap_or(400)
    }

    /// The family the file calls itself, for the window to show and to draw with.
    pub fn family(&self) -> Option<String> {
        let b = &self.tables[b"name"];
        let (count, strings) = (u16_at(b, 2)? as usize, u16_at(b, 4)? as usize);
        let mut best: Option<(u8, String)> = None;
        for i in 0..count {
            let at = 6 + 12 * i;
            let (platform, language, id) = (u16_at(b, at)?, u16_at(b, at + 4)?, u16_at(b, at + 6)?);
            // Windows' names, in English when there are several; the family of all the weights first
            let rank = match (platform, id, language) {
                (3, 16, 0x409) => 4,
                (3, 1, 0x409) => 3,
                (3, 16, _) => 2,
                (3, 1, _) => 1,
                _ => continue,
            };
            let from = strings + u16_at(b, at + 10)? as usize;
            let Some(raw) = b.get(from..from + u16_at(b, at + 8)? as usize) else {
                continue;
            };
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
            if best.as_ref().is_none_or(|b| b.0 < rank) {
                best = Some((rank, String::from_utf16_lossy(&units)));
            }
        }
        best.map(|b| b.1.trim().to_string()).filter(|n| !n.is_empty())
    }

    /// Whether the font has a letter, by its character map (formats 4 and 12, what fonts carry).
    pub fn has(&self, c: char) -> bool {
        let (b, c) = (&self.tables[b"cmap"], c as u32);
        let count = u16_at(b, 2).unwrap_or(0) as usize;
        (0..count).any(|i| {
            let Some(sub) = u32_at(b, 4 + 8 * i + 4).and_then(|at| b.get(at as usize..)) else {
                return false;
            };
            match u16_at(sub, 0) {
                Some(4) => in_format_4(sub, c).unwrap_or(false),
                Some(12) => {
                    let groups = u32_at(sub, 12).unwrap_or(0) as usize;
                    (0..groups)
                        .map_while(|g| u32_at(sub, 16 + 12 * g).zip(u32_at(sub, 20 + 12 * g)))
                        .any(|(from, to)| (from..=to).contains(&c))
                }
                _ => false,
            }
        })
    }

    /// This font as a file the game takes for `original`.
    pub fn dressed_as(&self, original: &FontFile) -> Vec<u8> {
        let mut tables: BTreeMap<Tag, Vec<u8>> =
            self.tables.iter().filter(|(tag, _)| !VARIABLE.contains(tag)).map(|(k, v)| (*k, v.clone())).collect();
        // a signature of the file as it was
        tables.remove(b"DSIG");
        tables.insert(*b"name", original.tables[b"name"].clone());
        let (ours, theirs) = (f64::from(self.units()), f64::from(original.units()));
        let scaled = |b: &[u8], at: usize, signed: bool| -> [u8; 2] {
            let raw = u16_at(b, at).unwrap_or(0);
            let v = if signed { f64::from(raw as i16) } else { f64::from(raw) };
            let v = (v * ours / theirs).round();
            if signed { (v as i16).to_be_bytes() } else { (v as u16).to_be_bytes() }
        };
        let from = &original.tables[b"OS/2"];
        let os2 = tables.get_mut(b"OS/2").expect("read() asks for it");
        // the weight, and the style bits with the family's class (panose) between them
        os2[4..6].copy_from_slice(&from[4..6]);
        os2[32..42].copy_from_slice(&from[32..42]);
        os2[62..64].copy_from_slice(&from[62..64]);
        for (at, signed) in [(68, true), (70, true), (72, true), (74, false), (76, false)] {
            put(os2, at, scaled(from, at, signed));
        }
        let from = &original.tables[b"hhea"];
        let hhea = tables.get_mut(b"hhea").expect("read() asks for it");
        for at in [4, 6, 8] {
            put(hhea, at, scaled(from, at, true));
        }
        let style = &original.tables[b"head"][44..46];
        let head = tables.get_mut(b"head").expect("read() asks for it");
        head[44..46].copy_from_slice(style);
        head[8..12].fill(0);
        self.written(&tables)
    }

    fn written(&self, tables: &BTreeMap<Tag, Vec<u8>>) -> Vec<u8> {
        let n = tables.len() as u16;
        let power = n.ilog2() as u16;
        let range = 16 << power;
        let mut out = Vec::new();
        out.extend_from_slice(&self.flavor);
        for v in [n, range, power, n * 16 - range] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        let mut at = 12 + 16 * tables.len();
        let mut head_at = 0;
        for (tag, data) in tables {
            if tag == b"head" {
                head_at = at;
            }
            out.extend_from_slice(tag);
            for v in [checksum(data), at as u32, data.len() as u32] {
                out.extend_from_slice(&v.to_be_bytes());
            }
            at += data.len().next_multiple_of(4);
        }
        for data in tables.values() {
            out.extend_from_slice(data);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        let whole = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[head_at + 8..head_at + 12].copy_from_slice(&whole.to_be_bytes());
        out
    }
}

fn in_format_4(sub: &[u8], c: u32) -> Option<bool> {
    let c = u16::try_from(c).ok()?;
    let twice = u16_at(sub, 6)? as usize;
    for i in (0..twice).step_by(2) {
        if u16_at(sub, 14 + i)? < c {
            continue;
        }
        let start = u16_at(sub, 16 + twice + i)?;
        if start > c {
            return Some(false);
        }
        let delta = u16_at(sub, 16 + 2 * twice + i)?;
        let range_at = 16 + 3 * twice + i;
        let range = u16_at(sub, range_at)? as usize;
        let glyph = if range == 0 {
            c.wrapping_add(delta)
        } else {
            match u16_at(sub, range_at + range + 2 * (c - start) as usize)? {
                0 => 0,
                g => g.wrapping_add(delta),
            }
        };
        return Some(glyph != 0);
    }
    Some(false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A font with every table read() asks for: `units` per em, a weight, a family, one letter.
    pub(crate) fn made(units: u16, weight: u16, family: &str, letter: char, extra: &[&Tag]) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        put(&mut head, 18, units.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        put(&mut hhea, 4, (units as i16).to_be_bytes());
        put(&mut hhea, 6, (-(units as i16) / 4).to_be_bytes());
        let mut os2 = vec![0u8; 78];
        put(&mut os2, 4, weight.to_be_bytes());
        put(&mut os2, 74, units.to_be_bytes());
        let text: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut name = Vec::new();
        for v in [0u16, 1, 18, 3, 1, 0x409, 1, text.len() as u16, 0] {
            name.extend_from_slice(&v.to_be_bytes());
        }
        name.extend_from_slice(&text);
        let mut cmap = Vec::new();
        for v in [0u16, 1, 3, 1, 0, 12] {
            cmap.extend_from_slice(&v.to_be_bytes());
        }
        let c = letter as u16;
        // format 4: the letter alone, then the segment every table ends with
        for v in [4u16, 32, 0, 4, 4, 1, 0, c, 0xffff, 0, c, 0xffff, 1u16.wrapping_sub(c), 1, 0, 0] {
            cmap.extend_from_slice(&v.to_be_bytes());
        }
        let mut tables: BTreeMap<Tag, Vec<u8>> = [
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"OS/2", os2),
            (*b"name", name),
            (*b"cmap", cmap),
            (*b"hmtx", vec![0; 4]),
            (*b"maxp", vec![0; 6]),
            (*b"CFF ", vec![1; 5]),
        ]
        .into_iter()
        .collect();
        for tag in extra {
            tables.insert(**tag, vec![7; 3]);
        }
        FontFile { flavor: *b"OTTO", tables: BTreeMap::new() }.written(&tables)
    }

    #[test]
    fn a_font_takes_the_games_name_weight_and_line_height_and_keeps_its_letters() {
        let game = FontFile::read(&made(1000, 700, "Radiance", 'A', &[])).unwrap();
        let mine = FontFile::read(&made(2048, 400, "Comic", 'Ж', &[b"fvar", b"DSIG", b"GPOS"])).unwrap();
        assert_eq!(mine.family().as_deref(), Some("Comic"));
        let out = mine.dressed_as(&game);
        assert_eq!(checksum(&out), 0xB1B0_AFBA, "the whole file adds up to what the format asks for");
        let out = FontFile::read(&out).unwrap();
        assert_eq!((out.family().as_deref(), out.weight(), out.units()), (Some("Radiance"), 700, 2048));
        assert_eq!(u16_at(&out.tables[b"hhea"], 4), Some(2048), "1000 of 1000 is 2048 of 2048");
        assert_eq!(u16_at(&out.tables[b"hhea"], 6).map(|v| v as i16), Some(-512));
        assert!(out.has('Ж') && !out.has('A'));
        assert!(out.tables.contains_key(b"GPOS"));
        assert!(!out.tables.contains_key(b"fvar") && !out.tables.contains_key(b"DSIG"));
    }

    #[test]
    fn a_web_font_unpacks_to_the_font_it_was_made_of() {
        use std::io::Write;
        let plain = FontFile::read(&made(1000, 400, "Web", 'Ж', &[])).unwrap();
        let (mut dir, mut data) = (Vec::new(), Vec::new());
        let start = 44 + 20 * plain.tables.len();
        for (tag, b) in &plain.tables {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
            z.write_all(b).unwrap();
            // a table that does not get smaller goes in as it is
            let packed = Some(z.finish().unwrap()).filter(|z| z.len() < b.len()).unwrap_or_else(|| b.clone());
            dir.extend_from_slice(tag);
            for v in [start + data.len(), packed.len(), b.len(), 0] {
                dir.extend_from_slice(&(v as u32).to_be_bytes());
            }
            data.extend_from_slice(&packed);
        }
        let mut woff = b"wOFFOTTO".to_vec();
        woff.extend_from_slice(&[0; 4]);
        woff.extend_from_slice(&(plain.tables.len() as u16).to_be_bytes());
        woff.resize(44, 0);
        woff.extend_from_slice(&dir);
        woff.extend_from_slice(&data);
        let out = FontFile::read(&woff).unwrap();
        assert!(out == plain);
        assert_eq!(FontFile::read(&out.bytes()).unwrap().family().as_deref(), Some("Web"));
        for n in 0..woff.len() {
            assert!(FontFile::read(&woff[..n]).is_err(), "cut at {n}");
        }
    }

    #[test]
    fn what_is_not_a_whole_font_is_refused() {
        let good = made(1000, 400, "A", 'A', &[]);
        assert!(FontFile::read(b"").is_err());
        assert!(FontFile::read(b"wOF2aaaaaaaaaaaaaaaa").is_err());
        assert!(FontFile::read(&good[..good.len() / 2]).is_err());
        for n in 0..good.len() {
            // never a panic, wherever the file ends
            let _ = FontFile::read(&good[..n]).map(|f| (f.family(), f.has('A')));
        }
    }

    #[test]
    fn every_font_of_the_game_is_read_when_the_folder_is_given() {
        let Ok(dir) = std::env::var("MM_TEST_FONTS") else {
            return;
        };
        let read = |n: &str| FontFile::read(&std::fs::read(std::path::Path::new(&dir).join(n)).unwrap()).unwrap();
        let (body, title) = (read("radiance-regular.otf"), read("reaver-bold.otf"));
        assert_eq!((body.family().as_deref(), body.weight()), (Some("Radiance"), 400));
        assert_eq!((title.family().as_deref(), title.weight()), (Some("Reaver"), 700));
        assert!(body.has('Ж') && body.has('a') && !body.has('\u{4e00}'));
        let out = FontFile::read(&title.dressed_as(&body)).unwrap();
        assert_eq!((out.family().as_deref(), out.weight()), (Some("Radiance"), 400));
    }
}
