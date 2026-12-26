//! Binary header readers for ELF64 (Linux), Mach-O 64 / universal (macOS) and PE32+ (Windows):
//! reads what each built binary asks its system for directly from the executable bytes.

use std::cmp::Ordering;

use indexmap::IndexMap;

fn u16_le(buf: &[u8], at: usize) -> Option<u16> {
    let s = buf.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(buf: &[u8], at: usize) -> Option<u32> {
    let s = buf.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u32_be(buf: &[u8], at: usize) -> Option<u32> {
    let s = buf.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_le(buf: &[u8], at: usize) -> Option<u64> {
    let s = buf.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn cstr_latin1(buf: &[u8], start: usize) -> Option<String> {
    let rest = buf.get(start..)?;
    let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    Some(rest[..end].iter().map(|&b| b as char).collect())
}

fn cstr_utf8(buf: &[u8], start: usize) -> Option<String> {
    let rest = buf.get(start..)?;
    let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// The libraries a 64-bit Linux program names (`DT_NEEDED`), and for each the versions of its
/// symbols the program will not start without: `{ "libc.so.6": ["GLIBC_2.34"], "libxcb.so.1": [] }`.
pub fn elf_needs(buf: &[u8]) -> Result<IndexMap<String, Vec<String>>, String> {
    let bad = |why: &str| format!("not a 64-bit Linux program: {why}");
    if buf.len() < 64 || &buf[0..4] != b"\x7fELF" {
        return Err(bad("no ELF header"));
    }
    if buf[4] != 2 || buf[5] != 1 || u16_le(buf, 18) != Some(62) {
        return Err(bad("built for another processor"));
    }
    let phoff = u64_le(buf, 32).ok_or_else(|| bad("truncated header"))?;
    let phentsize = u64::from(u16_le(buf, 54).ok_or_else(|| bad("truncated header"))?);
    let phnum = u64::from(u16_le(buf, 56).ok_or_else(|| bad("truncated header"))?);

    struct Segment {
        kind: u32,
        offset: u64,
        address: u64,
        size: u64,
    }
    let mut segments = Vec::with_capacity(phnum.min(4096) as usize);
    for i in 0..phnum {
        let at = phoff
            .checked_add(i.checked_mul(phentsize).ok_or_else(|| bad("bad phoff"))?)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| bad("bad program header"))?;
        let kind = u32_le(buf, at).ok_or_else(|| bad("truncated program header"))?;
        let offset = u64_le(buf, at + 8).ok_or_else(|| bad("truncated program header"))?;
        let address = u64_le(buf, at + 16).ok_or_else(|| bad("truncated program header"))?;
        let size = u64_le(buf, at + 32).ok_or_else(|| bad("truncated program header"))?;
        segments.push(Segment { kind, offset, address, size });
    }

    let offset_of = |address: u64| -> Result<usize, String> {
        let s = segments
            .iter()
            .find(|x| {
                x.kind == 1
                    && address >= x.address
                    && x.address.checked_add(x.size).is_some_and(|end| address < end)
            })
            .ok_or_else(|| bad("an address outside every segment"))?;
        let file_off = (address - s.address)
            .checked_add(s.offset)
            .ok_or_else(|| bad("segment offset overflow"))?;
        usize::try_from(file_off).map_err(|_| bad("segment offset overflow"))
    };

    let Some(dynamic) = segments.iter().find(|s| s.kind == 2) else {
        return Ok(IndexMap::new());
    };
    let dyn_start = usize::try_from(dynamic.offset).map_err(|_| bad("bad dynamic offset"))?;
    let dyn_end = dynamic
        .offset
        .checked_add(dynamic.size)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| bad("bad dynamic size"))?;

    let mut tags = Vec::new();
    let mut at = dyn_start;
    while at < dyn_end {
        let k = u64_le(buf, at).ok_or_else(|| bad("truncated dynamic table"))?;
        if k == 0 {
            break;
        }
        let v = u64_le(buf, at + 8).ok_or_else(|| bad("truncated dynamic table"))?;
        tags.push((k, v));
        at = at.checked_add(16).ok_or_else(|| bad("dynamic offset overflow"))?;
    }

    let find_tag = |n: u64| tags.iter().find(|(k, _)| *k == n).map(|(_, v)| *v);
    let strtab = find_tag(5).ok_or_else(|| bad("no table of names"))?;
    let strings = offset_of(strtab)?;
    let text = |n: u64| -> Result<String, String> {
        let off = usize::try_from(n)
            .ok()
            .and_then(|v| strings.checked_add(v))
            .ok_or_else(|| bad("string offset out of range"))?;
        cstr_latin1(buf, off).ok_or_else(|| bad("string outside file"))
    };

    let mut needs: IndexMap<String, Vec<String>> = IndexMap::new();
    for &(k, v) in &tags {
        if k == 1 {
            needs.insert(text(v)?, Vec::new());
        }
    }

    let Some(verneed) = find_tag(0x6fff_fffe) else {
        return Ok(needs);
    };
    let mut vn_at = offset_of(verneed)?;
    let mut left = find_tag(0x6fff_ffff).unwrap_or(0);
    while left > 0 {
        let cnt = u16_le(buf, vn_at + 2).ok_or_else(|| bad("truncated verneed"))?;
        let file_name = u32_le(buf, vn_at + 4).ok_or_else(|| bad("truncated verneed"))?;
        let aux_off = u32_le(buf, vn_at + 8).ok_or_else(|| bad("truncated verneed"))?;
        let next_off = u32_le(buf, vn_at + 12).ok_or_else(|| bad("truncated verneed"))?;
        let versions = needs.entry(text(u64::from(file_name))?).or_default();

        let mut aux = vn_at
            .checked_add(aux_off as usize)
            .ok_or_else(|| bad("verneed aux overflow"))?;
        for _ in 0..cnt {
            let flags = u16_le(buf, aux + 4).ok_or_else(|| bad("truncated vernaux"))?;
            let name = u32_le(buf, aux + 8).ok_or_else(|| bad("truncated vernaux"))?;
            let next_aux = u32_le(buf, aux + 12).ok_or_else(|| bad("truncated vernaux"))?;
            // a weak one is tried for and done without
            if flags & 2 == 0 {
                versions.push(text(u64::from(name))?);
            }
            aux = aux
                .checked_add(next_aux as usize)
                .ok_or_else(|| bad("vernaux overflow"))?;
        }
        vn_at = vn_at
            .checked_add(next_off as usize)
            .ok_or_else(|| bad("verneed next overflow"))?;
        left -= 1;
    }
    Ok(needs)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachoSlice {
    pub arch: String,
    pub minimum: Option<String>,
    pub libraries: Vec<String>,
}

/// Each program inside a Mac file: its processor, the oldest macOS it starts on, the libraries it
/// names.
pub fn macho_slices(buf: &[u8]) -> Result<Vec<MachoSlice>, String> {
    let bad = |why: &str| format!("not a 64-bit Mac program: {why}");
    if buf.len() < 32 {
        return Err(bad("too short"));
    }
    if u32_be(buf, 0) == Some(0xcafe_babe) {
        let count = u32_be(buf, 4).ok_or_else(|| bad("truncated fat header"))? as usize;
        let mut out = Vec::new();
        for i in 0..count {
            let at = 8usize
                .checked_add(i.checked_mul(20).ok_or_else(|| bad("bad fat header"))?)
                .ok_or_else(|| bad("bad fat header"))?;
            let off = u32_be(buf, at + 8).ok_or_else(|| bad("truncated fat entry"))? as usize;
            let len = u32_be(buf, at + 12).ok_or_else(|| bad("truncated fat entry"))? as usize;
            let slice = buf
                .get(off..off.checked_add(len).ok_or_else(|| bad("fat slice overflow"))?)
                .ok_or_else(|| bad("fat slice outside file"))?;
            out.extend(macho_slices(slice)?);
        }
        return Ok(out);
    }
    if u32_le(buf, 0) != Some(0xfeed_facf) {
        return Err(bad("no Mach-O header"));
    }
    let arch = match u32_le(buf, 4) {
        Some(0x0100_0007) => "x64",
        Some(0x0100_000c) => "arm64",
        _ => "unknown",
    }
    .to_string();
    let ncmds = u32_le(buf, 16).ok_or_else(|| bad("truncated Mach-O header"))?;
    let mut slice = MachoSlice {
        arch,
        minimum: None,
        libraries: Vec::new(),
    };
    let mut at = 32usize;
    for _ in 0..ncmds {
        let command = u32_le(buf, at).ok_or_else(|| bad("truncated load command"))?;
        let cmdsize = u32_le(buf, at + 4).ok_or_else(|| bad("truncated load command"))? as usize;
        if cmdsize < 8 || at.checked_add(cmdsize).is_none_or(|end| end > buf.len()) {
            return Err(bad("invalid load command size"));
        }
        // LC_BUILD_VERSION, or LC_VERSION_MIN_MACOSX of an older linker
        let version_off = match command {
            0x32 => Some(12usize),
            0x24 => Some(8usize),
            _ => None,
        };
        if let Some(off) = version_off {
            let v = u32_le(buf, at + off).ok_or_else(|| bad("truncated version command"))?;
            slice.minimum = Some(format!("{}.{}", v >> 16, (v >> 8) & 0xff));
        }
        // LC_LOAD_DYLIB, and its weak, re-exported and lazy kinds
        if matches!(command, 0xc | 0x8000_0018 | 0x8000_001f | 0x20) {
            let name_off = u32_le(buf, at + 8).ok_or_else(|| bad("truncated dylib command"))? as usize;
            let from = at.checked_add(name_off).ok_or_else(|| bad("dylib name overflow"))?;
            let name = cstr_utf8(buf, from).ok_or_else(|| bad("dylib name outside file"))?;
            slice.libraries.push(name);
        }
        at += cmdsize;
    }
    Ok(vec![slice])
}

/// The DLLs a 64-bit Windows PE32+ exe asks Windows for, delay-loaded ones included, in the order
/// it names them.
pub fn imported_dlls(buf: &[u8]) -> Result<Vec<String>, String> {
    let bad = |why: &str| format!("not a 64-bit Windows program: {why}");
    if buf.len() < 64 || &buf[0..2] != b"MZ" {
        return Err(bad("no MZ header"));
    }
    let pe = u32_le(buf, 0x3c).ok_or_else(|| bad("no PE header"))? as usize;
    if pe.checked_add(24).is_none_or(|end| end > buf.len()) || &buf[pe..pe + 4] != b"PE\0\0" {
        return Err(bad("no PE header"));
    }
    if u16_le(buf, pe + 4) != Some(0x8664) {
        return Err(bad("built for another processor"));
    }
    let opt = pe + 24;
    if u16_le(buf, opt) != Some(0x20b) {
        return Err(bad("not PE32+"));
    }
    let opt_size = u16_le(buf, pe + 20).ok_or_else(|| bad("truncated COFF header"))? as usize;
    let sections = opt.checked_add(opt_size).ok_or_else(|| bad("bad optional header size"))?;
    let count = u16_le(buf, pe + 6).ok_or_else(|| bad("truncated COFF header"))? as usize;

    let offset_of = |rva: u32| -> Result<usize, String> {
        let rva64 = u64::from(rva);
        for i in 0..count {
            let s = sections
                .checked_add(i.checked_mul(40).ok_or_else(|| bad("section table overflow"))?)
                .ok_or_else(|| bad("section table overflow"))?;
            let vsize = u32_le(buf, s + 8).ok_or_else(|| bad("truncated section header"))?;
            let start = u64::from(u32_le(buf, s + 12).ok_or_else(|| bad("truncated section header"))?);
            let rsize = u32_le(buf, s + 16).ok_or_else(|| bad("truncated section header"))?;
            let raw = u64::from(u32_le(buf, s + 20).ok_or_else(|| bad("truncated section header"))?);
            let size = u64::from(vsize.max(rsize));
            if rva64 >= start && rva64 < start + size {
                return usize::try_from((rva64 - start) + raw)
                    .map_err(|_| bad("section offset overflow"));
            }
        }
        Err(bad("an address outside every section"))
    };

    let directories = u32_le(buf, opt + 108).ok_or_else(|| bad("truncated optional header"))? as usize;
    let mut names = Vec::new();
    let mut read_table = |index: usize, entry: usize, name_at: usize| -> Result<(), String> {
        let rva = if index < directories {
            u32_le(buf, opt + 112 + index * 8).ok_or_else(|| bad("truncated data directory"))?
        } else {
            0
        };
        if rva == 0 {
            return Ok(());
        }
        let mut at = offset_of(rva)?;
        loop {
            let name = u32_le(buf, at + name_at).ok_or_else(|| bad("truncated import table"))?;
            if name == 0 {
                return Ok(());
            }
            let from = offset_of(name)?;
            names.push(cstr_latin1(buf, from).ok_or_else(|| bad("import name outside file"))?);
            at = at.checked_add(entry).ok_or_else(|| bad("import table overflow"))?;
        }
    };
    read_table(1, 20, 12)?; // the import table
    read_table(13, 32, 4)?; // the delay-load one
    Ok(names)
}

/// `11.0` before `12.3` before `12.10`: `Less` when `a` is the older.
pub fn compare_numbers(a: &str, b: &str) -> Ordering {
    let parse = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect() };
    let x = parse(a);
    let y = parse(b);
    for i in 0..x.len().max(y.len()) {
        let xi = x.get(i).copied().unwrap_or(0);
        let yi = y.get(i).copied().unwrap_or(0);
        if xi != yi {
            return xi.cmp(&yi);
        }
    }
    Ordering::Equal
}
