//! Shared release metadata, version checks, update feeds (`latest*.yml`, `portable.yml`) and
//! hashing helpers used by `package-linux`, `package-mac`, `package-win`, `sbom`, `licences` and
//! `aur`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use sha2::{Digest as _, Sha512};

use crate::radar::time::civil_from_days;
use crate::sandbox::tree::sha256_hex;

pub const PRODUCT: &str = "Dota 2 Mod Manager";
pub const PORTABLE_FILE: &str = "Dota-2-Mod-Manager-Portable.exe";

#[derive(Debug, Clone)]
pub struct PackageJson {
    pub name: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub product_name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub license: String,
    pub homepage: String,
}

pub fn read_package(root: &Path) -> Result<PackageJson, String> {
    let path = root.join("package.json");
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let field = |k: &str| {
        val.get(k)
            .and_then(serde_json::Value::as_str)
            .map(String::from)
            .ok_or_else(|| format!("{}: missing {k}", path.display()))
    };
    Ok(PackageJson {
        name: field("name")?,
        product_name: field("productName")?,
        version: field("version")?,
        description: field("description")?,
        author: field("author")?,
        license: field("license")?,
        homepage: field("homepage")?,
    })
}

/// True iff `version` matches `^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$`.
pub fn is_release_version(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (version, None),
    };
    let mut parts = core.split('.');
    let valid_core = (0..3).all(|_| {
        parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    }) && parts.next().is_none();
    if !valid_core {
        return false;
    }
    match pre {
        None => true,
        Some(p) => {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        }
    }
}

/// The version asked for, or package.json's: x.y.z or x.y.z-beta.n, with a tag's leading `v`
/// taken off.
pub fn release_version(asked: Option<&str>, pkg: &PackageJson) -> Result<String, String> {
    let raw = asked.filter(|s| !s.is_empty()).unwrap_or(&pkg.version);
    let version = raw.strip_prefix('v').unwrap_or(raw);
    if !is_release_version(version) {
        return Err(format!("bad version \"{version}\": x.y.z or x.y.z-beta.n"));
    }
    Ok(version.to_string())
}

pub fn sha512_base64(bytes: &[u8]) -> String {
    let digest = Sha512::digest(bytes);
    base64::engine::general_purpose::STANDARD.encode(digest)
}

pub fn now_utc_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Format UTC epoch milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ`, matching JS `Date.toISOString()`.
pub fn format_iso_millis(millis: i64) -> String {
    let total_secs = millis.div_euclid(1_000);
    let ms = millis.rem_euclid(1_000);
    let days = total_secs.div_euclid(86_400);
    let rem = total_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = rem / 3_600;
    let mm = (rem % 3_600) / 60;
    let ss = rem % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{ms:03}Z")
}

/// Generate a random UUID v4 string (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`).
pub fn random_uuid_v4() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| format!("random bytes: {e}"))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = crate::hex(&b);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// `latest.yml` and `latest-linux.yml` as electron-builder writes them. `path` and the outer
/// `sha512` repeat the first file: older electron-updaters read those, and `mm-ci aur` does.
pub fn update_yml(version: &str, files: &[(&str, &[u8])], date_iso: &str) -> Result<String, String> {
    if files.is_empty() {
        return Err("update_yml needs at least one file".into());
    }
    let mut listed: Vec<(&str, usize, String)> = Vec::with_capacity(files.len());
    for &(file, bytes) in files {
        listed.push((file, bytes.len(), sha512_base64(bytes)));
    }
    let mut lines = vec![format!("version: {version}"), "files:".to_string()];
    for (file, size, sha512) in &listed {
        lines.push(format!("  - url: {file}"));
        lines.push(format!("    sha512: {sha512}"));
        lines.push(format!("    size: {size}"));
    }
    lines.push(format!("path: {}", listed[0].0));
    lines.push(format!("sha512: {}", listed[0].2));
    lines.push(format!("releaseDate: '{date_iso}'"));
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// Contents of `portable.yml` for the built portable exe.
pub fn portable_yml(version: &str, file: &str, bytes: &[u8]) -> String {
    let ver = version.strip_prefix('v').unwrap_or(version);
    [
        format!("version: {ver}"),
        format!("file: {file}"),
        format!("size: {}", bytes.len()),
        format!("sha256: {}", sha256_hex(bytes)),
        String::new(),
    ]
    .join("\n")
}

/// Write `portable.yml` beside the built portable exe in `dist_dir`.
pub fn build_portable_manifest(
    dist_dir: &Path,
    version: &str,
    file: &str,
) -> Result<(PathBuf, String), String> {
    let exe = dist_dir.join(file);
    let buf = fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let text = portable_yml(version, file, &buf);
    let out = dist_dir.join("portable.yml");
    fs::write(&out, &text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok((out, text))
}

/// Resolve a path against the current working directory if relative, matching Node's `path.resolve`.
pub fn resolve_path(p: &Path) -> Result<PathBuf, String> {
    if p.is_absolute() {
        Ok(clean_lexical(p))
    } else {
        let cwd = std::env::current_dir().map_err(|e| format!("current_dir: {e}"))?;
        Ok(clean_lexical(&cwd.join(p)))
    }
}

/// Lexically collapse `.` and `..` components without touching the filesystem.
pub fn clean_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Make a unique temporary working directory under `std::env::temp_dir()`.
pub fn make_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let mut rand = [0u8; 6];
    for _ in 0..32 {
        getrandom::fill(&mut rand).map_err(|e| format!("random bytes: {e}"))?;
        let candidate = base.join(format!("{prefix}{}", crate::hex(&rand)));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", candidate.display())),
        }
    }
    Err(format!("could not create temp directory under {}", base.display()))
}

/// RAII cleanup guard for a temporary directory.
pub struct TempDirGuard(pub PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = crate::sandbox::tree::remove_tree_no_follow(&self.0);
    }
}
