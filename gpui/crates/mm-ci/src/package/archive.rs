//! A `.deb` without `dpkg-deb`: an `ar` archive of two gzipped `ustar` tarballs. Written directly
//! so the package comes out the same on every platform and its tests run on Windows too.

use std::collections::BTreeSet;
use std::io::Write;

use flate2::{Compression, GzBuilder};
use md5::{Digest as _, Md5};

const BLOCK: usize = 512;

#[derive(Debug, Clone)]
pub struct ArchiveFile {
    pub path: String,
    pub mode: u32,
    pub bytes: Vec<u8>,
}

fn write_octal(h: &mut [u8; BLOCK], value: u64, at: usize, length: usize) {
    let digits = format!("{value:o}");
    let width = length - 1;
    let padded = if digits.len() < width {
        format!("{}{digits}", "0".repeat(width - digits.len()))
    } else {
        digits
    };
    let src = padded.as_bytes();
    let n = src.len().min(width);
    h[at..at + n].copy_from_slice(&src[..n]);
}

fn tar_header(name: &str, mode: u32, size: usize, kind: u8, mtime: i64) -> Result<[u8; BLOCK], String> {
    if name.len() > 100 {
        return Err(format!("a name too long for a plain tar: {name}"));
    }
    let mut h = [0u8; BLOCK];
    h[..name.len()].copy_from_slice(name.as_bytes());
    write_octal(&mut h, u64::from(mode), 100, 8);
    write_octal(&mut h, 0, 108, 8); // root, whoever packs it
    write_octal(&mut h, 0, 116, 8);
    write_octal(&mut h, size as u64, 124, 12);
    write_octal(&mut h, mtime.max(0) as u64, 136, 12);
    h[148..156].copy_from_slice(b"        "); // the checksum counts itself as spaces
    h[156] = kind;
    h[257..265].copy_from_slice(b"ustar\x0000");
    h[265..269].copy_from_slice(b"root");
    h[297..301].copy_from_slice(b"root");
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    let check = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(&check.as_bytes()[..8]);
    Ok(h)
}

/// Every folder above these paths, the outer ones first.
pub fn folders_of(paths: &[&str]) -> Vec<String> {
    let mut found = BTreeSet::new();
    for p in paths {
        let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        for i in 1..parts.len() {
            found.insert(format!("/{}", parts[..i].join("/")));
        }
    }
    found.into_iter().collect()
}

/// A tar of `files` (paths starting with `/`), with the folders they lie in.
pub fn tar(files: &[ArchiveFile], mtime: i64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.extend_from_slice(&tar_header("./", 0o755, 0, b'5', mtime)?);
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for dir in folders_of(&paths) {
        out.extend_from_slice(&tar_header(&format!(".{dir}/"), 0o755, 0, b'5', mtime)?);
    }
    for f in files {
        out.extend_from_slice(&tar_header(
            &format!(".{}", f.path),
            f.mode,
            f.bytes.len(),
            b'0',
            mtime,
        )?);
        out.extend_from_slice(&f.bytes);
        let pad = (BLOCK - (f.bytes.len() % BLOCK)) % BLOCK;
        if pad > 0 {
            out.resize(out.len() + pad, 0);
        }
    }
    out.resize(out.len() + BLOCK * 2, 0);
    Ok(out)
}

/// An ar archive of `members`, in the plain form dpkg reads.
pub fn ar(members: &[(&str, &[u8])], mtime: i64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.extend_from_slice(b"!<arch>\n");
    for &(name, bytes) in members {
        let head = format!(
            "{name:<16}{mtime:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            "0",
            "0",
            "100644",
            bytes.len()
        );
        if head.len() != 60 {
            return Err(format!("a name too long for ar: {name}"));
        }
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(bytes);
        if bytes.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    Ok(out)
}

fn gzip_best(bytes: &[u8]) -> Result<Vec<u8>, String> {
    // the header node:zlib wrote on the Linux runner: no name, no time, OS 3 (Unix), level 9
    let mut enc = GzBuilder::new()
        .operating_system(3)
        .write(Vec::new(), Compression::best());
    enc.write_all(bytes).map_err(|e| format!("gzip write: {e}"))?;
    enc.finish().map_err(|e| format!("gzip finish: {e}"))
}

/// A `.deb`: dpkg wants these three members in this order.
pub fn deb(control: &[ArchiveFile], data: &[ArchiveFile], mtime: i64) -> Result<Vec<u8>, String> {
    let control_gz = gzip_best(&tar(control, mtime)?)?;
    let data_gz = gzip_best(&tar(data, mtime)?)?;
    ar(
        &[
            ("debian-binary", b"2.0\n"),
            ("control.tar.gz", &control_gz),
            ("data.tar.gz", &data_gz),
        ],
        mtime,
    )
}

/// MD5 as 32 lowercase hex characters, for the `.deb`'s `md5sums`.
pub fn md5_hex(input: &[u8]) -> String {
    crate::hex(&Md5::digest(input))
}
