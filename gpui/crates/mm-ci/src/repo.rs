//! Locate the repository root from cwd or the running binary.

use std::path::{Path, PathBuf};

/// Find the repository root (holding `package.json` and `gpui/Cargo.toml`) starting from cwd,
/// then from the running executable.
pub fn repo_root() -> Result<PathBuf, String> {
    let is_root =
        |p: &Path| p.join("package.json").is_file() && p.join("gpui").join("Cargo.toml").is_file();
    if let Ok(cwd) = std::env::current_dir() {
        for dir in cwd.ancestors() {
            if is_root(dir) {
                return Ok(dir.to_path_buf());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors() {
            if is_root(dir) {
                return Ok(dir.to_path_buf());
            }
        }
    }
    Err("repository root not found (run from the repository root)".into())
}
